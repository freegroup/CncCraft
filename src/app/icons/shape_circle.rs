//! The icon of the drawing tool `DrawTool::Circle`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.solid(pen.disc(0.0, 0.0, 9.5));
}
