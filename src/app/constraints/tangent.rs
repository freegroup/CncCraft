//! The "Tangente" tool (Fusion's **Tangent** between a line and a circle): pick a line (a side of a
//! shape, a segment of a vector) and a circle or arc, in any order; CncCraft keeps the line just
//! grazing the circle. It shows a small symbol — a circle with a bar touching it — beside the line,
//! joined to it by a thin lead, the same look as the other constraint symbols. Click the symbol to
//! choose it, Entf (or right-click) deletes it. The maths is in `shape_edit::constraints`
//! ([`Tangent`]); the solver moves the round shape until the line touches it. This is a slot-design
//! building block: two circles joined by two tangent lines, then the inner arcs trimmed away.

use super::{App, DrawTool};
use crate::theme::{CONSTRAINT, SELECT};
use egui::{Color32, Rect, Stroke, Vec2};
use shape_edit::constraints::{self, Anchor};
use shape_edit::{Constrains, ConstraintView, Tangent};

/// The mode: the first thing picked so far (a line or a round shape), what is under the pointer,
/// and the tool to fall back to when another is chosen.
pub(super) struct TangentMode {
    first: Option<Anchor>,
    hover: Option<Anchor>,
    tool: DrawTool,
}

impl TangentMode {
    pub(super) fn new(tool: DrawTool) -> Self {
        TangentMode { first: None, hover: None, tool }
    }
}

const PICK_PX: f64 = 10.0;
/// How far the symbol sits from the line (screen px) and how big it is.
const LEAD: f32 = 20.0;
const SYMBOL: f32 = 18.0;

impl App {
    /// Into the tangent mode, or out of it.
    pub(super) fn toggle_tangent_mode(&mut self) {
        if self.tangent_mode.is_some() {
            self.tangent_mode = None;
            self.status = "Tangente beendet".into();
            return;
        }
        self.dims = None;
        self.dim_mode = None;
        self.align_mode = None;
        self.on_line_mode = None;
        self.fix_mode = None;
        self.distance_edit = None;
        self.edit.rotate_mode = false;
        self.poly.clear();
        self.drawing = None;
        self.mode = super::ViewMode::TwoD;
        self.tool = DrawTool::Select;
        self.tool_form = None;
        self.tangent_mode = Some(TangentMode::new(self.tool));
        self.status = "Tangente: eine Linie und einen Kreis wählen (beliebige Reihenfolge) · Esc beendet".into();
    }

    /// Esc: take back the first pick, then leave the mode. Returns whether it did anything.
    pub(super) fn cancel_tangent_mode(&mut self) -> bool {
        match &mut self.tangent_mode {
            Some(m) if m.first.is_some() => {
                m.first = None;
                self.status = "Tangente: eine Linie und einen Kreis wählen".into();
                true
            }
            Some(_) => {
                self.tangent_mode = None;
                self.status = "Tangente beendet".into();
                true
            }
            None => false,
        }
    }

    /// The mode's clicks: the first picks a line or a circle, the second the other kind; together
    /// they make the constraint.
    pub(super) fn tangent_input(&mut self, resp: &egui::Response, mouse: Option<shape_edit::Pt>) {
        let Some(mode) = &self.tangent_mode else { return };
        if self.tool != mode.tool {
            self.tangent_mode = None;
            return;
        }
        let Some(m) = mouse else { return };
        let mut items = self.doc.shapes.clone();
        items.push(constraints::plate_item(self.doc.job.width, self.doc.job.height));
        let hover = constraints::pick(&items, m, PICK_PX / self.zoom as f64);
        let first = {
            let mode = self.tangent_mode.as_mut().expect("checked above");
            mode.hover = hover;
            mode.first
        };
        if !resp.clicked() {
            return;
        }
        let Some(h) = hover else { return };
        // whether an anchor sits on a circle/arc — those can be the round end of the tangent
        let is_round = |a: Anchor| items.iter().find(|s| s.id == a.shape()).is_some_and(|s| constraints::round_of(s).is_some());
        match (first, h) {
            // nothing picked yet: remember it, ask for the other kind
            (None, _) => {
                self.tangent_mode.as_mut().expect("checked above").first = Some(h);
                self.status = if is_round(h) { "Jetzt die Linie wählen".into() } else { "Jetzt den Kreis wählen".into() };
            }
            (Some(f), _) if f.shape() == h.shape() => {} // the same shape twice is not a tangent
            (Some(f), _) => {
                self.tangent_mode.as_mut().expect("checked above").first = None;
                match Tangent::between(&items, f, h) {
                    Some(tg) => match tg.check(&items) {
                        Ok(()) => {
                            // choose which shape moves (and refuse if neither can): the circle if it
                            // is free to reach the line, else the line if it can reach the circle,
                            // else nothing — when both ends are pinned by existing constraints
                            let vars = self.doc.derived.vars_resolved.clone();
                            let value = |e: &str| shape_edit::calc::eval(e, &vars).ok().filter(|v| *v > 0.0);
                            match tg.choose_mover(&items, &self.doc.cons.distances, &self.doc.cons.aligns, &self.doc.cons.on_lines, &self.doc.cons.tangents, &value) {
                                Some(chosen) => {
                                    if !self.doc.cons.tangents.iter().any(|t| t.line == chosen.line && t.round == chosen.round) {
                                        self.doc.cons.tangents.push(chosen);
                                    }
                                    self.apply_constraints();
                                    self.status = "Tangente festgelegt (Symbol anklicken und Entf löscht es)".into();
                                }
                                None => self.status = "Tangente nicht möglich: weder der Kreis noch die Linie kann sich dorthin bewegen (andere Constraints halten beide fest)".into(),
                            }
                        }
                        Err(why) => self.status = why,
                    },
                    None => self.status = "Tangente braucht eine Linie und einen Kreis".into(),
                }
            }
        }
    }

