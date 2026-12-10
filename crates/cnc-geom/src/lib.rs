//! Plain 2D geometry on `[f64; 2]` points, shared by every crate of CncCraft: the shape library,
//! the toolpaths, the scan and the tracing.
//!
//! WHY a crate of its own without dependencies: the scan (`cnc-vision`) and the tracing
//! (`cnc-tracecraft`) must not pull in the shape library with its fonts and editor just to measure a
//! distance, so each had grown its own copy of these few functions, differing in small ways.
//!
//! Rings are closed polylines given without repeating the first point; the last edge closes them.

mod ring;
mod segment;

pub use ring::{bounds, dist_to_ring, edges, orient, perimeter, point_in_ring, resampled, ring_within, signed_area};
pub use segment::{closest_on_segment, dist_to_segment, segment_crossing, segments_cross};

/// A point or vector, mm.
pub type Pt = [f64; 2];

/// The distance from `a` to `b`.
pub fn dist(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// The point `t` of the way from `a` to `b`.
pub fn lerp(a: Pt, b: Pt, t: f64) -> Pt {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// `v` scaled to length 1; None when it has (next to) no length.
pub fn unit(v: Pt) -> Option<Pt> {
    let l = v[0].hypot(v[1]);
    (l > 1e-12).then(|| [v[0] / l, v[1] / l])
}

/// The unit normal of the way from `a` to `b`, pointing to its left; None when `a` and `b` coincide.
pub fn normal(a: Pt, b: Pt) -> Option<Pt> {
    let u = unit([b[0] - a[0], b[1] - a[1]])?;
    Some([-u[1], u[0]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_and_vectors() {
        assert_eq!(dist([0.0, 0.0], [3.0, 4.0]), 5.0);
        assert_eq!(dot([1.0, 2.0], [3.0, 4.0]), 11.0);
        assert_eq!(lerp([0.0, 0.0], [10.0, 20.0], 0.25), [2.5, 5.0]);
        assert_eq!(unit([0.0, 5.0]), Some([0.0, 1.0]));
        assert_eq!(unit([0.0, 0.0]), None);
        assert_eq!(normal([0.0, 0.0], [2.0, 0.0]), Some([-0.0, 1.0]));
        assert_eq!(normal([1.0, 1.0], [1.0, 1.0]), None);
    }
}
