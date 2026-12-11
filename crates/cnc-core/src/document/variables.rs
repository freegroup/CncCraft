//! Variables: their values, and everything in the document that follows them.

use super::*;
use crate::guides::GuideAxis;
use shape_edit::{calc, Editable, VarEvent};

impl Document {
    /// What formulas may use without defining it: the job's size.
    /// The job's size as variables, in the document's unit (formulas are written in it).
    pub fn job_vars(&self) -> [(&'static str, f64); 3] {
        let u = self.unit();
        [(JOB_VARS[0], u.shown(self.job.width)), (JOB_VARS[1], u.shown(self.job.height)), (JOB_VARS[2], u.shown(self.job.thickness))]
    }

    /// The unit the document is shown and typed in, fixed when it was made (#40).
    pub fn unit(&self) -> shape_edit::units::Unit {
        shape_edit::units::Unit::of(self.job.inches)
    }

    /// Work the variables out as they are now, in the document's unit.
    pub fn resolved_now(&self) -> shape_edit::Resolved {
        self.vars.resolve_in(&self.job_vars(), self.unit())
    }

    /// Work the variables out and let everything that uses them follow: `events` says what was
    /// renamed or removed, and gets the changed values added. Returns whether toolpaths are affected.
    pub fn resolve_vars(&mut self, events: &mut Vec<VarEvent>) -> bool {
        // 1. structure: users follow a rename, bindings to a deleted variable are released
        let mut users_changed = false;
        for event in events.iter() {
            match event {
                VarEvent::Renamed { from, to } => {
                    self.vars.rename_users(from, to);
                    for tp in &mut self.toolpaths {
                        users_changed |= tp.rename_variable(from, to);
                    }
                    for c in &mut self.cons.distances {
                        if calc::names_in(&c.expr).iter().any(|n| n == from) {
                            c.expr = calc::rename_in(&c.expr, from, to);
                            users_changed = true;
                        }
                    }
                    for item in &mut self.shapes {
                        users_changed |= item.rename_variable(from, to);
                    }
                    for g in &mut self.guides {
                        users_changed |= g.rename_variable(from, to);
                    }
                    for o in &mut self.cons.offsets {
                        if calc::names_in(&o.expr).iter().any(|n| n == from) {
                            o.expr = calc::rename_in(&o.expr, from, to);
                            users_changed = true;
                        }
                    }
                    for p in &mut self.patterns {
                        users_changed |= p.rename_variable(from, to);
                    }
                }
                VarEvent::Removed(name) => {
                    users_changed |= self.release_bindings(name, &|_| true);
                    // a distance that used the variable is released: the shapes stay where they are
                    let before = self.cons.distances.len();
                    self.cons.distances.retain(|c| !calc::names_in(&c.expr).iter().any(|n| n == name));
                    users_changed |= self.cons.distances.len() != before;
                    // a construction line that used it stays where it is, as a plain number
                    for g in &mut self.guides {
                        users_changed |= g.release_variable(name);
                    }
                    // a pattern keeps its counts and distances; the old values are still resolved here
                    for p in &mut self.patterns {
                        users_changed |= p.release_variable(name, &self.derived.vars_resolved);
                    }
                }
                VarEvent::Added(_) | VarEvent::ValueChanged(_) => {}
            }
        }
        // 2. values: work them out and tell what changed
        let before = std::mem::take(&mut self.derived.vars_resolved);
        self.derived.vars_resolved = self.resolved_now();
        events.extend(self.derived.vars_resolved.changes_since(&before).into_iter().map(VarEvent::ValueChanged));
        // 3. a new value reaches the shapes bound to it and the toolpaths made from them
        let value_changed = events.iter().any(|e| matches!(e, VarEvent::ValueChanged(_)));
        let bound_changed = (value_changed || users_changed) && self.apply_bindings();
        // what plugins draw from formulas is drawn again
        let generated_changed = self.sync_generated();
        // construction lines given as formulas follow, and drag their attached shapes along
        let guides_moved = self.resolve_guides();
        // depths of toolpaths that are formulas ("platte_d/2") follow the variables and the job
        let mut depth_changed = false;
        for tp in &mut self.toolpaths {
            depth_changed |= tp.resolve_depths(&self.derived.vars_resolved);
        }
        let needs_initial = self.toolpaths.iter().any(|tp| tp.moves.is_empty() && !tp.shape_ids.is_empty());
        // a changed variable may resize a pattern source or change a pattern's count/distance
        // (both can be formulas), so rebuild the children before recomputing toolpaths
        let patterns_changed = (bound_changed || generated_changed || value_changed || guides_moved) && !self.patterns.is_empty() && self.sync_patterns();
        bound_changed || generated_changed || depth_changed || needs_initial || guides_moved || patterns_changed
    }

    /// The bindings to the variable `name` of the shapes `of` picks become the plain numbers they
    /// gave: their sizes, corner radii and plugin values, the offsets made from them and the depths
    /// of the toolpaths that cut them. Returns whether anything changed.
    fn release_bindings(&mut self, name: &str, of: &dyn Fn(Guid) -> bool) -> bool {
        let mut changed = false;
        for item in self.shapes.iter_mut().filter(|s| of(s.id)) {
            changed |= item.release_variable(name);
        }
        // an offset keeps its distance, as a plain number
        for o in self.cons.offsets.iter_mut().filter(|o| of(o.source)) {
            if calc::names_in(&o.expr).iter().any(|n| n == name) {
                o.expr.clear();
                changed = true;
            }
        }
        for tp in self.toolpaths.iter_mut().filter(|tp| tp.shape_ids.iter().any(|id| of(*id))) {
            tp.release_variable(name);
        }
        changed
    }

    /// The shapes `ids` were just pasted, with the relations and toolpaths that came along, from
    /// where the variables had the values `copied`. Every formula this document can work out stays
    /// and follows its variables here; every other one becomes the number it gave where it was
    /// copied, so nothing is left bound to a variable this document doesn't have.
    pub fn settle_pasted(&mut self, ids: &[Guid], copied: &Resolved) {
        let missing: Vec<String> = copied.names().into_iter().filter(|n| self.derived.vars_resolved.value(n).is_err()).collect();
        let of = |id: Guid| ids.contains(&id);
        for name in &missing {
            self.release_bindings(name, &of);
            // a distance holds its value in the formula alone: it becomes the number it gave there
            for c in self.cons.distances.iter_mut().filter(|c| of(c.from.shape()) || of(c.to.shape())) {
                if calc::names_in(&c.expr).iter().any(|n| n == name) {
                    if let Ok(v) = calc::eval(&c.expr, copied) {
                        c.expr = crate::pattern::plain_number(v);
                    }
                }
            }
        }
        // WHY: a variable this document has may have another value here; the pasted shapes take it
        // now, not only once a variable changes (depths and plugin shapes follow in resolve_vars)
        self.apply_bindings();
    }

    /// Set every bound size from its formula. Returns whether any shape changed.
    pub fn apply_bindings(&mut self) -> bool {
        let mut changed = false;
        for item in &mut self.shapes {
            // corner radii typed as formulas follow the variables too
            changed |= item.resolve_corners(&self.derived.vars_resolved);
            for (dim, expr) in item.bound.clone() {
                let Ok(value) = calc::eval_len(&expr, &self.derived.vars_resolved) else { continue };
                let next = item.shape.with_dimension_anchored(dim, value);
                if next != item.shape {
                    item.shape = next;
                    changed = true;
                }
            }
        }
        changed
    }

    /// Lines given as formulas follow their variables (and the job's size): each is worked out
    /// again and moved there, its attached shapes with it. Returns whether any line moved.
    pub fn resolve_guides(&mut self) -> bool {
        let wanted: Vec<(crate::guides::GuideId, f64)> = self
            .guides
            .iter()
            .filter_map(|g| g.expr.as_ref().and_then(|e| shape_edit::calc::eval_len(e, &self.derived.vars_resolved).ok()).map(|v| (g.id, v)))
            .filter(|(id, v)| self.guides.iter().any(|g| g.id == *id && (g.offset - v).abs() > 1e-9))
            .collect();
        for (id, v) in &wanted {
            self.apply_guide_move(*id, *v);
        }
        !wanted.is_empty()
    }

    /// Move a guide without an undo step: used when variables or the job size change, so the whole
    /// recompute is one action. Its attached shapes move with it.
    pub fn apply_guide_move(&mut self, id: crate::guides::GuideId, offset: f64) {
        let Some(g) = self.guides.iter().find(|g| g.id == id) else { return };
        let (axis, old, attached) = (g.axis, g.offset, g.attached.clone());
        let delta = offset - old;
        if delta == 0.0 {
            return;
        }
        let (dx, dy) = if axis == GuideAxis::Vertical { (delta, 0.0) } else { (0.0, delta) };
        // WHY: a circular pattern whose centre sits on this line takes its source along by the
        // centre (see `move_pattern_center`); moved here as an attached shape too it would go
        // twice as far and the radius would change instead of the pattern moving
        let by_centre: Vec<Guid> = self
            .patterns
            .iter()
            .filter(|p| p.circular.as_ref().is_some_and(|c| matches!(c.around, Some(crate::pattern::CenterOn::Guides(v, h)) if v == id || h == id)))
            .map(|p| p.source)
            .collect();
        for a in attached.iter().filter(|a| !by_centre.contains(&a.shape)) {
            if let Some(item) = self.shapes.iter_mut().find(|s| s.id == a.shape) {
                *item = item.translated(dx, dy);
            }
        }
        if let Some(g) = self.guides.iter_mut().find(|g| g.id == id) {
            g.offset = offset;
        }
        // an attached shape that is a pattern source takes its children along
        self.sync_patterns();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::Pattern;

    /// A document in `inches` (or mm) with a 19.05 mm board, a rectangle sized "3/4" by
    /// "platte_d / 2", a grid pattern of it 1 apart and a toolpath cutting "1/8" deep, worked out.
    fn sized_by_formulas(inches: bool) -> Document {
        use shape_edit::{Dim, Item, Rect};
        let mut doc = Document::default();
        doc.job.inches = inches;
        doc.job.thickness = 19.05;
        let (source, group) = (Guid::new(), Guid::new());
        let mut rect = Item::new(source, Rect::new([0.0, 0.0], 20.0, 10.0));
        rect.bound = vec![(Dim::Width, "3/4".into()), (Dim::Height, "platte_d / 2".into())];
        rect.groups.push(group);
        doc.shapes.push(rect);
        doc.patterns.push(Pattern { source, group, cols: "2".into(), rows: "1".into(), dist_x: "1".into(), dist_y: "1".into(), circular: None });
        let mut tp = crate::toolpath::default_toolpath("profile", &crate::tools::ToolLibrary::load(), &doc.job, vec![source]);
        tp.cut_expr = Some("1/8".into());
        doc.toolpaths.push(tp);
        doc.resolve_vars(&mut vec![]);
        doc
    }

    fn size(doc: &Document) -> (f64, f64) {
        let dims = doc.shapes[0].shape.dimensions();
        let of = |d: shape_edit::Dim| dims.iter().find(|(k, _)| *k == d).map(|(_, v)| *v).unwrap();
        (of(shape_edit::Dim::Width), of(shape_edit::Dim::Height))
    }

    #[test]
    fn formulas_are_written_in_the_documents_unit_and_kept_in_mm() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let inch = sized_by_formulas(true);
        let (w, h) = size(&inch);
        assert!(close(w, 19.05) && close(h, 9.525), "3/4 in and half the board: {w} × {h}");
        assert!(close(inch.patterns[0].resolved(&inch.derived.vars_resolved).unwrap().2, 25.4), "1 in apart");
        assert!(close(inch.toolpaths[0].cut_depth, 3.175), "1/8 in deep: {}", inch.toolpaths[0].cut_depth);
        let mm = sized_by_formulas(false);
        let (w, h) = size(&mm);
        assert!(close(w, 0.75) && close(h, 9.525), "3/4 mm, and half the board all the same: {w} × {h}");
        assert!(close(mm.patterns[0].resolved(&mm.derived.vars_resolved).unwrap().2, 1.0));
        assert!(close(mm.toolpaths[0].cut_depth, 0.125));
    }

    #[test]
    fn a_count_is_no_length_and_is_not_converted() {
        let mut doc = sized_by_formulas(true);
        doc.patterns[0].cols = "platte_d / 0.25".into();
        assert_eq!(doc.patterns[0].resolved(&doc.derived.vars_resolved).unwrap().0, 3, "0.75 in / 0.25 = 3 pieces");
    }

    #[test]
    fn a_wrong_length_says_its_value_in_the_documents_unit() {
        let mut doc = sized_by_formulas(true);
        doc.toolpaths[0].cut_expr = Some("platte_d - 1".into());
        shape_edit::units::set(doc.unit());
        let issues = doc.issues();
        shape_edit::units::set(shape_edit::units::Unit::Mm);
        assert!(issues.iter().any(|i| i.text.contains("-0.25 in")), "{issues:?}");
    }

    #[test]
    fn offsets_and_patterns_follow_a_renamed_variable_and_keep_their_values_when_it_is_removed() {
        let mut doc = Document::default();
        doc.vars.set("abstand", "12.5");
        doc.resolve_vars(&mut vec![]);
        let (source, group) = (Guid::new(), Guid::new());
        let mut rect = shape_edit::Item::new(source, shape_edit::Rect::new([0.0, 0.0], 20.0, 10.0));
        rect.groups.push(group);
        doc.shapes.push(rect);
        doc.cons.offsets.push(shape_edit::Offset { source, ghost: Guid::new(), dist: 25.0, expr: "abstand*2".into() });
        doc.patterns.push(Pattern { source, group, cols: "3".into(), rows: "2".into(), dist_x: "abstand".into(), dist_y: "abstand + 1".into(), circular: None });
        // renamed: the formulas use the new name
        doc.vars = Default::default();
        doc.vars.set("a", "12.5");
        doc.resolve_vars(&mut vec![VarEvent::Renamed { from: "abstand".into(), to: "a".into() }]);
        assert_eq!(doc.cons.offsets[0].expr, "a*2");
        assert_eq!((doc.patterns[0].dist_x.as_str(), doc.patterns[0].dist_y.as_str()), ("a", "a + 1"));
        // removed: each keeps the value it had, as a plain number
        doc.vars = Default::default();
        doc.resolve_vars(&mut vec![VarEvent::Removed("a".into())]);
        assert_eq!((doc.cons.offsets[0].expr.as_str(), doc.cons.offsets[0].dist), ("", 25.0));
        assert_eq!((doc.patterns[0].dist_x.as_str(), doc.patterns[0].dist_y.as_str(), doc.patterns[0].cols.as_str()), ("12.5", "13.5", "3"));
    }

    #[test]
    fn pasted_into_another_document_a_formula_it_knows_follows_its_variables_the_others_become_numbers() {
        use shape_edit::{Anchor, Axis, Dim, Distance, Item, Rect};
        // where it was copied: breite 40, tiefe 5
        let mut there = Document::default();
        there.vars.set("breite", "40");
        there.vars.set("tiefe", "5");
        there.resolve_vars(&mut vec![]);
        // here only breite is known, and it is 60
        let mut doc = Document::default();
        doc.vars.set("breite", "60");
        doc.resolve_vars(&mut vec![]);

        let (a, b) = (Guid::new(), Guid::new());
        let mut rect = Item::new(a, Rect::new([0.0, 0.0], 40.0, 10.0));
        rect.bound = vec![(Dim::Width, "breite".into()), (Dim::Height, "tiefe*2".into())];
        doc.shapes.push(rect);
        doc.shapes.push(Item::new(b, Rect::new([50.0, 0.0], 10.0, 10.0)));
        doc.cons.distances.push(Distance { from: Anchor::Point(a, 0), to: Anchor::Point(b, 0), axis: Axis::Horizontal, expr: "tiefe + 1".into(), place: [0.0, 0.0], offset: None });
        doc.cons.offsets.push(shape_edit::Offset { source: a, ghost: Guid::new(), dist: 5.0, expr: "tiefe".into() });
        let mut tp = crate::toolpath::default_toolpath("profile", &crate::tools::ToolLibrary::load(), &doc.job, vec![a]);
        (tp.cut_expr, tp.cut_depth) = (Some("tiefe".into()), 5.0);
        doc.toolpaths.push(tp);

        doc.settle_pasted(&[a, b], &there.derived.vars_resolved);

        let rect = &doc.shapes[0];
        assert_eq!(rect.bound, vec![(Dim::Width, "breite".to_string())], "no binding to a variable that isn't here");
        assert_eq!(rect.shape.dimensions(), vec![(Dim::Width, 60.0), (Dim::Height, 10.0)], "breite is this document's, the height stays what it was");
        assert_eq!(doc.cons.distances[0].expr, "6", "the distance keeps the value it had");
        assert_eq!((doc.cons.offsets[0].expr.as_str(), doc.cons.offsets[0].dist), ("", 5.0));
        assert_eq!((doc.toolpaths[0].cut_expr.as_deref(), doc.toolpaths[0].cut_depth), (None, 5.0));
    }
}
