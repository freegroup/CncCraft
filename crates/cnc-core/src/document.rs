//! The document: everything that is saved in a project and decides what is milled. It knows no
//! window.

use crate::geom::Item;
use crate::guides::Guide;
use crate::layers::Layers;
use crate::pattern::Pattern;
use crate::toolpath::{Job, Toolpath};
use shape_edit::{ConstraintSet, Resolved, Variables};

pub struct Document {
    pub job: Job,
    pub shapes: Vec<Item>,
    /// The id the next new shape or group gets.
    pub next_id: u64,
    pub toolpaths: Vec<Toolpath>,
    /// Named values the shape inputs can use (parametric sizes), and their resolved values.
    pub vars: Variables,
    pub vars_resolved: Resolved,
    /// Every relation held between the shapes (distances, level/upright lines, points on lines,
    /// tangents, poured texts, offsets), as one set the undo, the clipboard and the file carry too.
    pub cons: ConstraintSet,
    /// The layers (shown or hidden) every shape is on.
    pub layers: Layers,
    /// Construction lines and the shapes soft-attached to each (see [`crate::guides`]).
    pub guides: Vec<Guide>,
    pub next_guide_id: u64,
    /// The lock in the rulers' corner: locked guides can't be added, moved, edited or deleted
    /// (they still catch shapes). Open by default; saved with the project.
    pub guides_locked: bool,
    /// The rectangular patterns in the drawing, one per source shape (see [`Pattern`]).
    pub patterns: Vec<Pattern>,
}

impl Default for Document {
    fn default() -> Document {
        Document {
            job: Job::default(),
            shapes: vec![],
            next_id: 1,
            toolpaths: vec![],
            vars: Variables::default(),
            vars_resolved: Resolved::default(),
            cons: ConstraintSet::default(),
            layers: Layers::default(),
            guides: vec![],
            next_guide_id: 1,
            guides_locked: false,
            patterns: vec![],
        }
    }
}
