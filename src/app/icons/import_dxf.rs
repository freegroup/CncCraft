//! The icon `Icon::ImportDxf`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a page with a folded corner, marked DXF
    pen.line(&[(-9.0, 11.0), (-9.0, -11.0), (3.0, -11.0), (9.0, -5.0), (9.0, 11.0), (-9.0, 11.0)]);
    pen.line(&[(3.0, -11.0), (3.0, -5.0), (9.0, -5.0)]);
    pen.p.text(pen.at(0.0, 3.5), egui::Align2::CENTER_CENTER, "DXF", egui::FontId::proportional(9.5 * pen.scale.max(0.7)), pen.k.line);
}
