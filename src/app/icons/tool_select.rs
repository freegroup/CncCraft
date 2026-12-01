//! The icon of the drawing tool `DrawTool::Select`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.solid(vec![pen.at(-5.0, -10.0), pen.at(-5.0, 7.0), pen.at(-0.8, 3.2), pen.at(2.6, 10.0), pen.at(5.2, 8.8), pen.at(1.9, 2.0), pen.at(7.0, 1.4)]);
}
