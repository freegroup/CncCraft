//! The icon of the drawing tool `DrawTool::NodeEdit`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    pen.line(&[(-9.0, 8.0), (-2.0, -7.0), (9.0, 1.0)]);
    for (x, y) in [(-9.0, 8.0), (-2.0, -7.0), (9.0, 1.0)] {
        pen.node(x, y);
    }
}
