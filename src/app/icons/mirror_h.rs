//! The icon `Icon::MirrorH`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.mirrored(|x, y| (x, y));
}
