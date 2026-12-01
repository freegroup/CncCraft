//! The icon of the drawing tool `DrawTool::FilletOuter`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.corner_icon(true);
}
