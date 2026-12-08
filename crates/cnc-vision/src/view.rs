//! Finding the sheet in a camera picture: the tags give points whose millimetres on the sheet are
//! known, and from them comes how the camera sees the sheet — a perspective (the camera need not
//! look straight down) and the bending of its lens (straight lines bow outwards or inwards towards
//! the edge of a cheap lens). With that every point of the sheet has its place in the picture, so
//! the picture can be drawn again as the sheet seen straight from above, in millimetres
//! ([`rectify`]).

use crate::{Gray, Mm};
use kornia_apriltag::{family::TagFamilyKind, AprilTagDecoder, DecodeTagsConfig};
use kornia_image::{Image, ImageSize};

/// The fewest tags the sheet is found with: four corners each, so plenty of points; fewer, and
/// a tool or a hand likely covers most of the sheet.
pub const FEWEST_TAGS: usize = 4;
/// From this many tags on, the lens's bending is worked out too (fewer points leave it unsure).
const TAGS_FOR_LENS: usize = 8;

/// Why the sheet was not found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Missing {
    /// Only so many of its tags are in the picture.
    TooFewTags(usize),
    /// The tags found are all along one side: the rest of the sheet is covered or out of the picture.
    OneSide,
}

/// The least share of the sheet the tags found must span (the box round their middles).
const LEAST_SPAN: f64 = 0.25;

/// How the camera sees the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetView {
    /// Sheet millimetres to the picture as an ideal (pinhole) camera would take it: a homography,
    /// row by row, its last entry 1.
    h: [f64; 9],
    /// The lens's bending: a point at distance r from the middle of the picture (in half its larger
    /// side) lies at r · (1 + k₁r² + k₂r⁴) instead.
    k: [f64; 2],
    centre: [f64; 2],
    scale: f64,
    /// How many tags it was worked out from.
    pub tags: usize,
    /// How far, on average, the tags' corners are from where the view puts them, in pixels.
    pub error: f64,
}

impl SheetView {
    /// Where point `p` of the sheet is in the picture (pixels, from the top left corner).
    pub fn to_image(&self, p: Mm) -> [f64; 2] {
        project(&self.h, self.k, self.centre, self.scale, p)
    }

    /// About how many millimetres one pixel of the picture covers in the middle of the sheet.
    pub fn mm_per_pixel(&self) -> f64 {
        let [x, y] = crate::sheet::middle();
        let (a, b, c) = (self.to_image([x, y]), self.to_image([x + 10.0, y]), self.to_image([x, y + 10.0]));
        let px = ((b[0] - a[0]).hypot(b[1] - a[1]) + (c[0] - a[0]).hypot(c[1] - a[1])) / 2.0;
        10.0 / px.max(1e-9)
    }
}

/// Finds the sheet in pictures of one size; keeps what the tag search needs between pictures.
pub struct Finder {
    decoder: AprilTagDecoder,
    size: (usize, usize),
}

impl Finder {
    pub fn new(width: usize, height: usize) -> Finder {
        let size = ImageSize { width: width.max(1), height: height.max(1) };
        let config = DecodeTagsConfig::new(vec![TagFamilyKind::Tag36H11]).expect("the tag family is built in");
        Finder { decoder: AprilTagDecoder::new(config, size).expect("a picture of some size"), size: (size.width, size.height) }
    }

    /// The size of picture this finder is for.
    pub fn size(&self) -> (usize, usize) {
        self.size
    }

