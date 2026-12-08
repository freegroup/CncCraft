//! The tool's outline, traced on the sheet seen straight from above ([`crate::view::rectify`]):
//! what is darker than the threshold is tool, the rest paper. The edge between the two is
//! followed between the pixels (marching squares), so it sits finer than a pixel; the largest
//! dark shape is the tool (one tool to a picture), the paper inside it its holes. Then it is made
//! smooth and spare of points, and can be turned.

use crate::{Gray, Mm};
use std::collections::HashMap;

/// What the person sets in the dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Darker than this (0–255) is tool.
    pub threshold: u8,
    /// Shapes and holes smaller than this many mm² are left out (crumbs, dust, a shadow's rest).
    pub min_area: f64,
    /// How much the edge is smoothed, in mm: bumps shorter than this go.
    pub smoothing: f64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { threshold: 128, min_area: 20.0, smoothing: 0.5 }
    }
}

/// A tool's outline in millimetres on the sheet: its outer edge and its holes, each a closed
/// ring of points (the first not repeated at the end).
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub outer: Vec<Mm>,
    pub holes: Vec<Vec<Mm>>,
}

impl Outline {
    /// The smallest box round it: its top left and bottom right corner.
    pub fn bounds(&self) -> (Mm, Mm) {
        let mut lo = [f64::MAX; 2];
        let mut hi = [f64::MIN; 2];
        for p in &self.outer {
            for a in 0..2 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        (lo, hi)
    }

    /// Its width and height.
    pub fn size(&self) -> [f64; 2] {
        let (lo, hi) = self.bounds();
        [hi[0] - lo[0], hi[1] - lo[1]]
    }

    /// The middle of its box.
    pub fn middle(&self) -> Mm {
        let (lo, hi) = self.bounds();
        [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
    }

    /// Turned by `degrees` (clockwise as the sheet is seen, y down) about the middle of its box.
    pub fn turned(&self, degrees: f64) -> Outline {
        let c = self.middle();
        self.mapped(|p| turn(p, c, degrees))
    }

    /// For the drawing: the middle of its box at 0, y up (the sheet's y runs down), so that it
    /// looks in the drawing as the tool lies on the sheet.
    pub fn for_drawing(&self) -> Outline {
        let c = self.middle();
        self.mapped(|p| [p[0] - c[0], c[1] - p[1]])
    }

    fn mapped(&self, f: impl Fn(Mm) -> Mm) -> Outline {
        Outline { outer: self.outer.iter().map(|p| f(*p)).collect(), holes: self.holes.iter().map(|h| h.iter().map(|p| f(*p)).collect()).collect() }
    }

    /// The hole that point `p` lies in, if any.
    pub fn hole_at(&self, p: Mm) -> Option<usize> {
        self.holes.iter().position(|h| contains(h, p))
    }

    /// How many points it has, holes included.
    pub fn points(&self) -> usize {
        self.outer.len() + self.holes.iter().map(Vec::len).sum::<usize>()
    }
}

/// `p` turned by `degrees` (clockwise as the sheet is seen, y down) about `about`.
pub fn turn(p: Mm, about: Mm, degrees: f64) -> Mm {
    let (s, k) = degrees.to_radians().sin_cos();
    let (dx, dy) = (p[0] - about[0], p[1] - about[1]);
    [about[0] + dx * k - dy * s, about[1] + dx * s + dy * k]
}

/// The outline of the tool in `flat`, a picture of the sheet with its top left pixel's corner at
/// `origin` (mm) and `per_mm` pixels to a millimetre. None when nothing dark of at least the
/// least area is there.
pub fn trace(flat: &Gray, origin: Mm, per_mm: f64, settings: &Settings) -> Option<Outline> {
    let to_mm = |p: [f64; 2]| [origin[0] + (p[0] + 0.5) / per_mm, origin[1] + (p[1] + 0.5) / per_mm];
    let rings: Vec<Vec<Mm>> = rings(flat, settings.threshold as f64).into_iter().map(|r| r.into_iter().map(to_mm).collect()).collect();
    let big = |r: &Vec<Mm>| area(r).abs() >= settings.min_area;
    // the tool: the dark shape with the largest area. A dark shape's outer ring runs one way
    // round, a hole's the other (see `rings`)
    let outer = rings.iter().filter(|r| area(r) > 0.0 && big(r)).max_by(|a, b| area(a).total_cmp(&area(b)))?;
    let holes = rings
        .iter()
        .filter(|r| area(r) < 0.0 && big(r) && contains(outer, r[0]))
        .map(|h| smooth(h, settings.smoothing, per_mm))
        .filter(|h| h.len() >= 3)
        .collect();
    let outer = smooth(outer, settings.smoothing, per_mm);
    (outer.len() >= 3).then_some(Outline { outer, holes })
}

/// The closed edges between darker and lighter than `level` in `picture`, in pixels (0 is the
/// middle of the first pixel); everything outside the picture counts as light. Each ring has the
/// dark on its right as it runs (y down): a dark shape's outer edge has a positive [`area`], a
/// hole's a negative one.
fn rings(picture: &Gray, level: f64) -> Vec<Vec<[f64; 2]>> {
    let (w, h) = (picture.width as i64, picture.height as i64);
    let grey = |x: i64, y: i64| if x < 0 || y < 0 || x >= w || y >= h { 255.0 } else { picture.pixels[(y * w + x) as usize] as f64 };
    // a point on an edge of the grid: between pixel (x, y) and its right (`down` false) or lower neighbour
    type Edge = (i64, i64, bool);
    let at = |(x, y, down): Edge| {
        let (a, b) = (grey(x, y), if down { grey(x, y + 1) } else { grey(x + 1, y) });
        let t = if (a - b).abs() < 1e-9 { 0.5 } else { ((level - a) / (b - a)).clamp(0.0, 1.0) };
        if down { [x as f64, y as f64 + t] } else { [x as f64 + t, y as f64] }
    };
    // each cell (between the four pixels round it) gives one or two steps from edge to edge, with the dark on the right
    let mut next: HashMap<Edge, Edge> = HashMap::new();
    for y in -1..h {
        for x in -1..w {
            let dark = |dx: i64, dy: i64| grey(x + dx, y + dy) < level;
            let (top, right, bottom, left) = ((x, y, false), (x + 1, y, true), (x, y + 1, false), (x, y, true));
            let case = (dark(0, 0) as u8) | (dark(1, 0) as u8) << 1 | (dark(1, 1) as u8) << 2 | (dark(0, 1) as u8) << 3;
            let middle_dark = (grey(x, y) + grey(x + 1, y) + grey(x + 1, y + 1) + grey(x, y + 1)) / 4.0 < level;
            let steps: &[(Edge, Edge)] = match case {
                1 => &[(left, top)],
                2 => &[(top, right)],
                3 => &[(left, right)],
                4 => &[(right, bottom)],
                5 if middle_dark => &[(left, bottom), (right, top)],
                5 => &[(left, top), (right, bottom)],
                6 => &[(top, bottom)],
                7 => &[(left, bottom)],
                8 => &[(bottom, left)],
                9 => &[(bottom, top)],
                10 if middle_dark => &[(top, left), (bottom, right)],
                10 => &[(top, right), (bottom, left)],
                11 => &[(bottom, right)],
                12 => &[(right, left)],
                13 => &[(right, top)],
                14 => &[(top, left)],
                _ => &[],
            };
            for &(a, b) in steps {
                next.insert(a, b);
            }
        }
    }
    let mut out = Vec::new();
    while let Some(&start) = next.keys().next() {
        let mut ring = Vec::new();
        let mut e = start;
        while let Some(n) = next.remove(&e) {
            ring.push(at(e));
            e = n;
        }
        if ring.len() >= 3 {
            // the steps above have the dark on their left; turned round, on the right
            ring.reverse();
            out.push(ring);
        }
    }
    out
}

/// The area inside `ring` (shoelace), positive when it runs clockwise as seen with y down.
pub fn area(ring: &[Mm]) -> f64 {
    let n = ring.len();
    (0..n).map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1]).sum::<f64>() / 2.0
}

