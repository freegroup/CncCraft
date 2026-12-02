//! "Versatz" (Offset) as a constraint: a ghost outline at a fixed distance around (or inside) a
//! source shape, bound to it. The ghost is a real shape in the drawing, but frozen — it can be
//! selected, not moved or resized — and its outline is recomputed from the source and the distance
//! every frame (see the app's `sync_offsets`), so it follows every change of the source. Changing
//! the distance (a long-press on the ghost's value, like a dimension) moves the ghost; deleting the
//! relation takes the ghost away. Kept like the other constraints: in the undo snapshot, the
//! project file and the clipboard.
//!
//! A positive distance grows the outline (outside), a negative one shrinks it (inside). The maths
//! is [`crate::region`]'s buffer, the same the old one-shot Offset tool used.

use crate::Guid;
use crate::{Item, Region, Shape};
use serde::{Deserialize, Serialize};

/// One offset relation: the ghost sits `dist` mm from the source (positive outside, negative
/// inside). Both are shape ids in the drawing. `expr` is the value as the person typed it (a
/// number, a formula or variables); `dist` is its last worked-out value, which the geometry uses
/// and which is kept so an old file without the solver still draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offset {
    /// The shape the ghost is bound to.
    pub source: Guid,
    /// The ghost shape produced from it (frozen: selectable, not editable on its own).
    pub ghost: Guid,
    /// The distance in mm: positive grows the outline (outside), negative shrinks it (inside).
    pub dist: f64,
    /// The value as typed (a number, a formula or variables). Empty in files from before this.
    #[serde(default)]
    pub expr: String,
}

impl crate::Constrains for Offset {
    fn shapes(&self) -> Vec<Guid> {
        vec![self.source, self.ghost]
    }
}

impl Offset {
    /// The ghost's outline, worked out from `source` at distance `dist`: the source's area grown
    /// (or shrunk) by `dist`. `None` when the source has no area to offset, or the distance shrinks
    /// it away to nothing.
    pub fn outline_of(source: &Shape, dist: f64) -> Option<Shape> {
        Region::of(source).offset(dist).to_shape()
    }

    /// The ghost's outline from the current shapes (the source found by its id). `None` when the
    /// source is gone or the offset collapses.
    pub fn outline(&self, shapes: &[Item]) -> Option<Shape> {
        let source = shapes.iter().find(|s| s.id == self.source)?;
        Self::outline_of(&source.shape, self.dist)
    }

    /// Whether a shape can be a source for an offset: it has an area (a closed outline), so a ring
    /// around it makes sense. Open lines and lettering (a text) are refused.
    pub fn can_offset(item: &Item) -> bool {
        !matches!(item.shape, Shape::Text(_) | Shape::RefImage(_)) && Region::of(&item.shape).offset(1.0).to_shape().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Circle;

    #[test]
    fn an_offset_grows_or_shrinks_the_source() {
        let circle = Shape::Circle(Circle::new([0.0, 0.0], 10.0));
        let out = Offset::outline_of(&circle, 5.0).expect("grows");
        let (lo, hi) = out.bounds().unwrap();
        assert!((hi[0] - lo[0] - 30.0).abs() < 1.0, "a 10 mm circle + 5 mm each side ≈ 30 mm wide");
        let shrunk = Offset::outline_of(&circle, -5.0).expect("shrinks");
        let (lo, hi) = shrunk.bounds().unwrap();
        assert!((hi[0] - lo[0] - 10.0).abs() < 1.0, "shrunk to ≈ 10 mm wide");
        // shrinking a 10 mm circle by 20 mm leaves nothing
        assert!(Offset::outline_of(&circle, -20.0).is_none(), "shrunk away to nothing");
    }

    #[test]
    fn a_text_is_no_offset_source() {
        use crate::Text;
        assert!(!Offset::can_offset(&Item::new(Guid::from(1), Text::new([0.0, 0.0], "x", 10.0))));
        assert!(Offset::can_offset(&Item::new(Guid::from(2), Circle::new([0.0, 0.0], 5.0))));
    }
}
