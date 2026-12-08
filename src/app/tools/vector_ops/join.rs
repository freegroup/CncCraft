//! Vereinen (join) and Zusammenfügen (weld-join):
//! - [`App::join_selection`] is the boolean **union** — several overlapping filled shapes become one
//!   common outline.
//! - [`App::join_weld_selection`] is the geometric **join**: the loose ends of the selected vectors
//!   that lie closer than a chosen distance are welded to a single point in their middle, and the
//!   pieces are chained into one shape (an arc among them comes along as a fine polyline). This is
//!   what turns a run of separate lines and arcs — e.g. the result of trimming and cutting — into one
//!   closed outline that a pocket toolpath can fill.

use super::super::App;
use shape_edit::ops;

impl App {
    pub(in crate::app) fn join_selection(&mut self) {
        let shapes = self.selected_shapes();
        self.replace_selection(shapes.len(), ops::union(&shapes), t!("Formen vereint"));
    }

    /// Weld the loose ends of the selected vectors (those within `self.join_dist` of each other) into
    /// one shape and put it in place of the selection. One shape alone is enough: a path whose ends
    /// nearly meet closes (#53).
    pub(in crate::app) fn join_weld_selection(&mut self) {
        let shapes = self.selected_shapes();
        let tol = self.join_dist.max(0.0);
        let contours: Vec<_> = shapes.iter().flat_map(|s| s.contours()).collect();
        match shape_edit::vector::join::join(&contours, tol) {
            Some(result) => self.put_in_place_of_selection(result, t!("Vektoren zusammengefügt")),
            None => self.status = t!("Nichts zusammenzufügen: keine Enden liegen so nah beieinander"),
        }
    }
}
