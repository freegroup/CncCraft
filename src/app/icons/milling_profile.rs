//! The icon `Icon::Profile`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let slab = pen.slab();
    pen.cut_round(&slab, 0.68, pen.wood().groove, 2.4);
    pen.part_left(&slab);
}
