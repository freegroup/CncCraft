//! The picture on the scan window's first page: how the camera is placed over the sheet — a
//! camera on a clamped arm, straight over the calibration sheet with an object on it, the whole
//! sheet in its view. A bundled picture (`assets/scan/setup.png`); only the height, 40–60 cm, is
//! laid beside it as text, so that it is translated and stays sharp. The picture was made with an
//! image generator; the words on its sheet are not real.

use egui::{Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// The picture, decoded once and kept as a texture.
fn texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("scan_setup_picture");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let img = image::load_from_memory(include_bytes!("../../assets/scan/setup.png")).expect("bundled scan picture").to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let t = ctx.load_texture("scan_setup_picture", egui::ColorImage::from_rgba_unmultiplied(size, &img), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Draw it into `rect`, as large as fits, at its own shape, in the middle across and up or down
/// as `align` says.
pub(super) fn paint(p: &Painter, rect: Rect, align: egui::Align) {
    let t = texture(p.ctx());
    let size = t.size_vec2();
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let at = egui::Align2([egui::Align::Center, align]).align_size_within_rect(size * scale, rect);
    p.image(t.id(), at, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    // WHY only when large: small, the words would run into the camera's view
    if at.width() < 360.0 {
        return;
    }
    // the height, beside the camera's view: from the lens down to the table. WHY these fractions:
    // they are where the lens (its bottom, its right edge) and the table's back edge are in this
    // picture
    let spot = |x: f32, y: f32| at.min + Vec2::new(x * at.width(), y * at.height());
    let (a, b) = (spot(0.93, 0.257), spot(0.93, 0.58));
    // WHY the theme's colours here: the picture's background is see-through, so the measure stands
    // on the window's own
    let ink = crate::theme::ink();
    p.line_segment([a, b], Stroke::new(2.0_f32, ink));
    for (tip, dir) in [(a, 1.0), (b, -1.0)] {
        p.add(Shape::convex_polygon(vec![tip, tip + Vec2::new(-5.0, 11.0 * dir), tip + Vec2::new(5.0, 11.0 * dir)], ink, Stroke::NONE));
    }
    p.extend(Shape::dashed_line(&[spot(0.65, 0.257), a], Stroke::new(1.0_f32, crate::theme::muted()), 4.0, 3.0));
    let font = FontId::proportional((at.height() * 0.035).clamp(13.0, 20.0));
    let words = p.layout_no_wrap(t!("40–60 cm"), font, ink);
    p.galley(Pos2::new(a.x - 12.0 - words.size().x, (a.y + b.y - words.size().y) / 2.0), words, ink);
}
