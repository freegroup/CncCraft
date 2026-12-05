//! The icon `Icon::OnLine`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a line with a point held on it (Coincident): the point a ring, so the line shows through
    pen.line(&[(-8.1, 3.9), (0.0, -1.5), (8.1, 2.1)]);
    pen.solid(pen.disc(0.0, -1.5, 2.6));
}
