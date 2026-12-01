//! The icon `Icon::ClearSpiral`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // Continuous spiral from center outward (top-down view)
    let s = Stroke::new(pen.w(1.0), pen.k.line);
    let dim = Stroke::new(pen.w(0.7), pen.k.line.gamma_multiply(0.45));
    // outer boundary
    pen.p.add(Shape::closed_line(vec![
        pen.at(-11.0, -9.0), pen.at(11.0, -9.0),
        pen.at(11.0, 9.0), pen.at(-11.0, 9.0),
    ], s));
    // rectangular spiral from inside out
    let steps = 3;
    let mut pts: Vec<Pos2> = vec![pen.at(0.0, 0.0)];
    for i in 1..=steps {
        let f = i as f32;
        let mx = f * 3.2;
        let my = f * 2.6;
        // right, up, left, down — each ring goes one step further out
        pts.push(pen.at(mx, my - 2.6));
        pts.push(pen.at(mx, -my));
        pts.push(pen.at(-mx, -my));
        pts.push(pen.at(-mx, my));
        pts.push(pen.at(mx + 3.2, my));
    }
    pen.p.add(Shape::line(pts, dim));
}
