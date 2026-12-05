//! The "Fixieren" tool (Fusion's **Fix**): click a point (a corner, the centre, a vector node) and
//! it stays where it is — no drag, resize or other constraint carries it away; click a pinned
//! point again and it is free. A small pin marks each pinned point; click the pin to choose it,
//! Entf (or right-click) frees the point. The maths is in `shape_edit::constraints` ([`Fix`]).

use super::{App, DrawTool};
use crate::theme::{CONSTRAINT, SELECT};
use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use shape_edit::constraints::{self, Anchor};
use shape_edit::{Constrains, ConstraintView, Fix};

/// The mode: the point under the pointer, and the tool to fall back to when another is chosen.
pub(super) struct FixMode {
    hover: Option<Anchor>,
    tool: DrawTool,
}

const PICK_PX: f64 = 10.0;
/// How far the pin sits above its point (screen px) and how big its box is.
const LEAD: f32 = 16.0;
const SYMBOL: f32 = 18.0;

impl App {
    /// Into the fix mode, or out of it.
    pub(super) fn toggle_fix_mode(&mut self) {
        if self.fix_mode.is_some() {
            self.fix_mode = None;
            self.status = t!("Fixieren beendet");
            return;
        }
        self.dims = None;
        self.dim_mode = None;
        self.align_mode = None;
        self.on_line_mode = None;
        self.tangent_mode = None;
        self.text_fit_pick = None;
        self.distance_edit = None;
        self.edit.rotate_mode = false;
        self.poly.clear();
        self.drawing = None;
        self.mode = super::ViewMode::TwoD;
        self.tool = DrawTool::Select;
        self.tool_form = None;
        self.fix_mode = Some(FixMode { hover: None, tool: self.tool });
        self.status = t!("Fixieren: einen Punkt anklicken, er bleibt dann, wo er ist; ein fixierter Punkt wird wieder frei · Esc beendet");
    }

    /// Esc: leave the mode. Returns whether it did anything.
    pub(super) fn cancel_fix_mode(&mut self) -> bool {
        if self.fix_mode.take().is_some() {
            self.status = t!("Fixieren beendet");
            return true;
        }
        false
    }

    /// The mode's clicks: a point is pinned where it is, a pinned one is freed.
    pub(super) fn fix_input(&mut self, resp: &egui::Response, mouse: Option<shape_edit::Pt>) {
        let Some(mode) = &self.fix_mode else { return };
        if self.tool != mode.tool {
            self.fix_mode = None;
            return;
        }
        let Some(m) = mouse else { return };
        let items = self.doc.shapes.clone();
        // points only: a line can't be pinned
        let hover = constraints::pick(&items, m, PICK_PX / self.zoom as f64).filter(|a| matches!(a, Anchor::Point(..)));
        self.fix_mode.as_mut().expect("checked above").hover = hover;
        if !resp.clicked() {
            return;
        }
        let Some(point) = hover else {
            self.status = t!("Fixieren geht nur an einem Punkt: einer Ecke, der Mitte oder einem Knoten");
            return;
        };
        if let Some(i) = self.doc.cons.fixes.iter().position(|f| f.point == point) {
            self.delete_fix(i);
            return;
        }
        let Some(fix) = Fix::here(&items, point) else { return };
        self.push_undo();
        self.doc.cons.fixes.push(fix);
        self.apply_constraints();
        self.status = t!("Punkt fixiert (Stecknadel anklicken und Entf löst ihn wieder)");
    }

    /// Free the pinned point `i`: one undo step.
    pub(super) fn delete_fix(&mut self, i: usize) {
        if i >= self.doc.cons.fixes.len() {
            return;
        }
        self.push_undo();
        self.doc.cons.fixes.remove(i);
        self.selected_constraint = None;
        self.status = t!("Fixierung gelöst: der Punkt ist wieder frei");
    }

    /// The pins of the pinned points, and the mode's hover mark.
    pub(super) fn draw_fixes(&mut self, painter: &egui::Painter) {
        let chosen = self.constraint_selection();
        self.fix_labels.clear();
        let mode_on = self.fix_mode.is_some();
        if self.doc.cons.fixes.is_empty() && !mode_on {
            return;
        }
        let items = self.doc.shapes.clone();
        let mut labels = Vec::new();
        for (i, f) in self.doc.cons.fixes.iter().enumerate() {
            let view = if mode_on { ConstraintView::Full } else { f.view(self.show_dims, &chosen) };
            if view == ConstraintView::Hidden {
                continue;
            }
            let slim = view == ConstraintView::Slim;
            let Some(p) = f.now(&items) else { continue };
            let off = (p[0] - f.at[0]).abs() > 1e-6 || (p[1] - f.at[1]).abs() > 1e-6;
            let chosen = matches!(self.selected_constraint, Some(super::distance::LabelTarget::Fix(j)) if j == i);
            let tone = if chosen { SELECT } else if off { crate::theme::error() } else { CONSTRAINT };
            let tone = if slim { tone.gamma_multiply(0.5) } else { tone };
            let sp = self.to_screen(p);
            painter.circle_filled(sp, 3.0, tone);
            let at = sp + Vec2::new(LEAD, -LEAD);
            painter.line_segment([sp, at + Vec2::new(-SYMBOL / 2.0, SYMBOL / 2.0)], Stroke::new(1.0_f32, tone.gamma_multiply(0.8)));
            let rect = Rect::from_center_size(at, Vec2::splat(SYMBOL));
            painter.rect(rect, 4.0, if slim { Color32::TRANSPARENT } else { crate::theme::SHEET_LABEL }, Stroke::new(if chosen { 1.8_f32 } else { 1.2_f32 }, tone));
            pin(painter, rect.center(), SYMBOL * 0.32, Stroke::new(1.6_f32, tone));
            if !slim {
                labels.push((i, rect));
            }
        }
        self.fix_labels = labels;
        if let Some(Anchor::Point(id, k)) = self.fix_mode.as_ref().and_then(|m| m.hover) {
            if let Some(p) = items.iter().find(|s| s.id == id).and_then(|s| constraints::point_of(s, k)) {
                painter.circle_stroke(self.to_screen(p), 6.5, Stroke::new(2.0_f32, CONSTRAINT));
            }
        }
    }
}

/// A pin: a ring on a short stem standing on a bar (the look of the Fix icon).
fn pin(painter: &egui::Painter, c: Pos2, k: f32, stroke: Stroke) {
    painter.circle_stroke(c + Vec2::new(0.0, -k * 0.55), k * 0.55, stroke);
    painter.line_segment([c, c + Vec2::new(0.0, k * 1.05)], stroke);
    painter.line_segment([c + Vec2::new(-k * 0.7, k * 1.05), c + Vec2::new(k * 0.7, k * 1.05)], stroke);
}
