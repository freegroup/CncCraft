//! The copies of a pattern: rebuilt from their source, which a toolpath cuts with all of them.

use super::*;
use shape_edit::Editable;

impl Document {
    /// Where a pattern centre sitting on `on` is now: the middle of the shape (its own centre
    /// mark, else the middle of its box), or the crossing of the two guides; `None` once it is gone.
    pub fn center_at(&self, on: crate::pattern::CenterOn) -> Option<shape_edit::Pt> {
        match on {
            crate::pattern::CenterOn::Shape(id) => {
                let s = self.shapes.iter().find(|s| s.id == id)?;
                s.centre_point().or_else(|| s.bounds().map(|(lo, hi)| [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]))
            }
            crate::pattern::CenterOn::Guides(v, h) => {
                let x = self.guides.iter().find(|g| g.id == v && g.axis == crate::guides::GuideAxis::Vertical)?.offset;
                let y = self.guides.iter().find(|g| g.id == h && g.axis == crate::guides::GuideAxis::Horizontal)?.offset;
                Some([x, y])
            }
        }
    }

    /// A circular pattern whose centre sits on a shape or on two guides takes the centre from
    /// where they are now (and the source along, see [`Self::move_pattern_center`]); once they are
    /// gone the centre stays where it last was.
    fn follow_pattern_center(&mut self, group: Guid) {
        let Some(around) = self.patterns.iter().find(|p| p.group == group).and_then(|p| p.circular.as_ref()?.around) else { return };
        match self.center_at(around) {
            Some(at) => self.move_pattern_center(group, at),
            None => {
                if let Some(c) = self.patterns.iter_mut().find(|p| p.group == group).and_then(|p| p.circular.as_mut()) {
                    c.around = None;
                }
            }
        }
    }

    /// Put the centre of the circular pattern `group` at `to`. The source goes along by as much,
    /// so the radius stays and the whole pattern moves; moving the source alone is what changes
    /// the radius.
    pub fn move_pattern_center(&mut self, group: Guid, to: shape_edit::Pt) {
        let Some(p) = self.patterns.iter_mut().find(|p| p.group == group) else { return };
        let source = p.source;
        let Some(c) = p.circular.as_mut() else { return };
        let (dx, dy) = (to[0] - c.center[0], to[1] - c.center[1]);
        c.center = to;
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        if let Some(src) = self.shapes.iter_mut().find(|s| s.id == source) {
            *src = src.translated(dx, dy);
        }
    }

    /// Which pattern a shape is a child of (not the source), if any.
    pub fn pattern_of_child(&self, id: Guid) -> Option<&Pattern> {
        let item = self.shapes.iter().find(|s| s.id == id)?;
        self.patterns.iter().find(|p| p.source != id && item.groups.contains(&p.group))
    }

    /// The ids of every pattern child (a group member that is not the source). Pattern children are
    /// passive ghosts: frozen so only the source is picked, selected and shows edit handles.
    pub fn pattern_child_ids(&self) -> std::collections::HashSet<Guid> {
        self.patterns
            .iter()
            .flat_map(|p| self.shapes.iter().filter(move |s| s.id != p.source && s.groups.contains(&p.group)).map(|s| s.id))
            .collect()
    }

    /// Rebuild the children of the pattern with group `group` so each is the current source shape,
    /// translated to its cell. Children behave like references to the source: on every rebuild they
    /// take the source's shape afresh (its type, size and nodes), so changing the source changes
    /// every child. Child ids are kept across a rebuild as long as the cell still exists, so their
    /// toolpath bindings and selection survive a source edit; cells added by a larger count get new
    /// ids, cells removed by a smaller count drop out. Assumes the caller wraps this in an undo
    /// step. Does not recompute toolpaths.
    pub fn regenerate_pattern(&mut self, group: Guid) {
        self.follow_pattern_center(group);
        let Some(pattern) = self.patterns.iter().find(|p| p.group == group).cloned() else { return };
        let Some(places) = pattern.placements(&self.derived.vars_resolved) else { return };
        if places.len() >= MAX_CELLS {
            return; // a variable change blew the pattern up past the cap: leave the children as they were
        }
        let Some(src) = self.shapes.iter().find(|s| s.id == pattern.source).cloned() else { return };
        // the ids of the current children, in reading order, to reuse cell by cell
        let mut free: std::collections::VecDeque<Guid> = self.shapes.iter().filter(|s| s.groups.contains(&group) && s.id != pattern.source).map(|s| s.id).collect();
        // drop the current children; we add them back (reusing ids) so positions stay in order
        self.shapes.retain(|s| !(s.groups.contains(&group) && s.id != pattern.source));
        for place in places {
            {
                let id = free.pop_front().unwrap_or_else(|| Guid::new());
                let mut child = place.apply(&src);
                child.id = id;
                child.source = None; // a child is not an imported shape
                child.bound.clear(); // its size is the source's, not its own binding
                child.dim_offsets.clear();
                if !child.groups.contains(&group) {
                    child.groups.push(group);
                }
                self.shapes.push(child);
            }
        }
        // any ids left over (the count shrank) belonged to cells that no longer exist; their
        // toolpaths fall away with them on the next recompute
        let _ = free;
    }

