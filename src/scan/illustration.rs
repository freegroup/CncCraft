//! The picture in the scan window's second step: how the camera is placed over the sheet — a
//! camera on a clamped arm, straight over the calibration sheet with an object on it, the whole
//! sheet in its view. A bundled picture (`assets/scan/setup.jpg`); only the height, 40–60 cm, is
//! laid over it as text, so that it is translated and stays sharp. The picture was made with an
//! image generator; the words on its sheet are not real.

use egui::{Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// The picture, decoded once and kept as a texture.
fn texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("scan_setup_picture");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let img = image::load_from_memory(include_bytes!("../../assets/scan/setup.jpg")).expect("bundled scan picture").to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let t = ctx.load_texture("scan_setup_picture", egui::ColorImage::from_rgba_unmultiplied(size, &img), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Draw it into `rect`, as large as fits, at its own shape.
pub(super) fn paint(p: &Painter, rect: Rect) {
    let t = texture(p.ctx());
    let size = t.size_vec2();
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let at = Rect::from_center_size(rect.center(), size * scale);
    p.image(t.id(), at, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    // the height, right of the camera's view: from the lens down to the table. WHY these
    // fractions: they are where the lens (its bottom, its right edge) and the table's right corner
    // are in this picture
    let spot = |x: f32, y: f32| at.min + Vec2::new(x * at.width(), y * at.height());
    let (a, b) = (spot(0.80, 0.305), spot(0.80, 0.64));
    let ink = Color32::from_rgb(0x2b, 0x30, 0x38);
    p.line_segment([a, b], Stroke::new(2.0_f32, ink));
    for (tip, dir) in [(a, 1.0), (b, -1.0)] {
        p.add(Shape::convex_polygon(vec![tip, tip + Vec2::new(-5.0, 11.0 * dir), tip + Vec2::new(5.0, 11.0 * dir)], ink, Stroke::NONE));
    }
    p.extend(Shape::dashed_line(&[spot(0.60, 0.305), a], Stroke::new(1.0_f32, ink), 4.0, 3.0));
    let font = FontId::proportional((at.height() * 0.035).clamp(13.0, 20.0));
    let words = p.layout_no_wrap(t!("40–60 cm"), font, ink);
    let box_ = Rect::from_min_size(Pos2::new(a.x + 12.0, (a.y + b.y - words.size().y) / 2.0), words.size()).expand2(Vec2::new(6.0, 3.0));
    p.rect_filled(box_, 4.0, Color32::from_white_alpha(220));
    p.galley(box_.min + Vec2::new(6.0, 3.0), words, ink);
}
