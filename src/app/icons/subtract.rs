//! The icon `Icon::Subtract`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let [a, b] = pen.two_squares();
    pen.solid(rounded_rect(a, 2.0));
    fill_gradient(pen.p, &rounded_rect(a.intersect(b), 0.0), pen.k.back, pen.k.back);
    pen.dashed(&[b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom(), b.left_top()]);
}
