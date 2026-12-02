//! Text in eine Form zwingen (envelope distort): lettering is stretched to fill a closed outline — a
//! closed polyline or spline — as if poured into it. Plain geometry, no UI.
//!
//! The outline is read as a *column hull*: scanned from left to right, each upright column through
//! it has a floor (the lowest point of the outline there) and a ceiling (the highest). Everything
//! between counts as room, so a pocket reaching into the side of the outline — a dead end that a
//! scan from below or above cannot see — is simply filled over; only what the scan meets shapes the
//! text. The text's own bounding box is then mapped onto that room: its left edge to the outline's
//! leftmost point, its right edge to the rightmost, and in every column its bottom to the floor and
//! its top to the ceiling.
//!
//! The hull is exact, not sampled: between two corner x-values of a closed outline its edges do not
//! cross, so in each such span one edge is the floor and one the ceiling all the way across.
//! [`distort`] then splits every segment of the text wherever its image would stray more than a
//! tolerance from a straight chord; outlines stay closed and holes (in letters) stay holes, so the
//! result can be pocketed or V-carved like any other shape.

use crate::Guid;
use crate::geometry::{dist, Contour};
use crate::{Item, Pt, Shape};
use serde::{Deserialize, Serialize};

/// Where a point at fraction `u` across (0 = left, 1 = right) and `v` up (0 = bottom, 1 = top) of a
/// box lands after warping — what [`distort`] sends every point through.
pub trait Warp {
    fn map(&self, u: f64, v: f64) -> Pt;
}

/// One stretch of the outline's x-range with the edge forming its floor and the one forming its
/// ceiling there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    x0: f64,
    x1: f64,
    floor: (Pt, Pt),
    ceiling: (Pt, Pt),
}

/// The room inside a closed outline as seen by an upright scan from left to right (see the module
/// documentation).
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnHull {
    spans: Vec<Span>,
}

impl ColumnHull {
    /// The column hull of the closed outline through `pts` (the closing segment back to the first
    /// point is implied). `None` when the outline has no width or fewer than three corners.
    pub fn of(pts: &[Pt]) -> Option<ColumnHull> {
        if pts.len() < 3 {
            return None;
        }
        let edges: Vec<(Pt, Pt)> = (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).collect();
        let mut xs: Vec<f64> = pts.iter().map(|p| p[0]).collect();
        xs.sort_by(f64::total_cmp);
        xs.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        if xs.len() < 2 {
            return None;
        }
        let mut spans = Vec::with_capacity(xs.len() - 1);
        for w in xs.windows(2) {
            let (x0, x1) = (w[0], w[1]);
            // the edges crossing the middle of the span: none of them ends inside it, and they do not
            // cross each other, so the lowest stays lowest and the highest stays highest across it
            let mid = (x0 + x1) / 2.0;
            let crossing = edges.iter().filter(|(a, b)| a[0].min(b[0]) < mid && mid < a[0].max(b[0]));
            let (mut floor, mut ceiling): (Option<(f64, (Pt, Pt))>, Option<(f64, (Pt, Pt))>) = (None, None);
            for &(a, b) in crossing {
                let y = height(a, b, mid);
                if floor.is_none_or(|(f, _)| y < f) {
                    floor = Some((y, (a, b)));
                }
                if ceiling.is_none_or(|(c, _)| y > c) {
                    ceiling = Some((y, (a, b)));
                }
            }
            if let (Some((_, floor)), Some((_, ceiling))) = (floor, ceiling) {
                spans.push(Span { x0, x1, floor, ceiling });
            }
        }
        (!spans.is_empty()).then_some(ColumnHull { spans })
    }

    /// The left- and rightmost x of the outline.
    pub fn x_range(&self) -> (f64, f64) {
        (self.spans[0].x0, self.spans[self.spans.len() - 1].x1)
    }

    /// The floor and the ceiling at `x` (clamped into the outline's x-range).
    pub fn column(&self, x: f64) -> (f64, f64) {
        let i = self.spans.partition_point(|s| s.x1 < x).min(self.spans.len() - 1);
        let s = &self.spans[i];
        let x = x.clamp(s.x0, s.x1);
        (height(s.floor.0, s.floor.1, x), height(s.ceiling.0, s.ceiling.1, x))
    }
}

impl Warp for ColumnHull {
    fn map(&self, u: f64, v: f64) -> Pt {
        let (x0, x1) = self.x_range();
        let x = x0 + u * (x1 - x0);
        let (floor, ceiling) = self.column(x);
        [x, floor + v * (ceiling - floor)]
    }
}

/// The height of the line through `a` and `b` at `x` (they never share an x here).
fn height(a: Pt, b: Pt, x: f64) -> f64 {
    let t = (x - a[0]) / (b[0] - a[0]);
    a[1] + t * (b[1] - a[1])
}

/// A bent ribbon: the shape's top and bottom walls (both left→right), re-paired across the ribbon so
/// a text's box $(u,v)\in[0,1]^2$ can be poured on as a **ruled surface** — at fraction `u` along the
/// ribbon the cross-section runs straight from the bottom wall (v = 0) to the top wall (v = 1). This
/// follows a curved or even sharply bent shape (a banana, a boomerang), unlike the upright column
/// scan and unlike a plain Coons patch, whose arc-length pairing tears the letters at a sharp bend.
///
/// The outline is split at its left- and rightmost points, then the caps are **trimmed**: on each
/// end the top and bottom walls are followed inward until they stand a real distance apart (a
/// fraction of the shape's height), and that pair is the ribbon's end. The rounded tip past the end
/// is left as an empty margin, the way a banner leaves room at its rounded ends, so the fill does not
/// choke to a point there.
struct RibbonWarp {
    bottom: Vec<Pt>,
    top: Vec<Pt>,
}

