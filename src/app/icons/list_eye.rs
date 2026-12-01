//! The eye that shows or hides things in the lists.

use super::*;

/// An eye (crossed out when hidden), in the icon colours; also used by the lists.
pub(crate) fn paint_eye(p: &Painter, c: Pos2, open: bool, k: Colours, hover: bool) {
    let lid: Vec<Pos2> = (0..=16)
        .map(|i| c + Vec2::angled(PI * (1.0 + i as f32 / 16.0)) * Vec2::new(8.5, 5.5))
        .chain((0..=16).map(|i| c + Vec2::angled(PI * (i as f32 / 16.0)) * Vec2::new(8.5, 5.5)))
        .collect();
    let line = if hover { k.bottom } else { k.line };
    fill_gradient(p, &lid, k.back, k.back);
    p.add(Shape::closed_line(lid, Stroke::new(1.6_f32, line)));
    let pupil: Vec<Pos2> = (0..24).map(|i| c + Vec2::angled(i as f32 / 24.0 * TAU) * 2.9).collect();
    fill_gradient(p, &pupil, k.top, k.bottom);
    p.add(Shape::closed_line(pupil, Stroke::new(1.2_f32, line)));
    if !open {
        p.line_segment([c + Vec2::new(-8.5, 6.5), c + Vec2::new(8.5, -6.5)], Stroke::new(1.8_f32, line));
    }
}
