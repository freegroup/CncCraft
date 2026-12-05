//! The centre of a circular pattern: where it sits (a shape's middle, two guides' crossing, or
//! free) and how it takes the source along when it moves.

use super::*;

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
    pub(super) fn follow_pattern_center(&mut self, group: Guid) {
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
}
