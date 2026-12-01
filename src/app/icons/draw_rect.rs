//! The icon of the drawing tool `DrawTool::Rect`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.solid(pen.rrect(0.0, 0.0, 20.0, 15.0, 2.5));
}
