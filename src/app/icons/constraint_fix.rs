//! The icon `Icon::Fix`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a pin: a ring on a stem standing on a bar — this point stays where it is
    pen.outline(pen.disc(0.0, -4.3, 4.3));
    pen.line(&[(0.0, 0.0), (0.0, 8.6)]);
    pen.line(&[(-3.2, 8.6), (3.2, 8.6)]);
}
