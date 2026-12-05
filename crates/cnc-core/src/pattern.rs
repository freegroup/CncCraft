//! Rectangular patterns: one shape, and a grid of copies that follow it.
use shape_edit::Guid;

/// A rectangular pattern: a parametric grid of copies ("children") of one source shape. The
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
}

impl Pattern {
    /// Columns and rows as whole numbers (at least 1) and the centre distances as millimetres,
    /// worked out from the texts with the given variables; `None` if any text can't be evaluated.
    pub fn resolved(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<(usize, usize, f64, f64)> {
        let num = |t: &str| shape_edit::calc::eval(t.trim().trim_end_matches('=').trim(), vars).ok();
        let count = |t: &str| num(t).map(|v| v.round().max(1.0) as usize);
        Some((count(&self.cols)?, count(&self.rows)?, num(&self.dist_x)?, num(&self.dist_y)?))
    }

    /// The four texts, to change all alike.
    fn texts(&mut self) -> [&mut String; 4] {
        [&mut self.cols, &mut self.rows, &mut self.dist_x, &mut self.dist_y]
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

/// A value as a short number text ("12.5", not "12.500000").
fn plain_number(v: f64) -> String {
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
