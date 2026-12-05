//! The icon of the drawing tool `DrawTool::Connect`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // two loose ends (grey) joined by a straight line (blue), as Blend's icon with its curve
    pen.link(false);
}