    /// How the camera sees the sheet in `picture` (which must be of this finder's size).
    pub fn find(&mut self, picture: &Gray) -> Result<SheetView, Missing> {
        debug_assert_eq!((picture.width, picture.height), self.size);
        let image = Image::<u8, 1>::new(ImageSize { width: picture.width, height: picture.height }, picture.pixels.clone()).map_err(|_| Missing::TooFewTags(0))?;
        let found = self.decoder.decode(&image).unwrap_or_default();
        let ours: Vec<([Mm; 4], [[f64; 2]; 4])> = found
            .iter()
            .filter_map(|d| Some((crate::sheet::tag_corners(d.id as usize)?, d.quad.corners.map(|c| [c.x as f64, c.y as f64]))))
            .collect();
        if ours.len() < FEWEST_TAGS {
            return Err(Missing::TooFewTags(ours.len()));
        }
        let span = |axis: usize| {
            let v = ours.iter().map(|(mm, _)| (mm[0][axis] + mm[2][axis]) / 2.0);
            v.clone().fold(f64::MIN, f64::max) - v.fold(f64::MAX, f64::min)
        };
        if span(0) * span(1) < LEAST_SPAN * crate::sheet::WIDTH * crate::sheet::HEIGHT {
            return Err(Missing::OneSide);
        }
        // WHY: the detector gives a tag's corners in the picture's order (top right first), not the
        // tag's: on a turned sheet they are shifted. A rough view from the tags' middles says which
        // picture corner is which corner of the tag.
        let middle = |q: &[[f64; 2]; 4]| [q.iter().map(|c| c[0]).sum::<f64>() / 4.0, q.iter().map(|c| c[1]).sum::<f64>() / 4.0];
        let rough = homography(&ours.iter().map(|(mm, px)| (middle(mm), middle(px))).collect::<Vec<_>>());
        let mut pairs = Vec::new();
        for (mm, px) in &ours {
            let seen = mm.map(|p| project(&rough, [0.0, 0.0], [0.0, 0.0], 1.0, p));
            let miss = |shift: usize| (0..4).map(|i| (seen[i][0] - px[(i + shift) % 4][0]).hypot(seen[i][1] - px[(i + shift) % 4][1])).sum::<f64>();
            let shift = (0..4).min_by(|a, b| miss(*a).total_cmp(&miss(*b))).unwrap_or(0);
            pairs.extend((0..4).map(|i| (mm[i], px[(i + shift) % 4])));
        }
        Ok(fit(&pairs, picture.width, picture.height, ours.len()))
    }
}

/// Sheet point `p` through homography `h` and the lens's bending `k`.
fn project(h: &[f64; 9], k: [f64; 2], centre: [f64; 2], scale: f64, p: Mm) -> [f64; 2] {
    let w = h[6] * p[0] + h[7] * p[1] + h[8];
    let ideal = [(h[0] * p[0] + h[1] * p[1] + h[2]) / w, (h[3] * p[0] + h[4] * p[1] + h[5]) / w];
    let (dx, dy) = ((ideal[0] - centre[0]) / scale, (ideal[1] - centre[1]) / scale);
    let r2 = dx * dx + dy * dy;
    let bend = 1.0 + k[0] * r2 + k[1] * r2 * r2;
    [centre[0] + dx * bend * scale, centre[1] + dy * bend * scale]
}

/// The view that fits the `pairs` (sheet millimetres, picture pixels) best: first the
/// homography alone (a linear fit), then that and the lens's bending together, improved step by
/// step until the points sit as well as they can (Levenberg–Marquardt).
fn fit(pairs: &[(Mm, [f64; 2])], width: usize, height: usize, tags: usize) -> SheetView {
    let centre = [width as f64 / 2.0, height as f64 / 2.0];
    let scale = width.max(height) as f64 / 2.0;
    let h = homography(pairs);
    let lens = tags >= TAGS_FOR_LENS;
    // the parameters: h without its last entry, then k₁ and k₂
    let mut params: Vec<f64> = h[..8].to_vec();
    if lens {
        params.extend([0.0, 0.0]);
    }
    let unpack = |q: &[f64]| -> ([f64; 9], [f64; 2]) {
        let h = [q[0], q[1], q[2], q[3], q[4], q[5], q[6], q[7], 1.0];
        (h, if q.len() > 8 { [q[8], q[9]] } else { [0.0, 0.0] })
    };
    let residuals = |q: &[f64]| -> Vec<f64> {
        let (h, k) = unpack(q);
        pairs
            .iter()
            .flat_map(|(mm, px)| {
                let p = project(&h, k, centre, scale, *mm);
                [p[0] - px[0], p[1] - px[1]]
            })
            .collect()
    };
    let cost = |r: &[f64]| r.iter().map(|v| v * v).sum::<f64>();
    let mut r = residuals(&params);
    let mut damping = 1e-3;
    for _ in 0..50 {
        // the Jacobian by small steps, each in proportion to its parameter
        let n = params.len();
        let mut jac = vec![vec![0.0; n]; r.len()];
        for j in 0..n {
            let step = 1e-6 * params[j].abs().max(1e-6);
            let mut q = params.clone();
            q[j] += step;
            for (row, (a, b)) in jac.iter_mut().zip(residuals(&q).iter().zip(&r)) {
                row[j] = (a - b) / step;
            }
        }
        let mut jtj = vec![vec![0.0; n]; n];
        let mut jtr = vec![0.0; n];
        for (row, ri) in jac.iter().zip(&r) {
            for a in 0..n {
                jtr[a] += row[a] * ri;
                for b in 0..n {
                    jtj[a][b] += row[a] * row[b];
                }
            }
        }
        let mut improved = false;
        for _ in 0..10 {
            let mut m = jtj.clone();
            for (a, row) in m.iter_mut().enumerate() {
                row[a] += damping * jtj[a][a].max(1e-12);
            }
            let Some(delta) = solve(m, jtr.iter().map(|v| -v).collect()) else { break };
            let q: Vec<f64> = params.iter().zip(&delta).map(|(p, d)| p + d).collect();
            let rq = residuals(&q);
            if cost(&rq) < cost(&r) {
                let done = (cost(&r) - cost(&rq)) < 1e-10 * cost(&r).max(1e-12);
                (params, r, damping) = (q, rq, damping / 10.0);
                improved = !done;
                break;
            }
            damping *= 10.0;
        }
        if !improved {
            break;
        }
    }
    let (h, k) = unpack(&params);
    let error = (cost(&r) / pairs.len().max(1) as f64).sqrt();
    SheetView { h, k, centre, scale, tags, error }
}

