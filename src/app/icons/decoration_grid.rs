//! The icon `Icon::Grid`: showing the grid lines (a decoration only).

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.solid(pen.rrect(0.0, 0.0, 20.0, 20.0, 2.5));
    for f in [-3.3_f32, 3.3] {
        pen.p.line_segment([pen.at(f, -9.0), pen.at(f, 9.0)], Stroke::new(1.3_f32, pen.k.back));
        pen.p.line_segment([pen.at(-9.0, f), pen.at(9.0, f)], Stroke::new(1.3_f32, pen.k.back));
    }
}