impl RibbonWarp {
    /// Build the ribbon from a closed `outline`. `None` for fewer than three points.
    fn of(outline: &[Pt]) -> Option<RibbonWarp> {
        let n = outline.len();
        if n < 3 {
            return None;
        }
        let left_i = (0..n).min_by(|&a, &b| outline[a][0].total_cmp(&outline[b][0]))?;
        let right_i = (0..n).max_by(|&a, &b| outline[a][0].total_cmp(&outline[b][0]))?;
        let chain = |from: usize, to: usize| -> Vec<Pt> {
            let mut c = vec![outline[from]];
            let mut i = from;
            while i != to {
                i = (i + 1) % n;
                c.push(outline[i]);
            }
            c
        };
        // the two boundary runs between the extreme points; the one whose middle is higher is the top
        let a = chain(left_i, right_i);
        let mut b = chain(right_i, left_i);
        b.reverse(); // now left→right too
        let mid_y = |c: &[Pt]| c[c.len() / 2][1];
        let (top, bottom) = if mid_y(&a) >= mid_y(&b) { (a, b) } else { (b, a) };
        if length(&top) < 1e-9 || length(&bottom) < 1e-9 {
            return None;
        }
        // Re-pair the two walls so `along(top, u)` and `along(bottom, u)` land truly across from each
        // other. By their own arc length they drift apart at a sharp bend — the inner wall is much
        // shorter than the outer, so equal fractions meet points that are nowhere near opposite, and
        // the cross-section ribs tilt and cross, tearing the letters (a boomerang shape).
        let (top, bottom) = pair_walls(&top, &bottom, RIBBON_STEPS);
        Some(RibbonWarp { bottom, top })
    }
}

/// How much of each wall's arc length is left out at each end when the midline is laid: at a rounded
/// tip the two walls run together, so the fill there would choke to a point; leaving a little out
/// keeps that tip as a narrow margin (like a banner). Small, so a circle or oval is still filled
/// almost to its sides.
const CAP_TRIM: f64 = 0.06;

/// How many cross-sections the two walls are re-paired into: enough that a sharp bend reads smoothly.
const RIBBON_STEPS: usize = 200;

/// How often the midline's direction is averaged with its neighbours before the cross-sections are
/// cast: a sharp bend then turns them over a short stretch instead of all at one point.
const NORMAL_SMOOTH: usize = 12;

/// The polyline `pts` with the first and last `frac` of its arc length cut off, resampled evenly in
/// between. `frac` is clamped so a little of the middle always survives.
fn trim_ends(pts: &[Pt], frac: f64) -> Vec<Pt> {
    let frac = frac.clamp(0.0, 0.45);
    let steps = pts.len().max(2);
    (0..steps)
        .map(|i| {
            let t = frac + (1.0 - 2.0 * frac) * i as f64 / (steps - 1) as f64;
            along(pts, t)
        })
        .collect()
}

/// Re-pair the top and bottom walls so that, at every fraction `u`, `top` and `bottom` hold the two
/// points that face each other across the ribbon — not the two that happen to share the same arc
/// length of their own (unequal) wall. Returns the two walls resampled to `steps + 1` points each,
/// running left→right.
///
/// A midline is laid half-way between the walls (without the `CAP_TRIM` tips) and smoothed; from each
/// of its even steps a cross-section is cast **perpendicular to the midline** up to the top wall and
/// down to the bottom wall. Perpendicular, not "nearest point": in a tall oval or a circle the nearest
/// wall point to the middle is on the *side*, which squeezed the whole fill into a thin strip; the
/// perpendicular reaches the real top and bottom. Each wall is then only ever walked forward (the
/// cross-sections keep their order along both walls), so they never cross — not even on the inside
/// of a sharp bend, where perpendiculars converge.
fn pair_walls(top: &[Pt], bottom: &[Pt], steps: usize) -> (Vec<Pt>, Vec<Pt>) {
    // seed midline from the arc-length pairing of the walls without their tips
    let (top_in, bottom_in) = (trim_ends(top, CAP_TRIM), trim_ends(bottom, CAP_TRIM));
    let mut mid: Vec<Pt> = (0..=steps)
        .map(|i| {
            let u = i as f64 / steps as f64;
            let (t, b) = (along(&top_in, u), along(&bottom_in, u));
            [(t[0] + b[0]) / 2.0, (t[1] + b[1]) / 2.0]
        })
        .collect();
    smooth(&mut mid, 4);
    // resample the midline by its own arc length so the steps are evenly spaced along the bend
    let mid = resample(&mid, steps);
    let normals = normals_of(&mid, NORMAL_SMOOTH);
    // where each cross-section meets the walls, as arc length along the (whole) wall; a ray that
    // misses (the midline slipped outside on a very odd shape) falls back to the nearest wall point
    let mut s_top: Vec<f64> = Vec::with_capacity(mid.len());
    let mut s_bottom: Vec<f64> = Vec::with_capacity(mid.len());
    for (m, n) in mid.iter().zip(&normals) {
        s_top.push(ray_hit(top, *m, *n).unwrap_or_else(|| project_on(top, *m)));
        s_bottom.push(ray_hit(bottom, *m, [-n[0], -n[1]]).unwrap_or_else(|| project_on(bottom, *m)));
    }
    let (s_top, s_bottom) = (forward_only(&s_top), forward_only(&s_bottom));
    let (lt, lb) = (length(top), length(bottom));
    let new_top = s_top.iter().map(|s| along(top, s / lt)).collect();
    let new_bottom = s_bottom.iter().map(|s| along(bottom, s / lb)).collect();
    (new_top, new_bottom)
}

/// The arc length of the polyline `pts`.
fn length(pts: &[Pt]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// The left-hand unit normal of the polyline `pts` at each of its points (pointing "up" for a line
/// running left→right), from its direction averaged `rounds` times with the neighbours.
fn normals_of(pts: &[Pt], rounds: usize) -> Vec<Pt> {
    let n = pts.len();
    let mut dirs: Vec<Pt> = (0..n)
        .map(|i| {
            let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
            [b[0] - a[0], b[1] - a[1]]
        })
        .collect();
    for _ in 0..rounds {
        let prev = dirs.clone();
        for i in 0..n {
            let (a, b) = (prev[i.saturating_sub(1)], prev[(i + 1).min(n - 1)]);
            dirs[i] = [(a[0] + prev[i][0] + b[0]) / 3.0, (a[1] + prev[i][1] + b[1]) / 3.0];
        }
    }
    dirs.iter()
        .map(|d| {
            let len = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-12);
            [-d[1] / len, d[0] / len]
        })
        .collect()
}

