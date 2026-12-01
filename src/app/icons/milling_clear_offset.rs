//! The icon `Icon::ClearOffset`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // Concentric shrinking rectangles (top-down view of offset clearing)
    let s = Stroke::new(pen.w(1.0), pen.k.line);
    let dim = Stroke::new(pen.w(0.7), pen.k.line.gamma_multiply(0.45));
    // outer boundary
    pen.p.add(Shape::closed_line(vec![
        pen.at(-11.0, -9.0), pen.at(11.0, -9.0),
        pen.at(11.0, 9.0), pen.at(-11.0, 9.0),
    ], s));
    // inner rings
    for i in 1..=3 {
        let m = i as f32 * 2.8;
        pen.p.add(Shape::closed_line(vec![
            pen.at(-11.0 + m, -9.0 + m), pen.at(11.0 - m, -9.0 + m),
            pen.at(11.0 - m, 9.0 - m), pen.at(-11.0 + m, 9.0 - m),
        ], dim));
    }
}
