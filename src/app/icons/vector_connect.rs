//! The icon of the drawing tool `DrawTool::Connect`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let edge = Stroke::new(2.0_f32, pen.k.line);
    // two loose ends: existing segments, a new connecting segment (dashed)
    pen.p.line_segment([pen.at(-11.0, 7.0), pen.at(-4.0, 0.0)], edge);
    pen.p.line_segment([pen.at(4.0, 0.0), pen.at(11.0, -7.0)], edge);
    pen.dashed(&[pen.at(-4.0, 0.0), pen.at(4.0, 0.0)]);
    pen.dot(-4.0, 0.0);
    pen.dot(4.0, 0.0);
}
