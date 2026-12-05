//! The circular pattern: copies of the source turned about a centre.

use super::Placement;
use shape_edit::Guid;

/// A circular pattern: `count` pieces (the source among them) turned about `center`, spread over
/// `angle` degrees. Moving the source changes the radius for every copy; moving the centre takes
/// them all along.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Circular {
    /// How many pieces, the source included (a number, variable or formula).
    pub count: String,
    /// The angle they are spread over, in degrees: 360 is a full circle (evenly round), less
    /// puts the first and last piece at its two ends.
    pub angle: String,
    /// Where the centre is now (kept up to date from `around` while that exists).
    pub center: shape_edit::Pt,
    /// What the centre sits on, if it was picked on something: the copies then follow it when it
    /// moves. A free centre has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around: Option<CenterOn>,
}

/// What a circular pattern's centre sits on.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CenterOn {
    /// The middle of a shape (a hole, a hub).
    Shape(Guid),
    /// The crossing of a vertical and a horizontal construction line (in that order).
    Guides(Guid, Guid),
}

impl Circular {
    /// The count (at least 1) and the turn between neighbouring pieces in degrees, worked out
    /// from the texts; `None` if either can't be evaluated.
    pub fn resolved(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<(usize, f64)> {
        let num = |t: &str| shape_edit::calc::eval(t.trim().trim_end_matches('=').trim(), vars).ok();
        let count = num(&self.count)?.round().max(1.0) as usize;
        let angle = num(&self.angle)?;
        // a full circle shares it out evenly; a part spans it from the first piece to the last
        let full = (angle.abs() - 360.0).abs() < 1e-9;
        let step = if full || count < 2 { angle / count as f64 } else { angle / (count - 1) as f64 };
        Some((count, step))
    }

    /// The copies' turns about the centre (the source's own place left out); `None` if a text
    /// can't be evaluated.
    pub(super) fn placements(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<Vec<Placement>> {
        let (count, step) = self.resolved(vars)?;
        Some((1..count).map(|k| Placement::Turn { about: self.center, deg: step * k as f64 }).collect())
    }
}
