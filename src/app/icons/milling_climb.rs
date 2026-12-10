//! The icon `Icon::ClimbMilling`, and the drawing it shares with `Icon::ConventionalMilling`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    draw_direction(pen, true);
}

/// Seen from above: the cutter moves along the arrow over it and turns clockwise (M3), cutting
/// down to the wall that stays below it. Climbing, it moves right and that wall is on its right;
/// milling conventionally, it moves left and the wall is on its left. Only the spindle's turn is
/// not mirrored: it is the same in both.
pub(super) fn draw_direction(pen: &Pen, climb: bool) {
    let s = if climb { 1.0 } else { -1.0 };
    let at = |x: f32, y: f32| pen.at(s * x, y);
    let (cx, cy, r) = (1.0, -2.0, 3.5);
    // the stock: cut down to the finished wall behind the cutter, still standing ahead of it
    let block = vec![at(-11.0, cy + r), at(cx, cy + r), at(cx, cy), at(11.0, cy), at(11.0, 10.5), at(-11.0, 10.5)];
    fill_gradient(pen.p, &block, pen.k.bottom, shade(pen.k.bottom, 0.7));
    pen.p.add(Shape::closed_line(block, Stroke::new(pen.w(0.8), pen.k.line)));
    // the cutter with its four flutes
    let c = at(cx, cy);
    let cutter: Vec<Pos2> = (0..24).map(|i| c + Vec2::angled(i as f32 / 24.0 * TAU) * r * pen.scale).collect();
    fill_gradient(pen.p, &cutter, pen.k.top, pen.k.bottom);
    pen.p.add(Shape::closed_line(cutter, Stroke::new(pen.w(1.0), pen.k.line)));
    let fl = 2.3;
    pen.p.line_segment([at(cx - fl, cy), at(cx + fl, cy)], Stroke::new(pen.w(0.8), pen.k.line));
    pen.p.line_segment([at(cx, cy - fl), at(cx, cy + fl)], Stroke::new(pen.w(0.8), pen.k.line));
    // the spindle's turn, clockwise, on the cutter's free side behind it (angles grow clockwise
    // on the screen): up the left side when climbing, down the right side otherwise
    let ra = 5.5 * pen.scale;
    let (from, to) = if climb { (0.8 * PI, 1.4 * PI) } else { (1.6 * PI, 2.2 * PI) };
    let arc: Vec<Pos2> = (0..=10).map(|i| from + (to - from) * i as f32 / 10.0).map(|a| c + Vec2::angled(a) * ra).collect();
    let tip = arc[arc.len() - 1];
    pen.p.add(Shape::line(arc, Stroke::new(pen.w(1.2), pen.k.line)));
    pen.arrow_head(tip, Vec2::new(-to.sin(), to.cos()));
    // where the cutter moves, over it
    let y = -11.0;
    pen.p.line_segment([at(cx - 4.5, y), at(cx + 4.5, y)], Stroke::new(pen.w(1.2), pen.k.line));
    pen.arrow_head(at(cx + 6.0, y), Vec2::new(s, 0.0));
}
