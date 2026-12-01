//! The icon `Icon::Ruler`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a ruler: a long bar with tick marks, like the edge of a measuring rule
    pen.hollow(pen.rrect(0.0, 0.0, 22.0, 9.0, 1.0));
    for (i, x) in [-8.0, -4.0, 0.0, 4.0, 8.0].into_iter().enumerate() {
        let long = i % 2 == 0;
        pen.line(&[(x, -4.5), (x, if long { 0.5 } else { -1.5 })]);
    }
}