/// Whether `p` lies inside `ring` (even–odd).
pub fn contains(ring: &[Mm], p: Mm) -> bool {
    let mut inside = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

/// `ring` smoothed over `amount` mm — each point the mean of the ring within that distance along
/// it — and then spared of points that the shape doesn't need (none more than a tenth of a pixel,
/// at least a twentieth of a mm, off the edge, more for more smoothing).
fn smooth(ring: &[Mm], amount: f64, per_mm: f64) -> Vec<Mm> {
    let n = ring.len();
    // the length along the ring to each point, to smooth over a distance however dense the points
    let mut along = vec![0.0; n + 1];
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        along[i + 1] = along[i] + (b[0] - a[0]).hypot(b[1] - a[1]);
    }
    let total = along[n];
    let half = (amount / 2.0).min(total / 4.0);
    let smoothed: Vec<Mm> = if half <= 0.0 {
        ring.to_vec()
    } else {
        (0..n)
            .map(|i| {
                let (mut sum, mut k) = ([ring[i][0], ring[i][1]], 1.0);
                for dir in [1, n - 1] {
                    let mut j = (i + dir) % n;
                    loop {
                        let d = (along[j] - along[i]).rem_euclid(total);
                        let d = d.min(total - d);
                        if d > half || j == i {
                            break;
                        }
                        sum = [sum[0] + ring[j][0], sum[1] + ring[j][1]];
                        k += 1.0;
                        j = (j + dir) % n;
                    }
                }
                [sum[0] / k, sum[1] / k]
            })
            .collect()
    };
    use geo::Simplify;
    let tolerance = (0.1 / per_mm).max(0.05).max(amount / 8.0);
    let mut line: Vec<geo::Coord> = smoothed.iter().map(|p| geo::coord! { x: p[0], y: p[1] }).collect();
    line.push(line[0]);
    let mut spare: Vec<Mm> = geo::LineString::new(line).simplify(tolerance).0.into_iter().map(|c| [c.x, c.y]).collect();
    spare.pop();
    spare
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{camera_picture, Blob, Camera};

    /// `blobs` on the sheet, as the camera sees them, traced on the rectified sheet.
    fn traced(blobs: &[Blob], settings: &Settings) -> Option<Outline> {
        let cam = Camera::tilted();
        let picture = camera_picture(&cam, blobs);
        let view = crate::view::Finder::new(picture.width, picture.height).find(&picture).unwrap();
        let area = crate::sheet::inner();
        let per_mm = 4.0;
        trace(&crate::view::rectify(&picture, &view, area, per_mm), area.0, per_mm, settings)
    }

    #[test]
    fn a_tool_is_traced_true_to_size_with_its_hole() {
        let [mx, my] = crate::sheet::middle();
        let mut wrench = Blob::ellipse([mx, my], [25.0, 70.0], 0.25);
        wrench.holes.push(([mx, my - 40.0], [8.0, 8.0]));
        let o = traced(&[wrench], &Settings::default()).expect("a tool");
        let [w, h] = o.size();
        assert!((w - 50.0).abs() < 1.0 && (h - 140.0).abs() < 1.0, "{w} × {h}");
        assert!((area(&o.outer) - std::f64::consts::PI * 25.0 * 70.0).abs() < 0.02 * std::f64::consts::PI * 25.0 * 70.0);
        assert_eq!(o.holes.len(), 1);
        assert_eq!(o.hole_at([mx, my - 40.0]), Some(0), "the hole is where it was laid");
        assert!((area(&o.holes[0]).abs() - std::f64::consts::PI * 64.0).abs() < 15.0);
        assert!(o.points() < 400, "spare of points: {}", o.points());
    }

    #[test]
    fn crumbs_and_small_holes_are_left_out() {
        let [mx, my] = crate::sheet::middle();
        let mut tool = Blob::ellipse([mx, my], [20.0, 50.0], 0.25);
        tool.holes.push(([mx, my], [2.0, 2.0]));
        let crumb = Blob::ellipse([mx + 45.0, my + 60.0], [2.0, 2.0], 0.2);
        let o = traced(&[tool, crumb], &Settings { min_area: 20.0, ..Settings::default() }).unwrap();
        assert!(o.holes.is_empty(), "a hole of 13 mm² is less than 20");
        assert!((o.size()[1] - 100.0).abs() < 1.0, "the crumb is not the tool");
        let o = traced(&[Blob::ellipse([mx, my], [3.0, 3.0], 0.2)], &Settings { min_area: 50.0, ..Settings::default() });
        assert!(o.is_none(), "nothing big enough");
    }

    #[test]
    fn the_light_grey_cross_is_paper_and_the_threshold_decides_what_is_tool() {
        // nothing laid on the sheet: the cross and the bar are lighter than the threshold
        assert!(traced(&[], &Settings::default()).is_none());
        let [mx, my] = crate::sheet::middle();
        let grey_tool = [Blob::ellipse([mx, my], [20.0, 40.0], 0.6)];
        assert!(traced(&grey_tool, &Settings { threshold: 100, ..Settings::default() }).is_none(), "lighter than the threshold");
        assert!(traced(&grey_tool, &Settings { threshold: 180, ..Settings::default() }).is_some());
    }

    #[test]
    fn more_smoothing_means_fewer_points_and_turning_keeps_the_shape() {
        let [mx, my] = crate::sheet::middle();
        let tool = || [Blob::ellipse([mx, my], [20.0, 60.0], 0.25)];
        let fine = traced(&tool(), &Settings { smoothing: 0.0, ..Settings::default() }).unwrap();
        let soft = traced(&tool(), &Settings { smoothing: 3.0, ..Settings::default() }).unwrap();
        assert!(soft.points() < fine.points(), "{} < {}", soft.points(), fine.points());
        let turned = soft.turned(90.0);
        let ([w, h], [tw, th]) = (soft.size(), turned.size());
        assert!((w - th).abs() < 0.5 && (h - tw).abs() < 0.5, "a quarter turn swaps width and height");
        assert!((area(&turned.outer) - area(&soft.outer)).abs() < 1e-6, "turning keeps the area and the way round");
    }

    #[test]
    fn rings_of_a_square_run_with_the_dark_on_the_right() {
        // 4 × 4 dark pixels in a white 8 × 8 picture, the 2 × 2 in their middle white again
        let mut px = vec![255u8; 64];
        for y in 2..6 {
            for x in 2..6 {
                px[y * 8 + x] = 0;
            }
        }
        for (x, y) in [(3, 3), (4, 3), (3, 4), (4, 4)] {
            px[y * 8 + x] = 255;
        }
        let r = rings(&Gray { width: 8, height: 8, pixels: px }, 128.0);
        let mut areas: Vec<f64> = r.iter().map(|r| area(r)).collect();
        areas.sort_by(f64::total_cmp);
        assert_eq!(areas.len(), 2);
        assert!(areas[0] < 0.0 && areas[1] > 0.0, "a hole one way, the shape the other: {areas:?}");
        assert!((areas[1] - 16.0).abs() < 1.5 && (areas[0] + 4.0).abs() < 1.5, "{areas:?}");
    }
}
