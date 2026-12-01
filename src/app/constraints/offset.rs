//! "Versatz" (Offset) as a constraint: the O tool, the ghost shapes bound to their sources, and
//! the little +/− value field (like a dimension's) with which the distance is set or changed.
//!
//! Using it: press O (or the toolbar button — it stays where it is), click a closed shape, then a
//! field opens at the ghost with a starting distance; type a number (a positive one grows the
//! outline outside, a negative one shrinks it inside) and Enter. No property panel. From then on
//! the ghost is a frozen shape bound to the source: it can be selected and moved with the source,
//! but not resized on its own; it follows every change of the source; a long-press on its value
//! opens the field again to change the distance; deleting the relation (its value chosen, then
//! Entf, or a right-click) takes the ghost away.
//!
//! The ghost is a real [`Item`] in `shapes`, frozen and tagged as a pattern-like child so it is
//! left out of the save and the clipboard; [`App::sync_offsets`] rebuilds every ghost from its
//! source and distance each frame (and drops a relation whose source is gone). The geometry is in
//! `shape_edit::Offset`.

use super::fields::fmt;
use super::{App, DrawTool};
use crate::theme::{muted, CONSTRAINT};
use egui::Rect;
use shape_edit::{Editable, Offset};

/// The default distance a new offset starts at (mm, outside).
const DEFAULT_DIST: f64 = 5.0;

/// The O tool while it is placing or changing an offset.
pub(in crate::app) struct OffsetEdit {
    /// Which step it is in.
    stage: Stage,
    /// The value being typed (a signed number of millimetres).
    text: String,
    /// Linked (default): the result is a constraint — a driven ghost that follows the source and
    /// cannot be moved on its own. Unlinked: the result is a plain, independent copy that has
    /// nothing more to do with the source and can be moved and edited freely.
    linked: bool,
    /// Where the panel was drawn, so a click beside it can be told apart.
    rect: Rect,
    error: Option<String>,
}

enum Stage {
    /// Waiting for the first click to choose a source shape.
    PickSource,
    /// A source is chosen; the value field is open. `index` is the relation being changed (an
    /// existing one), or `None` for a new one on `source`.
    Typing { source: u64, index: Option<usize> },
}

impl App {
    /// O: into the offset tool (pick a source), or out of it.
    pub(in crate::app) fn toggle_offset_mode(&mut self) {
        if self.offset_edit.is_some() {
            self.offset_edit = None;
            self.status = t!("Versatz beendet");
            return;
        }
        // one picking tool at a time (they are exclusive)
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
        self.tool_form = None;
        self.mode = super::ViewMode::TwoD;
        self.tool = DrawTool::Select;
        self.offset_edit = Some(OffsetEdit { stage: Stage::PickSource, text: String::new(), linked: true, rect: Rect::NOTHING, error: None });
        self.status = t!("Versatz: eine geschlossene Form anklicken · O oder Esc beendet");
    }

    /// Esc while placing: back out a step, then leave the tool. Returns whether it did anything.
    pub(in crate::app) fn cancel_offset_mode(&mut self) -> bool {
        match &mut self.offset_edit {
            Some(e) if matches!(e.stage, Stage::Typing { .. }) => {
                e.stage = Stage::PickSource;
                e.error = None;
                self.status = t!("Versatz: eine geschlossene Form anklicken");
                true
            }
            Some(_) => {
                self.offset_edit = None;
                self.status = t!("Versatz beendet");
                true
            }
            None => false,
        }
    }

    /// Whether the O tool is active (for `picking_mode`).
    pub(in crate::app) fn offset_mode(&self) -> bool {
        self.offset_edit.is_some()
    }

    /// The offset relation whose ghost is shape `id`, if any (so a ghost is left out of copy/save
    /// and drawn as a ghost).
    pub(in crate::app) fn offset_of_ghost(&self, id: u64) -> Option<&Offset> {
        self.doc.cons.offsets.iter().find(|o| o.ghost == id)
    }

    /// Whether shape `id` is an offset ghost (a driven, frozen child).
    pub(in crate::app) fn is_offset_ghost(&self, id: u64) -> bool {
        self.offset_of_ghost(id).is_some()
    }

