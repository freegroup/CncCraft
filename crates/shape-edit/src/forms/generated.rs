use super::{flip_point, rotate, scale_point, Compound, DimLine, Flip, Form, Path, Shape, Slot, Spline, SplineNode};
use crate::geometry::{dist, dist_to_segment, point_in_ring, signed_area, Contour};
use crate::{Pt, Value, Values};
use serde::{Deserialize, Serialize};

/// A shape a plugin draws from a few values: open polylines and closed polygons, each with a name.
/// It can be drawn again with other values. The outlines are kept, so the shape is there without
/// its plugin too. Where it lies is its own business, not the plugin's: moved, turned or mirrored,
/// it stays so when it is drawn again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Generated {
    /// The plugin, by its key.
    pub plugin: String,
    /// The values as the person set them.
    pub values: Values,
    /// The values worked out, as it was drawn with them last.
    pub drawn: Values,
    /// What the plugin drew, about its own zero point.
    pub outlines: Vec<Outline>,
    /// Where that zero point lies.
    pub origin: Pt,
    /// Turned (degrees, anticlockwise), after mirroring left to right.
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub mirrored: bool,
}

/// One outline. Its name stays the same when the values change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    pub name: String,
    /// A closed polygon, or an open polyline.
    pub closed: bool,
    pub points: Vec<Vertex>,
    /// A slot: the open line is its centre line, swept round by this radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
}

/// One corner. Hard, unless it has a tension or handles of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub pos: Pt,
    /// How far the corner is rounded: its handles lie along the way from the corner before to the
    /// one after, this share of the distance to each (0 hard, 0.3 as the spline tool draws).
    #[serde(default)]
    pub tension: f64,
    /// The Bezier handles, from the corner; they go before the tension.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<Pt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out: Option<Pt>,
}

impl Generated {
    /// A point of the plugin's drawing, where it lies in the job.
    fn place(&self, p: Pt) -> Pt {
        let x = if self.mirrored { -p[0] } else { p[0] };
        let [x, y] = rotate([x, p[1]], [0.0, 0.0], self.rotation);
        [self.origin[0] + x, self.origin[1] + y]
    }

    /// Each outline as an ordinary shape: a path when all its corners are hard, else a spline.
    pub fn shapes(&self) -> Vec<Shape> {
        self.outlines.iter().map(|o| o.shape(&|p| self.place(p))).collect()
    }

    /// The outline called `name`, where it lies.
    pub fn contours_of(&self, name: &str) -> Vec<Contour> {
        self.outlines.iter().filter(|o| o.name == name).flat_map(|o| o.shape(&|p| self.place(p)).contours()).collect()
    }

    /// The outline a click at `p` means: the nearest line within `reach`, else the smallest closed
    /// outline around it, unless that is the shape's outermost (its inside is the shape as a whole).
    pub fn outline_at(&self, p: Pt, reach: f64) -> Option<&str> {
        let all: Vec<(&str, Contour)> = self.outlines.iter().flat_map(|o| o.shape(&|p| self.place(p)).contours().into_iter().map(|c| (o.name.as_str(), c))).collect();
        let away = |c: &Contour| c.segments().map(|(a, b)| dist_to_segment(p, a, b)).fold(f64::MAX, f64::min);
        let near = all.iter().map(|(n, c)| (n, away(c))).filter(|(_, d)| *d <= reach).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((name, _)) = near {
            return Some(name);
        }
        let area = |c: &Contour| signed_area(&c.pts).abs();
        let within = |c: &Contour, q: Pt| c.closed && point_in_ring(q, &c.pts);
        let (name, inner) = all.iter().filter(|(_, c)| within(c, p)).min_by(|a, b| area(&a.1).total_cmp(&area(&b.1)))?;
        // something lies around it: then it is not an outermost one
        all.iter().any(|(_, c)| area(c) > area(inner) && within(c, inner.pts[0])).then_some(name)
    }

    /// The same as editable curves, no longer tied to the plugin.
    pub(crate) fn to_curves(&self) -> Shape {
        let mut shapes = self.shapes();
        if shapes.len() == 1 {
            return shapes.remove(0);
        }
        let paths = shapes.into_iter().flat_map(|s| match s {
            Shape::Path(p) => vec![p],
            other => other.contours().into_iter().map(|c| Path::new(c.pts, c.closed)).collect(),
        });
        Compound::new(paths.collect()).into()
    }

