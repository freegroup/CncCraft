//! The icon of the drawing tool `DrawTool::FilletInner`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.corner_icon(shape_edit::CornerKind::Round);
}