    /// A click while the O tool is in "pick a source" step: a closed shape opens the value field;
    /// anything else is refused with a reason.
    pub(in crate::app) fn offset_input(&mut self, resp: &egui::Response, mouse: Option<shape_edit::Pt>) {
        let Some(e) = &self.offset_edit else { return };
        if !matches!(e.stage, Stage::PickSource) || !resp.clicked() {
            return;
        }
        let Some(m) = mouse else { return };
        let tol = 8.0 / self.zoom as f64;
        // prefer the shape whose stroke is under the pointer (topmost first), then one whose area
        // contains it — never an offset ghost (a driven overlay)
        let pickable = |s: &shape_edit::Item| !s.hidden && !s.frozen && !self.is_offset_ghost(s.id);
        let hit = (0..self.doc.shapes.len()).rev().find(|&i| pickable(&self.doc.shapes[i]) && self.doc.shapes[i].hit(m, tol)).or_else(|| (0..self.doc.shapes.len()).rev().find(|&i| pickable(&self.doc.shapes[i]) && self.doc.shapes[i].contains(m))).map(|i| &self.doc.shapes[i]);
        let Some(item) = hit else {
            self.status = t!("Hier ist keine Form – eine geschlossene Form anklicken (Esc bricht ab)");
            return;
        };
        if !Offset::can_offset(item) {
            self.status = t!("Diese Form hat keine Fläche zum Versetzen (offene Linie oder Text)");
            return;
        }
        let source = item.id;
        self.begin_offset_edit_text(source, None, fmt(DEFAULT_DIST));
    }

    /// Open the value field for a new offset on `source` (index `None`) or an existing relation,
    /// with `text` as the starting value (so a variable or formula is kept).
    fn begin_offset_edit_text(&mut self, source: u64, index: Option<usize>, text: String) {
        if let Some(e) = &mut self.offset_edit {
            e.stage = Stage::Typing { source, index };
            e.text = text;
            e.error = None;
            // an existing relation is already linked; a new one starts linked (the common case)
            e.linked = index.is_some() || e.linked;
        } else {
            self.offset_edit = Some(OffsetEdit { stage: Stage::Typing { source, index }, text, linked: true, rect: Rect::NOTHING, error: None });
        }
        self.status = t!("Versatz eingeben (+ außen, − innen) · „Verknüpft“ an = Constraint, aus = freie Kopie · Enter übernimmt");
    }

    /// A long-press on an offset's value opens it to change the distance.
    pub(in crate::app) fn open_offset_label(&mut self, index: usize) {
        let Some(o) = self.doc.cons.offsets.get(index) else { return };
        let (source, text) = (o.source, if o.expr.is_empty() { fmt(o.dist) } else { o.expr.clone() });
        self.toggle_offset_mode_on();
        self.begin_offset_edit_text(source, Some(index), text);
    }

    /// Make sure the O tool is on (used when a label opens it).
    fn toggle_offset_mode_on(&mut self) {
        if self.offset_edit.is_none() {
            self.toggle_offset_mode();
        }
    }

    /// Take the typed value, as the person leaves the field: a number, formula or variables (not
    /// zero). When "linked" is on it commits a constraint (a new relation with a fresh ghost, or a
    /// change to an existing one); when off it drops a plain, independent copy at that offset — a
    /// normal shape with no tie to the source. Returns the reason when it can't be used yet.
    fn take_offset(&mut self) -> Result<(), String> {
        let Some(e) = &self.offset_edit else { return Ok(()) };
        let Stage::Typing { source, index } = e.stage else { return Ok(()) };
        let linked = e.linked;
        let expr = e.text.trim().trim_end_matches('=').trim().to_string();
        let v = shape_edit::calc::eval(&expr, &self.doc.vars_resolved).map_err(|er| crate::lang::calc_message(&er))?;
        if v.abs() < 1e-6 {
            return Err(t!("Der Versatz darf nicht 0 sein"));
        }
        // the source must still exist and still have an area to offset
        let Some(item) = self.doc.shapes.iter().find(|s| s.id == source) else {
            self.offset_edit = None;
            return Err(t!("Die Form gibt es nicht mehr"));
        };
        let Some(outline) = Offset::outline_of(&item.shape, v) else {
            return Err(t!("Dieser Versatz lässt von der Form nichts übrig"));
        };
        let layer = item.layer;
        self.push_undo();
        match (index, linked) {
            // changing an existing constraint
            (Some(i), _) if i < self.doc.cons.offsets.len() => {
                self.doc.cons.offsets[i].dist = v;
                self.doc.cons.offsets[i].expr = expr;
            }
            // linked: a constraint — a driven ghost that follows the source
            (_, true) => {
                let ghost = self.new_id();
                self.doc.cons.offsets.push(Offset { source, ghost, dist: v, expr });
            }
            // unlinked: a plain, free copy at that offset, with nothing tying it to the source
            (_, false) => {
                let mut copy = shape_edit::Item::new(self.new_id(), outline);
                copy.layer = layer;
                self.edit.selection = vec![copy.id];
                self.doc.shapes.push(copy);
                self.offset_edit = None;
                self.sync_offsets();
                self.recompute_all();
                self.status = t!("Freie Kontur im Versatz angelegt (nicht mit der Form verknüpft)");
                return Ok(());
            }
        }
        self.offset_edit = None;
        self.sync_offsets();
        self.status = t!("Versatz gesetzt (Wert gedrückt halten ändert ihn, Rechtsklick löscht)");
        Ok(())
    }

