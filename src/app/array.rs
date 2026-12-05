//! The rectangular **pattern** tool ("Vervielfältigen"): a parametric grid of copies of one
//! source shape. Unlike a plain duplicate, a pattern stays live:
//!
//! - It is a [`Pattern`] record (source id, group id, counts and centre distances as text). The
//!   source and its children share one group, so they pick, move and scale as one "PatternShape".
//! - The children are rebuilt ([`App::regenerate_pattern`]) whenever the source moves or changes,
//!   or a variable the counts/distances use changes.
//! - The source carries a small marker; a double-click on it reopens the dialog ([`App::edit_pattern`]).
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

impl App {
    /// Open the pattern dialog for shape `source`: pre-filled from its pattern if it has one, else
    /// with sensible starting values based on the shape's size (distance = size, so copies sit edge
    /// to edge to begin with).
    pub(super) fn open_pattern_dialog(&mut self, source: Guid) {
        let existing = self.doc.patterns.iter().find(|p| p.source == source).cloned();
        let dialog = match existing {
            Some(p) => PatternDialog { source, group: Some(p.group), cols: p.cols, rows: p.rows, dist_x: p.dist_x, dist_y: p.dist_y, circular: p.circular, error: None },
            None => {
                let (w, h) = self.doc.shapes.iter().find(|s| s.id == source).and_then(|s| s.bounds()).map(|(lo, hi)| (hi[0] - lo[0], hi[1] - lo[1])).unwrap_or((20.0, 20.0));
                PatternDialog { source, group: None, cols: "3".into(), rows: "2".into(), dist_x: fmt_mm(w.max(1.0)), dist_y: fmt_mm(h.max(1.0)), circular: None, error: None }
            }
        };
        self.pattern_dialog = Some(dialog);
    }

