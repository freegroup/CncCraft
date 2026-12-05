//! The icon `Icon::Array`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a 3×2 grid on faint grid lines: the original top left in grey, the copies made from it blue
    let (xs, ys) = ([-8.25, 0.0, 8.25], [-5.25, 5.25]);
    let faint = Stroke::new(pen.w(1.0), GHOST);
    for y in ys {
        pen.p.extend(Shape::dashed_line(&[pen.at(xs[0], y), pen.at(xs[2], y)], faint, 1.2, 1.6));
    }
    for x in xs {
        pen.p.extend(Shape::dashed_line(&[pen.at(x, ys[0]), pen.at(x, ys[1])], faint, 1.2, 1.6));
    }
    for (r, y) in ys.iter().enumerate() {
        for (c, x) in xs.iter().enumerate() {
            let cell = rounded_rect(Rect::from_center_size(pen.at(*x, *y), Vec2::splat(pen.w(4.4))), 0.6);
            if r == 0 && c == 0 {
                fill_gradient(pen.p, &cell, GHOST_FILL, GHOST_FILL);
                pen.p.add(Shape::closed_line(cell, Stroke::new(pen.w(1.3), GHOST)));
            } else {
                fill_gradient(pen.p, &cell, pen.k.top, pen.k.bottom);
                pen.p.add(Shape::closed_line(cell, Stroke::new(pen.w(1.3), pen.k.line)));
            }
        }
    }
}
