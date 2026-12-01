//! The icon `Icon::ZoomFit`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.solid(rounded_rect(pen.zoomed(), 2.0));
    pen.lens();
}
