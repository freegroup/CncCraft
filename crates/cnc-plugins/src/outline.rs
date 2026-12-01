//! What a plugin draws: open polylines and closed polygons whose corners are hard or Bezier points.

use crate::Problem;
use serde::Deserialize;
use shape_edit::geometry::dist;
use shape_edit::{Path, Pt, Shape, Spline, SplineNode};

/// The most corners a plugin may draw in all, so a stray loop can't flood the drawing.
pub const MAX_VERTICES: usize = 100_000;

/// One outline. Its name stays the same when the values change, so a toolpath can keep to it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Outline {
    pub name: String,
    /// A closed polygon, or an open polyline.
    pub closed: bool,
    pub points: Vec<Vertex>,
}

/// One corner. Hard, unless it has a tension or handles of its own.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Vertex {
    pub pos: Pt,
    /// How far the corner is rounded: its handles lie along the way from the corner before to the
    /// one after, this share of the distance to each (0 hard, 0.3 as the spline tool draws).
    pub tension: f64,
    /// The Bezier handles, from the corner; they go before the tension.
    pub into: Option<Pt>,
    pub out: Option<Pt>,
}

impl Vertex {
    fn is_hard(&self) -> bool {
        self.tension == 0.0 && self.into.is_none() && self.out.is_none()
    }
}

impl Outline {
    /// The shape to draw: a path when every corner is hard, else a spline.
    pub fn shape(&self) -> Shape {
        if self.points.iter().all(Vertex::is_hard) {
            return Path::new(self.points.iter().map(|v| v.pos).collect(), self.closed).into();
        }
        Spline::new((0..self.points.len()).map(|i| self.node(i)).collect(), self.closed).into()
    }

    fn node(&self, i: usize) -> SplineNode {
        let v = &self.points[i];
        if v.is_hard() {
            return SplineNode::corner(v.pos);
        }
        let n = self.points.len();
        let prev = if i > 0 { i - 1 } else if self.closed { n - 1 } else { i };
        let next = if i + 1 < n { i + 1 } else if self.closed { 0 } else { i };
        let (prev, next) = (self.points[prev].pos, self.points[next].pos);
        let way = [next[0] - prev[0], next[1] - prev[1]];
        let len = way[0].hypot(way[1]).max(1e-12);
        let arm = |to: Pt, sign: f64| {
            let a = sign * v.tension * dist(to, v.pos) / len;
            [way[0] * a, way[1] * a]
        };
        let (into, out) = (v.into.unwrap_or_else(|| arm(prev, -1.0)), v.out.unwrap_or_else(|| arm(next, 1.0)));
        let at = |h: Pt| [v.pos[0] + h[0], v.pos[1] + h[1]];
        // smooth means that the handles lie on one line through the point
        let (cross, dot) = (into[0] * out[1] - into[1] * out[0], into[0] * out[0] + into[1] * out[1]);
        let smooth = dot < 0.0 && cross.abs() <= 1e-9 * into[0].hypot(into[1]) * out[0].hypot(out[1]);
        SplineNode { pos: v.pos, cp_in: at(into), cp_out: at(out), smooth }
    }
}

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
        if let Some(v) = o.points.iter().find(|v| !(0.0..=1.0).contains(&v.tension)) {
            return Err(Problem::new(t!("„%{name}“: die Spannung %{v} liegt nicht zwischen 0 und 1", name = o.name, v = v.tension)));
        }
    }
    Ok(outlines)
}
