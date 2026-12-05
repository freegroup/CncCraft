//! The icon of the drawing tool `DrawTool::Blend`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // two loose ends (grey) joined by a soft curve (blue) that runs on from both
    pen.link(true);
}
