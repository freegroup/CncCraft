//! V-carving that fills a shape.
//!
//! - **Areas** (closed outlines, letters): the cutter runs along the area's centre lines
//!   ([`shape_edit::medial`]), at every point as deep as its distance to the edge allows, so each
//!   stroke becomes one clean V and sharp corners are carved out into their tips. Where the area is
//!   wider than the cutter can reach (its diameter, the toolpath's depth or the flat-depth limit),
//!   the floor is cleared flat at that depth with offset rings.
//! - **Lines** (open vectors): the cutter runs right on the line at full depth and comes up towards
//!   each end, so the groove ends exactly where the line ends and never runs past it — the line's
//!   length comes before the depth (a short line is carved shallower).
//!
//! Parts and lines are cut one after the other, each starting near where the last one ended.

use super::vcarve::Carve;
use crate::geom::{dist, Contour, Pt, Region};
use crate::toolpath::{ring_dir, Keep, CutContext, Out};
use shape_edit::medial::{centre_lines, CentreLine};

/// The centre lines are worked out on points about this share of a part's size apart, kept
/// between [`MIN_SPACING`] and [`MAX_SPACING`] mm (estimated: fine enough for smooth lines in
/// letters, coarse enough to stay quick).
const SPACING_SHARE: f64 = 1.0 / 250.0;
const MIN_SPACING: f64 = 0.05;
const MAX_SPACING: f64 = 0.25;
/// Points along a carved line are at most this far apart (mm), so the depth follows the line's
/// ramps smoothly.
const LINE_STEP: f64 = 0.2;

pub(super) fn cut(carve: &Carve, out: &mut Out, cx: &CutContext) {
    let region = Region::from_contours(cx.contours);
    let mut parts = region.parts();
    let mut lines: Vec<&Contour> = cx.contours.iter().filter(|c| !c.closed && c.pts.len() >= 2).collect();
    // nearest next: a part (all its centre lines and its flat floor), or an open line
    while !parts.is_empty() || !lines.is_empty() {
        let here = [out.cur()[0], out.cur()[1]];
        let part_at = parts.iter().enumerate().map(|(i, p)| (i, near_dist(&p.rings().into_iter().flat_map(|r| r.pts).collect::<Vec<_>>(), here))).min_by(|a, b| a.1.total_cmp(&b.1));
        let line_at = lines.iter().enumerate().map(|(i, c)| (i, dist(c.pts[0], here).min(dist(*c.pts.last().unwrap(), here)))).min_by(|a, b| a.1.total_cmp(&b.1));
        match (part_at, line_at) {
            (Some((i, a)), Some((_, b))) if a <= b => area(carve, out, &parts.remove(i)),
            (Some((i, _)), None) => area(carve, out, &parts.remove(i)),
            (_, Some((j, _))) => line(carve, out, &lines.remove(j).pts),
            (None, None) => break,
        }
    }
}

