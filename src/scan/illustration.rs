//! The drawing in the scan window's second step: how the camera is placed over the sheet, as one
//! scene in perspective — a table, a camera on a clamped arm looking straight down, its view
//! falling on the sheet with its markers and an object on it, and the height marked 40–60 cm.
//! Drawn on a fixed canvas of 1120 × 900 units, scaled into the room it gets, in fixed colours on
//! a light card, as on paper: in the theme's colours a dark theme turned the camera white.

use cnc_vision::sheet;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

const CANVAS: Vec2 = Vec2::new(1120.0, 900.0);
const CARD: Color32 = Color32::from_rgb(0xf4, 0xf6, 0xf8);
const LINE: Color32 = Color32::from_rgb(0x2b, 0x30, 0x38);
const SOFT: Color32 = Color32::from_rgb(0x6b, 0x72, 0x80);
const BODY: Color32 = Color32::from_rgb(0x3a, 0x3f, 0x47);
const ARM: Color32 = Color32::from_rgb(0x4a, 0x50, 0x5a);
const OBJECT: Color32 = Color32::from_rgb(0x4a, 0x50, 0x5a);
const WOOD: Color32 = Color32::from_rgb(0xd9, 0xa0, 0x66);
const WOOD_DARK: Color32 = Color32::from_rgb(0xb0, 0x7a, 0x43);
const VIEW: Color32 = Color32::from_rgba_premultiplied(0x5a, 0x7c, 0x9c, 0x40);
const VIEW_EDGE: Color32 = Color32::from_rgb(0x7f, 0x95, 0xa8);

/// Canvas units to the screen.
struct Canvas {
    origin: Pos2,
    scale: f32,
}

impl Canvas {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x, y) * self.scale
    }

    fn all(&self, points: &[(f32, f32)]) -> Vec<Pos2> {
        points.iter().map(|&(x, y)| self.at(x, y)).collect()
    }

    fn stroke(&self, width: f32, colour: Color32) -> Stroke {
        Stroke::new(width * self.scale, colour)
    }
}

/// The sheet lies on the table in perspective; a point on it in mm (as printed, from its top left)
/// is put on the canvas by the two edges from its far corner.
fn on_sheet(x: f64, y: f64) -> (f32, f32) {
    const FAR: (f32, f32) = (640.0, 592.0); // the printed sheet's top left
    const ALONG_X: (f32, f32) = (430.0 - 640.0, 668.0 - 592.0); // its 210 mm edge
    const ALONG_Y: (f32, f32) = (935.0 - 640.0, 672.0 - 592.0); // its 297 mm edge
    let (u, v) = ((x / sheet::WIDTH) as f32, (y / sheet::HEIGHT) as f32);
    (FAR.0 + u * ALONG_X.0 + v * ALONG_Y.0, FAR.1 + u * ALONG_X.1 + v * ALONG_Y.1)
}

/// Draw it into `rect`.
pub(super) fn paint(p: &Painter, rect: Rect) {
    p.rect_filled(rect, 8.0, CARD);
    let scale = (rect.width() / CANVAS.x).min(rect.height() / CANVAS.y);
    let c = Canvas { origin: rect.center() - CANVAS * scale / 2.0, scale };
    let p = p.with_clip_rect(rect.shrink(1.0));
    table(&p, &c);
    paper(&p, &c);
    camera(&p, &c);
    measure(&p, &c);
}

/// The table: a leg, the front edge and the top, running out of the picture.
fn table(p: &Painter, c: &Canvas) {
    let edge = c.stroke(2.0, LINE);
    p.add(Shape::convex_polygon(c.all(&[(215.0, 700.0), (262.0, 712.0), (262.0, 900.0), (215.0, 900.0)]), WOOD_DARK, edge));
    p.add(Shape::convex_polygon(c.all(&[(200.0, 680.0), (800.0, 900.0), (705.0, 900.0), (200.0, 716.0)]), WOOD_DARK, edge));
    p.add(Shape::convex_polygon(c.all(&[(200.0, 680.0), (620.0, 540.0), (1120.0, 640.0), (1120.0, 900.0), (800.0, 900.0)]), WOOD, edge));
}

