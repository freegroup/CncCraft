//! The icon `Icon::SlotCapInner`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let line_s = Stroke::new(pen.w(1.6), pen.k.line);
    let groove_s = Stroke::new(pen.w(0.8), pen.k.line.gamma_multiply(0.4));
    pen.p.line_segment([pen.at(-10.0, 0.0), pen.at(4.0, 0.0)], line_s);
    pen.dot(4.0, 0.0);
    pen.p.line_segment([pen.at(-10.0, -3.5), pen.at(0.5, -3.5)], groove_s);
    pen.p.line_segment([pen.at(-10.0, 3.5), pen.at(0.5, 3.5)], groove_s);
    let cap: Vec<Pos2> = (0..13).map(|i| {
        let a = -FRAC_PI_2 + i as f32 / 12.0 * PI;
        pen.at(0.5 + a.cos() * 3.5, a.sin() * 3.5)
    }).collect();
    pen.p.add(Shape::line(cap, groove_s));
    let cutter: Vec<Pos2> = (0..24).map(|i| pen.at(0.5, 0.0) + Vec2::angled(i as f32 / 24.0 * TAU) * 3.5 * pen.scale).collect();
    fill_gradient(pen.p, &cutter, pen.k.top, pen.k.bottom);
    pen.p.add(Shape::closed_line(cutter, Stroke::new(pen.w(1.0), pen.k.line)));
}
