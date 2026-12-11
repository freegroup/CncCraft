//! Patterns: one shape, and copies that follow it. What all patterns share is here (the record,
//! the copies' places, variables in their values); each kind has its own file:
//!
//! - [`rect`]: a rectangular grid,
//! - [`circle`]: round a centre ([`Circular`]).

mod circle;
mod rect;

pub use circle::{CenterOn, Circular};
use shape_edit::Guid;

/// A pattern: a parametric set of copies ("children") of one source shape. The
/// source and all its children share the group id `group`, so picking, moving and scaling treat
/// them as one (a "PatternShape"). The counts and the centre-to-centre distances are held as
/// text, so each takes a number, a variable or a formula like every other value field; the
/// children are rebuilt from them whenever the source moves or changes, or the variables do.
/// Children never carry their own toolpaths: a toolpath on the source is applied to every child
/// when toolpaths are worked out.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Pattern {
    /// The shape the grid is built from. Cell (0, 0) is the source itself.
    pub source: Guid,
    /// The group the source and its children all belong to.
    pub group: Guid,
    pub cols: String,
    pub rows: String,
    /// Centre-to-centre distance between neighbouring columns (X) and rows (Y), in millimetres.
    pub dist_x: String,
    pub dist_y: String,
    /// Set for a circular pattern: the copies are the source turned about a centre (the grid
    /// fields are then unused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circular: Option<Circular>,
}

impl Pattern {
    /// The copies' places relative to the source: for a grid, the shift of each cell (reading
    /// order, the source's own cell left out); for a circle, the turn of each piece. With the
    /// centre where a circle's copies turn about. `None` if a text can't be evaluated.
    /// Too many pieces (see [`Pattern::pieces`]) give `None` too: the copies then stay as they were.
    pub fn placements(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<Vec<Placement>> {
        // WHY counted first: a count driven by a variable (n = 100000) asked for billions of places,
        // collected before any cap was checked, and ran out of memory (#6)
        if self.pieces(vars)? > crate::document::MAX_CELLS {
            return None;
        }
        match &self.circular {
            Some(c) => c.placements(vars),
            None => self.grid_placements(vars),
        }
    }

    /// How many pieces the texts ask for, the source among them, without placing any; `None` if a
    /// text can't be evaluated. Saturates rather than overflows.
    pub fn pieces(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<usize> {
        match &self.circular {
            Some(c) => c.resolved(vars).map(|(n, _)| n),
            None => self.resolved(vars).map(|(cols, rows, _, _)| cols.saturating_mul(rows)),
        }
    }

    /// The texts that are in use: the grid's, or the circle's.
    pub fn formulas(&self) -> Vec<&str> {
        match &self.circular {
            Some(c) => vec![&c.count, &c.angle],
            None => vec![&self.cols, &self.rows, &self.dist_x, &self.dist_y],
        }
    }

    /// The texts, to change all alike.
    fn texts(&mut self) -> Vec<&mut String> {
        let mut out = vec![&mut self.cols, &mut self.rows, &mut self.dist_x, &mut self.dist_y];
        if let Some(c) = &mut self.circular {
            out.push(&mut c.count);
            out.push(&mut c.angle);
        }
        out
    }

    /// A variable was renamed: the formulas use the new name. Returns whether any changed.
    pub fn rename_variable(&mut self, from: &str, to: &str) -> bool {
        let mut changed = false;
        for t in self.texts() {
            if shape_edit::calc::names_in(t).iter().any(|n| n == from) {
                *t = shape_edit::calc::rename_in(t, from, to);
                changed = true;
            }
        }
        changed
    }

    /// A variable is removed: each formula using it keeps the value it had (worked out with `vars`,
    /// the values before the removal) as a plain number. Returns whether any changed.
    pub fn release_variable(&mut self, name: &str, vars: &dyn shape_edit::calc::Lookup) -> bool {
        let mut changed = false;
        for t in self.texts() {
            if shape_edit::calc::names_in(t).iter().any(|n| n == name) {
                let value = shape_edit::calc::eval(t.trim().trim_end_matches('=').trim(), vars).unwrap_or(0.0);
                *t = plain_number(value);
                changed = true;
            }
        }
        changed
    }
}

/// Where one copy of a pattern goes, relative to its source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    Shift([f64; 2]),
    Turn { about: shape_edit::Pt, deg: f64 },
}

impl Placement {
    /// The source put at this place.
    pub fn apply(self, src: &shape_edit::Item) -> shape_edit::Item {
        use shape_edit::Editable;
        match self {
            Placement::Shift([dx, dy]) => src.translated(dx, dy),
            Placement::Turn { about, deg } => src.rotated(about, deg),
        }
    }
}

/// A value as a short number text ("12.5", not "12.500000").
pub(crate) fn plain_number(v: f64) -> String {
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

#[cfg(test)]
mod size_tests {
    use super::*;
    use shape_edit::calc::NoVars;

    fn grid(cols: &str, rows: &str) -> Pattern {
        Pattern { source: Guid::from(1), group: Guid::from(2), cols: cols.into(), rows: rows.into(), dist_x: "10".into(), dist_y: "10".into(), circular: None }
    }

    fn circle(count: &str) -> Pattern {
        Pattern { circular: Some(Circular { count: count.into(), angle: "360".into(), center: [0.0, 0.0], around: None }), ..grid("1", "1") }
    }

    #[test]
    fn a_pattern_too_large_gives_no_places_and_says_how_many_pieces_it_asks_for() {
        for (pattern, pieces) in [(grid("1000000", "1000000"), 1_000_000_000_000), (grid("10^30", "10^30"), usize::MAX), (circle("1000000"), 1_000_000), (circle("10^30"), usize::MAX)] {
            assert_eq!(pattern.pieces(&NoVars), Some(pieces));
            assert!(pattern.placements(&NoVars).is_none());
        }
        assert_eq!(grid("4", "5").placements(&NoVars).map(|p| p.len()), Some(19));
        assert_eq!(circle("6").placements(&NoVars).map(|p| p.len()), Some(5));
    }
}
