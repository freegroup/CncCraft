//! "Envelope" — a text poured into a closed outline. Chosen in the text's own properties (the
//! "Eigenschaften" panel): "Form wählen…", then a click on a closed polyline, spline, circle,
//! ellipse … in the drawing. From then on the text fills that outline; the maths is in
//! `shape_edit::vector::envelope` (a left-to-right column scan of the outline).
//!
//! It is kept like a constraint: a [`TextFit`] relation between the two shapes. The text shape
//! itself is never changed — every frame the poured letters are worked out from the text and the
//! outline as they are now and put on the text's `Item::fitted`, which drawing, picking, bounds and
//! toolpaths read. So the text follows every change of its outline at once, and "Lösen" (or deleting
//! either shape) brings plain text and outline back as if nothing had happened. Undo/redo, the
//! project file and the clipboard carry the relations with the other constraints.

use super::App;
use crate::theme::{muted, CONSTRAINT, SELECT};
use egui::{Stroke, Vec2};
use shape_edit::vector::envelope::TextFit;
use shape_edit::{Constrains, ConstraintView, Contour, Editable, Pt, Shape};

/// The poured letters of one relation and the two shapes they were worked out from: as long as
/// neither changes, the letters are taken from here instead of being poured again.
pub(super) struct Fitted {
    fit: TextFit,
    text: Shape,
    outline: Shape,
    letters: Vec<Contour>,
}

/// How close (screen pixels) the pointer must come to an outline to pick it.
const PICK_PX: f64 = 8.0;
/// The size of the Envelope symbol (screen px), like the other constraint symbols.
const SYMBOL: f32 = 18.0;

impl App {
    /// Put every attached text's poured letters on it and take them off every other shape. Runs
    /// every frame: a text follows each change of its outline (or of itself) at once. Relations
    /// whose text or outline is gone are dropped; the shape left over stays as it is.
    pub(super) fn apply_text_fits(&mut self) {
        {
            let shapes = &self.doc.shapes;
            let there = |id: u64| shapes.iter().any(|s| s.id == id);
            self.doc.cons.text_fits.retain(|f| there(f.text) && there(f.outline));
        }
        let mut cache = std::mem::take(&mut self.text_fit_cache);
        let mut next = Vec::with_capacity(self.doc.cons.text_fits.len());
        let mut changed = false;
        for fit in &self.doc.cons.text_fits {
            let (Some(text), Some(outline)) = (self.doc.shapes.iter().find(|s| s.id == fit.text), self.doc.shapes.iter().find(|s| s.id == fit.outline)) else { continue };
            let kept = cache.iter().position(|c| c.fit == *fit && c.text == text.shape && c.outline == outline.shape);
            let letters = match kept {
                Some(i) => Some(cache.swap_remove(i).letters),
                None => {
                    changed = true;
                    fit.fitted(&self.doc.shapes)
                }
            };
            if let Some(letters) = letters {
                next.push(Fitted { fit: fit.clone(), text: text.shape.clone(), outline: outline.shape.clone(), letters });
            }
        }
        // a relation that went away (taken off, undone) changes the picture too
        changed |= !cache.is_empty();
        for s in &mut self.doc.shapes {
            let poured = next.iter().find(|f| f.fit.text == s.id).map(|f| &f.letters);
            if s.fitted.as_ref() != poured {
                s.fitted = poured.cloned();
            }
            // a poured text is driven by its outline: selectable and movable, but not resized (that
            // would bake it into curves). Only texts are touched here — other shapes' resizability
            // belongs to their own owners (an offset ghost to sync_offsets), so the two never fight.
            if matches!(s.shape, Shape::Text(_)) {
                s.resizable = s.fitted.is_none();
            }
        }
        self.text_fit_cache = next;
        let _ = changed; // the letters are updated for display; a command (not this) triggers recompute
    }

    /// The relation the text `text` is poured in by, if any.
    fn text_fit_of(&self, text: u64) -> Option<&TextFit> {
        self.doc.cons.text_fits.iter().find(|f| f.text == text)
    }

    /// Start picking the outline for the text `text`: the next click in the drawing chooses it.
    /// Like every picking mode it ends the others (they are exclusive).
    pub(super) fn start_text_fit_pick(&mut self, text: u64) {
        self.dims = None;
        self.dim_mode = None;
        self.align_mode = None;
        self.on_line_mode = None;
        self.tangent_mode = None;
        self.distance_edit = None;
        self.selected_constraint = None;
        self.edit.rotate_mode = false;
        self.poly.clear();
        self.drawing = None;
        self.mode = super::ViewMode::TwoD;
        self.tool = super::DrawTool::Select;
        self.text_fit_pick = Some(text);
        self.status = t!("Envelope: die Form in der Zeichnung anklicken, in die der Text soll · Esc bricht ab");
    }

