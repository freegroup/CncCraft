//! The icon of the drawing tool `DrawTool::Erase`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let red = Stroke::new(2.2_f32, Color32::from_rgb(0xe0, 0x4b, 0x3a));
    let keep = Stroke::new(2.0_f32, pen.k.line);
    // a line with a gap: the removed segment is red, the rest stays (blue)
    pen.p.line_segment([pen.at(-11.0, 0.0), pen.at(-3.0, 0.0)], keep);
    pen.p.line_segment([pen.at(-3.0, 0.0), pen.at(3.0, 0.0)], red);
    pen.p.line_segment([pen.at(3.0, 0.0), pen.at(11.0, 0.0)], keep);
    pen.p.line_segment([pen.at(-3.0, -5.0), pen.at(-3.0, 5.0)], keep);
    pen.p.line_segment([pen.at(3.0, -5.0), pen.at(3.0, 5.0)], keep);
}
