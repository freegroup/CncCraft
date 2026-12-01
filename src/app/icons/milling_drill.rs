//! The icon `Icon::Drill`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let w = pen.wood();
    let slab = pen.slab();
    for (u, v) in [(-0.55, -0.42), (0.0, -0.42), (0.55, -0.42), (-0.55, 0.42), (0.0, 0.42), (0.55, 0.42)] {
        let c = slab.p(u, v);
        let hole: Vec<Pos2> = (0..20).map(|i| c + Vec2::angled(i as f32 / 20.0 * TAU) * Vec2::new(3.3, 2.0) * pen.scale).collect();
        fill_gradient(pen.p, &hole, w.through, w.groove);
        // a light rim on the near edge
        let rim: Vec<Pos2> = (2..9).map(|i| c + Vec2::new(0.0, 0.3) * pen.scale + Vec2::angled(i as f32 / 20.0 * TAU) * Vec2::new(2.8, 1.7) * pen.scale).collect();
        pen.p.add(Shape::line(rim, Stroke::new(pen.w(0.9), w.lip)));
    }
}
