//! The icon of the drawing tool `DrawTool::Polygon`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.solid(pen.polygon(6, 10.5, None, 0.0, 0.5));
}
