//! The icon `Icon::OnLine`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a line with a point sitting on it (Coincident: a point on a line)
    pen.line(&[(-9.0, 4.0), (9.0, 4.0)]);
    pen.solid(pen.disc(0.0, 4.0, 3.2));
}
