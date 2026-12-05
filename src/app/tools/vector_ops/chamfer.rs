//! Fase (chamfer): the corner clicked is cut off straight, the same length back along each edge.
//! The corner point stays; the length can be changed or the chamfer taken away at any time, as
//! with a rounded corner (see the shared corner code in `vector_ops`).

use super::super::App;
use shape_edit::{CornerKind, Pt};

impl App {
    pub(super) fn chamfer_click(&mut self, p: Pt) {
        self.corner_click(p, CornerKind::Chamfer);
    }
}
