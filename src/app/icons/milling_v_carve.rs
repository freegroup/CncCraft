//! The icon `Icon::VCarve`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let w = pen.wood();
    let slab = pen.slab();
    // the engraved V: a dark groove with a light edge beside it
    let v = [pen.at(-6.0, -6.5), pen.at(0.0, 3.0), pen.at(6.0, -6.5)];
    pen.p.add(Shape::line(v.to_vec(), Stroke::new(pen.w(3.6), w.groove)));
    pen.p.add(Shape::line(v.iter().map(|q| *q + Vec2::new(0.0, 0.2) * pen.scale).collect(), Stroke::new(pen.w(1.4), w.through)));
    let _ = slab;
}
