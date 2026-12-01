//! The icon `Icon::Union`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let [a, b] = pen.two_squares();
    fill_gradient(pen.p, &rounded_rect(a, 2.0), pen.k.top, pen.k.bottom);
    fill_gradient(pen.p, &rounded_rect(b, 2.0), pen.k.top, pen.k.bottom);
    pen.outline(rounded_rect(a, 2.0));
    pen.outline(rounded_rect(b, 2.0));
}
