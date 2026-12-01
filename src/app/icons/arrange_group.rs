//! The icon `Icon::Group`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // two shapes held together by a dashed frame
    pen.dashed_rect(Rect::from_center_size(pen.c, Vec2::splat(22.0 * pen.scale)));
    pen.solid(pen.rrect(-3.5, -3.5, 9.0, 9.0, 1.5));
    pen.hollow(pen.rrect(3.5, 3.5, 9.0, 9.0, 1.5));
}
