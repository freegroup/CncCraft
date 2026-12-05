//! The icon `Icon::SnapGrid`: snapping to the grid crossings.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // thin grid lines, and on one crossing the point that snaps there with a ring round it — thin
    // lines like the other snap icons
    let thin = Stroke::new(1.3_f32, pen.k.line);
    for f in [-6.0_f32, 0.0, 6.0] {
        pen.p.line_segment([pen.at(f, -10.0), pen.at(f, 10.0)], thin);
        pen.p.line_segment([pen.at(-10.0, f), pen.at(10.0, f)], thin);
    }
    pen.p.add(Shape::convex_polygon(pen.disc(0.0, 0.0, 4.6), pen.k.back, thin));
    pen.dot(0.0, 0.0);
}