/// Where the ray from `p` in direction `dir` first meets the polyline `wall`, as arc length along the
/// wall. `None` when it misses.
fn ray_hit(wall: &[Pt], p: Pt, dir: Pt) -> Option<f64> {
    let cross = |a: Pt, b: Pt| a[0] * b[1] - a[1] * b[0];
    let mut acc = 0.0;
    let mut best: Option<(f64, f64)> = None; // (distance along the ray, arc length on the wall)
    for w in wall.windows(2) {
        let e = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        let len = (e[0] * e[0] + e[1] * e[1]).sqrt();
        let denom = cross(dir, e);
        if denom.abs() > 1e-12 {
            let ap = [w[0][0] - p[0], w[0][1] - p[1]];
            let t = cross(ap, e) / denom;
            let f = cross(ap, dir) / denom;
            if t > 1e-9 && (0.0..=1.0).contains(&f) && best.is_none_or(|(bt, _)| t < bt) {
                best = Some((t, acc + f * len));
            }
        }
        acc += len;
    }
    best.map(|(_, s)| s)
}

/// The arc length along the polyline `pts` of its point nearest to `p`.
fn project_on(pts: &[Pt], p: Pt) -> f64 {
    let q = nearest_on(pts, p);
    let mut acc = 0.0;
    let (mut best, mut best_d) = (0.0, f64::MAX);
    for w in pts.windows(2) {
        let d = crate::geometry::dist_to_segment(q, w[0], w[1]);
        if d < best_d {
            best_d = d;
            best = acc + dist(w[0], q);
        }
        acc += dist(w[0], w[1]);
    }
    best
}

/// The positions `s` made to run forward only — the mean of the running maximum from the left and the
/// running minimum from the right — so cross-sections keep their order along a wall and never cross.
fn forward_only(s: &[f64]) -> Vec<f64> {
    let mut up = s.to_vec();
    for i in 1..up.len() {
        up[i] = up[i].max(up[i - 1]);
    }
    let mut down = s.to_vec();
    for i in (0..down.len().saturating_sub(1)).rev() {
        down[i] = down[i].min(down[i + 1]);
    }
    up.iter().zip(&down).map(|(a, b)| (a + b) / 2.0).collect()
}

/// Resample the polyline `pts` to `steps + 1` points evenly spaced along its arc length.
fn resample(pts: &[Pt], steps: usize) -> Vec<Pt> {
    (0..=steps).map(|i| along(pts, i as f64 / steps as f64)).collect()
}

/// Smooth a polyline in place with a 3-point moving average, `rounds` times; the ends are held so the
/// line keeps its reach.
fn smooth(pts: &mut [Pt], rounds: usize) {
    for _ in 0..rounds {
        let prev = pts.to_vec();
        for i in 1..prev.len().saturating_sub(1) {
            for k in 0..2 {
                pts[i][k] = (prev[i - 1][k] + prev[i][k] + prev[i + 1][k]) / 3.0;
            }
        }
    }
}

/// The point on the polyline `pts` nearest to `p`.
fn nearest_on(pts: &[Pt], p: Pt) -> Pt {
    let mut best = pts[0];
    let mut best_d = f64::MAX;
    for w in pts.windows(2) {
        let q = closest_on_segment(p, w[0], w[1]);
        let d = dist(p, q);
        if d < best_d {
            best_d = d;
            best = q;
        }
    }
    best
}

/// The point on the segment `a`–`b` nearest to `p`.
fn closest_on_segment(p: Pt, a: Pt, b: Pt) -> Pt {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    if len2 < 1e-12 {
        return a;
    }
    let t = (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0);
    [a[0] + ab[0] * t, a[1] + ab[1] * t]
}

impl Warp for RibbonWarp {
    fn map(&self, u: f64, v: f64) -> Pt {
        // a pure ruled surface between the two re-paired walls: at fraction `u` along the ribbon the
        // cross-section runs straight from the bottom wall (v = 0) to the top wall (v = 1). The walls
        // are paired across the ribbon (see `pair_walls`), so the ribs never cross — even on a sharp
        // bend — and the caps are already trimmed to a margin, so no left/right blend is needed.
        let b = along(&self.bottom, u);
        let t = along(&self.top, u);
        lerp(b, t, v)
    }
}

/// The point at fraction `t` (0..1) of the polyline `pts`' arc length.
fn along(pts: &[Pt], t: f64) -> Pt {
    if pts.len() < 2 {
        return pts.first().copied().unwrap_or([0.0, 0.0]);
    }
    let total: f64 = pts.windows(2).map(|w| dist(w[0], w[1])).sum();
    let target = t.clamp(0.0, 1.0) * total;
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let d = dist(w[0], w[1]);
        if acc + d >= target {
            let f = if d > 1e-12 { (target - acc) / d } else { 0.0 };
            return lerp(w[0], w[1], f);
        }
        acc += d;
    }
    *pts.last().unwrap()
}

fn lerp(a: Pt, b: Pt, t: f64) -> Pt {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// The box (lower-left, upper-right) around `contours`, or `None` when they hold no point.
pub fn bounds(contours: &[Contour]) -> Option<(Pt, Pt)> {
    let mut pts = contours.iter().flat_map(|c| c.pts.iter());
    let first = *pts.next()?;
    Some(pts.fold((first, first), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])))
}