    pub(crate) fn rotated(&self, about: Pt, deg: f64) -> Generated {
        Generated { origin: rotate(self.origin, about, deg), rotation: self.rotation + deg, ..self.clone() }
    }

    pub fn uses_variable(&self, name: &str) -> bool {
        self.values.values().any(|v| v.uses(name))
    }

    pub fn rename_variable(&mut self, from: &str, to: &str) {
        for v in self.values.values_mut() {
            if let Value::Formula { formula } = v {
                *formula = crate::calc::rename_in(formula, from, to);
            }
        }
    }

    /// A variable is gone: formulas that used it become the number they last gave.
    pub fn release_variable(&mut self, name: &str) -> bool {
        let mut changed = false;
        for (id, v) in &mut self.values {
            if v.uses(name) {
                if let Some(last) = self.drawn.get(id) {
                    *v = last.clone();
                    changed = true;
                }
            }
        }
        changed
    }
}

impl Outline {
    fn shape(&self, place: &dyn Fn(Pt) -> Pt) -> Shape {
        if let Some(radius) = self.radius {
            return Slot::new(self.points.iter().map(|v| place(v.pos)).collect(), radius).into();
        }
        if self.points.iter().all(Vertex::is_hard) {
            return Path::new(self.points.iter().map(|v| place(v.pos)).collect(), self.closed).into();
        }
        let nodes = (0..self.points.len()).map(|i| {
            let n = self.node(i);
            SplineNode { pos: place(n.pos), cp_in: place(n.cp_in), cp_out: place(n.cp_out), smooth: n.smooth }
        });
        Spline::new(nodes.collect(), self.closed).into()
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

impl Vertex {
    fn is_hard(&self) -> bool {
        self.tension == 0.0 && self.into.is_none() && self.out.is_none()
    }
}

impl Form for Generated {
    fn label(&self) -> &'static str {
        "Plugin-Form"
    }

    fn contours(&self) -> Vec<Contour> {
        self.shapes().iter().flat_map(Shape::contours).collect()
    }

    /// Its sizes are the plugin's values, so there are none to type in the drawing.
    fn decoration(&self) -> Vec<DimLine> {
        vec![]
    }

    /// Its size follows from the plugin's values.
    fn resizable(&self) -> bool {
        false
    }

    fn translated(&self, dx: f64, dy: f64) -> Self {
        Generated { origin: [self.origin[0] + dx, self.origin[1] + dy], ..self.clone() }
    }

    /// Its size is the plugin's business: scaled along with others it only moves to its new place.
    /// So nothing turns it into plain curves by the way; [`Shape::to_curves`] does, when asked to.
    fn scaled(&self, anchor: Pt, sx: f64, sy: f64) -> Shape {
        Generated { origin: scale_point(self.origin, anchor, sx, sy), ..self.clone() }.into()
    }

    fn mirrored(&self, axis: Pt, flip: Flip) -> Shape {
        // top to bottom is left to right and half a turn
        let turn = if flip == Flip::Vertical { 180.0 } else { 0.0 };
        Generated { origin: flip_point(self.origin, axis, flip), mirrored: !self.mirrored, rotation: (turn - self.rotation).rem_euclid(360.0), ..self.clone() }.into()
    }

    /// It has several outlines: cutting it up is the host's job.
    fn trim(&self, _cutters: &crate::vector::trim::Cutters) -> Option<Vec<Shape>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Guid;

    fn l_shape() -> Generated {
        let points = [[0.0, 0.0], [20.0, 0.0], [20.0, 5.0], [5.0, 5.0], [5.0, 30.0], [0.0, 30.0]].map(|pos| Vertex { pos, tension: if pos == [20.0, 5.0] { 0.3 } else { 0.0 }, into: None, out: None });
        Generated { plugin: "l".into(), values: Values::new(), drawn: Values::new(), outlines: vec![Outline { name: "l".into(), closed: true, points: points.to_vec(), radius: None }], origin: [40.0, 50.0], rotation: 0.0, mirrored: false }
    }

    fn same(a: &Shape, b: &Shape) -> bool {
        let (a, b) = (a.contours(), b.contours());
        a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.pts.len() == b.pts.len() && a.pts.iter().zip(&b.pts).all(|(p, q)| dist(*p, *q) < 1e-9))
    }

