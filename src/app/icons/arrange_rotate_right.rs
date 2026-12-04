//! The icon `Icon::RotateRight`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.turned(-1.0);
}
