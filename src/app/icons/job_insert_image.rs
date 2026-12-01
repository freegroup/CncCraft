//! The icon `Icon::InsertImage`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a picture frame with a mountain and sun
    let r = Rect::from_center_size(pen.at(0.0, 0.0), Vec2::new(20.0, 16.0));
    pen.solid(rounded_rect(r, 2.0));
    // mountain
    pen.p.add(Shape::line(vec![
        Pos2::new(r.left() + 3.0, r.bottom() - 3.0),
        Pos2::new(r.left() + 8.0, r.top() + 4.0),
        Pos2::new(r.left() + 11.0, r.top() + 7.0),
        Pos2::new(r.left() + 14.0, r.top() + 4.5),
        Pos2::new(r.right() - 3.0, r.bottom() - 3.0),
    ], Stroke::new(LINE, pen.k.back)));
    // sun
    pen.p.circle_filled(Pos2::new(r.right() - 5.5, r.top() + 5.0), 2.5, pen.k.back);
}
