//! The icon `Icon::Intersect`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let [a, b] = pen.two_squares();
    pen.hollow(rounded_rect(a, 2.0));
    pen.hollow(rounded_rect(b, 2.0));
    pen.solid(rounded_rect(a.intersect(b), 0.5));
}
