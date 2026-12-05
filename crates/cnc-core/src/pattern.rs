//! Patterns: one shape, and copies that follow it — in a rectangular grid, or round a centre.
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
    /// Set for a circular pattern: the copies are the source turned about a centre (the grid
    /// fields are then unused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circular: Option<Circular>,
}

/// A circular pattern: `count` pieces (the source among them) turned about `center`, spread over
/// `angle` degrees. Moving the source changes the radius for every copy; moving the centre takes
/// them all along.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Circular {
    /// How many pieces, the source included (a number, variable or formula).
    pub count: String,
    /// The angle they are spread over, in degrees: 360 is a full circle (evenly round), less
    /// puts the first and last piece at its two ends.
    pub angle: String,
    /// Where the centre is now (kept up to date from `around` while that exists).
    pub center: shape_edit::Pt,
    /// What the centre sits on, if it was picked on something: the copies then follow it when it
    /// moves. A free centre has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around: Option<CenterOn>,
}

/// What a circular pattern's centre sits on.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CenterOn {
    /// The middle of a shape (a hole, a hub).
    Shape(Guid),
    /// The crossing of a vertical and a horizontal construction line (in that order).
    Guides(Guid, Guid),
}

impl Circular {
    /// The count (at least 1) and the turn between neighbouring pieces in degrees, worked out
    /// from the texts; `None` if either can't be evaluated.
    pub fn resolved(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<(usize, f64)> {
        let num = |t: &str| shape_edit::calc::eval(t.trim().trim_end_matches('=').trim(), vars).ok();
        let count = num(&self.count)?.round().max(1.0) as usize;
        let angle = num(&self.angle)?;
        // a full circle shares it out evenly; a part spans it from the first piece to the last
        let full = (angle.abs() - 360.0).abs() < 1e-9;
        let step = if full || count < 2 { angle / count as f64 } else { angle / (count - 1) as f64 };
        Some((count, step))
    }
}

impl Pattern {
    /// Columns and rows as whole numbers (at least 1) and the centre distances as millimetres,
    /// worked out from the texts with the given variables; `None` if any text can't be evaluated.
    pub fn resolved(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<(usize, usize, f64, f64)> {
        let num = |t: &str| shape_edit::calc::eval(t.trim().trim_end_matches('=').trim(), vars).ok();
        let count = |t: &str| num(t).map(|v| v.round().max(1.0) as usize);
        Some((count(&self.cols)?, count(&self.rows)?, num(&self.dist_x)?, num(&self.dist_y)?))
    }

    /// The copies' places relative to the source: for a grid, the shift of each cell (reading
    /// order, the source's own cell left out); for a circle, the turn of each piece. With the
    /// centre where a circle's copies turn about. `None` if a text can't be evaluated.
    pub fn placements(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<Vec<Placement>> {
        if let Some(c) = &self.circular {
            let (count, step) = c.resolved(vars)?;
            return Some((1..count).map(|k| Placement::Turn { about: c.center, deg: step * k as f64 }).collect());
        }
        let (cols, rows, dist_x, dist_y) = self.resolved(vars)?;
        // rows grow downward (−Y), columns to the right (+X), centre to centre
        Some((0..rows).flat_map(|r| (0..cols).map(move |c| (c, r))).skip(1).map(|(c, r)| Placement::Shift([c as f64 * dist_x, -(r as f64) * dist_y])).collect())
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
fn plain_number(v: f64) -> String {
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
