//! The icon `Icon::AlignLeft`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.aligned(|x, y| (x, y));
}
