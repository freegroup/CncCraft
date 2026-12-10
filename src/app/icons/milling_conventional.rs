//! The icon `Icon::ConventionalMilling`: the climb icon's drawing, mirrored but for the spindle's
//! turn.

use super::*;

pub(super) fn draw(pen: &Pen) {
    milling_climb::draw_direction(pen, false);
}
