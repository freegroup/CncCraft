use crate::Guid;
use super::*;

/// "This line is tangent to this circle (or arc)": the perpendicular distance from the round
/// shape's centre to the (infinite) line through the edge is kept at the radius, so the line just
/// grazes the circle. The line is the reference; the round shape moves to meet it (solved together
/// with the distances, aligns and point-on-lines). The circle may touch the line from either side —
/// whichever side its centre starts on is kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tangent {
    pub line: Anchor,
    /// The circle or arc the line must touch (its shape id).
    pub round: Guid,
    /// Which shape the solver moves to meet the other. By default the round shape moves and the
    /// line stays; when the round shape can't move (pinned by other constraints) but the line can,
    /// this is set so the line is the one that moves instead. Old files have none (round moves).
    #[serde(default)]
    pub moves_line: bool,
}

impl Tangent {
    /// A tangent from two picks in any order: one on a circle/arc (the round end), one on a line
    /// (an [`Anchor::Edge`] of another, non-round shape). Clicking a circle picks an edge of its
    /// bounding box, so the round end is told apart by its **shape**, not by the anchor kind. `None`
    /// when the pair isn't a round shape and a line on two different shapes.
    pub fn between(items: &[Item], a: Anchor, b: Anchor) -> Option<Tangent> {
        let is_round = |x: Anchor| find(items, x.shape()).is_some_and(|it| round_of(it).is_some());
        let line_of = |x: Anchor| matches!(x, Anchor::Edge(..)).then_some(x).filter(|e| !is_round(*e));
        // try each pick as the round end; the other must then be a line
        for (round_pick, line_pick) in [(a, b), (b, a)] {
            if is_round(round_pick) {
                if let Some(line) = line_of(line_pick) {
                    if line.shape() != round_pick.shape() {
                        return Some(Tangent { line, round: round_pick.shape(), moves_line: false });
                    }
                }
            }
        }
        None
    }

    /// The shape this tangent moves (the mover) and the one it holds still (the reference).
    pub(super) fn mover_ref(&self) -> (Guid, Guid) {
        if self.moves_line {
            (self.line.shape(), self.round)
        } else {
            (self.round, self.line.shape())
        }
    }

    /// The line's two end points, the circle's centre and its radius, as they are now.
    pub(super) fn parts(&self, items: &[Item]) -> Option<(Pt, Pt, Pt, f64)> {
        let Anchor::Edge(il, k) = self.line else { return None };
        let (e0, e1) = edge_of(find(items, il)?, k)?;
        let (c, r) = round_of(find(items, self.round)?)?;
        Some((e0, e1, c, r))
    }

    /// How far the line is from touching the circle (0 when tangent), in mm: the gap between the
    /// centre's distance to the line and the radius.
    pub fn error(&self, items: &[Item]) -> Option<f64> {
        let (e0, e1, c, r) = self.parts(items)?;
        let n = normal(e0, e1)?;
        Some(dot([c[0] - e0[0], c[1] - e0[1]], n).abs() - r)
    }

    /// Both ends exist and the pair makes sense (a line and a round shape), or why it doesn't.
    pub fn check(&self, items: &[Item]) -> Result<(), String> {
        if !matches!(self.line, Anchor::Edge(..)) {
            return Err("Tangente braucht eine Linie und einen Kreis".into());
        }
        if self.parts(items).is_none() {
            return Err("Linie oder Kreis gibt es nicht mehr".into());
        }
        if self.round == PLATE || self.line.shape() == self.round {
            return Err("Tangente geht nur zwischen zwei Formen".into());
        }
        Ok(())
    }

    /// Choose which shape should move for this tangent, by trying each and keeping the one that
    /// works and costs least — the strategy a good CAD app uses for a two-shape constraint. For
    /// each candidate mover (the round shape, then the line) it solves on a copy of the document
    /// with that orientation and asks: did the tangent come to hold (feasible), and how many shapes
    /// had to move (the cost)? It returns this tangent with [`Self::moves_line`] set to the cheaper
    /// feasible choice, or `None` when neither can satisfy it (both ends pinned by existing
    /// constraints) — the caller then refuses to add it. `others` are the constraints already in the
    /// document (this tangent is weighed together with them); `value` resolves distance expressions.
    pub fn choose_mover(&self, items: &[Item], list: &[Distance], aligns: &[Align], on_lines: &[OnLine], tangents: &[Tangent], value: &dyn Fn(&str) -> Option<f64>) -> Option<Tangent> {
        // the cost of a candidate: solve on a copy with that orientation; None when it can't hold
        let cost = |moves_line: bool| -> Option<usize> {
            let mut trial = items.to_vec();
            let mut tgs = tangents.to_vec();
            let me = Tangent { moves_line, ..self.clone() };
            tgs.push(me.clone());
            let before: Vec<Pt> = trial.iter().filter_map(|it| it.bounds().map(|(lo, _)| lo)).collect();
            for _ in 0..30 {
                if !solve_all_complete(list, aligns, on_lines, &tgs, &mut trial, value) {
                    break;
                }
            }
            // feasible only if the new tangent came to hold AND no constraint already in place broke:
            // moving a shape to meet this one must not drag an existing constraint off its value
            if me.error(&trial).is_none_or(|e| e.abs() > 1e-3) {
                return None;
            }
            if !none_broken(list, aligns, on_lines, tangents, items, &trial, value) {
                return None;
            }
            // cost = how many shapes ended up moved from where they were
            let after: Vec<Pt> = trial.iter().filter_map(|it| it.bounds().map(|(lo, _)| lo)).collect();
            Some(before.iter().zip(&after).filter(|(a, b)| dist(**a, **b) > 1e-6).count())
        };
        let round_cost = cost(false);
        let line_cost = cost(true);
        match (round_cost, line_cost) {
            (None, None) => None,
            (Some(_), None) => Some(Tangent { moves_line: false, ..self.clone() }),
            (None, Some(_)) => Some(Tangent { moves_line: true, ..self.clone() }),
            // both work: move the side that drags fewer shapes (ties keep the round shape moving)
            (Some(rc), Some(lc)) => Some(Tangent { moves_line: lc < rc, ..self.clone() }),
        }
    }
}