/// The homography from sheet millimetres to the picture through the `pairs`, by least squares
/// with its last entry 1 (fine here: the sheet's middle is in the picture, so it is far from 0).
/// The points are moved and scaled to round about 1 first, or the sums lose their precision.
fn homography(pairs: &[(Mm, [f64; 2])]) -> [f64; 9] {
    let norm = |pts: Vec<[f64; 2]>| -> [f64; 3] {
        let n = pts.len() as f64;
        let (mx, my) = (pts.iter().map(|p| p[0]).sum::<f64>() / n, pts.iter().map(|p| p[1]).sum::<f64>() / n);
        let spread = pts.iter().map(|p| (p[0] - mx).hypot(p[1] - my)).sum::<f64>() / n;
        [mx, my, std::f64::consts::SQRT_2 / spread.max(1e-12)]
    };
    let a = norm(pairs.iter().map(|p| p.0).collect());
    let b = norm(pairs.iter().map(|p| p.1).collect());
    let mut m = vec![vec![0.0; 8]; 8];
    let mut v = vec![0.0; 8];
    for (mm, px) in pairs {
        let (x, y) = ((mm[0] - a[0]) * a[2], (mm[1] - a[1]) * a[2]);
        let (u, w) = ((px[0] - b[0]) * b[2], (px[1] - b[1]) * b[2]);
        for (row, rhs) in [([x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y], u), ([0.0, 0.0, 0.0, x, y, 1.0, -w * x, -w * y], w)] {
            for i in 0..8 {
                v[i] += row[i] * rhs;
                for j in 0..8 {
                    m[i][j] += row[i] * row[j];
                }
            }
        }
    }
    let g = solve(m, v).unwrap_or(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    // undo the scaling: H = B⁻¹ · G · A
    let gm = [[g[0], g[1], g[2]], [g[3], g[4], g[5]], [g[6], g[7], 1.0]];
    let am = [[a[2], 0.0, -a[2] * a[0]], [0.0, a[2], -a[2] * a[1]], [0.0, 0.0, 1.0]];
    let bi = [[1.0 / b[2], 0.0, b[0]], [0.0, 1.0 / b[2], b[1]], [0.0, 0.0, 1.0]];
    let mul = |p: [[f64; 3]; 3], q: [[f64; 3]; 3]| {
        let mut o = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                o[i][j] = (0..3).map(|k| p[i][k] * q[k][j]).sum();
            }
        }
        o
    };
    let h = mul(bi, mul(gm, am));
    let s = h[2][2];
    [h[0][0] / s, h[0][1] / s, h[0][2] / s, h[1][0] / s, h[1][1] / s, h[1][2] / s, h[2][0] / s, h[2][1] / s, 1.0]
}

