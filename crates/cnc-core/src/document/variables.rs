//! Variables: their values, and everything in the document that follows them.

use super::*;
use crate::guides::GuideAxis;
use shape_edit::{calc, Editable, VarEvent};

impl Document {
    /// What formulas may use without defining it: the job's size.
    pub fn job_vars(&self) -> [(&'static str, f64); 3] {
        [(JOB_VARS[0], self.job.width), (JOB_VARS[1], self.job.height), (JOB_VARS[2], self.job.thickness)]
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
                    for tp in &mut self.toolpaths {
                        tp.release_variable(name);
                    }
                    // a distance that used the variable is released: the shapes stay where they are
                    let before = self.cons.distances.len();
                    self.cons.distances.retain(|c| !calc::names_in(&c.expr).iter().any(|n| n == name));
                    users_changed |= self.cons.distances.len() != before;
                    for item in &mut self.shapes {
                        users_changed |= item.release_variable(name);
                    }
                    // a construction line that used it stays where it is, as a plain number
                    for g in &mut self.guides {
                        users_changed |= g.release_variable(name);
                    }
                    // an offset keeps its distance, as a plain number
                    for o in &mut self.cons.offsets {
                        if calc::names_in(&o.expr).iter().any(|n| n == name) {
                            o.expr.clear();
                            users_changed = true;
                        }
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
        self.derived.vars_resolved = self.vars.resolve(&self.job_vars());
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

    /// Set every bound size from its formula. Returns whether any shape changed.
    pub fn apply_bindings(&mut self) -> bool {
        let mut changed = false;
        for item in &mut self.shapes {
            // corner radii typed as formulas follow the variables too
            changed |= item.resolve_corners(&self.derived.vars_resolved);
            for (dim, expr) in item.bound.clone() {
                let Ok(value) = calc::eval(&expr, &self.derived.vars_resolved) else { continue };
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
            .filter_map(|g| g.expr.as_ref().and_then(|e| shape_edit::calc::eval(e, &self.derived.vars_resolved).ok()).map(|v| (g.id, v)))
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
}
