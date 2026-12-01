//! The icon `Icon::ConventionalMilling`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // Conventional: feed →, cutter on left edge, cleared step on left
    // Workpiece with step cut out on the left
    let block: Vec<Pos2> = vec![
        pen.at(-11.0, -6.0), pen.at(-2.0, -6.0),
        pen.at(-2.0, -1.0), pen.at(11.0, -1.0),
        pen.at(11.0, 8.0), pen.at(-11.0, 8.0),
    ];
    fill_gradient(pen.p, &block, pen.k.bottom, shade(pen.k.bottom, 0.7));
    pen.p.add(Shape::closed_line(block, Stroke::new(pen.w(0.8), pen.k.line)));
    // Cutter circle at the step edge
    let cx = -2.0;
    let cy = -6.0;
    let r = 5.0;
    let rs = r * pen.scale;
    let cutter: Vec<Pos2> = (0..24).map(|i| pen.at(cx, cy) + Vec2::angled(i as f32 / 24.0 * TAU) * rs).collect();
    fill_gradient(pen.p, &cutter, pen.k.top, pen.k.bottom);
    pen.p.add(Shape::closed_line(cutter, Stroke::new(pen.w(1.0), pen.k.line)));
    // 4-flute cross
    let fl = 3.2;
    pen.p.line_segment([pen.at(cx - fl, cy), pen.at(cx + fl, cy)], Stroke::new(pen.w(0.8), pen.k.line));
    pen.p.line_segment([pen.at(cx, cy - fl), pen.at(cx, cy + fl)], Stroke::new(pen.w(0.8), pen.k.line));
    // Rotation arrow: clockwise, arc on right side (sweeps right→bottom→left)
    let ra = r + 2.0;
    let arc: Vec<Pos2> = (0..10).map(|i| {
        let a = -PI * 0.15 - i as f32 / 9.0 * PI * 1.2;
        pen.at(cx + a.cos() * ra, cy + a.sin() * ra)
    }).collect();
    let arc_tip = arc.last().copied();
    pen.p.add(Shape::line(arc, Stroke::new(pen.w(1.2), pen.k.line)));
    if let Some(last) = arc_tip {
        let a_end = -PI * 0.15 - PI * 1.2;
        pen.arrow_head(last, Vec2::new(-a_end.sin(), a_end.cos()));
    }
    // Feed arrow: right → left, below block
    pen.p.line_segment([pen.at(9.0, 11.0), pen.at(-7.0, 11.0)], Stroke::new(pen.w(1.2), pen.k.line));
    pen.arrow_head(pen.at(-8.5, 11.0), Vec2::new(-1.0, 0.0));
}
