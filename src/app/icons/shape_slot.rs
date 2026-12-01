//! The icon of the drawing tool `DrawTool::Slot`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a slot: a horizontal capsule (two round caps joined by straight sides) with the
    // centre-line drawn through it, so it reads as "a fattened line"
    let (hw, r) = (6.0_f32, 5.0_f32);
    let cap = |cx: f32, from: f32, to: f32| (0..=12).map(move |i| from + (to - from) * i as f32 / 12.0).map(move |a: f32| (cx + a.cos() * r, a.sin() * r));
    let mut ring: Vec<(f32, f32)> = cap(hw, -FRAC_PI_2, FRAC_PI_2).collect();
    ring.extend(cap(-hw, FRAC_PI_2, FRAC_PI_2 + PI));
    pen.outline(ring.iter().map(|&(x, y)| pen.at(x, y)).collect());
    pen.line(&[(-hw, 0.0), (hw, 0.0)]);
    pen.dot(-hw, 0.0);
    pen.dot(hw, 0.0);
}