    /// Delete the offset relation `index`: the ghost shape is removed with it.
    pub(in crate::app) fn delete_offset(&mut self, index: usize) {
        if index >= self.doc.cons.offsets.len() {
            return;
        }
        self.push_undo();
        let ghost = self.doc.cons.offsets.remove(index).ghost;
        // take the ghost shape away too — no relation keeps it any longer
        self.doc.shapes.retain(|s| s.id != ghost);
        self.edit.selection.retain(|id| *id != ghost);
        self.sync_offsets();
        self.recompute_all();
        self.status = t!("Versatz gelöscht");
    }

    /// Rebuild every offset ghost from its source and distance; add a ghost shape for a new
    /// relation, drop the ghost (and relation) when the source is gone or the offset collapses.
    /// Runs every frame, so a ghost follows each change of its source. Returns whether the shapes
    /// changed (so toolpaths are redone once a drag ends).
    pub(in crate::app) fn sync_offsets(&mut self) -> bool {
        // relations whose source vanished go, and their ghosts with them
        let gone: Vec<u64> = self.doc.cons.offsets.iter().filter(|o| !self.doc.shapes.iter().any(|s| s.id == o.source)).map(|o| o.ghost).collect();
        if !gone.is_empty() {
            self.doc.cons.offsets.retain(|o| !gone.contains(&o.ghost));
        }
        self.doc.shapes.retain(|s| !gone.contains(&s.id) || self.doc.cons.offsets.iter().any(|o| o.ghost == s.id));
        let mut changed = !gone.is_empty();
        // re-resolve each distance from its formula (a variable may have changed)
        for o in &mut self.doc.cons.offsets {
            if !o.expr.is_empty() {
                if let Ok(v) = shape_edit::calc::eval(&o.expr, &self.doc.vars_resolved) {
                    if (v - o.dist).abs() > 1e-9 && v.abs() >= 1e-6 {
                        o.dist = v;
                        changed = true;
                    }
                }
            }
        }
        // each relation: compute the ghost outline and put it on the ghost item (made if missing)
        let relations = self.doc.cons.offsets.clone();
        let mut drop_relations: Vec<u64> = Vec::new();
        for o in &relations {
            let Some(source) = self.doc.shapes.iter().find(|s| s.id == o.source) else { continue };
            let Some(outline) = Offset::outline_of(&source.shape, o.dist) else {
                // the offset collapses: keep the relation (the person may change it) but no ghost
                self.doc.shapes.retain(|s| s.id != o.ghost);
                drop_relations.push(o.ghost);
                changed = true;
                continue;
            };
            let layer = source.layer;
            match self.doc.shapes.iter_mut().find(|s| s.id == o.ghost) {
                Some(ghost) => {
                    if ghost.shape != outline {
                        ghost.shape = outline;
                        changed = true;
                    }
                    // movable, but driven: not resizable, rebuilt from the source each frame (whether
                    // it is frozen is its layer's business: setting it here too would undo the layer
                    // sync every frame, and so ask for a recalculation every frame)
                    ghost.resizable = false;
                    ghost.fitted = None;
                    ghost.layer = layer;
                }
                None => {
                    let mut ghost = shape_edit::Item::new(o.ghost, outline);
                    ghost.resizable = false;
                    ghost.layer = layer;
                    self.doc.shapes.push(ghost);
                    changed = true;
                }
            }
        }
        // a collapsed offset's relation is kept only if its value can still be edited; here the ghost
        // id is just left without a shape — nothing more to do
        let _ = drop_relations;
        // the ghost shape is updated for display; the command that moved the source (not this)
        // triggers the recompute
        changed
    }