/// Pour the lettering `text` (its outlines) into the closed `outline`, filling it: the text's INK
/// box is mapped onto a [`RibbonWarp`] built from the outline's top and bottom walls, so the letters
/// bend along the shape and fill it from floor to ceiling. The vertical frame is the letters' real
/// ink extent — the highest ink lands on the ceiling, the lowest on the floor — so every letter
/// touches the edges and an ascender (f, t) does not spill over the top. In a round shape the fill
/// bulges like a fish-eye, which is expected. `tol` is how far a bent segment may stray from the true
/// curve, in mm. `None` when the outline encloses no room or the text is empty.
pub fn fit(text: &[Contour], outline: &[Pt], tol: f64) -> Option<Vec<Contour>> {
    let patch = RibbonWarp::of(&densify(outline))?;
    let (lo, hi) = bounds(text)?;
    // v = 0 on the bottom edge, v = 1 on the top edge: the ink fills the whole envelope
    Some(distort(text, (lo, hi), &patch, tol))
}

/// Line the letters up for pouring, each letter on its own: the box the whole text fills runs from
/// its lowest to its highest ink, so a capital — lower than an ascender like the "f" — would stop
/// short of the envelope's top. Instead every letter is stretched upright so that its own top (or the
/// cap line, if it is lower) lands on the top of its line and its own bottom (or the baseline, if it
/// is higher) on the bottom of its line. Capitals and ascenders then all touch the top, descenders
/// the bottom, and small letters keep their size against the capitals. Returns the letters' outlines,
/// letter by letter, in the order given.
fn align_letters(letters: &[crate::forms::Letter]) -> Vec<Vec<Contour>> {
    let ink = |cs: &[Contour]| bounds(cs).map(|(lo, hi)| (lo[1], hi[1]));
    // the top and bottom of each line: its highest ink (at least the cap line), its lowest ink (at
    // most the baseline)
    let line_of = |l: &crate::forms::Letter| {
        letters.iter().filter(|o| o.baseline == l.baseline).fold((l.baseline, l.cap), |(lo, hi), o| match ink(&o.contours) {
            Some((b, t)) => (lo.min(b), hi.max(t)),
            None => (lo, hi),
        })
    };
    letters
        .iter()
        .map(|l| {
            let (line_lo, line_hi) = line_of(l);
            let (own_lo, own_hi) = ink(&l.contours).map_or((l.baseline, l.cap), |(b, t)| (b.min(l.baseline), t.max(l.cap)));
            let k = (line_hi - line_lo) / (own_hi - own_lo).max(1e-9);
            l.contours.iter().map(|c| Contour { pts: c.pts.iter().map(|p| [p[0], line_lo + (p[1] - own_lo) * k]).collect(), closed: c.closed }).collect()
        })
        .collect()
}

/// The centre-line a text poured into `outline` sits on (the middle of each column), as a polyline
/// — a faint guide so the fill is visible. `None` when the shape has no room.
pub fn centre_line(outline: &[Pt]) -> Option<Vec<Pt>> {
    let hull = ColumnHull::of(&densify(outline))?;
    let (x0, x1) = hull.x_range();
    Some((0..=120).map(|i| { let x = x0 + (x1 - x0) * i as f64 / 120.0; let (f, c) = hull.column(x); [x, (f + c) / 2.0] }).collect())
}

/// The inner hull the text fills (ceiling, floor), for a debug overlay. `None` when no room.
pub fn hull_edges(outline: &[Pt]) -> Option<(Vec<Pt>, Vec<Pt>)> {
    let hull = ColumnHull::of(&densify(outline))?;
    let (x0, x1) = hull.x_range();
    let col = |ceiling: bool| (0..=120).map(|i| { let x = x0 + (x1 - x0) * i as f64 / 120.0; let (f, c) = hull.column(x); [x, if ceiling { c } else { f }] }).collect();
    Some((col(true), col(false)))
}

/// Split the outline's edges so none is longer than a small fraction of its size: the column hull
/// draws a straight floor and ceiling across each x-span between vertices, so a coarse outline
/// (e.g. an ellipse with few points near its tips) would give the poured text facets. Adding points
/// along every edge keeps floor and ceiling close to the true curve. The shape is unchanged — this
/// is only the sampling the hull reads.
fn densify(outline: &[Pt]) -> Vec<Pt> {
    let (mut lo, mut hi) = (outline[0], outline[0]);
    for p in outline {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    // the longest edge piece: a fiftieth of the bigger side, so even a tip reads as a curve
    let step = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / 50.0).max(1e-6);
    let n = outline.len();
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        out.push(a);
        let pieces = (dist(a, b) / step).ceil() as usize;
        for j in 1..pieces {
            out.push(lerp(a, b, j as f64 / pieces as f64));
        }
    }
    out
}

/// How far a bent stroke of the lettering may stray from the true curve, in mm: finer than any
/// cutter can show.
pub const FIT_TOLERANCE: f64 = 0.02;

/// "This text is poured into that outline": a relation between two shapes, kept like a constraint.
/// The text shape itself never changes — while the relation holds it is shown and milled poured
/// into the outline ([`TextFit::fitted`], put on the text's [`Item::fitted`] by the app every
/// frame, so it follows every change of either shape). Removing the relation brings the plain
/// text back as it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextFit {
    /// The text that is poured in.
    pub text: Guid,
    /// The shape whose closed outline it fills.
    pub outline: Guid,
}

impl crate::Constrains for TextFit {
    fn shapes(&self) -> Vec<Guid> {
        vec![self.text, self.outline]
    }
}

/// The one closed outline of `item`, if that is what it has: a closed polyline or spline, a
/// circle, an ellipse, a rectangle, a polygon. Open lines, lettering (many outlines) and shapes
/// with holes are no outline to pour into.
pub fn single_closed_outline(item: &Item) -> Option<Vec<Pt>> {
    if matches!(item.shape, Shape::Text(_) | Shape::RefImage(_)) {
        return None;
    }
    match item.outlines().as_slice() {
        [only] if only.closed && only.pts.len() >= 3 => Some(only.pts.clone()),
        _ => None,
    }
}

impl TextFit {
    /// Whether `item` can be the outline: why not, in the words the app shows.
    pub fn check_outline(item: &Item) -> Result<(), String> {
        match single_closed_outline(item) {
            Some(pts) if ColumnHull::of(&pts).is_some() => Ok(()),
            Some(_) => Err("Diese Form hat keine Fläche, in die ein Text passt".into()),
            None => Err("Bitte eine geschlossene Form wählen (Linienzug, Spline, Kreis, Ellipse …)".into()),
        }
    }

