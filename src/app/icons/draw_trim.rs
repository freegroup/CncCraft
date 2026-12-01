//! The icon of the drawing tool `DrawTool::Trim`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let red = Stroke::new(2.2_f32, Color32::from_rgb(0xe0, 0x4b, 0x3a));
    let keep = Stroke::new(2.0_f32, pen.k.line);
    // a horizontal line split by a vertical one: left and right pieces stay (blue),
    // the piece between the crossings is removed (red)
    pen.p.line_segment([pen.at(-11.0, 0.0), pen.at(-2.0, 0.0)], keep);
    pen.p.line_segment([pen.at(-2.0, 0.0), pen.at(2.0, 0.0)], red);
    pen.p.line_segment([pen.at(2.0, 0.0), pen.at(11.0, 0.0)], keep);
    pen.p.line_segment([pen.at(0.0, -10.0), pen.at(0.0, 10.0)], keep);
    pen.dot(-2.0, 0.0);
    pen.dot(2.0, 0.0);
}
