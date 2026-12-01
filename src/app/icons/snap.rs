//! The icon `Icon::Snap`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // SnapToGeometry (bounding box): a slim dashed box with solid corner L-marks and a
    // snapping dot — elegant thin lines, not a heavy filled magnet
    let thin = Stroke::new(1.3_f32, pen.k.line);
    let b = Rect::from_center_size(pen.c, Vec2::splat(18.0));
    pen.p.extend(Shape::dashed_line(&[b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom(), b.left_top()], thin, 2.6, 2.2));
    let corner = 4.0;
    for (cx, cy, dx, dy) in [(-9.0, -9.0, 1.0, 1.0), (9.0, -9.0, -1.0, 1.0), (9.0, 9.0, -1.0, -1.0), (-9.0, 9.0, 1.0, -1.0)] {
        pen.p.line_segment([pen.at(cx, cy), pen.at(cx + dx * corner, cy)], thin);
        pen.p.line_segment([pen.at(cx, cy), pen.at(cx, cy + dy * corner)], thin);
    }
    pen.dot(0.0, 0.0);
}
