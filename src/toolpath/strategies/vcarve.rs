//! V-carve tool. With a V-bit the depth at a point is its distance from the nearest edge divided by
//! tan(half the tip angle): the cone then just touches the edge, so the groove's rim is the outline.
//!
//! - **Areas** (closed outlines, letters): the cutter runs once along the area's centre lines
//!   ([`shape_edit::medial`]), at every point as deep as its distance to the edge allows, so each
//!   stroke becomes one clean V and sharp corners are carved out into their tips. Where the area is
//!   wider than the cutter can reach (its diameter, the toolpath's depth or the flat-depth limit),
//!   the floor is cleared flat at that depth with offset rings.
//! - **Lines** (open vectors): the cutter runs right on the line at full depth and comes up towards
//!   each end, so the groove ends exactly where the line ends and never runs past it — the line's
//!   length comes before the depth (a short line is carved shallower).
//!
//! Like every cutter it goes down in passes no deeper than its stepdown, until the depth is reached.
//!
//! Parts and lines are cut one after the other, each starting near where the last one ended.

use crate::geom::{dist, Contour, Pt, Region};
use crate::toolpath::{pass_depths, ring_dir, CutContext, Out, ToolpathKind};
use serde::{Deserialize, Serialize};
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

pub struct VCarveTool {
    /// Flat-depth limit: the deepest the V may go before the floor is cleared flat (0 = no limit,
    /// only the cutter and the toolpath's depth limit it).
    pub max_depth: f64,
    /// Whether the cutter fills a shape's area or just follows its outline (see [`VMode`]).
    pub mode: VMode,
}

/// How a V-carve treats a closed shape.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum VMode {
    /// Fill the area: run the centre lines of every stroke, deepen by the distance to the edge, and
    /// clear the floor flat where it is wider than the cutter reaches. For lettering and signs.
    #[default]
    Fill,
    /// Follow the outline: the cutter runs right on the line (centre of the groove on the outline),
    /// pass after pass down to full depth, like engraving a contour — for cutting a circle or a
    /// shape's edge, not its area.
    OnLine,
}

impl ToolpathKind for VCarveTool {
    fn label(&self) -> String {
        t!("V-Carving")
    }

    fn cut(&self, out: &mut Out, cx: &CutContext) -> Option<String> {
        let carve = Carve::of(self, cx);
        out.set_top(carve.top);
        // follow the outline: the cutter runs on every contour (closed or open) down to full depth, the
        // groove centred on the line — no area fill, no floor clearing
        if self.mode == VMode::OnLine {
            for c in cx.contours.iter().filter(|c| c.pts.len() >= 2) {
                carve.on_line(out, &c.pts, c.closed);
            }
            out.retract();
            return None;
        }
        let region = Region::from_contours(cx.contours);
        let mut parts = region.parts();
        let mut lines: Vec<&Contour> = cx.contours.iter().filter(|c| !c.closed && c.pts.len() >= 2).collect();
        // nearest next: a part (all its centre lines and its flat floor), or an open line
        while !parts.is_empty() || !lines.is_empty() {
            let here = [out.cur()[0], out.cur()[1]];
            let part_at = parts.iter().enumerate().map(|(i, p)| (i, near_dist(&p.rings().into_iter().flat_map(|r| r.pts).collect::<Vec<_>>(), here))).min_by(|a, b| a.1.total_cmp(&b.1));
            let line_at = lines.iter().enumerate().map(|(i, c)| (i, dist(c.pts[0], here).min(dist(*c.pts.last().unwrap(), here)))).min_by(|a, b| a.1.total_cmp(&b.1));
            match (part_at, line_at) {
                (Some((i, a)), Some((_, b))) if a <= b => carve.area(out, &parts.remove(i)),
                (Some((i, _)), None) => carve.area(out, &parts.remove(i)),
                (_, Some((j, _))) => carve.line(out, &lines.remove(j).pts),
                (None, None) => break,
            }
        }
        out.retract();
        None
    }
}

/// How deep the cutter goes for a given distance to the edge.
#[derive(Clone, Copy)]
struct Carve<'a> {
    /// tan(half the tip angle): horizontal reach per mm of depth.
    tan: f64,
    /// The material's top here (the start depth).
    top: f64,
    /// The deepest the V goes, below `top`.
    deepest: f64,
    tool: &'a crate::tools::Tool,
}

impl<'a> Carve<'a> {
    fn of(tool: &VCarveTool, cx: &CutContext<'a>) -> Self {
        let tan = (cx.tool.angle.max(10.0) / 2.0).to_radians().tan();
        let top = -cx.start_depth;
        // the cone is only as deep as the cutter is wide; the toolpath's depth and the flat-depth
        // limit stop it sooner
        let mut deepest = cx.radius() / tan;
        deepest = deepest.min((cx.cut_depth - cx.start_depth).max(0.01));
        if tool.max_depth > 0.0 {
            deepest = deepest.min(tool.max_depth);
        }
        Carve { tan, top, deepest, tool: cx.tool }
    }

