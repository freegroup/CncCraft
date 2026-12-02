//! A plugin's icon: what it draws with the same pen as the program's own icons, on a grid of 24
//! points around the middle.

use crate::Problem;
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stroke {
    pub kind: Kind,
    pub points: Vec<[f32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Filled with the gradient, with its outline.
    Solid,
    /// Filled plain, with its outline.
    Hollow,
    Outline,
    Line,
    Dashed,
    /// A small square around the one point.
    Node,
}

/// The most points an icon may have in all.
pub const MAX_POINTS: usize = 5000;

pub(crate) fn checked(icon: Vec<Stroke>) -> Result<Vec<Stroke>, Problem> {
    if icon.iter().map(|s| s.points.len()).sum::<usize>() > MAX_POINTS {
        return Err(Problem::new(t!("Das Icon hat zu viele Punkte (höchstens %{n})", n = MAX_POINTS)));
    }
    let least = |k: Kind| match k {
        Kind::Node => 1,
        Kind::Line | Kind::Dashed => 2,
        _ => 3,
    };
    Ok(icon.into_iter().filter(|s| s.points.len() >= least(s.kind)).collect())
}