    /// The symbols of the tangent constraints, each beside its line; also the pick marks of the mode.
    pub(super) fn draw_tangents(&mut self, painter: &egui::Painter) {
        let chosen = self.constraint_selection();
        self.tangent_labels.clear();
        let mode_on = self.tangent_mode.is_some();
        if self.doc.cons.tangents.is_empty() && !mode_on {
            return;
        }
        let mut items = self.doc.shapes.clone();
        items.push(constraints::plate_item(self.doc.job.width, self.doc.job.height));
        let mut labels = Vec::new();
        for (i, tg) in self.doc.cons.tangents.iter().enumerate() {
            let view = if mode_on { ConstraintView::Full } else { tg.view(self.show_dims, &chosen) };
            if view == ConstraintView::Hidden {
                continue;
            }
            let slim = view == ConstraintView::Slim;
            let Anchor::Edge(il, ek) = tg.line else { continue };
            let Some((e0, e1)) = items.iter().find(|s| s.id == il).and_then(|s| constraints::edge_of(s, ek)) else { continue };
            let Some(c) = items.iter().find(|s| s.id == tg.round).and_then(constraints::round_of).map(|(c, _)| c) else { continue };
            let off = tg.error(&items).is_some_and(|e| e.abs() > 1e-6);
            let chosen = matches!(self.selected_constraint, Some(super::distance::LabelTarget::Tangent(j)) if j == i);
            let tone = if chosen { SELECT } else if off { crate::theme::error() } else { CONSTRAINT };
            let tone = if slim { tone.gamma_multiply(0.5) } else { tone };
            // the symbol hangs at the touch point — the foot of the perpendicular from the circle's
            // centre onto the line (that point lies on the circle) — not at the middle of the line
            let d = [e1[0] - e0[0], e1[1] - e0[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            let t = if len2 > 1e-12 { ((c[0] - e0[0]) * d[0] + (c[1] - e0[1]) * d[1]) / len2 } else { 0.5 };
            let foot = [e0[0] + d[0] * t, e0[1] + d[1] * t];
            let touch = self.to_screen(foot);
            let (sa, sb) = (self.to_screen(e0), self.to_screen(e1));
            let along = if (sb - sa).length() > 0.5 { (sb - sa).normalized() } else { Vec2::X };
            let mut normal = Vec2::new(-along.y, along.x);
            // point the lead at the circle's centre
            if (self.to_screen(c) - touch).dot(normal) < 0.0 {
                normal = -normal;
            }
            let at = touch + normal * LEAD;
            painter.line_segment([touch + normal * 2.0, at - normal * (SYMBOL / 2.0)], Stroke::new(1.0_f32, tone.gamma_multiply(0.8)));
            let rect = Rect::from_center_size(at, Vec2::splat(SYMBOL));
            painter.rect(rect, 4.0, if slim { Color32::TRANSPARENT } else { crate::theme::SHEET_LABEL }, Stroke::new(if chosen { 1.8_f32 } else { 1.2_f32 }, tone));
            // the glyph: a small circle with a bar just touching its underside (tangent)
            let cc = rect.center();
            let r = SYMBOL * 0.22;
            painter.circle_stroke(cc + Vec2::new(0.0, -1.5), r, Stroke::new(1.4_f32, tone));
            painter.line_segment([cc + Vec2::new(-SYMBOL * 0.32, -1.5 + r), cc + Vec2::new(SYMBOL * 0.32, -1.5 + r)], Stroke::new(1.6_f32, tone));
            if !slim {
                labels.push((i, rect));
            }
        }
        self.tangent_labels = labels;
        // the thing already picked and the one under the pointer
        if let Some(mode) = &self.tangent_mode {
            let mark = |a: Anchor, strong: bool| {
                let id = a.shape();
                let Some(s) = items.iter().find(|s| s.id == id) else { return };
                if let Some((c, r)) = constraints::round_of(s) {
                    // a round shape: ring it
                    let col = if strong { CONSTRAINT } else { CONSTRAINT.gamma_multiply(0.6) };
                    painter.circle_stroke(self.to_screen(c), (r * self.zoom as f64) as f32, Stroke::new(if strong { 2.4_f32 } else { 2.0 }, col));
                } else if let Anchor::Edge(_, k) = a {
                    if let Some((p0, p1)) = constraints::edge_of(s, k) {
                        painter.line_segment([self.to_screen(p0), self.to_screen(p1)], Stroke::new(if strong { 2.8_f32 } else { 2.4 }, CONSTRAINT));
                    }
                }
            };
            if let Some(f) = mode.first {
                mark(f, true);
            }
            if let Some(h) = mode.hover {
                mark(h, false);
            }
        }
    }
}