    /// Esc while picking: stop. Returns whether it did anything.
    pub(super) fn cancel_text_fit_pick(&mut self) -> bool {
        if self.text_fit_pick.take().is_some() {
            self.status = t!("Abgebrochen");
            true
        } else {
            false
        }
    }

    /// The topmost shape under `m` that could be picked as the outline (not the text itself). Both
    /// an ordinary shape and an offset ghost are allowed — a ghost is a real closed outline, so a
    /// text may be poured into it too; whichever is under the pointer wins, its stroke first (so a
    /// click on the source takes the source, a click on the ghost takes the ghost).
    fn text_fit_candidate(&self, m: Pt, text: u64) -> Option<usize> {
        let tol = PICK_PX / self.zoom as f64;
        let pickable = |s: &shape_edit::Item| s.id != text && !s.hidden && !s.frozen;
        // prefer the shape whose stroke is under the pointer (topmost first); only if none is on a
        // line fall back to the topmost whose area contains the pointer
        (0..self.doc.shapes.len()).rev().find(|&i| pickable(&self.doc.shapes[i]) && self.doc.shapes[i].hit(m, tol)).or_else(|| (0..self.doc.shapes.len()).rev().find(|&i| pickable(&self.doc.shapes[i]) && self.doc.shapes[i].contains(m)))
    }

    /// A click while picking: a closed outline becomes the text's envelope; anything else is
    /// refused with the reason, and the picking goes on.
    pub(super) fn text_fit_input(&mut self, resp: &egui::Response, mouse: Option<Pt>) {
        let (Some(text), Some(m)) = (self.text_fit_pick, mouse) else { return };
        if !resp.clicked() {
            return;
        }
        let Some(i) = self.text_fit_candidate(m, text) else {
            self.status = t!("Hier ist keine Form – eine geschlossene Form anklicken (Esc bricht ab)");
            return;
        };
        if let Err(why) = TextFit::check_outline(&self.doc.shapes[i]) {
            self.status = why;
            return;
        }
        let outline = self.doc.shapes[i].id;
        self.push_undo();
        self.doc.cons.text_fits.retain(|f| f.text != text);
        self.doc.cons.text_fits.push(TextFit { text, outline });
        self.text_fit_pick = None;
        self.edit.selection = vec![text];
        self.apply_text_fits();
        self.status = t!("Text in die Form gegossen · in den Eigenschaften nimmt „Lösen“ ihn wieder heraus");
    }

    /// Take the text `text` out of its outline again: plain text and outline, as before.
    pub(super) fn release_text_fit(&mut self, text: u64) {
        if self.text_fit_of(text).is_none() {
            return;
        }
        self.push_undo();
        self.doc.cons.text_fits.retain(|f| f.text != text);
        self.apply_text_fits();
        self.status = t!("Envelope gelöst: Text und Form sind wieder für sich");
    }

