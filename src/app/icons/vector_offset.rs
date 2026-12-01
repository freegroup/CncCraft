//! The icon `Icon::Offset`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.solid(pen.rrect(0.0, 0.0, 10.0, 8.0, 1.5));
    pen.dashed_rect(Rect::from_center_size(pen.c, Vec2::new(22.0, 20.0)));
}
