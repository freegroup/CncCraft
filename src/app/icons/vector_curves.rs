//! The icon `Icon::Curves`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let pts: Vec<Pos2> = (0..=24).map(|i| i as f32 / 24.0).map(|t| pen.at(-10.0 + 20.0 * t, -(t * TAU).sin() * 7.0)).collect();
    pen.p.add(Shape::line(pts, pen.stroke()));
    pen.node(-10.0, 0.0);
    pen.node(10.0, 0.0);
}
