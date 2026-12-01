//! The icon `Icon::Dimensions`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a dimension line: two extension ticks, the dashed line between them, arrow heads
    pen.line(&[(-10.0, -8.0), (-10.0, 8.0)]);
    pen.line(&[(10.0, -8.0), (10.0, 8.0)]);
    pen.dashed(&[pen.at(-8.0, 0.0), pen.at(8.0, 0.0)]);
    pen.arrow_head(pen.at(-10.0, 0.0), Vec2::new(-1.0, 0.0));
    pen.arrow_head(pen.at(10.0, 0.0), Vec2::new(1.0, 0.0));
}
