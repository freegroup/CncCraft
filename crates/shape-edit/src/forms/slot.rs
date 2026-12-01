//! A slot: an open centre-line (a polyline, exactly like [`Path`]) plus a `radius`. Its real outline
//! is the capsule swept by a disc of that radius travelling along the line — a straight slot with
//! round caps when the line is one segment, a bent slot when it has more. It is **drawn and edited
//! like a line**: a drag lays down its centre-line, and its nodes, segments and constraints
//! (length, horizontal, …) all act on that line. The radius is one extra parameter that puffs the
//! line out into the swept shape. Milling (pocket, profile, cutout …) reads the shape's
//! [`Form::contours`], which here is the swept outline — so it mills the slot, not the bare line.

use super::{DimLine, Draw, Flip, Form, Path, Shape};
use crate::geometry::Contour;
use crate::region::Region;
use crate::Pt;
use serde::{Deserialize, Serialize};

/// A slot: its centre-line and the radius of the round sweep around it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// The centre-line, held as an open [`Path`] so every line edit and constraint works on it.
    pub line: Path,
    /// The radius of the disc swept along the line (half the slot's width).
    pub radius: f64,
}

/// The radius a freshly drawn slot gets, in mm, until it is changed in the properties.
pub const DEFAULT_RADIUS: f64 = 5.0;

impl Slot {
    pub fn new(points: Vec<Pt>, radius: f64) -> Self {
        Slot { line: Path::new(points, false), radius }
    }

    /// The same slot with another centre-line, its radius kept.
    pub fn with_line(&self, line: Path) -> Self {
        Slot { line, radius: self.radius }
    }

    /// The swept outline (the capsule the radius puffs the line into), as a region.
    fn swept(&self) -> Region {
        Region::swept(std::slice::from_ref(&self.line.points), self.radius)
    }
}

impl Draw for Slot {
    /// A drag lays the first segment of the centre-line, from `start` to `end`; the radius is the
    /// default until it is set in the properties. (More points are added like a polyline.)
    fn from_drag(start: Pt, end: Pt) -> Self {
        Slot::new(vec![start, end], DEFAULT_RADIUS)
    }
}

impl Form for Slot {
    fn label(&self) -> &'static str {
        "Langloch"
    }

    /// The swept outline, so milling and the region operations use the real slot. Falls back to the
    /// bare centre-line when the radius is zero or the sweep is empty (a degenerate slot).
    fn contours(&self) -> Vec<Contour> {
        let swept = self.swept();
        if swept.is_empty() {
            return self.line.contours();
        }
        swept.rings().into_iter().map(|r| Contour { pts: r.pts, closed: true }).collect()
    }

    /// A slot is edited by its centre-line, so it shows no width/height box. It does show its
    /// **radius** — one plain line from the start of the centre-line out to the slot's edge
    /// (perpendicular to the first segment), with the value on it — so the radius can be typed
    /// right after drawing, exactly like a circle's diameter. `outward` is zero: no witness lines.
    fn decoration(&self) -> Vec<DimLine> {
        let pts = &self.line.points;
        if pts.len() < 2 || self.radius <= 0.0 {
            return vec![];
        }
        let (a, b) = (pts[0], pts[1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        // the unit normal of the first segment; the radius line runs from the start across the cap
        let n = if len > 1e-12 { [-dy / len, dx / len] } else { [0.0, 1.0] };
        vec![DimLine { dim: crate::Dim::Radius, from: a, to: [a[0] + n[0] * self.radius, a[1] + n[1] * self.radius], outward: [0.0, 0.0] }]
    }

    fn translated(&self, dx: f64, dy: f64) -> Self {
        self.with_line(self.line.translated(dx, dy))
    }

    fn scaled(&self, anchor: Pt, sx: f64, sy: f64) -> Shape {
        let Shape::Path(line) = self.line.scaled(anchor, sx, sy) else { return self.clone().into() };
        // scale the radius with the line's size; a uniform scale keeps the slot round, a
        // non-uniform one takes the average so it stays a sensible disc
        Slot { line, radius: self.radius * (sx.abs() + sy.abs()) / 2.0 }.into()
    }

    fn mirrored(&self, axis: Pt, flip: Flip) -> Shape {
        let Shape::Path(line) = self.line.mirrored(axis, flip) else { return self.clone().into() };
        self.with_line(line).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region::Region;

    #[test]
    fn a_one_segment_slot_is_a_capsule_around_its_line() {
        // a 40 mm horizontal line, radius 5: the outline is a 50×10 capsule (area = 40·10 + π·25)
        let slot = Slot::new(vec![[0.0, 0.0], [40.0, 0.0]], 5.0);
        let outline = slot.contours();
        assert!(outline.iter().all(|c| c.closed), "the slot outline is closed");
        let area = Region::from_contours(&outline).area();
        let expected = 40.0 * 10.0 + std::f64::consts::PI * 25.0;
        assert!((area - expected).abs() / expected < 0.02, "capsule area ≈ {expected}, got {area}");
    }

    #[test]
    fn a_slot_is_edited_through_its_centre_line() {
        let slot = Slot::new(vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0]], 4.0);
        // the centre-line is a plain open polyline with the slot's points
        assert_eq!(slot.line.points, vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0]]);
        assert!(!slot.line.closed);
        // moving it keeps the radius; scaling grows it
        assert_eq!(slot.translated(5.0, 0.0).radius, 4.0);
        assert!(matches!(slot.scaled([0.0, 0.0], 2.0, 2.0), Shape::Slot(s) if (s.radius - 8.0).abs() < 1e-9));
    }

    #[test]
    fn a_slot_shows_and_takes_a_radius_dimension() {
        // the radius dimension drives the field shown right after drawing, like a circle's diameter
        let slot: Shape = Slot::new(vec![[0.0, 0.0], [40.0, 0.0]], 5.0).into();
        let dims = slot.dimensions();
        assert_eq!(dims, vec![(crate::Dim::Radius, 5.0)], "one radius dimension, value = radius");
        // typing a radius sets it (via with_dimension, the same path the field uses)
        assert!(matches!(slot.with_dimension(crate::Dim::Radius, 8.0), Shape::Slot(s) if (s.radius - 8.0).abs() < 1e-9));
    }
}
