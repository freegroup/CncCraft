//! The small mark on a part that something is wrong with it: a red (!) for an error, a yellow
//! /!\ for a warning. A click on it opens the list of everything that is wrong in the document.

use crate::app::tooltip::WithTip;
use crate::app::tooltip::Tip;
use cnc_core::issues::{Issue, Severity, Subject};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};

/// How wide a badge is.
pub const SIZE: f32 = 13.0;

/// The colour of a severity.
pub fn colour(severity: Severity) -> Color32 {
    match severity {
        Severity::Error => crate::theme::error(),
        Severity::Warning => crate::theme::warning(),
    }
}

/// Paint the badge for `severity` centred on `at`.
pub fn paint(painter: &egui::Painter, at: Pos2, severity: Severity) {
    let r = SIZE / 2.0;
    let fill = colour(severity);
    let edge = Stroke::new(1.0_f32, crate::theme::row());
    match severity {
        Severity::Error => {
            painter.circle_filled(at, r, fill);
            painter.circle_stroke(at, r, edge);
        }
        Severity::Warning => {
            let pts = vec![at + Vec2::new(0.0, -r - 0.5), at + Vec2::new(r + 0.5, r - 0.5), at + Vec2::new(-r - 0.5, r - 0.5)];
            painter.add(egui::Shape::convex_polygon(pts, fill, edge));
        }
    }
    // WHY drawn, not a glyph: the interface font sits the "!" off centre at this size
    let ink = if severity == Severity::Error { Color32::WHITE } else { Color32::from_rgb(0x3a, 0x2a, 0x00) };
    let (top, bottom) = match severity {
        Severity::Error => (at.y - r * 0.55, at.y + r * 0.18),
        Severity::Warning => (at.y - r * 0.35, at.y + r * 0.25),
    };
    painter.line_segment([Pos2::new(at.x, top), Pos2::new(at.x, bottom)], Stroke::new(1.6_f32, ink));
    painter.circle_filled(Pos2::new(at.x, bottom + r * 0.32), 0.95, ink);
}

/// The badge for what `issues` say about `subject`, centred on `at`, if they say anything: its tip
/// lists them. Returns whether it was clicked.
pub fn show(ui: &mut egui::Ui, at: Pos2, issues: &[Issue], subject: &Subject, id: egui::Id) -> bool {
    let about: Vec<&Issue> = issues.iter().filter(|i| i.about.contains(subject)).collect();
    show_these(ui, at, &about, id)
}

/// The badge for all of `issues`, the document's as a whole, if there are any.
pub fn show_all(ui: &mut egui::Ui, at: Pos2, issues: &[Issue], id: egui::Id) -> bool {
    show_these(ui, at, &issues.iter().collect::<Vec<_>>(), id)
}

fn show_these(ui: &mut egui::Ui, at: Pos2, about: &[&Issue], id: egui::Id) -> bool {
    let Some(worst) = about.iter().map(|i| i.severity).max() else { return false };
    let rect = Rect::from_center_size(at, Vec2::splat(SIZE + 2.0));
    let resp = ui.interact(rect, id, Sense::click());
    paint(ui.painter(), at, worst);
    let list = about.iter().map(|i| format!("– {}", i.text)).collect::<Vec<_>>().join("\n");
    let title = title_of(about);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(&Tip::new(title, format!("{list}\n\n{}", t!("Klick: alle Probleme des Dokuments")))).clicked()
}

/// "2 Fehler, 1 Warnung" for the entries `of`.
pub fn title_of(of: &[&Issue]) -> String {
    let errors = of.iter().filter(|i| i.severity == Severity::Error).count();
    let warnings = of.len() - errors;
    let e = match errors {
        0 => None,
        1 => Some(t!("1 Fehler")),
        n => Some(t!("%{n} Fehler", n = n)),
    };
    let w = match warnings {
        0 => None,
        1 => Some(t!("1 Warnung")),
        n => Some(t!("%{n} Warnungen", n = n)),
    };
    [e, w].into_iter().flatten().collect::<Vec<_>>().join(", ")
}
