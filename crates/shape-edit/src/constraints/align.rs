use super::*;

/// Which way a line is kept: level, or upright.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Orient {
    Horizontal,
    Vertical,
}

impl Orient {
    /// The way of the better fit: level when the two ends are further apart sideways than up.
    pub fn best_for(a: Pt, b: Pt) -> Orient {
        if (b[1] - a[1]).abs() <= (b[0] - a[0]).abs() {
            Orient::Horizontal
        } else {
            Orient::Vertical
        }
    }

    /// The direction in which the two ends must not differ: up for a level line, sideways for an
    /// upright one.
    pub(super) fn across(self) -> Pt {
        match self {
            Orient::Horizontal => [0.0, 1.0],
            Orient::Vertical => [1.0, 0.0],
        }
    }
}

/// "These two points lie level" or "upright": the line between them (a side of a shape, a segment
/// of a vector, or any two points) keeps that way. The first point is the reference; between two
/// shapes the shape of the second point moves (translated, solved together with the distances),
/// on a vector the second node moves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Align {
    pub a: Anchor,
    pub b: Anchor,
    pub orient: Orient,
}

impl Align {
    /// A constraint for the line between two points, kept the way that fits better.
    pub fn between(items: &[Item], a: Anchor, b: Anchor) -> Option<Align> {
        let (Anchor::Point(ia, i), Anchor::Point(ib, j)) = (a, b) else { return None };
        let (pa, pb) = (point_of(find(items, ia)?, i)?, point_of(find(items, ib)?, j)?);
        Some(Align { a, b, orient: Orient::best_for(pa, pb) })
    }

    /// A constraint for a line (a side or a segment): between its two end points.
    pub fn along(items: &[Item], edge: Anchor) -> Option<Align> {
        let probe = length_of(items, edge, [0.0, 0.0])?;
        Align::between(items, probe.from, probe.to)
    }

    /// Where the two points are now.
    pub fn ends(&self, items: &[Item]) -> Option<(Pt, Pt)> {
        let (Anchor::Point(ia, i), Anchor::Point(ib, j)) = (self.a, self.b) else { return None };
        Some((point_of(find(items, ia)?, i)?, point_of(find(items, ib)?, j)?))
    }

    /// How far the points are from lying the right way (0 when they do), in mm.
    pub fn error(&self, items: &[Item]) -> Option<f64> {
        let (pa, pb) = self.ends(items)?;
        let w = self.orient.across();
        Some(((pb[0] - pa[0]) * w[0] + (pb[1] - pa[1]) * w[1]).abs())
    }

    /// Both points exist and the pair makes sense, or why it doesn't (for a message).
    pub fn check(&self, items: &[Item]) -> Result<(), String> {
        if self.ends(items).is_none() {
            return Err("Eine der Formen gibt es nicht mehr".into());
        }
        if self.a == self.b {
            return Err("Zwei verschiedene Punkte wählen".into());
        }
        if self.b.shape() == PLATE {
            return Err("Die Platte bleibt, wo sie ist: zuerst die Form, dann die Platte wählen".into());
        }
        if self.a.shape() == self.b.shape() {
            // on one shape only the nodes of a vector can move by themselves; anything else must
            // already lie that way (the sides of a rectangle always do)
            let (Anchor::Point(_, i), Anchor::Point(_, j)) = (self.a, self.b) else { return Err("Nur Punkte".into()) };
            let nodes = i >= 5 && j >= 5 && find(items, self.a.shape()).is_some_and(|it| it.nodes().is_some());
            if !nodes && self.error(items).is_some_and(|e| e > 1e-6) {
                return Err("Auf derselben Form geht das nur an den Knoten eines Vektors; diese Linie liegt nicht so".into());
            }
        }
        Ok(())
    }

    /// On one vector: the second node moves until the points lie the right way. Returns whether
    /// anything changed. (Between two shapes the solver does it, see [`solve_all_with`].)
    pub fn apply_nodes(&self, items: &mut [Item]) -> bool {
        if self.a.shape() != self.b.shape() || self.check(items).is_err() {
            return false;
        }
        let (Anchor::Point(id, i), Anchor::Point(_, j)) = (self.a, self.b) else { return false };
        if i < 5 || j < 5 {
            return false;
        }
        let Some((pa, pb)) = self.ends(items) else { return false };
        let w = self.orient.across();
        let off = (pb[0] - pa[0]) * w[0] + (pb[1] - pa[1]) * w[1];
        if off.abs() < 1e-9 {
            return false;
        }
        let moved = [pb[0] - w[0] * off, pb[1] - w[1] * off];
        let Some(item) = items.iter_mut().find(|it| it.id == id) else { return false };
        *item = item.with_node(j - 5, moved);
        true
    }
}