    /// A small floating panel at the ghost (or the source) while the offset is placed or changed: a
    /// value field (+ outside, − inside; numbers, formulas and variables) and — for a new offset —
    /// a "Verknüpft" checkbox (on = a constraint whose driven ghost follows the form, off = a free,
    /// independent copy). Enter or a click away takes it, Esc cancels. No property dialog.
    pub(in crate::app) fn offset_edit_ui(&mut self, ctx: &egui::Context, _painter: &egui::Painter) {
        let id = egui::Id::new("offset_value_field");
        let Some(mut e) = self.offset_edit.take() else {
            ctx.memory_mut(|m| {
                if m.has_focus(id) {
                    m.surrender_focus(id);
                }
            });
            return;
        };
        let Stage::Typing { source, index } = e.stage else {
            self.offset_edit = Some(e);
            return;
        };
        // where: the middle-top of the ghost if there is one, else the source
        let at_world = index
            .and_then(|i| self.doc.cons.offsets.get(i))
            .and_then(|o| self.doc.shapes.iter().find(|s| s.id == o.ghost))
            .or_else(|| self.doc.shapes.iter().find(|s| s.id == source))
            .and_then(|s| s.bounds())
            .map(|(lo, hi)| [(lo[0] + hi[0]) / 2.0, hi[1]]);
        let Some(at_world) = at_world else {
            self.offset_edit = Some(e);
            return;
        };
        let at = self.to_screen(at_world) - egui::vec2(0.0, 24.0);

        let mut commit = false;
        let mut cancel = false;
        let area = egui::Area::new(egui::Id::new("offset_panel")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(crate::theme::panel()).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.label(t!("Versatz"));
                    let field = ui.add(egui::TextEdit::singleline(&mut e.text).id(id).desired_width(70.0).hint_text("+5"));
                    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        commit = true;
                    }
                    // focus the field the first frame it appears, with the text selected to overtype
                    if !ctx.memory(|m| m.has_focus(id)) && e.error.is_none() {
                        field.request_focus();
                    }
                    ui.label("mm");
                });
                // the linking choice, only for a new offset (an existing relation is already linked)
                if index.is_none() {
                    ui.checkbox(&mut e.linked, t!("Verknüpft (folgt der Form)"));
                    let hint = if e.linked { t!("Constraint: der Versatz folgt der Form und lässt sich nicht einzeln verschieben.") } else { t!("Freie Kopie: eine eigenständige Kontur, frei verschiebbar – ohne Bindung an die Form.") };
                    ui.label(egui::RichText::new(hint).small().color(crate::theme::muted()));
                }
                if let Some(why) = &e.error {
                    ui.label(egui::RichText::new(why).small().color(crate::theme::error()));
                }
            });
        });
        let rect = area.response.rect;
        e.rect = rect;
        // a press outside the panel takes the value (like Enter); Esc cancels
        let pressed_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.expand(4.0).contains(p)));
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        } else if pressed_outside {
            commit = true;
        }
        self.offset_edit = Some(e);
        if cancel {
            self.cancel_offset_mode();
        } else if commit {
            if let Err(why) = self.take_offset() {
                if let Some(e) = &mut self.offset_edit {
                    e.error = Some(why.clone());
                }
                self.status = format!("{}: {why}", t!("Eingabe nicht übernommen"));
            }
        }
    }

    /// Swallow a canvas press that lands on the offset panel, so it does not also select a shape
    /// underneath. The panel itself handles typing, the checkbox, and taking the value; a press
    /// outside it commits (there, not here).
    pub(in crate::app) fn accept_offset_on_press(&mut self, ctx: &egui::Context, _canvas: Rect) -> bool {
        let Some(e) = &self.offset_edit else { return false };
        if !matches!(e.stage, Stage::Typing { .. }) {
            return false;
        }
        let at = ctx.input(|i| if i.pointer.primary_pressed() { i.pointer.press_origin() } else { None });
        at.is_some_and(|p| e.rect.expand(4.0).contains(p))
    }

    /// Draw every offset's value label (so it can be long-pressed to change, right-clicked to
    /// delete), and record where each is. Ghost outlines are drawn with the shapes; this only adds
    /// the small distance label by the ghost.
    pub(in crate::app) fn draw_offsets(&mut self, painter: &egui::Painter) {
        self.offset_labels.clear();
        let selection = self.edit.selection.clone();
        let mut labels = Vec::new();
        for (i, o) in self.doc.cons.offsets.iter().enumerate() {
            let Some(ghost) = self.doc.shapes.iter().find(|s| s.id == o.ghost) else { continue };
            // shown when the ghost or its source is selected, or the O tool is on, or dims are shown
            let shown = self.offset_edit.is_some() || self.show_dims || selection.contains(&o.ghost) || selection.contains(&o.source);
            if !shown {
                continue;
            }
            let Some((lo, hi)) = ghost.bounds() else { continue };
            let at = self.to_screen([(lo[0] + hi[0]) / 2.0, hi[1]]) - egui::vec2(0.0, 10.0);
            let sign = if o.dist >= 0.0 { "+" } else { "−" };
            let text = format!("{sign}{} mm", fmt(o.dist.abs()));
            let tone = if selection.contains(&o.ghost) || selection.contains(&o.source) { CONSTRAINT } else { muted() };
            let rect = crate::app::fields::value_label(painter, at, text, tone);
            labels.push((i, rect));
        }
        self.offset_labels = labels;
    }
}