/// One connected area: its centre lines, then the flat floor where it is wider than the cone.
fn area(carve: &Carve, out: &mut Out, part: &Region) {
    let (lo, hi) = part.rings().iter().flat_map(|r| r.pts.iter()).fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
    let spacing = (dist(lo, hi) * SPACING_SHARE).clamp(MIN_SPACING, MAX_SPACING);
    let lines = centre_lines(part, spacing);
    // the rings that clear the floor, the same in every pass
    let mut floor: Vec<Vec<Pt>> = vec![];
    let mut d = carve.deepest * carve.tan;
    loop {
        let rings = part.offset(-d).rings();
        if rings.is_empty() {
            break;
        }
        floor.extend(rings.iter().map(|r| ring_dir(r, true, Keep::Around)));
        d += carve.tool.stepover.max(0.1);
    }
    for (pass, done) in carve.passes() {
        out.set_top(carve.top - done);
        // a line the passes before already cut to its full depth is finished
        let mut left: Vec<&CentreLine> = lines.iter().filter(|l| l.reach.iter().any(|r| r / carve.tan > done + 1e-9)).collect();
        while !left.is_empty() {
            let here = [out.cur()[0], out.cur()[1]];
            let (i, _) = left.iter().enumerate().map(|(i, l)| (i, near_dist(&l.pts, here))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            follow(&pass, out, left.remove(i), here);
        }
        for ring in &floor {
            out.cut_ring(ring, pass.top - pass.deepest, None);
        }
        out.retract();
    }
}

/// Run along one centre line at the depth its reach allows, from its end nearest `here`.
fn follow(carve: &Carve, out: &mut Out, line: &CentreLine, here: Pt) {
    let mut pts: Vec<(Pt, f64)> = line.pts.iter().copied().zip(line.reach.iter().map(|&r| carve.z(r))).collect();
    if line.closed {
        let k = pts.iter().enumerate().min_by(|a, b| dist(a.1 .0, here).total_cmp(&dist(b.1 .0, here))).map(|(k, _)| k).unwrap_or(0);
        pts.rotate_left(k);
        pts.push(pts[0]);
    } else if dist(pts.last().unwrap().0, here) < dist(pts[0].0, here) {
        pts.reverse();
    }
    carve.cut_along(out, &pts);
}

/// An open line in passes, as far down as its length allows.
fn line(carve: &Carve, out: &mut Out, line: &[Pt]) {
    let half: f64 = line.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>() / 2.0;
    for (pass, done) in carve.passes() {
        if half / carve.tan > done + 1e-9 {
            line_pass(&pass, out, line);
        }
    }
}

/// One pass of an open line: right on it, the pass's depth in the middle, coming up to the top
/// at both ends so the groove (as wide as it is deep) ends exactly at the line's ends.
fn line_pass(carve: &Carve, out: &mut Out, line: &[Pt]) {
    let here = [out.cur()[0], out.cur()[1]];
    let mut line = line.to_vec();
    if dist(*line.last().unwrap(), here) < dist(line[0], here) {
        line.reverse();
    }
    let mut cum = vec![0.0];
    for w in line.windows(2) {
        cum.push(cum.last().unwrap() + dist(w[0], w[1]));
    }
    let len = *cum.last().unwrap();
    if len < 1e-9 {
        return;
    }
    // positions along the line: its corners, an even spread, and where the end ramps level off
    let ramp = carve.deepest * carve.tan;
    let n = (len / LINE_STEP).ceil() as usize;
    let mut at: Vec<f64> = cum.clone();
    at.extend((1..n).map(|i| len * i as f64 / n as f64));
    at.extend([ramp, len - ramp].into_iter().filter(|s| *s > 0.0 && *s < len));
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let mut seg = 0;
    let pts: Vec<(Pt, f64)> = at
        .iter()
        .map(|&s| {
            while seg + 2 < cum.len() && cum[seg + 1] < s {
                seg += 1;
            }
            let f = ((s - cum[seg]) / (cum[seg + 1] - cum[seg]).max(1e-12)).clamp(0.0, 1.0);
            let (a, b) = (line[seg], line[seg + 1]);
            ([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], carve.z(s.min(len - s)))
        })
        .collect();
    carve.cut_along(out, &pts);
    out.retract();
}

/// The distance from `p` to the nearest of `pts`.
fn near_dist(pts: &[Pt], p: Pt) -> f64 {
    pts.iter().map(|q| dist(*q, p)).fold(f64::MAX, f64::min)
}

#[cfg(test)]
mod tests {
    use crate::toolpath::strategies::vcarve::tests::{carve, cuts};
    use shape_edit::Rect;

    #[test]
    fn a_bar_is_carved_along_its_middle_at_half_its_width() {
        // 40 × 6 with a 90° bit: down the middle at 3 mm deep, into the corners, nothing outside
        let tp = carve(Rect::new([50.0, 50.0], 40.0, 6.0), 10.0, 0.0);
        let c = cuts(&tp);
        let deepest = c.iter().map(|p| p[2]).fold(0.0, f64::min);
        assert!((deepest + 3.0).abs() < 0.05, "deepest {deepest}");
        for p in &c {
            // the cone never reaches past the outline
            let r = -p[2];
            assert!(p[0] - r >= 30.0 - 1e-3 && p[0] + r <= 70.0 + 1e-3 && p[1] - r >= 47.0 - 1e-3 && p[1] + r <= 53.0 + 1e-3, "{p:?} cuts past the edge");
        }
        assert!(c.iter().any(|p| (p[0] - 30.0).abs() < 0.05 && (p[1] - 47.0).abs() < 0.05), "into the corner");
        assert!(c.len() < 2000, "one line down the middle, not hundreds of rings: {}", c.len());
    }

    #[test]
    fn wider_than_the_flat_depth_allows_the_floor_is_cleared_flat() {
        let tp = carve(Rect::new([50.0, 50.0], 40.0, 20.0), 10.0, 2.0);
        let c = cuts(&tp);
        assert!(c.iter().all(|p| p[2] >= -2.0 - 1e-9));
        // the floor ring at the flat depth runs 2 mm in from the edge
        assert!(c.iter().any(|p| (p[2] + 2.0).abs() < 1e-9 && (p[0] - 32.0).abs() < 0.05));
    }

    #[test]
    fn an_open_line_is_carved_on_the_line_and_comes_up_at_its_ends() {
        // a 30 mm line, 4 mm deep: it ramps 4 mm long at each end, so the groove ends at the line's ends
        let line = shape_edit::Path::new(vec![[10.0, 20.0], [40.0, 20.0]], false);
        let tp = carve(line, 4.0, 0.0);
        let c = cuts(&tp);
        assert!(c.iter().all(|p| (p[1] - 20.0).abs() < 1e-9), "right on the line");
        for p in &c {
            let to_end = (p[0] - 10.0).min(40.0 - p[0]);
            assert!(-p[2] <= to_end + 1e-9, "{p:?}: the groove would run past the end");
        }
        let deepest = c.iter().map(|p| p[2]).fold(0.0, f64::min);
        assert!((deepest + 4.0).abs() < 1e-9);
        assert!(c.iter().any(|p| (p[0] - 25.0).abs() < 0.2 && (p[2] + 4.0).abs() < 1e-9), "full depth in the middle");
        // a short line: the length comes first, it is carved shallower
        let short = carve(shape_edit::Path::new(vec![[10.0, 20.0], [14.0, 20.0]], false), 4.0, 0.0);
        let deepest = cuts(&short).iter().map(|p| p[2]).fold(0.0, f64::min);
        assert!((deepest + 2.0).abs() < 1e-9, "{deepest}");
    }

    #[test]
    fn lettering_is_carved_quickly_and_never_past_its_outline() {
        let text = shape_edit::Text::new([150.0, 100.0], "CncCraft", 40.0);
        let area = shape_edit::Region::of(&text.clone().into());
        let started = std::time::Instant::now();
        let tp = carve(text, 10.0, 0.0);
        let took = started.elapsed();
        assert!(took.as_secs_f64() < 5.0, "took {took:?}");
        let c = cuts(&tp);
        let inside = c.iter().filter(|p| p[2] < -0.05).all(|p| area.contains([p[0], p[1]]));
        assert!(inside, "every cut below the top lies in the letters");
        let minutes = tp.stats().minutes;
        eprintln!("{} cuts, {minutes:.1} min, computed in {took:?}", c.len());
    }

    #[test]
    fn the_cutter_never_goes_deeper_than_the_max_depth_however_wide_the_stroke() {
        // big letters and a long line, wide enough for 6 mm with this cutter: 4 mm set, 4 mm cut;
        // the stroke's width only ever stops it sooner
        for (depth, flat) in [(4.0, 0.0), (4.0, 8.0), (2.5, 3.0)] {
            for shape in [shape_edit::Shape::from(shape_edit::Text::new([150.0, 100.0], "Te", 80.0)), shape_edit::Path::new(vec![[10.0, 20.0], [80.0, 20.0]], false).into()] {
                let tp = carve(shape, depth, flat);
                let deepest = tp.moves.iter().map(|m| m.to[2]).fold(0.0, f64::min);
                assert!(deepest >= -depth - 1e-9, "max depth {depth}: cut to {deepest}");
                assert!((deepest + depth).abs() < 1e-6, "wide enough to reach {depth}: {deepest}");
            }
        }
    }
}
