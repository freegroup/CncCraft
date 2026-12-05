use super::*;

/// "This point stays where it is" (Fusion's **Fix**): a corner, the centre or a node of a shape is
/// pinned to the place `at`. Nothing moves it: a drag, a resize or another constraint that would
/// carry it away is undone by moving the shape back, and the solver treats the shape as a
/// reference that the other end of a relation gives way to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub point: Anchor,
    pub at: Pt,
}

impl Fix {
    /// A fix of `point` where it is now; `None` when it is no point or not there.
    pub fn here(items: &[Item], point: Anchor) -> Option<Fix> {
        let Anchor::Point(id, k) = point else { return None };
        Some(Fix { point, at: point_of(find(items, id)?, k)? })
    }

    /// Where the point is now.
    pub fn now(&self, items: &[Item]) -> Option<Pt> {
        let Anchor::Point(id, k) = self.point else { return None };
        point_of(find(items, id)?, k)
    }

    /// Put the point back where it is pinned: the whole shape moves back by what the point moved,
    /// so a pinned shape keeps its place and its form. Returns whether it had moved.
    pub fn hold(&self, items: &mut [Item]) -> bool {
        let Some(p) = self.now(items) else { return false };
        let (dx, dy) = (self.at[0] - p[0], self.at[1] - p[1]);
        if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
            return false;
        }
        let Some(it) = items.iter_mut().find(|it| it.id == self.point.shape()) else { return false };
        *it = it.translated(dx, dy);
        true
    }
}
