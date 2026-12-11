//! The rectangular pattern: a grid of copies of the source, columns and rows.

use super::{Pattern, Placement};

impl Pattern {
    /// Columns and rows as whole numbers (at least 1) and the centre distances in mm,
    /// worked out from the texts with the given variables; `None` if any text can't be evaluated.
    pub fn resolved(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<(usize, usize, f64, f64)> {
        let num = |t: &str| shape_edit::calc::eval(t.trim().trim_end_matches('=').trim(), vars).ok();
        let count = |t: &str| num(t).map(|v| v.round().max(1.0) as usize);
        let mm = |t: &str| shape_edit::calc::eval_len(t.trim().trim_end_matches('=').trim(), vars).ok();
        Some((count(&self.cols)?, count(&self.rows)?, mm(&self.dist_x)?, mm(&self.dist_y)?))
    }

    /// The shift of each cell, in reading order, the source's own cell left out; `None` if a
    /// text can't be evaluated.
    pub(super) fn grid_placements(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<Vec<Placement>> {
        let (cols, rows, dist_x, dist_y) = self.resolved(vars)?;
        // rows grow downward (−Y), columns to the right (+X), centre to centre
        Some((0..rows).flat_map(|r| (0..cols).map(move |c| (c, r))).skip(1).map(|(c, r)| Placement::Shift([c as f64 * dist_x, -(r as f64) * dist_y])).collect())
    }
}
