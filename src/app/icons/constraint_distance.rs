//! The icon `Icon::Distance`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // two points with a dimension line above them
    for x in [-8.0, 8.0] {
        pen.line(&[(x, 5.0), (x, -6.0)]);
        pen.solid(pen.disc(x, 7.0, 2.8));
    }
    pen.line(&[(-8.0, -4.0), (8.0, -4.0)]);
    pen.arrow_head(pen.at(-8.0, -4.0), Vec2::new(-1.0, 0.0));
    pen.arrow_head(pen.at(8.0, -4.0), Vec2::new(1.0, 0.0));
}
