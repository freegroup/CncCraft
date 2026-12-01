//! The icon `Icon::Transform`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.dashed_rect(Rect::from_center_size(pen.c, Vec2::splat(11.0)));
    for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        pen.p.line_segment([pen.c + d * 7.5, pen.c + d * 11.5], pen.stroke());
        pen.arrow_head(pen.c + d * 12.5, d);
    }
}
