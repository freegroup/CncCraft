//! Straight segments between two points.

use crate::{dist, Pt};

/// The point of the segment `a`–`b` nearest `p`.
pub fn closest_on_segment(p: Pt, a: Pt, b: Pt) -> Pt {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    // WHY a floor: a segment of (next to) no length has its start as the nearest point
    if l2 < 1e-18 {
        return a;
    }
    let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
    [a[0] + t * d[0], a[1] + t * d[1]]
}

/// The distance from `p` to the segment `a`–`b`.
pub fn dist_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    dist(p, closest_on_segment(p, a, b))
}

/// Where the segment `a0`–`a1` meets the segment `b0`–`b1`: the fraction along the first, if they
/// meet. Touching at an end counts (within 1e-9 of the ends); parallel segments never meet.
pub fn segment_crossing(a0: Pt, a1: Pt, b0: Pt, b1: Pt) -> Option<f64> {
    let (r, s) = ([a1[0] - a0[0], a1[1] - a0[1]], [b1[0] - b0[0], b1[1] - b0[1]]);
    let den = r[0] * s[1] - r[1] * s[0];
    if den.abs() < 1e-12 {
        return None;
    }
    let q = [b0[0] - a0[0], b0[1] - a0[1]];
    let t = (q[0] * s[1] - q[1] * s[0]) / den;
    let u = (q[0] * r[1] - q[1] * r[0]) / den;
    ((-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u)).then_some(t.clamp(0.0, 1.0))
}

/// Whether the segments `p`–`q` and `u`–`v` cross properly: each one's ends lie strictly on both
/// sides of the other. Unlike [`segment_crossing`], touching at an end, a T, or lying along each
/// other is no crossing.
pub fn segments_cross(p: Pt, q: Pt, u: Pt, v: Pt) -> bool {
    let side = |a: Pt, b: Pt, c: Pt| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let apart = |d1: f64, d2: f64| (d1 > 1e-12 && d2 < -1e-12) || (d1 < -1e-12 && d2 > 1e-12);
    apart(side(p, q, u), side(p, q, v)) && apart(side(u, v, p), side(u, v, q))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_point_and_distance() {
        assert_eq!(closest_on_segment([5.0, 3.0], [0.0, 0.0], [10.0, 0.0]), [5.0, 0.0]);
        assert_eq!(closest_on_segment([-4.0, 3.0], [0.0, 0.0], [10.0, 0.0]), [0.0, 0.0]);
        assert_eq!(dist_to_segment([13.0, 4.0], [0.0, 0.0], [10.0, 0.0]), 5.0);
        assert_eq!(dist_to_segment([3.0, 4.0], [0.0, 0.0], [0.0, 0.0]), 5.0);
    }

    #[test]
    fn meeting_and_crossing() {
        assert_eq!(segment_crossing([0.0, 0.0], [4.0, 0.0], [1.0, -1.0], [1.0, 1.0]), Some(0.25));
        assert_eq!(segment_crossing([0.0, 0.0], [4.0, 0.0], [4.0, 0.0], [4.0, 1.0]), Some(1.0));
        assert_eq!(segment_crossing([0.0, 0.0], [4.0, 0.0], [0.0, 1.0], [4.0, 1.0]), None);
        assert_eq!(segment_crossing([0.0, 0.0], [4.0, 0.0], [5.0, -1.0], [5.0, 1.0]), None);
        assert!(segments_cross([0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]));
        // touching at an end, a T, lying along each other, apart
        assert!(!segments_cross([0.0, 0.0], [1.0, 1.0], [1.0, 1.0], [2.0, 0.0]));
        assert!(!segments_cross([0.0, 0.0], [2.0, 0.0], [1.0, 0.0], [1.0, 1.0]));
        assert!(!segments_cross([0.0, 0.0], [2.0, 0.0], [1.0, 0.0], [3.0, 0.0]));
        assert!(!segments_cross([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]));
    }
}
