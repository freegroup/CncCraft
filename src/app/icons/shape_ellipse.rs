//! The icon of the drawing tool `DrawTool::Ellipse`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.solid(pen.ellipse(0.0, 0.0, 11.0, 7.0));
}
