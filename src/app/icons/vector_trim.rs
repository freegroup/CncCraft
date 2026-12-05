//! The icon of the drawing tool `DrawTool::Trim`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a line between two boundaries (grey): the pieces outside stay (blue), the piece between
    // them is cut away and only a grey stub of it is left
    pen.ghost_line(&[(-3.75, -8.25), (-3.75, 8.25)]);
    pen.ghost_line(&[(3.75, -8.25), (3.75, 8.25)]);
    pen.line(&[(-9.4, 0.0), (-3.75, 0.0)]);
    pen.line(&[(3.75, 0.0), (9.4, 0.0)]);
    pen.ghost_line(&[(-1.5, 0.0), (1.5, 0.0)]);
}