    /// While picking: ring the shape under the pointer — in the constraint colour when it can take
    /// the text, in the error colour when it can't.
    /// The Envelope symbols — one on each poured text, a lead to the outline — and, while picking,
    /// the ring on the shape under the pointer. The symbol is clicked to choose it (Entf or
    /// right-click then lets go of the pouring), like every other constraint symbol.
    pub(super) fn draw_text_fits(&mut self, painter: &egui::Painter) {
        self.text_fit_labels.clear();
        let selection = self.edit.selection.clone();
        let show_all = self.show_dims;
        let mut labels = Vec::new();
        for (i, fit) in self.doc.cons.text_fits.iter().enumerate() {
            let view = fit.view(show_all, &selection);
            if view == ConstraintView::Hidden {
                continue;
            }
            let slim = view == ConstraintView::Slim;
            let (Some(text), Some(outline)) = (self.doc.shapes.iter().find(|s| s.id == fit.text), self.doc.shapes.iter().find(|s| s.id == fit.outline)) else { continue };
            // the symbol sits beside the text, a thin lead reaching to the outline's centre
            let Some((tlo, thi)) = text.bounds() else { continue };
            let anchor = self.to_screen([thi[0], thi[1]]);
            let at = anchor + Vec2::new(10.0, -10.0);
            let chosen = matches!(self.selected_constraint, Some(super::distance::LabelTarget::TextFit(j)) if j == i);
            let tone = if chosen { SELECT } else { CONSTRAINT };
            let tone = if slim { tone.gamma_multiply(0.5) } else { tone };
            if let Some((olo, ohi)) = outline.bounds() {
                let oc = self.to_screen([(olo[0] + ohi[0]) / 2.0, (olo[1] + ohi[1]) / 2.0]);
                painter.line_segment([at, oc], Stroke::new(1.0_f32, tone.gamma_multiply(0.5)));
            }
            let _ = (tlo,);
            let rect = egui::Rect::from_center_size(at, Vec2::splat(SYMBOL));
            painter.rect(rect, 4.0, if slim { egui::Color32::TRANSPARENT } else { crate::theme::SHEET_LABEL }, Stroke::new(if chosen { 1.8_f32 } else { 1.2_f32 }, tone));
            // the glyph: a letter "A" dropping into a little bowl (text poured into a shape)
            let c = rect.center();
            let k = SYMBOL * 0.30;
            painter.text(c + Vec2::new(0.0, -k * 0.5), egui::Align2::CENTER_CENTER, "A", egui::FontId::proportional(SYMBOL * 0.5), tone);
            let bowl = [c + Vec2::new(-k, k * 0.5), c + Vec2::new(-k, k), c + Vec2::new(k, k), c + Vec2::new(k, k * 0.5)];
            painter.add(egui::Shape::line(bowl.to_vec(), Stroke::new(1.4_f32, tone)));
            if !slim {
                labels.push((i, rect));
            }
        }
        self.text_fit_labels = labels;

        // while picking an outline: ring the shape under the pointer
        if let (Some(text), Some(m)) = (self.text_fit_pick, self.mouse_mm) {
            if let Some(i) = self.text_fit_candidate(m, text) {
                let s = &self.doc.shapes[i];
                let colour = if TextFit::check_outline(s).is_ok() { CONSTRAINT } else { crate::theme::error() };
                for c in s.outlines() {
                    let mut pts: Vec<egui::Pos2> = c.pts.iter().map(|p| self.to_screen(*p)).collect();
                    if c.closed && !pts.is_empty() {
                        pts.push(pts[0]);
                    }
                    painter.add(egui::Shape::line(pts, Stroke::new(3.0_f32, colour)));
                }
            }
        }
    }

    /// The "Envelope" section of a text's properties: pour it into a shape, or take it out again.
    /// A compact block — a title, one line of state, one button row — not a tall framed box.
    pub(super) fn text_fit_section(&mut self, ui: &mut egui::Ui, text: u64) {
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(4.0);
        ui.label(egui::RichText::new(t!("Envelope")).strong().size(13.0).color(crate::theme::ink()));
        ui.add_space(4.0);
        let attached = self.text_fit_of(text).cloned();
        let picking = self.text_fit_pick == Some(text);
        if picking {
            ui.label(t!("Jetzt die Form in der Zeichnung anklicken, in die der Text soll."));
        } else if let Some(fit) = &attached {
            let kind = self.doc.shapes.iter().find(|s| s.id == fit.outline).map_or("", |s| s.shape.label());
            ui.label(t!("Der Text füllt: %{kind}", kind = kind));
        } else {
            ui.label(egui::RichText::new(t!("Den Text in eine geschlossene Form gießen: Linienzug, Spline, Kreis, Ellipse …")).color(muted()));
        }
        ui.add_space(6.0);
        // a plain horizontal row (sizes to the buttons' height) with the buttons pushed to the
        // right — not a full-height right-to-left layout, which would strand them at the bottom
        ui.horizontal(|ui| {
            let size = Vec2::new(104.0, 24.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if picking {
                    if ui.add(egui::Button::new(t!("Abbrechen")).min_size(size)).clicked() {
                        self.cancel_text_fit_pick();
                    }
                } else if attached.is_some() {
                    if ui.add(egui::Button::new(t!("Lösen")).min_size(size)).on_hover_text(t!("Text und Form wieder trennen – als ob nie etwas gewesen wäre")).clicked() {
                        self.release_text_fit(text);
                    }
                    if ui.add(egui::Button::new(t!("Andere Form…")).min_size(size)).clicked() {
                        self.start_text_fit_pick(text);
                    }
                } else if ui.add(egui::Button::new(t!("Form wählen…")).min_size(size)).clicked() {
                    self.start_text_fit_pick(text);
                }
            });
        });
    }
}
