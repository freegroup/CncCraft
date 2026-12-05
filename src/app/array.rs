//! The rectangular **pattern** tool ("Vervielfältigen"): a parametric grid of copies of one
//! source shape. Unlike a plain duplicate, a pattern stays live:
//!
//! - It is a [`Pattern`] record (source id, group id, counts and centre distances as text). The
//!   source and its children share one group, so they pick, move and scale as one "PatternShape".
//! - The children are rebuilt ([`App::regenerate_pattern`]) whenever the source moves or changes,
//!   or a variable the counts/distances use changes.
//! - The source carries a small marker; a click chooses the pattern (Entf deletes it), a double-click shows
//!   its values under "Eigenschaften" ([`App::pattern_properties`]).
//! - A toolpath put on the source is applied to every child too ([`App::pattern_toolpath_ids`]);
//!   children never own toolpaths of their own.
//! - Deleting the source deletes the children; `Ungroup` frees the children, copying the source's
//!   toolpaths onto each so they stand on their own.
//!
//! Everything goes through the shapes+patterns snapshot, so it is all undo/redo.

use super::*;
use cnc_core::document::MAX_CELLS;
use crate::theme::{ink, muted};

/// Diameter of the round pattern marker button, in screen points.
const MARKER: f32 = 16.0;

impl PatternForm {
    /// The form filled from the pattern `p`.
    pub(super) fn of(p: &Pattern) -> Self {
        PatternForm { source: p.source, group: Some(p.group), cols: p.cols.clone(), rows: p.rows.clone(), dist_x: p.dist_x.clone(), dist_y: p.dist_y.clone(), circular: p.circular.clone(), error: None }
    }
}

impl App {
    /// The pattern of shape `source`, shown under "Eigenschaften" (the panel opens): one it has
    /// already, or else a new one made at once with sensible starting values (distance = size, so
    /// the copies sit edge to edge) — the copies show while the values are changed.
    pub(super) fn show_pattern_form(&mut self, source: Guid) {
        if let Some(group) = self.doc.patterns.iter().find(|p| p.source == source).map(|p| p.group) {
            self.choose_pattern(group);
            return;
        }
        let (w, h) = self.doc.shapes.iter().find(|s| s.id == source).and_then(|s| s.bounds()).map(|(lo, hi)| (hi[0] - lo[0], hi[1] - lo[1])).unwrap_or((20.0, 20.0));
        let form = PatternForm { source, group: None, cols: "3".into(), rows: "2".into(), dist_x: fmt_mm(w.max(1.0)), dist_y: fmt_mm(h.max(1.0)), circular: None, error: None };
        self.apply_pattern_form(&form);
    }

    /// Choose the pattern `group` (as a constraint is chosen) and show its values under
    /// "Eigenschaften", opening the panel.
    pub(super) fn choose_pattern(&mut self, group: Guid) {
        self.selected_constraint = Some(super::distance::LabelTarget::Pattern(group));
        self.pattern_form = self.doc.patterns.iter().find(|p| p.group == group).map(PatternForm::of);
        self.tool_form = Some(ToolForm::Transform);
    }

    /// Create or update the pattern from `d`, rebuild its children and show it under
    /// "Eigenschaften". One undo step.
    pub(super) fn apply_pattern_form(&mut self, d: &PatternForm) {
        let before = self.snapshot();
        let group = d.group.unwrap_or_else(|| self.new_id());
        let pattern = Pattern { source: d.source, group, cols: d.cols.clone(), rows: d.rows.clone(), dist_x: d.dist_x.clone(), dist_y: d.dist_y.clone(), circular: d.circular.clone() };
        // put the source into the pattern group (new patterns), and replace any existing record
        if let Some(src) = self.doc.shapes.iter_mut().find(|s| s.id == d.source) {
            if !src.groups.contains(&group) {
                src.groups.push(group);
            }
        }
        match self.doc.patterns.iter_mut().find(|p| p.source == d.source) {
            Some(p) => *p = pattern,
            None => self.doc.patterns.push(pattern),
        }
        self.regenerate_pattern(group);
        self.edit.selection = vec![d.source];
        self.push_undo_from(before);
        self.recompute_all();
        self.choose_pattern(group);
        self.status = t!("Muster angelegt: die Werte stehen unter „Eigenschaften“");
    }

