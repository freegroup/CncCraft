//! The icon `Icon::Ungroup`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // the frame is gone, the two shapes lie apart
    pen.solid(pen.rrect(-6.0, -6.0, 9.0, 9.0, 1.5));
    pen.hollow(pen.rrect(6.0, 6.0, 9.0, 9.0, 1.5));
}