    /// The passes down to `deepest`, each no deeper than the stepdown: the carve limited to the
    /// pass's depth, and the depth the passes before it reached.
    fn passes(&self) -> Vec<(Carve<'a>, f64)> {
        let mut done = 0.0;
        pass_depths(0.0, self.deepest, self.tool.stepdown)
            .into_iter()
            .map(|z| {
                let pass = (Carve { deepest: -z, ..*self }, done);
                done = -z;
                pass
            })
            .collect()
    }

    /// The cutter's height where the nearest edge is `reach` away.
    fn z(&self, reach: f64) -> f64 {
        self.top - (reach / self.tan).min(self.deepest)
    }

    /// One connected area: its centre lines, then the flat floor where it is wider than the cone.
    fn area(&self, out: &mut Out, part: &Region) {
        let (lo, hi) = part.rings().iter().flat_map(|r| r.pts.iter()).fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
        let spacing = (dist(lo, hi) * SPACING_SHARE).clamp(MIN_SPACING, MAX_SPACING);
        let lines = centre_lines(part, spacing);
        // the rings that clear the floor, the same in every pass
        let mut floor: Vec<Vec<Pt>> = vec![];
        let mut d = self.deepest * self.tan;
        loop {
            let rings = part.offset(-d).rings();
            if rings.is_empty() {
                break;
            }
            floor.extend(rings.iter().map(|r| ring_dir(r, true)));
            d += self.tool.stepover.max(0.1);
        }
        for (pass, done) in self.passes() {
            out.set_top(self.top - done);
            // a line the passes before already cut to its full depth is finished
            let mut left: Vec<&CentreLine> = lines.iter().filter(|l| l.reach.iter().any(|r| r / self.tan > done + 1e-9)).collect();
            while !left.is_empty() {
                let here = [out.cur()[0], out.cur()[1]];
                let (i, _) = left.iter().enumerate().map(|(i, l)| (i, near_dist(&l.pts, here))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                pass.follow(out, left.remove(i), here);
            }
            for ring in &floor {
                out.cut_ring(ring, pass.top - pass.deepest, None);
            }
            out.retract();
        }
    }

    /// Run along one centre line at the depth its reach allows, from its end nearest `here`.
    fn follow(&self, out: &mut Out, line: &CentreLine, here: Pt) {
        let mut pts: Vec<(Pt, f64)> = line.pts.iter().copied().zip(line.reach.iter().map(|&r| self.z(r))).collect();
        if line.closed {
            let k = pts.iter().enumerate().min_by(|a, b| dist(a.1 .0, here).total_cmp(&dist(b.1 .0, here))).map(|(k, _)| k).unwrap_or(0);
            pts.rotate_left(k);
            pts.push(pts[0]);
        } else if dist(pts.last().unwrap().0, here) < dist(pts[0].0, here) {
            pts.reverse();
        }
        self.cut_along(out, &pts);
    }

    /// An open line in passes, as far down as its length allows.
    fn line(&self, out: &mut Out, line: &[Pt]) {
        let half: f64 = line.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>() / 2.0;
        for (pass, done) in self.passes() {
            if half / self.tan > done + 1e-9 {
                pass.line_pass(out, line);
            }
        }
    }

    /// One pass of an open line: right on it, the pass's depth in the middle, coming up to the top
    /// at both ends so the groove (as wide as it is deep) ends exactly at the line's ends.
    fn line_pass(&self, out: &mut Out, line: &[Pt]) {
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
        let ramp = self.deepest * self.tan;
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
                ([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], self.z(s.min(len - s)))
            })
            .collect();
        self.cut_along(out, &pts);
        out.retract();
    }

    /// Come down at the first point and feed through the rest, each at its own depth.
    fn cut_along(&self, out: &mut Out, pts: &[(Pt, f64)]) {
        let Some(&(p, z)) = pts.first() else { return };
        let cur = out.cur();
        // the next line starts where the last one ended (a junction): go on without lifting
        if !(dist([cur[0], cur[1]], p) < 1e-6 && cur[2] <= self.top + 1e-6) {
            out.go_to([p[0], p[1], z]);
        } else if (cur[2] - z).abs() > 1e-9 {
            // the next pass starts here: down to its depth first, not sloping along the line
            out.feed([p[0], p[1], z]);
        }
        for &(p, z) in &pts[1..] {
            out.feed([p[0], p[1], z]);
        }
    }

    /// Follow a contour: the cutter runs right on it, pass after pass down to full depth, the
    /// V-groove centred on the line. A closed contour is cut round (back to its first point); an
    /// open one end to end, back and forth.
    fn on_line(&self, out: &mut Out, pts: &[Pt], closed: bool) {
        for (i, (pass, _)) in self.passes().into_iter().enumerate() {
            let z = pass.top - pass.deepest;
            let mut ring: Vec<(Pt, f64)> = pts.iter().map(|&p| (p, z)).collect();
            if closed {
                ring.push((pts[0], z));
            } else if i % 2 == 1 {
                ring.reverse();
            }
            self.cut_along(out, &ring);
        }
    }
}

