//! The icon `Icon::Variables`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // f(x): an italic f with a small (x) after it
    pen.p.text(pen.at(-5.0, 0.0), egui::Align2::CENTER_CENTER, "ƒ", egui::FontId::proportional(20.0), pen.k.line);
    pen.p.text(pen.at(5.0, 1.0), egui::Align2::CENTER_CENTER, "(x)", egui::FontId::proportional(11.0), pen.k.line);
}
