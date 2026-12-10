//! Small geometry helpers on points and polylines, shared by the shape classes, the regions
//! and the host's toolpath code. The plain functions come from `cnc-geom`; this adds the contour.

use crate::Pt;
use cnc_geom::{bounds, edges};
pub use cnc_geom::{closest_on_segment, dist, dist_to_ring, dist_to_segment, dot, lerp, normal, orient, perimeter, point_in_ring, resampled, ring_within, segment_crossing, segments_cross, signed_area, unit};
use serde::{Deserialize, Serialize};

/// One outline of a shape in world coordinates: a polyline, closed or open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contour {
    pub pts: Vec<Pt>,
    pub closed: bool,
}

impl Contour {
    pub fn closed(pts: Vec<Pt>) -> Self {
        Contour { pts, closed: true }
    }
    pub fn open(pts: Vec<Pt>) -> Self {
        Contour { pts, closed: false }
    }
    /// The segments as index pairs (wrapping round for closed contours).
    pub fn segments(&self) -> impl Iterator<Item = (Pt, Pt)> + '_ {
        edges(&self.pts, self.closed)
    }
}

/// Axis-aligned bounds of all points of the contours.
pub fn bounds_of(contours: &[Contour]) -> Option<(Pt, Pt)> {
    bounds(contours.iter().flat_map(|c| c.pts.iter()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_of_all_contours() {
        let sq = Contour::closed(vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
        assert_eq!(bounds_of(&[sq, Contour::open(vec![[-1.0, 1.0], [1.0, 3.0]])]), Some(([-1.0, 0.0], [2.0, 3.0])));
        assert_eq!(bounds_of(&[]), None);
    }
}
