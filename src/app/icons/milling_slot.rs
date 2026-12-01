//! The icon `Icon::Slot`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a groove milled along the slab surface (isometric, following the u-axis)
    let w = pen.wood();
    let slab = pen.slab();
    let half = 0.14_f32;
    let groove: Vec<Pos2> = vec![
        slab.p(-0.9, -half),
        slab.p(-0.9, half),
        slab.p(0.9, half),
        slab.p(0.9, -half),
    ];
    fill_gradient(pen.p, &groove, w.pit.0, w.pit.1);
    // dark wall on the far side, light lip on the near side
    pen.p.line_segment([slab.p(-0.9, -half), slab.p(0.9, -half)], Stroke::new(pen.w(1.4), w.groove));
    pen.p.line_segment([slab.p(-0.9, half), slab.p(0.9, half)], Stroke::new(pen.w(1.0), w.lip));
}
