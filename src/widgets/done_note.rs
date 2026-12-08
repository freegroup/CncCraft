//! A short note that something is done: a drawn tick before the text. The font has no tick
//! glyph, so it is painted, in the accent colour.

use egui::{Color32, FontId, Sense, Stroke, Ui, Vec2};

/// Show `text` with a tick before it, in `colour`, at `size` points. Works in any layout.
pub fn done_note(ui: &mut Ui, text: &str, size: f32, colour: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(size), colour);
    let tick = size;
    let gap = size * 0.35;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(tick + gap + galley.size().x, galley.size().y.max(tick)), Sense::hover());
    let at = |x: f32, y: f32| egui::Pos2::new(rect.left() + x * tick, rect.center().y + (y - 0.5) * tick);
    let stroke = Stroke::new((size / 7.0).max(1.5), crate::theme::ACCENT);
    ui.painter().line_segment([at(0.12, 0.52), at(0.4, 0.8)], stroke);
    ui.painter().line_segment([at(0.4, 0.8), at(0.9, 0.2)], stroke);
    ui.painter().galley(egui::Pos2::new(rect.left() + tick + gap, rect.center().y - galley.size().y / 2.0), galley, colour);
}
