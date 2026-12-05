//! The icon `Icon::ArrayCircle`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // six small squares on a faint circle round a centre cross: the original on the right in grey,
    // the copies turned from it blue (each turned with its place, as the pattern makes them)
    let r = 7.6_f32;
    pen.p.add(Shape::closed_line(pen.disc(0.0, 0.0, r), Stroke::new(pen.w(1.0), GHOST)));
    for (a, b) in [((-2.2, 0.0), (2.2, 0.0)), ((0.0, -2.2), (0.0, 2.2))] {
        pen.p.line_segment([pen.at(a.0, a.1), pen.at(b.0, b.1)], Stroke::new(pen.w(1.2), pen.k.line));
    }
    for k in 0..6 {
        let a = k as f32 / 6.0 * TAU;
        let (c, s) = (a.cos(), a.sin());
        let h = 2.3_f32;
        let corner = |u: f32, v: f32| pen.at(r * c + u * c - v * s, r * s + u * s + v * c);
        let cell = vec![corner(-h, -h), corner(h, -h), corner(h, h), corner(-h, h)];
        if k == 0 {
            fill_gradient(pen.p, &cell, GHOST_FILL, GHOST_FILL);
            pen.p.add(Shape::closed_line(cell, Stroke::new(pen.w(1.3), GHOST)));
        } else {
            fill_gradient(pen.p, &cell, pen.k.top, pen.k.bottom);
            pen.p.add(Shape::closed_line(cell, Stroke::new(pen.w(1.3), pen.k.line)));
        }
    }
}