/// The printed sheet with its markers and the light grey cross, an object on it.
fn paper(p: &Painter, c: &Canvas) {
    let mapped = |points: &[(f64, f64)]| -> Vec<Pos2> { points.iter().map(|&(x, y)| on_sheet(x, y)).map(|(x, y)| c.at(x, y)).collect() };
    let (w, h) = (sheet::WIDTH, sheet::HEIGHT);
    p.add(Shape::convex_polygon(mapped(&[(0.0, 0.0), (0.0, h), (w, h), (w, 0.0)]), Color32::WHITE, c.stroke(1.5, SOFT)));
    for (_, at) in sheet::tags() {
        let (t, i) = (sheet::TAG, sheet::TAG * 0.1);
        let (x, y) = (at[0], at[1]);
        p.add(Shape::convex_polygon(mapped(&[(x + i, y + i), (x + i, y + t - i), (x + t - i, y + t - i), (x + t - i, y + i)]), Color32::BLACK, Stroke::NONE));
    }
    let [mx, my] = sheet::middle();
    let grey = c.stroke(1.5, Color32::from_gray(200));
    p.line_segment(mapped(&[(mx - 14.0, my), (mx + 14.0, my)]).try_into().unwrap(), grey);
    p.line_segment(mapped(&[(mx, my - 14.0), (mx, my + 14.0)]).try_into().unwrap(), grey);
    // the object: a wrench, a shaft with an open jaw at one end and a ring at the other
    let round = |x: f64, y: f64, r: f64| mapped(&(0..32).map(|k| (k as f64 / 32.0 * std::f64::consts::TAU).sin_cos()).map(|(s, co)| (x + r * co, y + r * s)).collect::<Vec<_>>());
    p.add(Shape::convex_polygon(mapped(&[(mx - 6.0, my - 55.0), (mx - 6.0, my + 55.0), (mx + 6.0, my + 55.0), (mx + 6.0, my - 55.0)]), OBJECT, Stroke::NONE));
    p.add(Shape::convex_polygon(round(mx, my + 60.0, 15.0), OBJECT, Stroke::NONE));
    p.add(Shape::convex_polygon(round(mx, my + 60.0, 7.0), Color32::WHITE, Stroke::NONE));
    p.add(Shape::convex_polygon(round(mx, my - 60.0, 17.0), OBJECT, Stroke::NONE));
    p.add(Shape::convex_polygon(mapped(&[(mx - 7.0, my - 80.0), (mx - 7.0, my - 60.0), (mx + 7.0, my - 60.0), (mx + 7.0, my - 80.0)]), Color32::WHITE, Stroke::NONE));
}

/// The clamped arm, the camera at its end and what it sees: the whole sheet.
fn camera(p: &Painter, c: &Canvas) {
    // the clamp on the table's back edge, the arm from it up and over the sheet
    p.add(Shape::convex_polygon(c.all(&[(372.0, 592.0), (440.0, 592.0), (440.0, 618.0), (372.0, 618.0)]), BODY, Stroke::NONE));
    p.add(Shape::convex_polygon(c.all(&[(398.0, 618.0), (412.0, 618.0), (412.0, 650.0), (398.0, 650.0)]), BODY, Stroke::NONE));
    let joints = [(405.0, 594.0), (330.0, 235.0), (600.0, 150.0), (640.0, 186.0)];
    for pair in joints.windows(2) {
        p.line_segment([c.at(pair[0].0, pair[0].1), c.at(pair[1].0, pair[1].1)], c.stroke(14.0, ARM));
    }
    for &(x, y) in &joints[1..3] {
        p.circle_filled(c.at(x, y), 11.0 * c.scale, BODY);
        p.circle_filled(c.at(x, y), 4.0 * c.scale, SOFT);
    }
    // the view, below the camera so that the camera sits in front of it
    let (l1, l2) = ((655.0, 282.0), (712.0, 282.0));
    let (left, right) = (on_sheet(sheet::WIDTH + 6.0, -6.0), on_sheet(-6.0, sheet::HEIGHT + 6.0));
    let near = on_sheet(sheet::WIDTH + 6.0, sheet::HEIGHT + 6.0);
    p.add(Shape::convex_polygon(c.all(&[l1, l2, right, near, left]), VIEW, Stroke::NONE));
    for (a, b) in [(l1, left), (l2, right)] {
        p.extend(Shape::dashed_line(&c.all(&[a, b]), c.stroke(2.0, VIEW_EDGE), 12.0 * c.scale, 8.0 * c.scale));
    }
    // the camera: body, lens underneath
    p.rect_filled(Rect::from_min_max(c.at(590.0, 185.0), c.at(775.0, 255.0)), 16.0 * c.scale, BODY);
    p.rect_filled(Rect::from_min_max(c.at(648.0, 252.0), c.at(719.0, 284.0)), 6.0 * c.scale, LINE);
    p.circle_filled(c.at(752.0, 212.0), 4.0 * c.scale, SOFT);
}

/// The height: from the lens down to the sheet, with its words.
fn measure(p: &Painter, c: &Canvas) {
    let x = 990.0;
    let (top, bottom) = (282.0, on_sheet(0.0, sheet::HEIGHT).1);
    let (a, b) = (c.at(x, top), c.at(x, bottom));
    p.line_segment([a, b], c.stroke(2.5, LINE));
    for (tip, dir) in [(a, 1.0), (b, -1.0)] {
        let s = c.scale;
        p.add(Shape::convex_polygon(vec![tip, tip + Vec2::new(-8.0 * s, 18.0 * s * dir), tip + Vec2::new(8.0 * s, 18.0 * s * dir)], LINE, Stroke::NONE));
    }
    let dashed = c.stroke(1.5, SOFT);
    p.extend(Shape::dashed_line(&c.all(&[(730.0, top), (x, top)]), dashed, 8.0 * c.scale, 6.0 * c.scale));
    let font = FontId::proportional((30.0 * c.scale).max(13.0));
    p.text(c.at(x + 14.0, (top + bottom) / 2.0), Align2::LEFT_CENTER, t!("40–60 cm"), font, LINE);
}
