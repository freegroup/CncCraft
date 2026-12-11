//! Offset outlines: ghost shapes that follow their source at a distance.

use super::*;

impl Document {
    /// The offset relation whose ghost is shape `id`, if any (so a ghost is left out of copy/save
    /// and drawn as a ghost).
    pub fn offset_of_ghost(&self, id: Guid) -> Option<&Offset> {
        self.cons.offsets.iter().find(|o| o.ghost == id)
    }

    /// Whether shape `id` is an offset ghost (a driven, frozen child).
    pub fn is_offset_ghost(&self, id: Guid) -> bool {
        self.offset_of_ghost(id).is_some()
    }

    /// Rebuild every offset ghost from its source and distance; add a ghost shape for a new
    /// relation, drop the ghost (and relation) when the source is gone or the offset collapses.
    /// Runs every frame, so a ghost follows each change of its source. Returns whether the shapes
    /// changed (so toolpaths are redone once a drag ends).
    pub fn sync_offsets(&mut self) -> bool {
        // relations whose source vanished go, and their ghosts with them
        let gone: Vec<Guid> = self.cons.offsets.iter().filter(|o| !self.shapes.iter().any(|s| s.id == o.source)).map(|o| o.ghost).collect();
        if !gone.is_empty() {
            self.cons.offsets.retain(|o| !gone.contains(&o.ghost));
        }
        self.shapes.retain(|s| !gone.contains(&s.id) || self.cons.offsets.iter().any(|o| o.ghost == s.id));
        let mut changed = !gone.is_empty();
        // re-resolve each distance from its formula (a variable may have changed)
        for o in &mut self.cons.offsets {
            if !o.expr.is_empty() {
                if let Ok(v) = shape_edit::calc::eval_len(&o.expr, &self.derived.vars_resolved) {
                    if (v - o.dist).abs() > 1e-9 && v.abs() >= 1e-6 {
                        o.dist = v;
                        changed = true;
                    }
                }
            }
        }
        // each relation: compute the ghost outline and put it on the ghost item (made if missing)
        let relations = self.cons.offsets.clone();
        let mut drop_relations: Vec<Guid> = Vec::new();
        for o in &relations {
            let Some(source) = self.shapes.iter().find(|s| s.id == o.source) else { continue };
            let Some(outline) = Offset::outline_of(&source.shape, o.dist) else {
                // the offset collapses: keep the relation (the person may change it) but no ghost
                self.shapes.retain(|s| s.id != o.ghost);
                drop_relations.push(o.ghost);
                changed = true;
                continue;
            };
            let layer = source.layer;
            match self.shapes.iter_mut().find(|s| s.id == o.ghost) {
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
                    self.shapes.push(ghost);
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
}
