//! The icon `Icon::Tangent`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a circle with a line just grazing its underside (tangent)
    pen.outline(pen.ellipse(0.0, -2.0, 6.0, 6.0));
    pen.line(&[(-9.0, 4.0), (9.0, 4.0)]);
}
