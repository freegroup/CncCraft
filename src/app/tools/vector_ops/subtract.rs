//! Abziehen (subtract): the closed shape selected first, less the other closed ones.

use super::super::App;
use shape_edit::ops;

impl App {
    pub(in crate::app) fn subtract_selection(&mut self) {
        let ids = self.boolean_inputs();
        let shapes = self.shapes_of(&ids);
        let result = shapes.split_first().and_then(|(first, rest)| ops::subtract(first, rest));
        self.replace_shapes(&ids, result);
    }
}
