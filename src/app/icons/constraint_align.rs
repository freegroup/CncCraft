//! The icon `Icon::Align`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a level bar and an upright bar, each with a tick at its ends
    pen.line(&[(-9.0, -5.0), (9.0, -5.0)]);
    pen.line(&[(-9.0, -8.0), (-9.0, -2.0)]);
    pen.line(&[(9.0, -8.0), (9.0, -2.0)]);
    pen.line(&[(-6.0, 0.0), (-6.0, 10.0)]);
    pen.line(&[(-9.0, 0.0), (-3.0, 0.0)]);
    pen.line(&[(-9.0, 10.0), (-3.0, 10.0)]);
}