    #[test]
    fn moved_turned_and_mirrored_it_stays_what_it_is_and_lies_where_plain_curves_would() {
        let start: Shape = l_shape().into();
        let mut generated = start.clone();
        let mut plain = start.to_curves();
        let steps: [&dyn Fn(&Shape) -> Shape; 6] = [&|s| s.translated(3.0, -7.0), &|s| s.rotated([10.0, 20.0], 33.0), &|s| s.mirrored([15.0, 5.0], Flip::Horizontal), &|s| s.rotated([0.0, 0.0], -70.0), &|s| s.mirrored([15.0, 5.0], Flip::Vertical), &|s| s.translated(1.0, 1.0)];
        for (i, step) in steps.iter().enumerate() {
            (generated, plain) = (step(&generated), step(&plain));
            assert!(matches!(generated, Shape::Generated(_)) && same(&generated, &plain), "step {i}");
        }
    }

    #[test]
    fn as_curves_it_keeps_its_outline_and_forgets_the_plugin() {
        let shape: Shape = l_shape().into();
        assert!(matches!(shape.to_curves(), Shape::Spline(_)) && same(&shape.to_curves(), &shape));
        let mut two = l_shape();
        two.outlines.push(Outline { name: "line".into(), closed: false, points: vec![Vertex { pos: [1.0, 1.0], tension: 0.0, into: None, out: None }, Vertex { pos: [3.0, 1.0], tension: 0.0, into: None, out: None }], radius: None });
        let shape: Shape = two.into();
        assert!(matches!(shape.to_curves(), Shape::Compound(_)) && same(&shape.to_curves(), &shape));
    }
    #[test]
    fn it_shows_no_handles_until_it_is_plain_curves() {
        use crate::{Editable, Item, SelectionStyle};
        let mut item = Item::new(Guid::from(1), l_shape());
        assert!(matches!(item.selection_style(), SelectionStyle::Driven));
        item.shape = item.shape.to_curves();
        assert!(matches!(item.selection_style(), SelectionStyle::Box));
    }

    #[test]
    fn a_click_means_the_outline_under_it() {
        let square = |name: &str, x: f64, r: f64, closed: bool| Outline { name: name.into(), closed, points: [[x - r, -r], [x + r, -r], [x + r, r], [x - r, r]].map(|pos| Vertex { pos, tension: 0.0, into: None, out: None }).to_vec(), radius: None };
        let g = Generated { outlines: vec![square("plate", 0.0, 50.0, true), square("left", -20.0, 5.0, true), square("right", 20.0, 5.0, true), square("core", 20.0, 2.0, true), square("line", 0.0, 30.0, false)], origin: [100.0, 100.0], ..l_shape() };
        let at = |x: f64, y: f64| g.outline_at([100.0 + x, 100.0 + y], 1.0);
        assert_eq!(at(49.5, 0.0), Some("plate"), "on its line");
        assert_eq!((at(-20.0, 0.0), at(24.0, 4.0), at(20.0, 0.0)), (Some("left"), Some("right"), Some("core")), "inside it");
        assert_eq!((at(0.0, -30.3), at(-31.5, 0.0)), (Some("line"), None), "an open one only on its line");
        assert_eq!((at(0.0, 5.0), at(80.0, 0.0)), (None, None), "inside the outermost is the whole shape, outside is nothing");
        let turned = Generated { rotation: 90.0, mirrored: true, ..g.clone() };
        assert_eq!(turned.outline_at([100.0, 100.0 + 20.0], 1.0), Some("left"), "where it lies, not where it was drawn");
    }

    #[test]
    fn a_slot_comes_out_as_a_slot_where_it_lies() {
        let line = [[0.0, 0.0], [10.0, 0.0]].map(|pos| Vertex { pos, tension: 0.0, into: None, out: None }).to_vec();
        let g = Generated { outlines: vec![Outline { name: "slot".into(), closed: false, points: line, radius: Some(2.0) }], rotation: 90.0, ..l_shape() };
        let Shape::Slot(slot) = &g.shapes()[0] else { panic!("not a slot") };
        assert_eq!(slot.radius, 2.0);
        assert!(dist(slot.line.points[0], [40.0, 50.0]) < 1e-9 && dist(slot.line.points[1], [40.0, 60.0]) < 1e-9, "turned with the shape");
    }

    #[test]
    fn scaled_it_moves_and_keeps_its_size() {
        let shape: Shape = l_shape().into();
        let scaled = shape.scaled([0.0, 0.0], 2.0, 3.0);
        assert!(same(&scaled, &shape.translated(40.0, 100.0)) && matches!(scaled, Shape::Generated(_)));
    }
}
