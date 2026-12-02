use crate::Guid;
use super::*;

/// "This point lies on this line" — the Fusion "Coincident" case of a point on a line/edge. The
/// point's perpendicular distance to the (infinite) line through the edge is kept at zero. The
/// line is the reference; between two shapes the shape of the point moves (translated, solved
/// together with the distances and aligns), on a vector the point's own node moves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OnLine {
    pub point: Anchor,
    pub line: Anchor,
    /// Which shape the solver moves between two shapes: by default the point's shape moves onto the
    /// line; when that shape is pinned but the line's shape can move, this is set so the line moves
    /// to the point instead. Old files have none (the point's shape moves). A node point ignores
    /// this — the node itself always moves onto the line.
    #[serde(default)]
    pub moves_line: bool,
}

impl OnLine {
    /// A point-on-line constraint from a picked point and a picked line (any order from the UI is
    /// sorted here: the [`Anchor::Point`] is the point, the [`Anchor::Edge`] is the line).
    pub fn between(a: Anchor, b: Anchor) -> Option<OnLine> {
        match (a, b) {
            (Anchor::Point(..), Anchor::Edge(..)) => Some(OnLine { point: a, line: b, moves_line: false }),
            (Anchor::Edge(..), Anchor::Point(..)) => Some(OnLine { point: b, line: a, moves_line: false }),
            _ => None,
        }
    }

    /// The shape this moves (the mover) and the one it holds still (the reference), for a
    /// between-shapes point-on-line.
    pub(super) fn mover_ref(&self) -> (Guid, Guid) {
        if self.moves_line {
            (self.line.shape(), self.point.shape())
        } else {
            (self.point.shape(), self.line.shape())
        }
    }

    /// The point and the line's two end points, as they are now.
    pub(super) fn parts(&self, items: &[Item]) -> Option<(Pt, Pt, Pt)> {
        let Anchor::Point(ip, i) = self.point else { return None };
        let Anchor::Edge(il, k) = self.line else { return None };
        let p = point_of(find(items, ip)?, i)?;
        let (e0, e1) = edge_of(find(items, il)?, k)?;
        Some((p, e0, e1))
    }

    /// The point's signed perpendicular distance to the line (0 when it lies on it), in mm.
    pub fn error(&self, items: &[Item]) -> Option<f64> {
        let (p, e0, e1) = self.parts(items)?;
        let n = normal(e0, e1)?;
        Some(dot([p[0] - e0[0], p[1] - e0[1]], n))
    }

    /// Both ends exist and the pair makes sense (a point and a line), or why it doesn't.
    pub fn check(&self, items: &[Item]) -> Result<(), String> {
        if !matches!((self.point, self.line), (Anchor::Point(..), Anchor::Edge(..))) {
            return Err("Punkt auf Linie braucht einen Punkt und eine Linie".into());
        }
        if self.parts(items).is_none() {
            return Err("Punkt oder Linie gibt es nicht mehr".into());
        }
        if self.point.shape() == PLATE {
            return Err("Die Platte bleibt, wo sie ist: zuerst den Punkt der Form, dann die Linie wählen".into());
        }
        if self.point.shape() == self.line.shape() {
            // on one shape only a vector's node can move to reach its own line; a box corner sits on
            // its own side already, anything else can't move by itself
            let Anchor::Point(_, i) = self.point else { return Err("Nur ein Punkt".into()) };
            let node = i >= 5 && find(items, self.point.shape()).is_some_and(|it| it.nodes().is_some());
            if !node && self.error(items).is_some_and(|e| e.abs() > 1e-6) {
                return Err("Auf derselben Form geht das nur an den Knoten eines Vektors".into());
            }
        }
        Ok(())
    }

    /// Whether the point end is a vector/polygon node (index 5 and up), not a box corner or centre.
    /// Such a point is moved by itself onto the line, so reshaping the other shape leaves the rest
    /// of the polygon alone — the one node stays on the line (the user's bug: a polygon's start node
    /// on a line must stay there when the polygon is changed).
    pub fn point_is_node(&self, items: &[Item]) -> bool {
        matches!(self.point, Anchor::Point(_, i) if i >= 5) && find(items, self.point.shape()).is_some_and(|it| it.nodes().is_some())
    }

    /// Move just the point's node perpendicularly onto its line, whether the line is on the same
    /// shape (a vector onto its own side) or another shape. Only when the point is a node (see
    /// [`Self::point_is_node`]); between two shapes with a plain corner/centre point the translation
    /// solver moves the whole shape instead. Returns whether anything changed.
    pub fn apply_nodes(&self, items: &mut [Item]) -> bool {
        if !self.point_is_node(items) || self.check(items).is_err() {
            return false;
        }
        let Anchor::Point(id, i) = self.point else { return false };
        let Some((p, e0, e1)) = self.parts(items) else { return false };
        let Some(n) = normal(e0, e1) else { return false };
        let off = dot([p[0] - e0[0], p[1] - e0[1]], n);
        if off.abs() < 1e-9 {
            return false;
        }
        let moved = [p[0] - n[0] * off, p[1] - n[1] * off];
        let Some(item) = items.iter_mut().find(|it| it.id == id) else { return false };
        *item = item.with_node(i - 5, moved);
        true
    }

    /// Choose which shape moves for this point-on-line, by trying each and keeping the feasible,
    /// cheaper one; `None` when neither can (both pinned). Same strategy as [`Tangent::choose_mover`].
    /// A node point (it moves itself) is always feasible as-is and keeps `moves_line = false`.
    pub fn choose_mover(&self, items: &[Item], list: &[Distance], aligns: &[Align], on_lines: &[OnLine], tangents: &[Tangent], value: &dyn Fn(&str) -> Option<f64>) -> Option<OnLine> {
        if self.point_is_node(items) {
            return Some(self.clone());
        }
        let cost = |cand: &OnLine| -> Option<usize> {
            let mut trial = items.to_vec();
            let mut ols = on_lines.to_vec();
            ols.push(cand.clone());
            let before = corners_now(&trial);
            for _ in 0..30 {
                if !solve_all_complete(list, aligns, &ols, tangents, &mut trial, value) {
                    break;
                }
            }
            // feasible only if the new constraint holds AND it did not break one already in place
            if cand.error(&trial).is_none_or(|e| e.abs() > 1e-3) {
                return None;
            }
            if !none_broken(list, aligns, on_lines, tangents, items, &trial, value) {
                return None;
            }
            Some(moved_count(&before, &trial))
        };
        pick_cheaper_order(OnLine { moves_line: false, ..self.clone() }, OnLine { moves_line: true, ..self.clone() }, cost)
    }
}
