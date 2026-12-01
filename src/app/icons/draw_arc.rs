//! The icon of the drawing tool `DrawTool::Arc`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // an open arc (about 270°) with a dot at each end: a piece of a circle
    let r = 9.5;
    let (a0, a1) = (-FRAC_PI_2 * 0.5, TAU - FRAC_PI_2 * 0.5 - FRAC_PI_2);
    let pts: Vec<Pos2> = (0..=28).map(|i| a0 + (a1 - a0) * i as f32 / 28.0).map(|a| pen.at(r * a.cos(), r * a.sin())).collect();
    let ends = [pts[0], pts[pts.len() - 1]];
    pen.p.add(Shape::line(pts, Stroke::new(LINE, pen.k.line)));
    for e in ends {
        pen.p.circle_filled(e, 2.3, pen.k.line);
    }
}