    /// What the values of `d` give: the number of pieces, or why they can't be worked out.
    fn pattern_check(&self, d: &PatternForm) -> Result<String, String> {
        let probe = Pattern { source: d.source, group: Guid::new(), cols: d.cols.clone(), rows: d.rows.clone(), dist_x: d.dist_x.clone(), dist_y: d.dist_y.clone(), circular: d.circular.clone() };
        let vars = &self.doc.derived.vars_resolved;
        let too_many = || t!("Höchstens %{n} Kopien", n = MAX_CELLS.to_string());
        let unknown = || t!("Eine Eingabe lässt sich nicht berechnen");
        match &probe.circular {
            Some(c) => match c.resolved(vars) {
                Some((n, _)) if n > MAX_CELLS => Err(too_many()),
                Some((n, step)) => Ok(t!("%{n} Stück, je %{a}° gedreht", n = n.to_string(), a = fmt_mm(step))),
                None => Err(unknown()),
            },
            None => match probe.resolved(vars) {
                Some((c, r, _, _)) if c.saturating_mul(r) > MAX_CELLS => Err(too_many()),
                Some((c, r, _, _)) => Ok(t!("%{n} Kopien (%{c} × %{r})", n = (c * r).to_string(), c = c.to_string(), r = r.to_string())),
                None => Err(unknown()),
            },
        }
    }

