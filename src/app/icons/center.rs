//! The icon `Icon::Center`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.hollow(pen.rrect(0.0, 0.0, 22.0, 18.0, 2.0));
    pen.solid(pen.rrect(0.0, 0.0, 8.0, 6.0, 1.0));
    for (from, to) in [((-11.0, 0.0), (-6.0, 0.0)), ((11.0, 0.0), (6.0, 0.0)), ((0.0, -9.0), (0.0, -5.0)), ((0.0, 9.0), (0.0, 5.0))] {
        pen.line(&[from, to]);
    }
}
