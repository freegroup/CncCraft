//! The icon `Icon::Origin`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // the axes seen from above with the zero point where they meet
    pen.line(&[(-9.0, 9.0), (-9.0, -9.0)]);
    pen.line(&[(-9.0, 9.0), (9.0, 9.0)]);
    pen.arrow_head(pen.at(-9.0, -10.0), Vec2::new(0.0, -1.0));
    pen.arrow_head(pen.at(10.0, 9.0), Vec2::new(1.0, 0.0));
    pen.solid(pen.disc(-9.0, 9.0, 3.2));
    pen.dashed(&[pen.at(-9.0, 9.0), pen.at(5.0, -5.0)]);
}
