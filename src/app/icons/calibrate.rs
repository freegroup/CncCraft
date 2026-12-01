//! The icon `Icon::Calibrate`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // two crosshairs connected by a double-arrow with a ruler mark
    let a = pen.at(-6.0, -4.0);
    let b = pen.at(6.0, 4.0);
    let arm = 3.5_f32;
    // crosshair A
    pen.p.line_segment([a - Vec2::new(arm, 0.0), a + Vec2::new(arm, 0.0)], Stroke::new(LINE, pen.k.line));
    pen.p.line_segment([a - Vec2::new(0.0, arm), a + Vec2::new(0.0, arm)], Stroke::new(LINE, pen.k.line));
    pen.p.circle_stroke(a, 2.5, Stroke::new(LINE, pen.k.line));
    // crosshair B
    pen.p.line_segment([b - Vec2::new(arm, 0.0), b + Vec2::new(arm, 0.0)], Stroke::new(LINE, pen.k.line));
    pen.p.line_segment([b - Vec2::new(0.0, arm), b + Vec2::new(0.0, arm)], Stroke::new(LINE, pen.k.line));
    pen.p.circle_stroke(b, 2.5, Stroke::new(LINE, pen.k.line));
    // dashed line between
    let mid = a + (b - a) * 0.5;
    pen.p.line_segment([a + Vec2::new(arm + 1.0, 0.0), mid - Vec2::new(1.0, 0.0)], Stroke::new(LINE * 0.8, pen.k.line));
    pen.p.line_segment([mid + Vec2::new(1.0, 0.0), b - Vec2::new(arm + 1.0, 0.0)], Stroke::new(LINE * 0.8, pen.k.line));
    // dimension text
    pen.p.text(pen.at(0.0, -1.0), egui::Align2::CENTER_BOTTOM, "d", egui::FontId::proportional(9.0), pen.k.line);
}
