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
    /// The shapes and, last, the material plate: what constraints look at.
    pub fn with_plate(&self) -> Vec<Item> {
        let mut items = self.shapes.clone();
        items.push(constraints::plate_item(self.job.width, self.job.height));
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
        if self.cons.distances.is_empty() && self.cons.aligns.is_empty() && self.cons.on_lines.is_empty() && self.cons.tangents.is_empty() {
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
        }
        let before = self.cons.distances.len();
        let shapes = &self.shapes;
        let there = |id: Guid| id == constraints::PLATE || shapes.iter().any(|s| s.id == id);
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
        let value = |e: &str| calc::eval(e, vars).ok().filter(|v| *v > 0.0);
        // the plate takes part for a moment, as the last item
        self.shapes.push(constraints::plate_item(self.job.width, self.job.height));
        self.cons.solve(&mut self.shapes, &value);
        self.shapes.pop();
        dropped
    }
}