    /// The pattern dialog window: counts and centre distances (each a number, variable or formula),
    /// a live copy count, and OK/Cancel. OK creates or updates the pattern and regenerates it.
    pub(super) fn pattern_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.pattern_dialog.take() else { return };
        if !self.doc.shapes.iter().any(|s| s.id == d.source) {
            return; // the source is gone
        }
        let mut ok = false;
        let mut cancel = false;
        let title = match (d.group.is_some(), d.circular.is_some()) {
            (true, _) => t!("Muster ändern"),
            (false, true) => t!("Kreismuster"),
            (false, false) => t!("Rechteckiges Muster"),
        };
        dialogs::window("pattern_dialog", ctx).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.set_width(300.0);
            if dialogs::header(ui, &title) {
                cancel = true;
            }
            let intro = if d.circular.is_some() { t!("Anzahl und Winkel – je als Zahl, Variable oder Formel.") } else { t!("Anzahl und Abstand (Mitte zu Mitte) – je als Zahl, Variable oder Formel.") };
            ui.label(egui::RichText::new(intro).small().color(muted()));
            ui.add_space(6.0);
            let field = |ui: &mut egui::Ui, label: String, text: &mut String, id: &str| {
                ui.horizontal(|ui| {
                    ui.add_sized(Vec2::new(90.0, 0.0), egui::Label::new(egui::RichText::new(label).color(ink())));
                    ui.add(egui::TextEdit::singleline(text).id_salt(id).desired_width(150.0).font(egui::TextStyle::Monospace));
                });
            };
            if let Some(c) = &mut d.circular {
                dialog_group(ui, &t!("Im Kreis"), |ui| {
                    field(ui, t!("Anzahl"), &mut c.count, "pat_count");
                    field(ui, t!("Winkel (°)"), &mut c.angle, "pat_angle");
                });
                ui.label(egui::RichText::new(t!("Anzahl mit der Form selbst. 360° verteilt sie gleichmäßig; ein kleinerer Winkel setzt die erste und die letzte an seine Enden.")).small().color(muted()));
            } else {
                dialog_group(ui, &t!("Achse 1 (X)"), |ui| {
                    field(ui, t!("Anzahl"), &mut d.cols, "pat_cols");
                    field(ui, t!("Abstand"), &mut d.dist_x, "pat_dist_x");
                });
                dialog_group(ui, &t!("Achse 2 (Y)"), |ui| {
                    field(ui, t!("Anzahl"), &mut d.rows, "pat_rows");
                    field(ui, t!("Abstand"), &mut d.dist_y, "pat_dist_y");
                });
            }
            // the live result, or why it can't be worked out
            let probe = Pattern { source: d.source, group: Guid::new(), cols: d.cols.clone(), rows: d.rows.clone(), dist_x: d.dist_x.clone(), dist_y: d.dist_y.clone(), circular: d.circular.clone() };
            let circle = probe.circular.as_ref().map(|c| c.resolved(&self.doc.derived.vars_resolved).map(|(n, step)| (n, step)));
            match (circle, probe.resolved(&self.doc.derived.vars_resolved)) {
                (Some(Some((n, step))), _) if n <= MAX_CELLS => {
                    d.error = None;
                    ui.label(egui::RichText::new(t!("%{n} Stück, je %{a}° gedreht", n = n.to_string(), a = fmt_mm(step))).small().color(muted()));
                }
                (Some(Some(_)), _) => {
                    d.error = Some(t!("Höchstens %{n} Kopien", n = MAX_CELLS.to_string()));
                    ui.label(egui::RichText::new(d.error.clone().unwrap()).small().color(crate::theme::error()));
                }
                (Some(None), _) => {
                    d.error = Some(t!("Eine Eingabe lässt sich nicht berechnen"));
                    ui.label(egui::RichText::new(d.error.clone().unwrap()).small().color(crate::theme::error()));
                }
                (None, Some((c, r, _, _))) if c.saturating_mul(r) <= MAX_CELLS => {
                    d.error = None;
                    ui.label(egui::RichText::new(t!("%{n} Kopien (%{c} × %{r})", n = (c * r).to_string(), c = c.to_string(), r = r.to_string())).small().color(muted()));
                }
                (None, Some(_)) => {
                    d.error = Some(t!("Höchstens %{n} Kopien", n = MAX_CELLS.to_string()));
                    ui.label(egui::RichText::new(d.error.clone().unwrap()).small().color(crate::theme::error()));
                }
                (None, None) => {
                    d.error = Some(t!("Eine Eingabe lässt sich nicht berechnen"));
                    ui.label(egui::RichText::new(d.error.clone().unwrap()).small().color(crate::theme::error()));
                }
            }
            dialog_buttons(ui, |ui| {
                let primary = if d.group.is_some() { t!("Übernehmen") } else { t!("Erstellen") };
                let button = egui::Button::new(egui::RichText::new(&primary).strong().color(INK)).fill(ACCENT).min_size(Vec2::new(100.0, 30.0)).rounding(4.0);
                if ui.add_enabled(d.error.is_none(), button).clicked() {
                    ok = true;
                }
                ui.add_space(4.0);
                if ui.add(egui::Button::new(t!("Abbrechen")).min_size(Vec2::new(100.0, 30.0)).rounding(4.0)).clicked() {
                    cancel = true;
                }
            });
        });
        if ok {
            self.apply_pattern_dialog(&d);
        } else if !cancel {
            self.pattern_dialog = Some(d);
        }
    }

    /// Create or update the pattern from the dialog, then rebuild its children. One undo step.
    pub(super) fn apply_pattern_dialog(&mut self, d: &PatternDialog) {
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
        self.status = t!("Muster angelegt");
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
            self.open_pattern_dialog(source);
            return true;
        }
        // a click chooses the pattern like a constraint: Entf then takes the pattern away
        if resp.clicked() {
            if let Some(group) = self.doc.patterns.iter().find(|p| p.source == source).map(|p| p.group) {
                self.selected_constraint = Some(super::distance::LabelTarget::Pattern(group));
                self.status = t!("Muster gewählt: Entf löscht die Kopien, die Form selbst bleibt · Doppelklick ändert es");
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