/// `m · x = v` by Gaussian elimination with the largest pivot; None when `m` is singular.
fn solve(mut m: Vec<Vec<f64>>, mut v: Vec<f64>) -> Option<Vec<f64>> {
    let n = v.len();
    for c in 0..n {
        let p = (c..n).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))?;
        if m[p][c].abs() < 1e-300 {
            return None;
        }
        m.swap(c, p);
        v.swap(c, p);
        let pivot = m[c].clone();
        for r in c + 1..n {
            let f = m[r][c] / pivot[c];
            for (a, p) in m[r][c..].iter_mut().zip(&pivot[c..]) {
                *a -= f * p;
            }
            v[r] -= f * v[c];
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        x[r] = (v[r] - (r + 1..n).map(|k| m[r][k] * x[k]).sum::<f64>()) / m[r][r];
    }
    Some(x)
}

/// The part `area` (top left and bottom right corner, mm) of the sheet as seen straight from
/// above, `per_mm` pixels to a millimetre: each pixel takes the picture's grey where the view puts
/// that point of the sheet (between pixels, blended from the four around it). A point outside the
/// picture is white, as the paper.
pub fn rectify(picture: &Gray, view: &SheetView, area: (Mm, Mm), per_mm: f64) -> Gray {
    let (lo, hi) = area;
    let (w, h) = ((((hi[0] - lo[0]) * per_mm).round() as usize).max(1), (((hi[1] - lo[1]) * per_mm).round() as usize).max(1));
    let mut pixels = vec![255u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = view.to_image([lo[0] + (x as f64 + 0.5) / per_mm, lo[1] + (y as f64 + 0.5) / per_mm]);
            if let Some(g) = picture.sample(p[0] - 0.5, p[1] - 0.5) {
                pixels[y * w + x] = g;
            }
        }
    }
    Gray { width: w, height: h, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{camera_picture, Camera};

    #[test]
    fn the_sheet_is_found_and_the_middle_lands_where_it_is_in_the_picture() {
        let cam = Camera::tilted();
        let picture = camera_picture(&cam, &[]);
        let view = Finder::new(picture.width, picture.height).find(&picture).expect("the sheet is there");
        assert_eq!(view.tags, crate::sheet::tags().len());
        assert!(view.error < 0.5, "the corners fit: {}", view.error);
        // where the tool lies, far from any tag, the view is still true to a fraction of a pixel
        let ([l, t], [r, b]) = crate::sheet::inner();
        let mut worst: f64 = 0.0;
        for i in 0..=10 {
            for j in 0..=10 {
                let p = [l + (r - l) * i as f64 / 10.0, t + (b - t) * j as f64 / 10.0];
                let (got, want) = (view.to_image(p), cam.to_image(p));
                worst = worst.max((got[0] - want[0]).hypot(got[1] - want[1]));
            }
        }
        assert!(worst < 0.5, "off by {worst} pixels");
        assert!((view.mm_per_pixel() - 1.0 / cam.per_mm).abs() < 0.05, "{}", view.mm_per_pixel());
    }

    #[test]
    fn a_sheet_mostly_covered_is_not_found() {
        let cam = Camera::tilted();
        let mut picture = camera_picture(&cam, &[]);
        // a hand over all but the left part of the sheet
        let cut = picture.width / 3;
        for y in 0..picture.height {
            for x in cut..picture.width {
                picture.pixels[y * picture.width + x] = 40;
            }
        }
        match Finder::new(picture.width, picture.height).find(&picture) {
            Err(Missing::TooFewTags(n)) => assert!(n < FEWEST_TAGS),
            Err(Missing::OneSide) => {}
            Ok(v) => panic!("found with {} tags", v.tags),
        }
    }

    #[test]
    fn the_rectified_sheet_shows_the_tool_true_to_size() {
        let cam = Camera::tilted();
        // a tool: an ellipse 60 × 160 mm in the middle
        let picture = camera_picture(&cam, &[crate::testing::Blob::ellipse(crate::sheet::middle(), [30.0, 80.0], 0.2)]);
        let view = Finder::new(picture.width, picture.height).find(&picture).unwrap();
        let area = crate::sheet::inner();
        let flat = rectify(&picture, &view, area, 4.0);
        assert_eq!((flat.width, flat.height), (((area.1[0] - area.0[0]) * 4.0).round() as usize, ((area.1[1] - area.0[1]) * 4.0).round() as usize));
        let dark = flat.pixels.iter().filter(|&&g| g < 128).count() as f64 / 16.0;
        let want = std::f64::consts::PI * 30.0 * 80.0;
        assert!((dark - want).abs() / want < 0.02, "{dark} mm² dark, the tool has {want}");
    }
}
