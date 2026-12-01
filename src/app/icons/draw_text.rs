//! The icon of the drawing tool `DrawTool::Text`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.line(&[(-8.0, -8.0), (8.0, -8.0)]);
    pen.line(&[(0.0, -8.0), (0.0, 9.0)]);
    pen.line(&[(-3.0, 9.0), (3.0, 9.0)]);
}
