//! The drawing in the scan window's second step: how the camera is placed over the sheet. Above,
//! seen from the side: the camera straight over the sheet, 40–60 cm up, the whole sheet in its
//! view; below, the sheet seen from above with its markers round the edge and the tool in the middle.

use crate::theme::{ink, muted, ACCENT};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// Draw it into `rect`.
pub(super) fn paint(p: &Painter, rect: Rect) {
    p.rect_filled(rect, 8.0, crate::theme::field_bg());
    let inner = rect.shrink(18.0);
    let (side, top) = inner.split_top_bottom_at_fraction(0.58);
    side_view(p, side);
    top_view(p, top.shrink2(Vec2::new(0.0, 10.0)));
}

/// The camera over the sheet, seen from the side.
fn side_view(p: &Painter, r: Rect) {
    let line = Stroke::new(1.5_f32, ink());
    let thin = Stroke::new(1.0_f32, muted());
    let mid = r.center().x;
    // the table and the sheet on it, with the tool
    let table_y = r.bottom() - 8.0;
    p.line_segment([Pos2::new(r.left(), table_y), Pos2::new(r.right(), table_y)], line);
    let half = (r.width() * 0.3).min(110.0);
    let sheet = Rect::from_min_max(Pos2::new(mid - half, table_y - 4.0), Pos2::new(mid + half, table_y));
    p.rect_filled(sheet, 0.0, Color32::WHITE);
    p.rect_stroke(sheet, 0.0, thin);
    p.rect_filled(Rect::from_center_size(Pos2::new(mid, table_y - 8.0), Vec2::new(half * 0.7, 8.0)), 3.0, ink());
    // the camera, straight above
    let cam = Rect::from_center_size(Pos2::new(mid, r.top() + 18.0), Vec2::new(44.0, 26.0));
    p.rect_filled(cam, 5.0, ink());
    let lens = Pos2::new(mid, cam.bottom());
    p.rect_filled(Rect::from_center_size(lens + Vec2::new(0.0, 3.0), Vec2::new(18.0, 8.0)), 2.0, ink());
    // what it sees: the whole sheet
    let cone = vec![lens + Vec2::new(0.0, 7.0), Pos2::new(sheet.left() - 8.0, sheet.top()), Pos2::new(sheet.right() + 8.0, sheet.top())];
    p.add(Shape::convex_polygon(cone.clone(), Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 40), Stroke::NONE));
    p.line_segment([cone[0], cone[1]], Stroke::new(1.0_f32, ACCENT));
    p.line_segment([cone[0], cone[2]], Stroke::new(1.0_f32, ACCENT));
    // straight down
    p.extend(Shape::dashed_line(&[lens + Vec2::new(0.0, 7.0), Pos2::new(mid, sheet.top())], thin, 4.0, 3.0));
    // the height, beside it
    let x = sheet.right() + 34.0;
    let (a, b) = (Pos2::new(x, cam.center().y), Pos2::new(x, sheet.top()));
    p.line_segment([a, b], line);
    for (tip, dir) in [(a, 1.0), (b, -1.0)] {
        p.add(Shape::convex_polygon(vec![tip, tip + Vec2::new(-4.0, 8.0 * dir), tip + Vec2::new(4.0, 8.0 * dir)], ink(), Stroke::NONE));
    }
    p.text(Pos2::new(x + 8.0, (a.y + b.y) / 2.0), Align2::LEFT_CENTER, t!("40–60 cm"), FontId::proportional(15.0), ink());
    p.text(Pos2::new(cam.left() - 10.0, cam.center().y), Align2::RIGHT_CENTER, t!("senkrecht nach unten"), FontId::proportional(13.0), muted());
}

/// The sheet seen from above: markers round the edge, the cross in the middle, the tool on it.
fn top_view(p: &Painter, r: Rect) {
    // A4 upright, as large as fits
    let h = r.height();
    let w = h * 210.0 / 297.0;
    let sheet = Rect::from_center_size(r.center(), Vec2::new(w, h));
    p.rect_filled(sheet, 2.0, Color32::WHITE);
    p.rect_stroke(sheet, 2.0, Stroke::new(1.0_f32, muted()));
    // the markers, as on the printed sheet (cnc_vision::sheet::tags), made small
    let k = w / 210.0;
    for (_, at) in cnc_vision::sheet::tags() {
        let m = Rect::from_min_size(sheet.min + Vec2::new(at[0] as f32, at[1] as f32) * k, Vec2::splat(cnc_vision::sheet::TAG as f32 * k)).shrink(cnc_vision::sheet::TAG as f32 * k * 0.1);
        p.rect_filled(m, 0.0, Color32::BLACK);
    }
    let c = sheet.center();
    let grey = Stroke::new(1.0_f32, Color32::from_gray(200));
    p.line_segment([c - Vec2::new(12.0 * k * 3.0, 0.0), c + Vec2::new(12.0 * k * 3.0, 0.0)], grey);
    p.line_segment([c - Vec2::new(0.0, 12.0 * k * 3.0), c + Vec2::new(0.0, 12.0 * k * 3.0)], grey);
    // a wrench in the middle: a shaft with a jaw at one end and a ring at the other
    let len = h * 0.42;
    let shaft = Rect::from_center_size(c, Vec2::new(w * 0.07, len));
    let tool = Color32::from_gray(60);
    p.rect_filled(shaft, 3.0, tool);
    p.circle_filled(Pos2::new(c.x, shaft.bottom()), w * 0.09, tool);
    p.circle_filled(Pos2::new(c.x, shaft.bottom()), w * 0.045, Color32::WHITE);
    let jaw = Pos2::new(c.x, shaft.top());
    p.circle_filled(jaw, w * 0.1, tool);
    p.rect_filled(Rect::from_center_size(jaw - Vec2::new(0.0, w * 0.05), Vec2::new(w * 0.08, w * 0.11)), 0.0, Color32::WHITE);
    p.text(Pos2::new(sheet.right() + 12.0, sheet.center().y), Align2::LEFT_CENTER, t!("von oben gesehen"), FontId::proportional(13.0), muted());
}
