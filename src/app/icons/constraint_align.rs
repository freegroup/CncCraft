//! The icon `Icon::Align`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // an upright line and a level one: the two directions a line can be held in
    pen.line(&[(-6.75, -6.3), (-6.75, 2.7)]);
    pen.line(&[(-3.15, 6.3), (6.75, 6.3)]);
}