    /// A copy of `tp` whose `shape_ids` also list the pattern children of each source it cuts, so
    /// one toolpath covers the whole grid when its moves are worked out.
    pub fn with_pattern_children(&self, mut tp: Toolpath) -> Toolpath {
        // a copy of a pattern is cut at the same outlines as its source
        let copied = tp.parts.iter().flat_map(|p| {
            let ids = Self::toolpath_ids_with_children(&[p.shape], &self.patterns, &self.shapes);
            ids.into_iter().skip(1).map(|shape| crate::toolpath::Part { shape, outline: p.outline.clone() })
        });
        tp.parts = tp.parts.iter().cloned().chain(copied).collect();
        tp.shape_ids = Self::toolpath_ids_with_children(&tp.shape_ids, &self.patterns, &self.shapes);
        tp
    }

    /// The shapes without any pattern children, for saving: children are references to their
    /// source, so they are not stored but rebuilt from the source and the pattern on load.
    pub fn shapes_without_pattern_children(&self) -> Vec<Item> {
        // offset ghosts are left out too: they are rebuilt from their relation on load (sync_offsets)
        self.shapes.iter().filter(|s| self.pattern_of_child(s.id).is_none() && !self.is_offset_ghost(s.id)).cloned().collect()
    }

    /// `ids` with every pattern source's children added (no duplicates). A free function so it can
    /// run on the background compute thread, which has only the patterns and shapes, not the App.
    pub fn toolpath_ids_with_children(ids: &[Guid], patterns: &[Pattern], shapes: &[Item]) -> Vec<Guid> {
        let mut out = ids.to_vec();
        for &id in ids {
            if let Some(p) = patterns.iter().find(|p| p.source == id) {
                for s in shapes.iter().filter(|s| s.id != id && s.groups.contains(&p.group)) {
                    if !out.contains(&s.id) {
                        out.push(s.id);
                    }
                }
            }
        }
        out
    }

    /// When the source of a pattern has moved or changed, rebuild every pattern whose source still
    /// exists; patterns whose source is gone are dropped (with their children). Call after a shape
    /// edit. Returns whether anything changed.
    pub fn sync_patterns(&mut self) -> bool {
        let groups: Vec<Guid> = self.patterns.iter().map(|p| p.group).collect();
        // drop patterns whose source vanished, and their children
        let gone: Vec<Guid> = self.patterns.iter().filter(|p| !self.shapes.iter().any(|s| s.id == p.source)).map(|p| p.group).collect();
        if !gone.is_empty() {
            self.shapes.retain(|s| !s.groups.iter().any(|g| gone.contains(g)));
            self.patterns.retain(|p| !gone.contains(&p.group));
        }
        let before = self.shapes.clone();
        for g in groups {
            if self.patterns.iter().any(|p| p.group == g) {
                self.regenerate_pattern(g);
            }
        }
        self.shapes != before || !gone.is_empty()
    }

    /// Rebuild the patterns whose copies are not what their source and settings ask for.
    pub fn sync_stale_patterns(&mut self) {
        let stale: Vec<Guid> = self.patterns.iter().filter(|p| self.pattern_is_stale(p)).map(|p| p.group).collect();
        for group in stale {
            self.regenerate_pattern(group);
        }
    }

    fn pattern_is_stale(&self, pattern: &Pattern) -> bool {
        // a circle whose centre shape has moved is stale whatever its copies look like
        if pattern.circular.as_ref().is_some_and(|c| c.around.and_then(|on| self.center_at(on)).is_some_and(|at| at != c.center)) {
            return true;
        }
        let Some(places) = pattern.placements(&self.derived.vars_resolved) else { return false };
        let Some(src) = self.shapes.iter().find(|s| s.id == pattern.source) else { return false };
        // too large: regenerating leaves the copies as they are
        if places.len() >= MAX_CELLS {
            return false;
        }
        let mut copies = self.shapes.iter().filter(|s| s.id != pattern.source && s.groups.contains(&pattern.group));
        for place in places {
            let wanted = place.apply(&src);
            if copies.next().is_none_or(|copy| copy.shape != wanted.shape) {
                return true;
            }
        }
        copies.next().is_some()
    }
}
