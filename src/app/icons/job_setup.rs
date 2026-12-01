//! The icon `Icon::Job`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a board seen from above at an angle, with its thickness
    pen.hollow(vec![pen.at(-10.0, -1.0), pen.at(-10.0, 5.0), pen.at(3.0, 5.0), pen.at(3.0, -1.0)]);
    pen.hollow(vec![pen.at(3.0, -1.0), pen.at(3.0, 5.0), pen.at(10.0, -2.0), pen.at(10.0, -8.0)]);
    pen.solid(vec![pen.at(-10.0, -1.0), pen.at(-3.0, -8.0), pen.at(10.0, -8.0), pen.at(3.0, -1.0)]);
}
