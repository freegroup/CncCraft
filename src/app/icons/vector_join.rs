//! The icon `Icon::Join`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // two separate line pieces whose near ends weld into one dot in the middle
    pen.p.add(Shape::line(vec![pen.at(-10.0, -6.0), pen.at(-1.0, -0.5)], pen.stroke()));
    pen.p.add(Shape::line(vec![pen.at(10.0, 6.0), pen.at(1.0, 0.5)], pen.stroke()));
    pen.node(-10.0, -6.0);
    pen.node(10.0, 6.0);
    // the welded point in the centre, filled, where the two loose ends became one
    let c = pen.at(0.0, 0.0);
    pen.p.circle(c, pen.w(3.0), pen.k.bottom, Stroke::new(pen.w(1.2), pen.k.line));
}
