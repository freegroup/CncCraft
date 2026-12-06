//! What a plugin draws: open polylines and closed polygons whose corners are hard or Bezier points.

use crate::Problem;
pub use shape_edit::{Outline, Vertex};

/// The most corners a plugin may draw in all, so a stray loop can't flood the drawing.
pub const MAX_VERTICES: usize = 100_000;

/// Check what was drawn, and take out a last point that only repeats the first of a polygon.
pub(crate) fn checked(mut outlines: Vec<Outline>) -> Result<Vec<Outline>, Problem> {
    if outlines.iter().map(|o| o.points.len()).sum::<usize>() > MAX_VERTICES {
        return Err(Problem::new(t!("Das Plugin zeichnet zu viele Punkte (höchstens %{n})", n = MAX_VERTICES)));
    }
    for i in 0..outlines.len() {
        if outlines[..i].iter().any(|o| o.name == outlines[i].name) {
            return Err(Problem::new(t!("Der Name „%{name}“ kommt zweimal vor", name = outlines[i].name)));
        }
        let o = &mut outlines[i];
        if o.closed && o.points.len() > 1 && o.points[0].pos == o.points[o.points.len() - 1].pos {
            let last = o.points.pop().expect("more than one point");
            // the handle that led into the repeated point leads into the first one
            let first = &mut o.points[0];
            first.into = first.into.or(last.into);
        }
        let least = if o.closed { 3 } else { 2 };
        if o.points.len() < least {
            return Err(Problem::new(t!("„%{name}“ braucht mindestens %{n} Punkte", name = o.name, n = least)));
        }
        if let Some(r) = o.radius {
            // WHY: a slot's line is its centre line, which the app keeps as plain straight points
            if o.closed || !(r.is_finite() && r > 0.0) || o.points.iter().any(|v| v.tension != 0.0 || v.into.is_some() || v.out.is_some()) {
                return Err(Problem::new(t!("„%{name}“ ist kein gültiges Langloch", name = o.name)));
            }
        }
        if let Some(v) = o.points.iter().find(|v| !(0.0..=1.0).contains(&v.tension)) {
            return Err(Problem::new(t!("„%{name}“: die Spannung %{v} liegt nicht zwischen 0 und 1", name = o.name, v = v.tension)));
        }
    }
    Ok(outlines)
}
