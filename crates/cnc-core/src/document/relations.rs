//! Holding the relations between the shapes.

use super::*;
use shape_edit::{calc, constraints};

/// The distances [`Document::apply_constraints`] had to take out.
#[derive(Default)]
pub struct Dropped {
    /// One of the shapes is gone.
    pub gone: bool,
    /// The two lines are no longer parallel.
    pub not_parallel: bool,
}

impl Document {
    /// The shapes and, last, the references that never move: the material plate and the
    /// construction lines. What constraints look at.
    pub fn with_plate(&self) -> Vec<Item> {
        let mut items = self.shapes.clone();
        // a shape with a pinned point never gives way either
        self.cons.mark_pinned(&mut items);
        items.extend(self.references());
        items
    }

    /// The plate, every construction line and every circular pattern's centre as items. A line reaches well past the plate on
    /// both sides, so it can be picked wherever it is drawn.
    pub fn references(&self) -> Vec<Item> {
        let (w, h) = (self.job.width, self.job.height);
        let mut items = vec![constraints::plate_item(w, h)];
        for g in &self.guides {
            let (a, b) = match g.axis {
                crate::guides::GuideAxis::Vertical => ([g.offset, -h], [g.offset, 2.0 * h]),
                crate::guides::GuideAxis::Horizontal => ([-w, g.offset], [2.0 * w, g.offset]),
            };
            items.push(constraints::guide_item(g.id, a, b));
        }
        // a circular pattern's centre, a point to measure from. It gives way to its distances
        // (and takes the source along, see `apply_constraints`), even one sitting on a shape or
        // guides: a distance pulling at it frees it from them, as a person measuring it means
        for p in &self.patterns {
            if let Some(c) = &p.circular {
                items.push(constraints::point_item(p.group, c.center, false));
            }
        }
        items
    }

    /// Hold every relation: pour the texts, forget relations whose shapes are gone, and move the
    /// shapes until sizes, distances and the others hold. Says which distances had to go.
    pub fn apply_constraints(&mut self) -> Dropped {
        let mut dropped = Dropped::default();
        // texts poured into an outline follow it at once (every frame, so also during a drag)
        self.apply_text_fits();
        // the sides a shape's size constraints hold, for the editor (their handles do nothing)
        let list = &self.cons.distances;
        for it in &mut self.shapes {
            it.locked = shape_edit::constraints::locked_sides(it, list);
        }
        if self.cons.distances.is_empty() && self.cons.aligns.is_empty() && self.cons.on_lines.is_empty() && self.cons.tangents.is_empty() && self.cons.fixes.is_empty() {
            // nothing to solve (a poured text, if any, was already updated above)
            return dropped;
        }
        // level/upright, point-on-line and tangent constraints whose shapes are gone are forgotten
        {
            let shapes = &self.shapes;
            let there = |id: Guid| id == constraints::PLATE || shapes.iter().any(|s| s.id == id);
            self.cons.aligns.retain(|al| there(al.a.shape()) && there(al.b.shape()));
            self.cons.on_lines.retain(|ol| there(ol.point.shape()) && there(ol.line.shape()));
            self.cons.tangents.retain(|tg| there(tg.line.shape()) && there(tg.round));
            self.cons.fixes.retain(|f| there(f.point.shape()));
        }
        let before = self.cons.distances.len();
        let shapes = &self.shapes;
        // a distance may also measure from a construction line
        let guides = &self.guides;
        // … or from a circular pattern's centre
        let centres = &self.patterns;
        let there = |id: Guid| id == constraints::PLATE || shapes.iter().any(|s| s.id == id) || guides.iter().any(|g| g.id == id) || centres.iter().any(|p| p.group == id && p.circular.is_some());
        self.cons.distances.retain(|c| there(c.from.shape()) && there(c.to.shape()));
        if self.cons.distances.len() != before {
            dropped.gone = true;
        }
        // a line↔line distance only holds while the two lines are parallel. When an edit (or an
        // undo/redo) leaves them no longer parallel, the constraint can no longer be measured, so it
        // is dropped. Because `distances` is part of the undo snapshot, a following undo brings the
        // lines back parallel AND restores this constraint (the removal is part of the undo).
        let before_parallel = self.cons.distances.len();
        let items = self.with_plate();
        self.cons.distances.retain(|c| c.measure(&items).is_some());
        if self.cons.distances.len() != before_parallel {
            dropped.not_parallel = true;
        }
        let vars = &self.derived.vars_resolved;
        let value = |e: &str| calc::eval_len(e, vars).ok().filter(|v| *v > 0.0);
        // the plate and the construction lines take part for a moment, as the last items
        let references = self.references();
        let n = self.shapes.len();
        self.shapes.extend(references);
        self.cons.solve(&mut self.shapes, &value);
        // a pattern centre the solver moved: the pattern goes there (its source along), and a
        // centre that sat on a shape or guides is free from then on (the distance holds it)
        let moved: Vec<(Guid, shape_edit::Pt)> = self.shapes[n..]
            .iter()
            .filter(|it| self.patterns.iter().any(|p| p.group == it.id && p.circular.is_some()))
            .filter_map(|it| Some((it.id, constraints::point_of(it, 4)?)))
            .collect();
        self.shapes.truncate(n);
        for (group, at) in moved {
            let was = self.patterns.iter().find(|p| p.group == group).and_then(|p| p.circular.as_ref()).map(|c| c.center);
            if was.is_some_and(|w| (w[0] - at[0]).abs() > 1e-9 || (w[1] - at[1]).abs() > 1e-9) {
                if let Some(c) = self.patterns.iter_mut().find(|p| p.group == group).and_then(|p| p.circular.as_mut()) {
                    c.around = None;
                }
                self.move_pattern_center(group, at);
                self.regenerate_pattern(group);
            }
        }
        dropped
    }
}
