//! The icon of the drawing tool `DrawTool::Polyline`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let pts = [(-10.0, 9.0), (-4.0, -8.0), (3.0, 6.0), (10.0, -8.0)];
    pen.line(&pts);
    for (x, y) in pts {
        pen.dot(x, y);
    }
}
