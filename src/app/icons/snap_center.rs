//! The icon `Icon::SnapCenter`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // two slim concentric rings with a centre dot and short cross ticks — thin lines
    let thin = Stroke::new(1.3_f32, pen.k.line);
    pen.p.add(Shape::closed_line(pen.disc(0.0, 0.0, 8.5), thin));
    pen.p.add(Shape::closed_line(pen.disc(0.0, 0.0, 3.0), thin));
    for (a, b) in [((-11.0, 0.0), (-8.0, 0.0)), ((8.0, 0.0), (11.0, 0.0)), ((0.0, -11.0), (0.0, -8.0)), ((0.0, 8.0), (0.0, 11.0))] {
        pen.p.line_segment([pen.at(a.0, a.1), pen.at(b.0, b.1)], thin);
    }
    pen.dot(0.0, 0.0);
}
