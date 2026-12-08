//! The picture in the scan window: the sheet drawn straight with the outline over it (turned as it
//! will be taken), the holes taken out dashed, and the outline's box with its width and height.

use crate::theme::ACCENT;
use cnc_vision::outline::{self, Outline};
use cnc_vision::Mm;
use egui::{Color32, Pos2, Rect, Stroke};

/// The outline `o` (sheet mm, turned) over the picture; `all` is the outline as traced, unturned,
/// with the turn and the points of the holes taken out, to show those dashed.
pub(super) fn paint_outline(painter: &egui::Painter, o: &Outline, to_screen: &dyn Fn(Mm) -> Pos2, all: Option<(&Outline, f64, &[Mm])>) {
    let line = Stroke::new(2.0_f32, ACCENT);
    let ring = |r: &[Mm]| r.iter().map(|p| to_screen(*p)).collect::<Vec<_>>();
    painter.add(egui::Shape::closed_line(ring(&o.outer), line));
    for h in &o.holes {
        painter.add(egui::Shape::closed_line(ring(h), line));
    }
    if let Some((all, turn, removed)) = all {
        let c = all.middle();
        for h in all.holes.iter().filter(|h| removed.iter().any(|p| outline::contains(h, *p))) {
            let mut pts: Vec<Pos2> = h.iter().map(|p| to_screen(outline::turn(*p, c, turn))).collect();
            pts.extend(pts.first().copied());
            painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0_f32, crate::theme::muted()), 4.0, 3.0));
        }
    }
    // the box and its sizes
    let (lo, hi) = o.bounds();
    let [w, h] = o.size();
    let (a, b) = (to_screen(lo), to_screen(hi));
    painter.rect_stroke(Rect::from_two_pos(a, b), 0.0, Stroke::new(1.0_f32, crate::theme::error()));
    let font = egui::FontId::proportional(13.0);
    let tag = |at: Pos2, align: egui::Align2, text: String| {
        let galley = painter.layout_no_wrap(text, font.clone(), Color32::WHITE);
        let r = align.anchor_size(at, galley.size());
        painter.rect_filled(r.expand(3.0), 3.0, Color32::from_black_alpha(170));
        painter.galley(r.min, galley, Color32::WHITE);
    };
    tag(Pos2::new((a.x + b.x) / 2.0, a.y.min(b.y) - 6.0), egui::Align2::CENTER_BOTTOM, format!("{w:.1} mm"));
    tag(Pos2::new(a.x.max(b.x) + 6.0, (a.y + b.y) / 2.0), egui::Align2::LEFT_CENTER, format!("{h:.1} mm"));
}

/// `texture` showing `image` as picture number `number`: made once, set anew only for a new number.
pub(super) fn texture(ctx: &egui::Context, texture: &mut Option<(egui::TextureHandle, u64)>, name: &str, number: u64, image: impl FnOnce() -> egui::ColorImage) -> egui::TextureId {
    match texture {
        Some((tex, shown)) if *shown != number => {
            tex.set(image(), egui::TextureOptions::LINEAR);
            *shown = number;
        }
        Some(_) => {}
        None => *texture = Some((ctx.load_texture(name, image(), egui::TextureOptions::LINEAR), number)),
    }
    texture.as_ref().map(|(t, _)| t.id()).unwrap_or_default()
}

/// The largest rectangle of the proportions `size` in the middle of `room`, and its scale.
pub(super) fn fit(room: Rect, size: [f32; 2]) -> (Rect, f32) {
    let k = (room.width() / size[0]).min(room.height() / size[1]);
    (Rect::from_center_size(room.center(), egui::vec2(size[0] * k, size[1] * k)), k)
}
