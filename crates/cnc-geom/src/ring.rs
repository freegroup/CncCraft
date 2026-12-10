//! Polylines and closed rings of points.

use crate::{dist, dist_to_segment, lerp, segments_cross, Pt};

/// The edges of a polyline as point pairs; for a `closed` one the last edge runs back to the start.
pub fn edges(pts: &[Pt], closed: bool) -> impl Iterator<Item = (Pt, Pt)> + '_ {
    let n = pts.len();
    let m = if closed { n } else { n.saturating_sub(1) };
    (0..m).map(move |i| (pts[i], pts[(i + 1) % n]))
}

/// The smallest and largest corner of the box round all `pts`; None when there are none.
pub fn bounds<'a>(pts: impl IntoIterator<Item = &'a Pt>) -> Option<(Pt, Pt)> {
    let mut pts = pts.into_iter();
    let first = *pts.next()?;
    Some(pts.fold((first, first), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])))
}

/// The length along the polyline (back to the start when `closed`).
pub fn perimeter(pts: &[Pt], closed: bool) -> f64 {
    edges(pts, closed).map(|(a, b)| dist(a, b)).sum()
}

/// The signed area of a closed ring: positive when it runs anticlockwise (from the x axis towards
/// the y axis).
pub fn signed_area(ring: &[Pt]) -> f64 {
    edges(ring, true).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0
}

/// The ring running anticlockwise when `ccw`, else clockwise.
pub fn orient(mut ring: Vec<Pt>, ccw: bool) -> Vec<Pt> {
    if (signed_area(&ring) > 0.0) != ccw {
        ring.reverse();
    }
    ring
}

/// Whether `p` lies inside the closed ring (even–odd rule).
pub fn point_in_ring(p: Pt, ring: &[Pt]) -> bool {
    let mut inside = false;
    for (a, b) in edges(ring, true) {
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    inside
}

/// How far `p` is from the closed ring's edge (inside or out); infinite for an empty ring.
pub fn dist_to_ring(p: Pt, ring: &[Pt]) -> f64 {
    edges(ring, true).map(|(a, b)| dist_to_segment(p, a, b)).fold(f64::INFINITY, f64::min)
}

/// The polyline with points evenly `step` apart (or a hair closer, so that each edge is cut into
/// equal parts), starting at its first point. An open one keeps its last point too.
pub fn resampled(pts: &[Pt], closed: bool, step: f64) -> Vec<Pt> {
    let mut out = Vec::new();
    for (a, b) in edges(pts, closed) {
        let parts = ((dist(a, b) / step).ceil() as usize).max(1);
        out.extend((0..parts).map(|j| lerp(a, b, j as f64 / parts as f64)));
    }
    if !closed {
        out.extend(pts.last().copied());
    }
    out
}

/// Whether the closed ring `a` lies wholly inside the closed ring `b`: within its bounds, crossing
/// none of its edges, and most of its corners inside it. A corner on `b`'s very edge (where two
/// letters touch) is not inside, so rings that only touch lie in neither.
pub fn ring_within(a: &[Pt], b: &[Pt]) -> bool {
    let (Some(ba), Some(bb)) = (bounds(a), bounds(b)) else { return false };
    let eps = 1e-9;
    if ba.0[0] < bb.0[0] - eps || ba.0[1] < bb.0[1] - eps || ba.1[0] > bb.1[0] + eps || ba.1[1] > bb.1[1] + eps {
        return false;
    }
    for (p, q) in edges(a, true) {
        let (lo, hi) = ([p[0].min(q[0]), p[1].min(q[1])], [p[0].max(q[0]), p[1].max(q[1])]);
        for (u, v) in edges(b, true) {
            // WHY the box test first: a letter has hundreds of edges, most nowhere near each other
            if u[0].max(v[0]) < lo[0] || u[0].min(v[0]) > hi[0] || u[1].max(v[1]) < lo[1] || u[1].min(v[1]) > hi[1] {
                continue;
            }
            if segments_cross(p, q, u, v) {
                return false;
            }
        }
    }
    // WHY a sample of at most 16 corners: once no edge crosses, the corners only tell inside from
    // touching; a whole letter's worth would make this the slow part
    let step = a.len().div_ceil(16).max(1);
    let (inside, all) = a.iter().step_by(step).fold((0, 0), |(n, m), &p| (n + point_in_ring(p, b) as usize, m + 1));
    2 * inside > all
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQ: [Pt; 4] = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];

    #[test]
    fn area_length_and_bounds() {
        assert_eq!(signed_area(&SQ), 4.0);
        let mut cw = SQ.to_vec();
        cw.reverse();
        assert_eq!(signed_area(&cw), -4.0);
        assert_eq!(signed_area(&orient(cw, true)), 4.0);
        assert_eq!(signed_area(&orient(SQ.to_vec(), false)), -4.0);
        assert_eq!(perimeter(&SQ, true), 8.0);
        assert_eq!(perimeter(&SQ, false), 6.0);
        assert_eq!(bounds(&[[1.0, 5.0], [-2.0, 3.0], [4.0, -1.0]]), Some(([-2.0, -1.0], [4.0, 5.0])));
        assert_eq!(bounds(&[]), None);
        assert_eq!(edges(&SQ, true).count(), 4);
        assert_eq!(edges(&SQ, false).count(), 3);
    }

    #[test]
    fn inside_and_distance() {
        assert!(point_in_ring([1.0, 1.0], &SQ));
        assert!(!point_in_ring([3.0, 1.0], &SQ));
        assert_eq!(dist_to_ring([1.0, 1.5], &SQ), 0.5);
        assert_eq!(dist_to_ring([5.0, 1.0], &SQ), 3.0);
        assert_eq!(dist_to_ring([1.0, 1.0], &[]), f64::INFINITY);
    }

    #[test]
    fn resampling_keeps_the_corners_and_spaces_evenly() {
        let closed = resampled(&SQ, true, 0.5);
        assert_eq!(closed.len(), 16);
        assert_eq!(closed[4], [2.0, 0.0]);
        let open = resampled(&[[0.0, 0.0], [1.0, 0.0]], false, 0.3);
        assert_eq!(open.len(), 5);
        assert_eq!(open[4], [1.0, 0.0]);
        assert!(open.windows(2).all(|w| (dist(w[0], w[1]) - 0.25).abs() < 1e-12));
    }

    #[test]
    fn a_ring_lies_within_another_only_wholly() {
        let inner = [[0.5, 0.5], [1.5, 0.5], [1.5, 1.5], [0.5, 1.5]];
        assert!(ring_within(&inner, &SQ));
        assert!(!ring_within(&SQ, &inner));
        // overlapping, with its first point inside the square
        assert!(!ring_within(&[[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]], &SQ));
        // touching the square's edge from outside
        assert!(!ring_within(&[[2.0, 0.0], [3.0, 0.0], [3.0, 2.0], [2.0, 2.0]], &SQ));
    }
}