    /// Whether `item` can be the text: why not, in the words the app shows.
    pub fn check_text(item: &Item) -> Result<(), String> {
        match &item.shape {
            Shape::Text(_) => Ok(()),
            _ => Err("Bitte einen Text wählen".into()),
        }
    }

    /// The text's outlines poured into the outline, from the shapes as they are now (`None` when
    /// either is gone or no longer fits the rule — the text then shows as it is).
    pub fn fitted(&self, items: &[Item]) -> Option<Vec<Contour>> {
        let text = items.iter().find(|i| i.id == self.text)?;
        let outline = items.iter().find(|i| i.id == self.outline)?;
        Self::check_text(text).ok()?;
        // the text's own letters, never an earlier bent version of them: lined up letter by letter
        // (capitals and ascenders all reach the top), then filled to the ink extent
        let Shape::Text(t) = &text.shape else { return None };
        let letters: Vec<Contour> = align_letters(&t.letters()).into_iter().flatten().collect();
        fit(&letters, &single_closed_outline(outline)?, FIT_TOLERANCE)
    }

    /// The centre-line the text is bent along, for a faint guide in the drawing. `None` when the
    /// outline is gone or no longer a shape with room.
    pub fn centre_line(&self, items: &[Item]) -> Option<Vec<Pt>> {
        let outline = items.iter().find(|i| i.id == self.outline)?;
        centre_line(&single_closed_outline(outline)?)
    }

    /// The inner hull's two edges (ceiling, floor), for a debug overlay.
    pub fn hull_edges(&self, items: &[Item]) -> Option<(Vec<Pt>, Vec<Pt>)> {
        let outline = items.iter().find(|i| i.id == self.outline)?;
        hull_edges(&single_closed_outline(outline)?)
    }
}

/// The deepest a segment is split while following a bend (2¹⁴ pieces), so a wild outline can't
/// run away.
const MAX_DEPTH: u32 = 14;

/// Send `contours` through `warp`. `frame` (lower-left, upper-right) is the box that maps onto the
/// warp's unit square — usually the bounds of what is being bent. Every segment is split until its
/// image stays within `tol` of straight chords.
pub fn distort(contours: &[Contour], frame: (Pt, Pt), warp: &dyn Warp, tol: f64) -> Vec<Contour> {
    let (lo, hi) = frame;
    let (w, h) = ((hi[0] - lo[0]).max(1e-12), (hi[1] - lo[1]).max(1e-12));
    let image = |p: Pt| warp.map((p[0] - lo[0]) / w, (p[1] - lo[1]) / h);
    let tol = tol.max(1e-6);
    contours
        .iter()
        .filter(|c| !c.pts.is_empty())
        .map(|c| {
            let mut pts = vec![image(c.pts[0])];
            for (a, b) in c.segments() {
                follow(&image, a, b, image(a), image(b), tol, 0, &mut pts);
            }
            if c.closed && pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) < 1e-9 {
                pts.pop(); // the closing segment came back to the start
            }
            Contour { pts, closed: c.closed }
        })
        .collect()
}

