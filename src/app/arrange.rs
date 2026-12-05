//! Lining shapes up: the selection's left, right, top or bottom edges are brought to the one
//! furthest that way. A group (and a pattern) moves as one, as when it is dragged.

use super::App;
use shape_edit::{Editable, Guid};

/// Which edges are lined up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl App {
    /// Line the selection up on `side`. Needs two or more shapes or groups; one undo step.
    pub(super) fn align_selection(&mut self, side: Side) {
        let units = self.selected_units();
        if units.len() < 2 {
            self.status = t!("Zum Ausrichten mindestens zwei Formen oder Gruppen auswählen");
            return;
        }
        // each unit's bounds, and the edge they all go to
        let bounds: Vec<([f64; 2], [f64; 2])> = units.iter().filter_map(|ids| self.bounds_of(ids)).collect();
        if bounds.len() != units.len() {
            return;
        }
        let edge = |b: &([f64; 2], [f64; 2])| match side {
            Side::Left => b.0[0],
            Side::Right => b.1[0],
            // y grows upwards: the top is the largest y
            Side::Top => b.1[1],
            Side::Bottom => b.0[1],
        };
        let target = match side {
            Side::Left | Side::Bottom => bounds.iter().map(edge).fold(f64::INFINITY, f64::min),
            Side::Right | Side::Top => bounds.iter().map(edge).fold(f64::NEG_INFINITY, f64::max),
        };
        let before = self.snapshot();
        let mut moved = false;
        for (ids, b) in units.iter().zip(&bounds) {
            let d = target - edge(b);
            if d.abs() < 1e-9 {
                continue;
            }
            let (dx, dy) = if matches!(side, Side::Left | Side::Right) { (d, 0.0) } else { (0.0, d) };
            for it in self.doc.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
                *it = it.translated(dx, dy);
            }
            moved = true;
        }
        if !moved {
            self.status = t!("Schon ausgerichtet");
            return;
        }
        // a pattern source that moved takes its copies along
        self.sync_patterns();
        self.push_undo_from(before);
        self.recompute_all();
    }

    /// The selection as the units that move together: each outermost group with all its shapes,
    /// each loose shape on its own.
    fn selected_units(&self) -> Vec<Vec<Guid>> {
        let mut units: Vec<(Option<Guid>, Vec<Guid>)> = Vec::new();
        for id in &self.edit.selection {
            let Some(item) = self.doc.shapes.iter().find(|s| s.id == *id) else { continue };
            let key = item.groups.last().copied();
            match key {
                Some(g) if units.iter().any(|(k, _)| *k == Some(g)) => {}
                Some(g) => units.push((Some(g), self.doc.shapes.iter().filter(|s| s.groups.last() == Some(&g)).map(|s| s.id).collect())),
                None => units.push((None, vec![*id])),
            }
        }
        units.into_iter().map(|(_, ids)| ids).collect()
    }

    /// The box round the shapes `ids`.
    fn bounds_of(&self, ids: &[Guid]) -> Option<([f64; 2], [f64; 2])> {
        self.doc.shapes.iter().filter(|s| ids.contains(&s.id)).filter_map(|s| s.bounds()).reduce(|a, b| ([a.0[0].min(b.0[0]), a.0[1].min(b.0[1])], [a.1[0].max(b.1[0]), a.1[1].max(b.1[1])]))
    }
}