    /// The chosen pattern under "Eigenschaften": its values, live (each change rebuilds the copies
    /// and is one undo step, as a shape's values are), and buttons to free or delete it.
    pub(super) fn pattern_properties(&mut self, ui: &mut egui::Ui, group: Guid) {
        let Some(record) = self.doc.patterns.iter().find(|p| p.group == group).cloned() else { return };
        let mut form = match self.pattern_form.take() {
            Some(f) if f.group == Some(group) => f,
            _ => PatternForm::of(&record),
        };
        let title = if record.circular.is_some() { t!("Kreismuster") } else { t!("Rechteckiges Muster") };
        ui.label(egui::RichText::new(title).strong().color(ink()));
        let intro = if record.circular.is_some() { t!("Anzahl und Winkel – je als Zahl, Variable oder Formel.") } else { t!("Anzahl und Abstand (Mitte zu Mitte) – je als Zahl, Variable oder Formel.") };
        ui.label(egui::RichText::new(intro).small().color(muted()));
        ui.add_space(4.0);
        let (mut changed, mut focused) = (false, false);
        let mut field = |ui: &mut egui::Ui, label: String, text: &mut String, id: &str| {
            ui.horizontal(|ui| {
                ui.add_sized(Vec2::new(80.0, 0.0), egui::Label::new(egui::RichText::new(label).color(ink())));
                let r = ui.add(egui::TextEdit::singleline(text).id_salt(id).desired_width(130.0).font(egui::TextStyle::Monospace));
                changed |= r.changed();
                focused |= r.has_focus();
            });
        };
        if let Some(c) = &mut form.circular {
            dialog_group(ui, &t!("Im Kreis"), |ui| {
                field(ui, t!("Anzahl"), &mut c.count, "pat_count");
                field(ui, t!("Winkel (°)"), &mut c.angle, "pat_angle");
            });
            ui.label(egui::RichText::new(t!("Anzahl mit der Form selbst. 360° verteilt sie gleichmäßig; ein kleinerer Winkel setzt die erste und die letzte an seine Enden.")).small().color(muted()));
        } else {
            dialog_group(ui, &t!("Achse 1 (X)"), |ui| {
                field(ui, t!("Anzahl"), &mut form.cols, "pat_cols");
                field(ui, t!("Abstand"), &mut form.dist_x, "pat_dist_x");
            });
            dialog_group(ui, &t!("Achse 2 (Y)"), |ui| {
                field(ui, t!("Anzahl"), &mut form.rows, "pat_rows");
                field(ui, t!("Abstand"), &mut form.dist_y, "pat_dist_y");
            });
        }
        let check = self.pattern_check(&form);
        match &check {
            Ok(what) => ui.label(egui::RichText::new(what).small().color(muted())),
            Err(why) => ui.label(egui::RichText::new(why).small().color(crate::theme::error())),
        };
        form.error = check.as_ref().err().cloned();
        if changed && check.is_ok() {
            let before = self.snapshot();
            if let Some(p) = self.doc.patterns.iter_mut().find(|p| p.group == group) {
                (p.cols, p.rows, p.dist_x, p.dist_y) = (form.cols.clone(), form.rows.clone(), form.dist_x.clone(), form.dist_y.clone());
                // WHY only count and angle: the centre is the marker's (dragged, or following a
                // shape or guides) and may have moved since the form was filled
                if let (Some(c), Some(f)) = (p.circular.as_mut(), form.circular.as_ref()) {
                    (c.count, c.angle) = (f.count.clone(), f.angle.clone());
                }
            }
            self.regenerate_pattern(group);
            self.recompute_all();
            self.field_changed(ui.ctx(), before);
        } else if !changed && !focused {
            // WHY: out of the fields the record leads (undo, a dragged centre); a value that
            // could not be worked out is dropped when its field is left
            form = PatternForm::of(&record);
        }
        self.pattern_form = Some(form);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let free = ui.button(t!("Muster entkoppeln")).tip(&Tip::new(t!("Muster entkoppeln"), t!("Die Kopien werden eigene Formen und bekommen die Werkzeugwege der Urform.")));
            if free.clicked() {
                self.push_undo();
                self.unlink_pattern(group);
                self.recompute_all();
                self.selected_constraint = None;
                self.status = t!("Muster entkoppelt: jede Kopie ist eine eigene Form");
            }
            let delete = ui.button(t!("Löschen")).tip(&Tip::new(t!("Muster löschen"), t!("Die Kopien gehen, die Form selbst bleibt (wie Entf).")));
            if delete.clicked() {
                self.push_undo();
                self.remove_pattern(group);
                self.selected_constraint = None;
                self.status = t!("Muster gelöscht: die Form selbst bleibt");
            }
        });
    }

    /// See [`cnc_core::document::Document::pattern_of_child`].
    pub(super) fn pattern_of_child(&self, id: Guid) -> Option<&Pattern> {
        self.doc.pattern_of_child(id)
    }

    /// If `id` is a pattern child, the id of its source; otherwise `None`.
    pub(super) fn pattern_source_of(&self, id: Guid) -> Option<Guid> {
        self.pattern_of_child(id).map(|p| p.source)
    }

    /// See [`cnc_core::document::Document::pattern_child_ids`].
    pub(super) fn pattern_child_ids(&self) -> std::collections::HashSet<Guid> {
        self.doc.pattern_child_ids()
    }

    /// Mark every pattern child frozen now (used where there is no layer sync to carry it, e.g. a
    /// test). In the running app the freezing happens inside [`crate::layers::Layers::sync_with`].
    pub(super) fn freeze_pattern_children(&mut self) {
        let children = self.pattern_child_ids();
        for item in self.doc.shapes.iter_mut().filter(|s| children.contains(&s.id)) {
            item.frozen = true;
        }
    }

    /// The source of the pattern child nearest the point `p` on screen (within the view tolerance),
    /// so a click on a ghost child can select the pattern through its source.
    pub(super) fn pattern_child_source_at(&self, p: Pt, view: shape_edit::View) -> Option<Guid> {
        // a frozen child is skipped by the editor's hit test, so test the children directly here
        let tol = view.tolerance;
        self.doc.shapes
            .iter()
            .filter(|s| !s.hidden && self.pattern_of_child(s.id).is_some())
            .find(|s| s.hit(p, tol))
            .and_then(|s| self.pattern_source_of(s.id))
    }

    /// Draw a small marker on every pattern source: a 2×2 grid of dots just outside its top-left
    /// corner, in a round button that lights up when the pointer is over it. A double-click on the
    /// marker (or on the source) opens the dialog. Remembers each marker's rect for the hit test.
    pub(super) fn draw_pattern_markers(&mut self, painter: &egui::Painter, hover: Option<egui::Pos2>) {
        use crate::theme::{ACCENT, CONSTRAINT};
        let mut rects = Vec::new();
        for p in &self.doc.patterns {
            let Some(item) = self.doc.shapes.iter().find(|s| s.id == p.source) else { continue };
            if item.hidden {
                continue;
            }
            let Some((lo, hi)) = item.bounds() else { continue };
            // centre of the marker, just outside the source's top-left corner (Y points down)
            let centre = self.to_screen([lo[0], hi[1]]) + egui::vec2(-9.0, -9.0);
            let rect = egui::Rect::from_center_size(centre, egui::vec2(MARKER, MARKER));
            let hot = hover.is_some_and(|h| rect.contains(h));
            let chosen = matches!(self.selected_constraint, Some(super::distance::LabelTarget::Pattern(g)) if g == p.group);
            // drawn like a constraint's label (a pattern is a relation of the copies to the source):
            // the label's ground, its tone round it — the choice colour when chosen (Entf deletes it)
            let tone = if chosen { crate::theme::SELECT } else if hot { ACCENT } else { CONSTRAINT };
            painter.circle(centre, MARKER / 2.0, crate::theme::SHEET_LABEL, egui::Stroke::new(if chosen { 1.6 } else { 1.0_f32 }, tone));
            let dot = tone;
            // a grid of four dots, or a ring of six for a circular pattern
            let dots: Vec<egui::Vec2> = if p.circular.is_some() {
                (0..6).map(|k| egui::Vec2::angled(k as f32 / 6.0 * std::f32::consts::TAU) * 3.6).collect()
            } else {
                [(-2.0, -2.0), (2.0, -2.0), (-2.0, 2.0), (2.0, 2.0)].iter().map(|&(x, y)| egui::vec2(x, y)).collect()
            };
            for d in dots {
                painter.circle_filled(centre + d, if p.circular.is_some() { 1.1 } else { 1.4 }, dot);
            }
            rects.push((p.source, rect));
        }
        self.pattern_markers = rects;
    }

    /// A press or double-click on a pattern marker: a double-click opens its dialog. Returns whether
    /// the marker took the event, so the canvas does not also select or move underneath it. Also
    /// shows the hand cursor while the pointer is over a marker.
    pub(super) fn pattern_marker_interact(&mut self, resp: &egui::Response) -> bool {
        let Some(p) = resp.interact_pointer_pos().or_else(|| resp.hover_pos()) else { return false };
        let Some((source, _)) = self.pattern_markers.iter().find(|(_, r)| r.contains(p)).copied() else { return false };
        resp.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        if resp.double_clicked() {
            self.show_pattern_form(source);
            return true;
        }
        // a click chooses the pattern like a constraint: Entf then takes the pattern away
        if resp.clicked() {
            if let Some(group) = self.doc.patterns.iter().find(|p| p.source == source).map(|p| p.group) {
                self.selected_constraint = Some(super::distance::LabelTarget::Pattern(group));
                self.status = t!("Muster gewählt: Entf löscht die Kopien, die Form selbst bleibt · Doppelklick zeigt es unter „Eigenschaften“");
            }
            return true;
        }
        // a single press on the marker is swallowed too, so it never starts a drag of the shape
        resp.clicked() || resp.drag_started_by(egui::PointerButton::Primary)
    }

    /// See [`cnc_core::document::Document::regenerate_pattern`].
    pub(super) fn regenerate_pattern(&mut self, group: Guid) {
        self.doc.regenerate_pattern(group)
    }

    /// See [`cnc_core::document::Document::with_pattern_children`].
    pub(super) fn with_pattern_children(&self, tp: Toolpath) -> Toolpath {
        self.doc.with_pattern_children(tp)
    }

    /// See [`cnc_core::document::Document::sync_patterns`].
    pub(super) fn sync_patterns(&mut self) -> bool {
        self.doc.sync_patterns()
    }

    /// Take the pattern with group `group` away: its copies go, the source stays as a shape of its
    /// own (as deleting a constraint leaves the shapes). Assumes the caller wraps this in an undo step.
    pub(super) fn remove_pattern(&mut self, group: Guid) {
        let Some(pattern) = self.doc.patterns.iter().find(|p| p.group == group).cloned() else { return };
        self.doc.shapes.retain(|s| s.id == pattern.source || !s.groups.contains(&group));
        if let Some(src) = self.doc.shapes.iter_mut().find(|s| s.id == pattern.source) {
            src.groups.retain(|g| *g != group);
        }
        self.doc.patterns.retain(|p| p.group != group);
        self.edit.retain_existing(&self.doc.shapes);
        self.recompute_all();
    }

    /// Free the pattern with group `group`: the source and all its children stop being one group
    /// and the pattern record goes away. Each former child gets the source's toolpaths copied onto
    /// it, so every piece now stands on its own and can take its own milling operations. Assumes
    /// the caller wraps this in an undo step.
    pub(super) fn unlink_pattern(&mut self, group: Guid) {
        let Some(pattern) = self.doc.patterns.iter().find(|p| p.group == group).cloned() else { return };
        let children: Vec<Guid> = self.doc.shapes.iter().filter(|s| s.id != pattern.source && s.groups.contains(&group)).map(|s| s.id).collect();
        // the source's toolpaths, now copied onto every former child
        let source_tps: Vec<Toolpath> = self.doc.toolpaths.iter().filter(|tp| tp.shape_ids.contains(&pattern.source)).cloned().collect();
        for child in &children {
            for tp in &source_tps {
                let mut copy = tp.clone();
                copy.shape_ids = vec![*child];
                copy.parts.retain(|p| p.shape == pattern.source);
                copy.parts.iter_mut().for_each(|p| p.shape = *child);
                copy.moves.clear();
                self.doc.toolpaths.push(copy);
            }
        }
        // drop the shared group tag from source and children (keeping any other groups they are in)
        for item in self.doc.shapes.iter_mut().filter(|s| s.groups.contains(&group)) {
            item.groups.retain(|g| *g != group);
        }
        self.doc.patterns.retain(|p| p.group != group);
    }
}

/// A millimetre value as short text for a field (no trailing zeros).
fn fmt_mm(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}