/// Add the image of the segment `a`–`b` (images `ia`, `ib`; `ia` is already in `out`), split in the
/// middle as long as the middle's image strays more than `tol` from the chord.
#[allow(clippy::too_many_arguments)]
fn follow(image: &dyn Fn(Pt) -> Pt, a: Pt, b: Pt, ia: Pt, ib: Pt, tol: f64, depth: u32, out: &mut Vec<Pt>) {
    let m = lerp(a, b, 0.5);
    let im = image(m);
    if depth < MAX_DEPTH && dist(im, lerp(ia, ib, 0.5)) > tol {
        follow(image, a, m, ia, im, tol, depth + 1, out);
        follow(image, m, b, im, ib, tol, depth + 1, out);
    } else if out.last().is_none_or(|last| dist(*last, ib) > 1e-9) {
        // (where the outline narrows to a tip, a whole stroke can land on one point: no
        // zero-length segments)
        out.push(ib);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Pt, b: Pt) -> bool {
        dist(a, b) < 1e-9
    }

    /// A box 0..100 × 0..40.
    fn rect() -> Vec<Pt> {
        vec![[0.0, 0.0], [100.0, 0.0], [100.0, 40.0], [0.0, 40.0]]
    }

    #[test]
    fn a_rectangle_gives_straight_floor_and_ceiling() {
        let hull = ColumnHull::of(&rect()).unwrap();
        assert_eq!(hull.x_range(), (0.0, 100.0));
        for x in [0.0, 13.0, 50.0, 100.0] {
            assert_eq!(hull.column(x), (0.0, 40.0), "at x = {x}");
        }
        assert!(close(hull.map(0.25, 0.5), [25.0, 20.0]));
    }

    #[test]
    fn text_poured_into_a_box_of_its_own_size_stays_as_it_is() {
        let square = Contour::closed(vec![[10.0, 5.0], [60.0, 5.0], [60.0, 35.0], [10.0, 35.0]]);
        let frame = ([0.0, 0.0], [100.0, 40.0]);
        let out = distort(&[square.clone()], frame, &ColumnHull::of(&rect()).unwrap(), 0.01);
        assert_eq!(out[0].pts.len(), 4, "straight stays straight: no extra points");
        assert!(out[0].pts.iter().zip(&square.pts).all(|(a, b)| close(*a, *b)));
    }

    #[test]
    fn a_diamond_squeezes_the_ends_to_points_and_lifts_the_middle() {
        let diamond = vec![[0.0, 20.0], [50.0, 0.0], [100.0, 20.0], [50.0, 40.0]];
        let hull = ColumnHull::of(&diamond).unwrap();
        assert!(close(hull.map(0.5, 1.0), [50.0, 40.0]), "top of the middle column is the top corner");
        assert!(close(hull.map(0.5, 0.0), [50.0, 0.0]));
        let (f, c) = hull.column(25.0);
        assert!((f - 10.0).abs() < 1e-9 && (c - 30.0).abs() < 1e-9, "a quarter in, the room is 10..30: {f}..{c}");
        assert!(close(hull.map(0.0, 0.3), [0.0, 20.0]) && close(hull.map(0.0, 0.9), [0.0, 20.0]), "the left tip is a single point");
    }

    #[test]
    fn a_pocket_reaching_in_from_the_side_is_filled_over() {
        // the user's "Blinddarm": a slot running into the box from the right at mid height
        // (y 15..25, x 60..100). An upright scan never sees it, so the room stays 0..40 there.
        let with_slot = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 15.0], [60.0, 15.0], [60.0, 25.0], [100.0, 25.0], [100.0, 40.0], [0.0, 40.0]];
        let hull = ColumnHull::of(&with_slot).unwrap();
        for x in [30.0, 70.0, 95.0] {
            assert_eq!(hull.column(x), (0.0, 40.0), "at x = {x} the slot is ignored");
        }
    }

    #[test]
    fn a_notch_cut_down_from_the_top_is_followed() {
        // a dip in the top edge is seen by the scan (it is the ceiling there), unlike a side pocket
        let notched = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 40.0], [60.0, 40.0], [50.0, 20.0], [40.0, 40.0], [0.0, 40.0]];
        let hull = ColumnHull::of(&notched).unwrap();
        assert_eq!(hull.column(50.0), (0.0, 20.0), "the bottom of the notch is the ceiling");
        assert_eq!(hull.column(20.0), (0.0, 40.0));
    }

    #[test]
    fn a_bent_line_follows_the_ceiling_within_the_tolerance() {
        // an arch: the ceiling climbs from 40 to 60 in the middle and back
        let arch = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 40.0], [50.0, 60.0], [0.0, 40.0]];
        let hull = ColumnHull::of(&arch).unwrap();
        let top_line = Contour::open(vec![[0.0, 40.0], [100.0, 40.0]]);
        let out = distort(&[top_line], ([0.0, 0.0], [100.0, 40.0]), &hull, 0.01);
        let pts = &out[0].pts;
        assert!(close(pts[0], [0.0, 40.0]) && close(*pts.last().unwrap(), [100.0, 40.0]));
        assert!(pts.iter().any(|p| close(*p, [50.0, 60.0])), "it reaches the peak: {pts:?}");
        assert!(pts.iter().all(|p| (p[1] - hull.column(p[0]).1).abs() < 1e-9), "every point lies on the ceiling");
    }

    #[test]
    fn lettering_keeps_its_holes_and_every_outline_stays_closed() {
        let outer = Contour::closed(vec![[10.0, 5.0], [40.0, 5.0], [40.0, 35.0], [10.0, 35.0]]);
        let hole = Contour::closed(vec![[20.0, 15.0], [30.0, 15.0], [30.0, 25.0], [20.0, 25.0]]);
        let blob = vec![[0.0, 10.0], [30.0, 0.0], [80.0, 5.0], [100.0, 30.0], [60.0, 50.0], [20.0, 45.0]];
        let out = fit(&[outer, hole], &blob, 0.02).unwrap();
        assert_eq!(out.len(), 2, "outline and hole both kept");
        assert!(out.iter().all(|c| c.closed && c.pts.len() >= 4), "both still closed");
        assert!(!close(out[0].pts[0], *out[0].pts.last().unwrap()), "no doubled closing point");
        // the letter fills the blob across its body (the tips are trimmed back so the fill does not
        // choke to a point, so it reaches into — not exactly onto — the blob's extremes)
        let (lo, hi) = bounds(&out).unwrap();
        assert!(lo[0] < 10.0 && hi[0] > 75.0, "spans the blob's body: {lo:?}..{hi:?}");
    }

    #[test]
    fn the_lettering_touches_the_envelope_and_an_ascender_does_not_spill_over() {
        // the fix for the "f" floating inside / the "C" spilling over: the fill frames the text by
        // its real INK extent, so the highest ink lands on the top edge and the lowest on the bottom
        // edge, and no poured point leaves the envelope — not even an ascender like the "f".
        use crate::forms::Form;
        let text = crate::Text::new([100.0, 95.0], "CncCraft", 40.0).contours();
        let ellipse = crate::Ellipse::new([150.0, 100.0], 130.0, 70.0).contours()[0].pts.clone();
        let out = fit(&text, &ellipse, 0.02).unwrap();
        // every poured point is inside the ellipse (or at most a hair on its edge) — nothing spills
        let dense = densify(&ellipse);
        for p in out.iter().flat_map(|c| c.pts.iter()) {
            let inside = crate::geometry::point_in_ring(*p, &dense);
            let on_edge = (0..dense.len()).any(|i| crate::geometry::dist_to_segment(*p, dense[i], dense[(i + 1) % dense.len()]) < 0.5);
            assert!(inside || on_edge, "poured point {p:?} spilled out of the envelope");
        }
        // the fill keeps a real height across the body — it does not choke to a point at the ends
        let patch = RibbonWarp::of(&dense).unwrap();
        let mid_top = patch.map(0.5, 1.0);
        let mid_bot = patch.map(0.5, 0.0);
        assert!(mid_top[1] > mid_bot[1] + 90.0, "the fill spans most of the ellipse's height");
    }

    #[test]
    fn a_capsule_does_not_choke_the_fill_at_its_rounded_ends() {
        // the user's "Abschnürung": a capsule (straight sides, round caps) used to pinch the fill to
        // a point at each tip, squeezing the first and last letters. The cap is now trimmed, so the
        // left and right edges of the patch have real height and the fill keeps its height end to end.
        let r = 40.0;
        let mut caps = Vec::new();
        // bottom side left→right, right cap (down→up), top side right→left, left cap
        caps.push([60.0, 100.0 - r]);
        caps.push([240.0, 100.0 - r]);
        for k in 0..=12 {
            let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * k as f64 / 12.0;
            caps.push([240.0 + r * a.cos(), 100.0 + r * a.sin()]);
        }
        caps.push([240.0, 100.0 + r]);
        caps.push([60.0, 100.0 + r]);
        for k in 0..=12 {
            let a = std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * k as f64 / 12.0;
            caps.push([60.0 + r * a.cos(), 100.0 + r * a.sin()]);
        }
        let patch = RibbonWarp::of(&densify(&caps)).unwrap();
        // near both ends (u = 0.05 and u = 0.95) the column still has most of the capsule's height
        for &u in &[0.05_f64, 0.95] {
            let h = patch.map(u, 1.0)[1] - patch.map(u, 0.0)[1];
            assert!(h > r, "at u={u} the fill height {h:.1} choked below the cap radius {r}");
        }
    }

    #[test]
    fn capitals_reach_the_top_like_the_ascenders_and_small_letters_keep_their_size() {
        // the user's picture-206: the middle "C" stayed below the envelope's top while the "f"
        // touched it — the text box's top was the f's ascender, higher than a capital. Lined up letter
        // by letter, both C's and the f end on the same top; the n stays smaller, as in the font.
        let letters = crate::Text::new([30.0, 40.0], "CncCraft", 20.0).letters();
        assert_eq!(letters.len(), 8, "one entry per letter");
        let aligned = align_letters(&letters);
        let top = |i: usize| bounds(&aligned[i]).unwrap().1[1];
        let bottom = |i: usize| bounds(&aligned[i]).unwrap().0[1];
        let (c1, c2, f) = (top(0), top(3), top(6));
        assert!((c1 - f).abs() < 1e-9 && (c2 - f).abs() < 1e-9, "C {c1:.3}, C {c2:.3} and f {f:.3} share the top");
        assert!(top(1) < f - 2.0, "the n stays a small letter: {:.3} vs {f:.3}", top(1));
        assert!((bottom(0) - bottom(1)).abs() < 1e-9, "every letter stands on the same bottom");
        // before lining up, the f's top was clearly higher than the C's
        let raw_top = |i: usize| bounds(&letters[i].contours).unwrap().1[1];
        assert!(raw_top(6) > raw_top(3) + 0.5, "the font's f is taller than its C");
    }

    #[test]
    fn a_tall_oval_and_a_circle_are_filled_top_to_bottom() {
        // the user's picture-205: shrinking an oval to a circle (or making it taller than wide) left
        // the text as a thin straight strip in the middle — the walls were paired by nearest point,
        // which in a tall shape is on the side. Cast across the midline, the fill reaches the top and
        // the bottom again.
        use crate::forms::Form;
        let text = crate::Text::new([0.0, 0.0], "CncCraft", 10.0).contours();
        for (rx, ry) in [(40.0, 80.0), (50.0, 50.0)] {
            let outline = crate::Ellipse::new([0.0, 0.0], rx, ry).contours()[0].pts.clone();
            let out = fit(&text, &outline, 0.02).unwrap();
            let (lo, hi) = bounds(&out).unwrap();
            assert!(hi[1] - lo[1] > 1.6 * ry * 0.8, "{rx}×{ry}: the fill is only {:.1} high of {:.1}", hi[1] - lo[1], 2.0 * ry);
            assert!(hi[0] - lo[0] > 1.6 * rx * 0.8, "{rx}×{ry}: the fill is only {:.1} wide of {:.1}", hi[0] - lo[0], 2.0 * rx);
        }
    }

    #[test]
    fn a_sharply_bent_boomerang_does_not_tear_the_fill() {
        // the user's picture-204: a sharp chevron tore the lettering apart — the plain arc-length
        // pairing of the two walls crossed the cross-section ribs at the bend. With the walls re-paired
        // across the ribbon the ribs must march forward along the shape and never cross (fold back).
        // A V-shaped band: a thick chevron pointing down, bending at the middle.
        let band = vec![
            [0.0, 60.0],   // lower wall, left
            [100.0, 10.0], // lower wall, elbow (bottom of the V)
            [200.0, 60.0], // lower wall, right
            [200.0, 90.0], // upper wall, right
            [100.0, 40.0], // upper wall, elbow
            [0.0, 90.0],   // upper wall, left
        ];
        let patch = RibbonWarp::of(&densify(&band)).unwrap();
        // the centre of each cross-section (v = 0.5) must advance along the band without folding: the
        // step from one to the next never reverses direction sharply (no rib crossing the previous).
        let centres: Vec<Pt> = (0..=40).map(|i| patch.map(i as f64 / 40.0, 0.5)).collect();
        let mut prev_dir: Option<[f64; 2]> = None;
        for w in centres.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
            assert!(len > 1e-6, "a cross-section collapsed onto the previous one (a tear)");
            if let Some(p) = prev_dir {
                // the direction turns smoothly through the bend — never flips back on itself
                let dot = (p[0] * d[0] + p[1] * d[1]) / len;
                assert!(dot > -0.2, "the fill folded back on itself at the bend (dot {dot:.2})");
            }
            prev_dir = Some([d[0] / len, d[1] / len]);
        }
    }

    #[test]
    fn the_inner_hull_never_leaves_the_envelope() {
        // the user's invariant: the ceiling/floor the text fills are found by casting a ray from the
        // centre-line to the wall, so every hull point lies ON the outline — never outside it. Test a
        // wobbly blob: all hull points are inside (or on) the outline, within a hair.
        let blob = vec![[0.0, 30.0], [40.0, 2.0], [90.0, 8.0], [140.0, 0.0], [200.0, 35.0], [180.0, 55.0], [120.0, 48.0], [70.0, 60.0], [20.0, 52.0]];
        let (ceil, floor) = hull_edges(&blob).unwrap();
        for p in ceil.iter().chain(floor.iter()) {
            // inside the polygon, or at most a hair outside (on the boundary)
            let inside = crate::geometry::point_in_ring(*p, &densify(&blob));
            let on_edge = (0..blob.len()).any(|i| crate::geometry::dist_to_segment(*p, blob[i], blob[(i + 1) % blob.len()]) < 0.5);
            assert!(inside || on_edge, "hull point {p:?} is outside the envelope");
        }
    }

    #[test]
    fn a_banana_shape_bends_the_text_along_its_curve() {
        // a "würstchen": a band that arcs up in the middle (a smile). Pour a straight horizontal line
        // (the text's centre) into it — it must come out curved, rising in the middle, not straight.
        let mut top = Vec::new();
        let mut bot = Vec::new();
        for i in 0..=40 {
            let x = i as f64 / 40.0 * 200.0;
            let arc = 40.0 * (x / 200.0 * std::f64::consts::PI).sin(); // 0 at ends, 40 in the middle
            top.push([x, 30.0 + arc]);
            bot.push([x, 10.0 + arc]);
        }
        let mut outline = top;
        outline.extend(bot.into_iter().rev());
        // a straight line across the middle of the text box
        let line = Contour::open(vec![[0.0, 0.0], [100.0, 0.0]]);
        let out = fit(&[line], &outline, 0.1).unwrap();
        let pts = &out[0].pts;
        let ends = (pts.first().unwrap()[1] + pts.last().unwrap()[1]) / 2.0;
        let top_y = pts.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        assert!(top_y > ends + 15.0, "the line arcs up in the middle (peak {top_y} vs ends {ends})");
        // and it is smooth, not a single kink: many points
        assert!(pts.len() > 20, "the bent line has many points: {}", pts.len());
    }

    #[test]
    fn a_circle_is_an_outline_too() {
        use crate::forms::Form;
        let circle = crate::Circle::new([50.0, 50.0], 30.0).contours();
        let hull = ColumnHull::of(&circle[0].pts).unwrap();
        let (x0, x1) = hull.x_range();
        assert!((x0 - 20.0).abs() < 1e-6 && (x1 - 80.0).abs() < 1e-6, "as wide as the circle: {x0}..{x1}");
        let (f, c) = hull.column(50.0);
        assert!((f - 20.0).abs() < 0.1 && (c - 80.0).abs() < 0.1, "full height through the middle: {f}..{c}");
    }

    #[test]
    fn a_text_fit_pours_the_text_and_only_accepts_the_right_shapes() {
        let text = Item::new(Guid::from(1), crate::Text::new([500.0, 500.0], "OK", 10.0));
        let outline = Item::new(Guid::from(2), crate::Ellipse::new([50.0, 50.0], 40.0, 20.0)); // radii: 10..90 × 30..70
        let line = Item::new(Guid::from(3), crate::Path::new(vec![[0.0, 0.0], [10.0, 0.0]], false));
        assert!(TextFit::check_outline(&outline).is_ok(), "an ellipse is a closed outline");
        assert!(TextFit::check_outline(&line).is_err(), "an open line is not");
        assert!(TextFit::check_outline(&text).is_err(), "lettering is not an outline");
        assert!(TextFit::check_text(&text).is_ok() && TextFit::check_text(&outline).is_err());
        let rel = TextFit { text: Guid::from(1), outline: Guid::from(2) };
        let items = vec![text, outline];
        let fitted = rel.fitted(&items).expect("it pours");
        let (lo, hi) = bounds(&fitted).unwrap();
        // the text left its own place (around 500/500) and fills the ellipse (10..90 × 30..70); the
        // ends are trimmed back a little so the fill does not choke to a point at the tips
        assert!(lo[0] >= 10.0 - 0.5 && hi[0] <= 90.0 + 0.5 && lo[0] < 25.0 && hi[0] > 75.0, "fills most of the width: {lo:?}..{hi:?}");
        assert!(lo[1] >= 30.0 - 0.5 && hi[1] <= 70.0 + 0.5, "inside its height: {lo:?}..{hi:?}");
        // the item shows the bent letters once the app puts them on it, and its bounds follow
        let mut shown = items[0].clone();
        shown.fitted = Some(fitted.clone());
        assert_eq!(shown.outlines(), fitted);
        assert_eq!(crate::Editable::bounds(&shown), Some((lo, hi)));
        // a fit whose outline is gone gives nothing: the text shows as it is
        assert!(rel.fitted(&items[..1]).is_none());
    }

    #[test]
    fn an_outline_without_room_is_refused() {
        assert!(ColumnHull::of(&[[0.0, 0.0], [10.0, 0.0]]).is_none(), "two points enclose nothing");
        assert!(ColumnHull::of(&[[5.0, 0.0], [5.0, 10.0], [5.0, 20.0]]).is_none(), "no width");
        assert!(fit(&[], &rect(), 0.01).is_none(), "no text, nothing to pour");
    }
}
#[cfg(test)]
mod topcheck {
    use super::*;
    use crate::forms::Form;
    #[test]
    fn the_box_top_maps_to_the_ceiling_so_the_tallest_letter_fills_it() {
        // a point at the top of the text box (v = 1) lands exactly on the shape's ceiling, so the
        // tallest letter touches the top; a letter that is lower in the box (a cap "C" reaches ~90 %
        // of the box, below the ascenders) stays proportionally below — not stretched to fill.
        let text = crate::Text::new([100.0, 95.0], "CncCraft", 40.0).contours();
        let ellipse = crate::Ellipse::new([150.0, 100.0], 130.0, 70.0).contours()[0].pts.clone();
        let hull = ColumnHull::of(&densify(&ellipse)).unwrap();
        let (tlo, thi) = bounds(&text).unwrap();
        // the actual highest point of the lettering (an ascender) sits on the ceiling of its column
        let top = text.iter().flat_map(|c| c.pts.iter()).copied().fold([0.0, f64::MIN], |m, p| if p[1] > m[1] { p } else { m });
        let u = (top[0] - tlo[0]) / (thi[0] - tlo[0]);
        let mapped = hull.map(u, 1.0);
        assert!((mapped[1] - hull.column(mapped[0]).1).abs() < 1e-6, "v = 1 lands on the ceiling");
        // a point 90 % up the box lands 90 % up its column, clearly below the ceiling
        let mid = hull.map(0.5, 0.9);
        let (f, c) = hull.column(mid[0]);
        assert!((mid[1] - (f + 0.9 * (c - f))).abs() < 1e-6 && mid[1] < c, "lower box points stay proportionally lower");
    }
}
