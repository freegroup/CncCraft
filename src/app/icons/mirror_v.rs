//! The icon `Icon::MirrorV`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.mirrored(|x, y| (y, x));
}
