//! The picture in the scan window: the sheet drawn straight and turned, with the outline traced
//! on it over it, the holes taken out grey, and the outline's box with its width and height.

use crate::theme::ACCENT;
use cnc_vision::outline::{self, Edge, Outline};
use cnc_vision::Mm;
use egui::{Color32, Pos2, Rect, Stroke};

/// The picture `tex`, filling `shown` (`k` screen points to a mm, its top left at sheet mm `lo`),
/// turned by `degrees` (clockwise) about sheet mm `about`; the caller's painter clips what sticks out.
pub(super) fn paint_turned(painter: &egui::Painter, tex: egui::TextureId, shown: Rect, k: f32, about: Mm, lo: Mm, degrees: f64) {
    let c = Pos2::new(shown.left() + (about[0] - lo[0]) as f32 * k, shown.top() + (about[1] - lo[1]) as f32 * k);
    let (s, co) = (degrees.to_radians() as f32).sin_cos();
    let at = |p: Pos2| Pos2::new(c.x + (p.x - c.x) * co - (p.y - c.y) * s, c.y + (p.x - c.x) * s + (p.y - c.y) * co);
    let mut mesh = egui::Mesh::with_texture(tex);
    for (corner, uv) in [(shown.left_top(), (0.0, 0.0)), (shown.right_top(), (1.0, 0.0)), (shown.right_bottom(), (1.0, 1.0)), (shown.left_bottom(), (0.0, 1.0))] {
        mesh.vertices.push(egui::epaint::Vertex { pos: at(corner), uv: Pos2::new(uv.0, uv.1), color: Color32::WHITE });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// The outline `o` (sheet mm, as traced on the turned picture) over the picture; `all` is it with
/// the holes taken out still in, and the points of those (turned with the picture), to show them grey.
pub(super) fn paint_outline(painter: &egui::Painter, o: &Outline, to_screen: &dyn Fn(Mm) -> Pos2, all: Option<(&Outline, Vec<Mm>)>) {
    let line = Stroke::new(2.0_f32, ACCENT);
    let ring = |r: &[Mm]| r.iter().map(|p| to_screen(*p)).collect::<Vec<_>>();
    painter.add(egui::Shape::closed_line(ring(&o.outer), line));
    for h in &o.holes {
        painter.add(egui::Shape::closed_line(ring(h), line));
    }
    if let Some((all, removed)) = all {
        for h in all.holes.iter().filter(|h| removed.iter().any(|p| outline::contains(h, *p))) {
            // WHY as thick as the outline, only grey: at a glance it is plainly not part of the
            // shape any more, and as plainly still there to be clicked back in
            let pts: Vec<Pos2> = h.iter().map(|p| to_screen(*p)).collect();
            painter.add(egui::Shape::closed_line(pts, Stroke::new(2.0_f32, Color32::from_gray(150))));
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

/// Where the pieces of a simplified outline meet: a small dot each.
pub(super) fn paint_joints(painter: &egui::Painter, joints: &[Mm], to_screen: &dyn Fn(Mm) -> Pos2) {
    for p in joints {
        let at = to_screen(*p);
        painter.circle(at, 3.0, ACCENT, Stroke::new(1.0_f32, Color32::from_black_alpha(160)));
    }
}

/// What a click on the picture would do, where the pointer is (on the still only).
pub(super) enum Aim {
    /// Turn the picture so that this edge (sheet mm, as shown) lies level (`level`) or upright.
    Edge { edge: Edge, level: bool },
    /// Take this hole out, or back in when it is `out` already.
    Hole { ring: Vec<Mm>, out: bool },
}

impl Aim {
    /// Of the edge `edge`: level or upright, whichever it is nearer.
    pub(super) fn edge(edge: Edge) -> Aim {
        Aim::Edge { edge, level: edge.degrees.abs() < 45.0 }
    }

    /// How far the picture is to be turned for the edge to lie level or upright (degrees).
    pub(super) fn correction(edge: &Edge) -> f64 {
        -(edge.degrees - 90.0 * (edge.degrees / 90.0).round())
    }

    /// What the pointer turns into: the way the edge will lie, or a hand on a hole.
    pub(super) fn cursor(&self) -> egui::CursorIcon {
        match self {
            Aim::Edge { level: true, .. } => egui::CursorIcon::ResizeHorizontal,
            Aim::Edge { level: false, .. } => egui::CursorIcon::ResizeVertical,
            Aim::Hole { .. } => egui::CursorIcon::PointingHand,
        }
    }

    /// What a click does, in words beside the pointer.
    pub(super) fn hint(&self) -> String {
        match self {
            // WHY a word when it lies so already: a click would do next to nothing, and the
            // person sees that the edge is right
            Aim::Edge { edge, level } if Aim::correction(edge).abs() < 0.05 => if *level { t!("Kante liegt waagerecht") } else { t!("Kante liegt senkrecht") },
            Aim::Edge { level: true, .. } => t!("Kante waagerecht ausrichten"),
            Aim::Edge { level: false, .. } => t!("Kante senkrecht ausrichten"),
            Aim::Hole { out: false, .. } => t!("Loch herausnehmen"),
            Aim::Hole { out: true, .. } => t!("Loch wieder aufnehmen"),
        }
    }
}

/// `aim` over the picture: the edge or the hole drawn thick, and beside the pointer `at` what a
/// click does.
pub(super) fn paint_aim(painter: &egui::Painter, aim: &Aim, to_screen: &dyn Fn(Mm) -> Pos2, at: Pos2) {
    let under = Stroke::new(7.0_f32, Color32::from_black_alpha(140));
    let over = Stroke::new(4.0_f32, Color32::WHITE);
    match aim {
        Aim::Edge { edge, .. } => {
            let (a, b) = (to_screen(edge.from), to_screen(edge.to));
            painter.line_segment([a, b], under);
            painter.line_segment([a, b], over);
        }
        Aim::Hole { ring, .. } => {
            let pts: Vec<Pos2> = ring.iter().map(|p| to_screen(*p)).collect();
            painter.add(egui::Shape::closed_line(pts.clone(), under));
            painter.add(egui::Shape::closed_line(pts, over));
        }
    }
    let galley = painter.layout_no_wrap(aim.hint(), egui::FontId::proportional(13.0), Color32::WHITE);
    let r = egui::Align2::LEFT_TOP.anchor_size(at + egui::vec2(16.0, 18.0), galley.size());
    painter.rect_filled(r.expand(3.0), 3.0, Color32::from_black_alpha(190));
    painter.galley(r.min, galley, Color32::WHITE);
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
