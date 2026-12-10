//! The two depths of a toolpath, beside their fields in the toolpath editor.

use super::*;

/// How wide the sketch is for a given height: it is drawn on the 24-point grid, but only 18 wide.
pub(crate) fn depths_width(height: f32) -> f32 {
    height * 18.0 / 24.0
}

/// A cut through the stock: both depths count down from the surface, the start depth (grey, dashed) to
/// where cutting begins, the target depth (blue) to the floor. With nothing between them
/// (`wrong`) the target arrow is drawn in the error red.
pub(crate) fn paint_depths(p: &Painter, rect: Rect, wrong: bool) {
    let pen = Pen { p, c: rect.center(), k: Colours::normal(), scale: rect.height() / 24.0 };
    let (surface, start, floor) = (-10.0, -2.5, 8.0);
    // the stock: cleared down to the start depth beside the wall, the floor reaching under both
    // arrows, so the target arrow plainly ends on it
    pen.solid(vec![
        pen.at(-9.0, surface),
        pen.at(-5.5, surface),
        pen.at(-5.5, start),
        pen.at(-2.0, start),
        pen.at(-2.0, floor),
        pen.at(9.0, floor),
        pen.at(9.0, 11.0),
        pen.at(-9.0, 11.0),
    ]);
    // WHY no surface line: the stock's top edge already shows where both arrows start
    let arrow = |x: f32, to: f32, color: Color32, dashed: bool| {
        let (shaft, stroke) = ([pen.at(x, surface), pen.at(x, to - 2.0)], Stroke::new(pen.w(1.4), color));
        if dashed {
            p.extend(Shape::dashed_line(&shaft, stroke, 2.0 * pen.scale, 1.5 * pen.scale));
        } else {
            p.line_segment(shaft, stroke);
        }
        let (tip, side, back) = (pen.at(x, to), Vec2::new(2.2, 0.0) * pen.scale, Vec2::new(0.0, 3.2) * pen.scale);
        p.add(Shape::convex_polygon(vec![tip, tip - back + side, tip - back - side], color, Stroke::NONE));
    };
    arrow(4.5, start, GHOST, true);
    arrow(8.0, floor, if wrong { crate::theme::error() } else { pen.k.line }, false);
}
