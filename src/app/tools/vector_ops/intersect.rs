//! Schnittmenge (intersect): the selected shapes become what they all cover.

use super::super::App;
use shape_edit::ops;

impl App {
    pub(in crate::app) fn intersect_selection(&mut self) {
        let ids = self.boolean_inputs();
        let result = ops::intersect(&self.shapes_of(&ids));
        self.replace_shapes(&ids, result);
    }
}
