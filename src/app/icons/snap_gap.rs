//! The icon `Icon::SnapGap`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // two slim outlined boxes with a measured gap (a thin double arrow) between them
    let thin = Stroke::new(1.3_f32, pen.k.line);
    pen.p.add(Shape::closed_line(pen.rrect(-8.0, 0.0, 5.0, 14.0, 1.0), thin));
    pen.p.add(Shape::closed_line(pen.rrect(8.0, 0.0, 5.0, 14.0, 1.0), thin));
    pen.p.line_segment([pen.at(-4.5, 0.0), pen.at(4.5, 0.0)], thin);
    pen.thin_arrow(pen.at(-4.5, 0.0), Vec2::new(-1.0, 0.0));
    pen.thin_arrow(pen.at(4.5, 0.0), Vec2::new(1.0, 0.0));
}