/// The distance from `p` to the nearest of `pts`.
fn near_dist(pts: &[Pt], p: Pt) -> f64 {
    pts.iter().map(|q| dist(*q, p)).fold(f64::MAX, f64::min)
}

#[cfg(test)]
mod tests {
    use super::VMode;
    use crate::tools::{Tool, ToolKind, ToolLibrary};
    use crate::toolpath::{default_toolpath, Job, Strategy, Toolpath};
    use shape_edit::{Item, Rect};

    fn vbit() -> Tool {
        Tool { name: "V".into(), kind: ToolKind::VBit, diameter: 12.0, angle: 90.0, feed: 1000.0, plunge: 300.0, rpm: 13000, stepdown: 2.0, stepover: 0.5 }
    }

    fn carve(shape: impl Into<shape_edit::Shape>, depth: f64, flat: f64) -> Toolpath {
        carve_mode(shape, depth, flat, VMode::Fill)
    }

    fn carve_mode(shape: impl Into<shape_edit::Shape>, depth: f64, flat: f64, mode: VMode) -> Toolpath {
        let job = Job::default();
        let mut tp = default_toolpath("vcarve", &ToolLibrary::load(), &job, vec![1]);
        tp.strategy = Strategy::VCarve { max_depth: flat, mode };
        tp.tool = vbit();
        tp.start_depth = 0.0;
        tp.cut_depth = depth;
        tp.compute(&job, &[Item::new(1, shape)]);
        tp
    }

    fn cuts(tp: &Toolpath) -> Vec<[f64; 3]> {
        tp.moves.iter().filter(|m| !m.rapid).map(|m| m.to).collect()
    }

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

    #[test]
    fn both_modes_go_down_in_passes_of_the_stepdown() {
        // 5 mm with a 2 mm stepdown: three equal passes
        let levels = [-5.0 / 3.0, -10.0 / 3.0, -5.0];
        let circle = shape_edit::Circle::new([50.0, 50.0], 20.0);
        for mode in [VMode::OnLine, VMode::Fill] {
            let tp = carve_mode(circle.clone(), 5.0, 0.0, mode);
            let c = cuts(&tp);
            let first = |z: f64| c.iter().position(|p| p[2] < z + 1e-6).unwrap_or_else(|| panic!("{mode:?}: never down to {z}"));
            assert!(first(levels[0]) < first(levels[1]) && first(levels[1]) < first(levels[2]), "{mode:?}: level after level");
            assert!(c.iter().all(|p| p[2] >= -5.0 - 1e-9), "{mode:?}");
            // before a level is reached, the one above it was cut
            let (a, b) = (first(levels[0]), first(levels[1]));
            assert!(c[a..b].iter().filter(|p| (p[2] - levels[0]).abs() < 1e-6).count() > 20, "{mode:?}: the first pass goes all round");
        }
        // on the line every pass runs round completely, without sloping into the next one
        let c = cuts(&carve_mode(circle, 5.0, 0.0, VMode::OnLine));
        assert!(c.iter().all(|p| levels.iter().any(|z| (p[2] - z).abs() < 1e-6)));
    }

    #[test]
    fn on_line_follows_the_outline_at_full_depth_instead_of_filling() {
        // a circle of radius 20: "fill" carves its area (the cutter stays well inside the rim);
        // "on the line" runs the cutter right on the rim at full depth
        let circle = shape_edit::Circle::new([50.0, 50.0], 20.0);
        let fill = carve_mode(circle.clone(), 4.0, 0.0, VMode::Fill);
        let line = carve_mode(circle, 4.0, 0.0, VMode::OnLine);
        let radius = |tp: &Toolpath| -> (f64, f64) {
            let rs: Vec<f64> = tp.moves.iter().filter(|m| !m.rapid).map(|m| ((m.to[0] - 50.0).powi(2) + (m.to[1] - 50.0).powi(2)).sqrt()).collect();
            (rs.iter().cloned().fold(f64::MAX, f64::min), rs.iter().cloned().fold(0.0, f64::max))
        };
        // on the line: every cut sits on the rim (r ≈ 20)
        let (lo, hi) = radius(&line);
        assert!(lo > 19.5 && hi < 20.5, "on-line cuts hug the rim: {lo}..{hi}");
        assert!(cuts(&line).iter().all(|p| [-2.0, -4.0].iter().any(|z| (p[2] - z).abs() < 1e-6)), "two passes of 2 mm");
        // fill: the cutter reaches the centre area (small radii appear)
        let (flo, _) = radius(&fill);
        assert!(flo < 10.0, "fill reaches inward, min radius {flo}");
    }
}
