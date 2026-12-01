//! The icon `Icon::Array`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a 3×2 grid of small squares: the top-left one solid (the original), the rest hollow
    for (r, c) in (0..2).flat_map(|r| (0..3).map(move |c| (r, c))) {
        let x = -8.0 + c as f32 * 8.0;
        let y = -5.0 + r as f32 * 10.0;
        let cell = Rect::from_center_size(pen.at(x, y), Vec2::new(pen.w(5.5), pen.w(5.5)));
        if r == 0 && c == 0 {
            pen.p.rect_filled(cell, 1.0, pen.k.line);
        } else {
            pen.p.rect_stroke(cell, 1.0, pen.stroke());
        }
    }
}
