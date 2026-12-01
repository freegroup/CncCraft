//! The icon `Icon::Cutout`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let slab = pen.slab();
    pen.cut_round(&slab, 0.74, pen.wood().through, 3.2);
    // tabs: the cut leaves two bridges
    for (u, v) in [(0.0, -0.74), (0.0, 0.74)] {
        let c = slab.p(u, v);
        pen.p.add(Shape::line(vec![c + Vec2::new(-1.6, -0.8) * pen.scale, c + Vec2::new(1.6, 0.8) * pen.scale], Stroke::new(pen.w(3.0), pen.wood().top.0)));
    }
    pen.part_left(&slab);
}
