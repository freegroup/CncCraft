//! The icon `Icon::ZoomSelection`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.dashed_rect(pen.zoomed());
    pen.lens();
}
