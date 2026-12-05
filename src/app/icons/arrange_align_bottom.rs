//! The icon `Icon::AlignBottom`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.aligned(|x, y| (y, -x));
}
