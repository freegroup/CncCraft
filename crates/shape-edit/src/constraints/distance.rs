use super::*;

/// A distance that must hold: `from` is the reference, the shape of `to` moves to keep it.
/// The value is text (a number, a formula or variables) and is worked out by the caller.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Distance {
    pub from: Anchor,
    pub to: Anchor,
    pub axis: Axis,
    pub expr: String,
    /// Where the dimension line was put when it was made (world coordinates). Only this first
    /// place is absolute; once the constraint has been measured it is kept as an `offset` from
    /// what it measures, so the dimension follows the shapes (see [`Distance::place_world`]).
    pub place: Pt,
    /// The dimension line's place relative to the middle of the two measured ends. `None` for a
    /// constraint that hasn't been measured yet (and in files from before this was kept so).
    #[serde(default)]
    pub offset: Option<Pt>,
}

/// A distance worked out on the current shapes.
#[derive(Clone, Copy, Debug)]
pub struct Measured {
    /// Where the two ends are (for a line: the foot of the perpendicular from the other end).
    pub a: Pt,
    pub b: Pt,
    /// The direction the distance is measured in (unit), and the signed distance along it.
    pub dir: Pt,
    pub d: f64,
}

impl Distance {
    /// The middle of the two measured ends: what the dimension's place is relative to.
    fn middle(m: &Measured) -> Pt {
        [(m.a[0] + m.b[0]) / 2.0, (m.a[1] + m.b[1]) / 2.0]
    }

    /// Where the dimension line is now, in world coordinates: the offset from the middle of what it
    /// measures (so it moves with the shapes), or, before it was measured, the place it was put.
    pub fn place_world(&self, m: &Measured) -> Pt {
        match self.offset {
            Some(o) => {
                let mid = Self::middle(m);
                [mid[0] + o[0], mid[1] + o[1]]
            }
            None => self.place,
        }
    }

    /// Put the dimension line at `p` (world coordinates), kept relative to what it measures.
    pub fn set_place_world(&mut self, m: &Measured, p: Pt) {
        let mid = Self::middle(m);
        self.place = p;
        self.offset = Some([p[0] - mid[0], p[1] - mid[1]]);
    }

    /// Both ends exist and the pair makes sense, or why it doesn't (for a message).
    /// Whether an end is a point of the plate (which offers its four edges only).
    /// (The length of a plate edge, both ends on the plate, is geometry only, never a constraint.)
    fn plate_point(&self) -> bool {
        let on_plate = |a: &Anchor| a.shape() == PLATE;
        !(on_plate(&self.from) && on_plate(&self.to)) && [self.from, self.to].iter().any(|a| matches!(a, Anchor::Point(id, _) if *id == PLATE))
    }

    pub fn check(&self, items: &[Item]) -> Result<(), String> {
        let (fa, fb) = (find(items, self.from.shape()), find(items, self.to.shape()));
        let (Some(_), Some(_)) = (fa, fb) else { return Err("Eine der Formen gibt es nicht mehr".into()) };
        if self.from == self.to {
            return Err("Zwei verschiedene Punkte wählen".into());
        }
        if self.from.shape() != self.to.shape() && is_fixed(items, self.from.shape()) && is_fixed(items, self.to.shape()) {
            return Err("Platte und Hilfslinien bleiben, wo sie sind: eine Form muss dabei sein".into());
        }
        if is_fixed(items, self.to.shape()) {
            return Err("Die Platte und die Hilfslinien bleiben, wo sie sind: zuerst die Form, dann den Bezug wählen".into());
        }
        if self.from.shape() == self.to.shape() && fa.is_some_and(|i| !i.shape.resizable()) {
            return Err("Die Größe einer Plugin-Form folgt aus ihren Eigenschaften und lässt sich nicht bemaßen".into());
        }
        if self.plate_point() {
            return Err("Die Platte bietet nur ihre vier Kanten zum Bemaßen".into());
        }
        if self.from.shape() == PLATE && self.to.shape() == PLATE {
            return Err("Beide Enden liegen auf der Platte".into());
        }
        if let (Anchor::Edge(_, k), Anchor::Edge(_, l)) = (self.from, self.to) {
            // two lines may be dimensioned only while they are parallel: the gap between them is
            // the perpendicular distance. Non-parallel lines have no single distance.
            let (ia, ib) = (find(items, self.from.shape()), find(items, self.to.shape()));
            let edges = ia.and_then(|a| edge_of(a, k)).zip(ib.and_then(|b| edge_of(b, l)));
            match edges {
                Some(((a0, a1), (b0, b1))) if edges_parallel(a0, a1, b0, b1) => {}
                Some(_) => return Err("Die beiden Linien sind nicht parallel: nur parallele Linien lassen sich so bemaßen".into()),
                None => return Err("Eine der Linien gibt es nicht mehr".into()),
            }
        }
        if self.from.shape() == self.to.shape() {
            // the corners and sides of a rectangle or ellipse are those of its box: when it is
            // turned another way than by quarters they say nothing about its own size
            if let Some(it) = find(items, self.from.shape()) {
                if matches!(it.shape, crate::Shape::Rect(_) | crate::Shape::Ellipse(_)) && along_axes(it).is_none() {
                    return Err("Die Form ist schräg gedreht: ihre Maße gelten erst wieder, wenn sie gerade steht".into());
                }
            }
            // two things on one shape: the shape itself is scaled until the distance holds
            let m = self.measure(items).ok_or("Eine der Formen gibt es nicht mehr")?;
            if m.d.abs() < 1e-9 {
                return Err("Diese beiden Punkte haben in dieser Richtung keinen Abstand: so lässt sich die Form nicht skalieren".into());
            }
            if self.scale_factors(&m).is_none() {
                return Err("Auf derselben Form geht das nur an waagrechten oder senkrechten Linien".into());
            }
        }
        Ok(())
    }

    /// How a shape holding both ends is stretched to change the distance: `(1, 1)` for a straight
    /// point-to-point distance (scaled evenly), `(1, 0)` / `(0, 1)` when only x or only y changes,
    /// `None` when the direction is neither an axis nor a straight point-to-point direction.
    fn scale_factors(&self, m: &Measured) -> Option<(f64, f64)> {
        let aligned = matches!((self.from, self.to), (Anchor::Point(..), Anchor::Point(..))) && self.axis == Axis::Aligned;
        if aligned {
            return Some((1.0, 1.0));
        }
        if m.dir[0].abs() > 0.999_999 {
            Some((1.0, 0.0))
        } else if m.dir[1].abs() > 0.999_999 {
            Some((0.0, 1.0))
        } else {
            None
        }
    }

    /// For a distance between two nodes of the same vector (indices 5 and up): the second node's
    /// index in the node list, where it is, the measuring direction and the signed distance now.
    /// `None` for anything else (box corners, two shapes, a shape without nodes).
    fn node_end(&self, items: &[Item]) -> Option<(usize, Pt, Pt, f64)> {
        let (Anchor::Point(ia, i), Anchor::Point(ib, j)) = (self.from, self.to) else { return None };
        if ia != ib || i < 5 || j < 5 {
            return None;
        }
        find(items, ia)?.nodes()?;
        let m = self.measure(items)?;
        Some((j - 5, m.b, m.dir, m.d))
    }

    /// The distance as it is now, or `None` when an end is missing.
    pub fn measure(&self, items: &[Item]) -> Option<Measured> {
        // a point of the plate (a corner, its middle) is nothing to measure from: such a distance
        // cannot be measured and so is dropped
        if self.plate_point() {
            return None;
        }
        let ia = find(items, self.from.shape())?;
        let ib = find(items, self.to.shape())?;
        match (self.from, self.to) {
            (Anchor::Point(_, i), Anchor::Point(_, j)) => {
                let (a, b) = (point_of(ia, i)?, point_of(ib, j)?);
                let v = [b[0] - a[0], b[1] - a[1]];
                let (dir, d) = match self.axis {
                    Axis::Horizontal => ([1.0, 0.0], v[0]),
                    Axis::Vertical => ([0.0, 1.0], v[1]),
                    Axis::Aligned => match unit(v) {
                        Some(u) => (u, dot(v, u)),
                        None => ([1.0, 0.0], 0.0),
                    },
                };
                Some(Measured { a, b, dir, d })
            }
            (Anchor::Point(_, i), Anchor::Edge(_, k)) => {
                let p = point_of(ia, i)?;
                let (e0, e1) = edge_of(ib, k)?;
                let n = normal(e0, e1)?;
                let d = dot([e0[0] - p[0], e0[1] - p[1]], n);
                Some(Measured { a: p, b: [p[0] + n[0] * d, p[1] + n[1] * d], dir: n, d })
            }
            (Anchor::Edge(_, k), Anchor::Point(_, j)) => {
                let q = point_of(ib, j)?;
                let (e0, e1) = edge_of(ia, k)?;
                let n = normal(e0, e1)?;
                let d = dot([q[0] - e0[0], q[1] - e0[1]], n);
                Some(Measured { a: [q[0] - n[0] * d, q[1] - n[1] * d], b: q, dir: n, d })
            }
            (Anchor::Edge(_, k), Anchor::Edge(_, l)) => {
                // two parallel lines: the perpendicular gap between them. Measured only while the
                // lines are parallel; once they are not, there is no measurement (and the host drops
                // the constraint). `a` is the foot on the first line below the second line's start.
                let (a0, a1) = edge_of(ia, k)?;
                let (b0, b1) = edge_of(ib, l)?;
                if !edges_parallel(a0, a1, b0, b1) {
                    return None;
                }
                let n = normal(a0, a1)?;
                let d = dot([b0[0] - a0[0], b0[1] - a0[1]], n);
                Some(Measured { a: [b0[0] - n[0] * d, b0[1] - n[1] * d], b: b0, dir: n, d })
            }
        }
    }

    /// Make the distance `value` (above zero): the shape of the second end moves along the
    /// measuring direction, or, on one shape, its width or height is set. Returns whether
    /// anything changed.
    pub fn apply(&self, items: &mut [Item], value: f64) -> bool {
        if self.check(items).is_err() || !(value > 0.0) {
            return false;
        }
        if self.from.shape() == self.to.shape() {
            // two nodes of one vector (a segment's length, or any two of its points): only the
            // second node moves, along the measuring direction — the rest of the vector stays. (Scaling
            // the whole vector instead made two lengths on one polyline fight each other: each fix
            // rescaled everything about another point, so the shape crept away frame after frame.)
            if let Some((index, b, dir, d)) = self.node_end(items) {
                let target = if d < 0.0 { -value } else { value };
                let shift = target - d;
                if shift.abs() < 1e-9 {
                    return false;
                }
                let Some(item) = items.iter_mut().find(|it| it.id == self.to.shape()) else { return false };
                *item = item.with_node(index, [b[0] + dir[0] * shift, b[1] + dir[1] * shift]);
                return true;
            }
            // anything else on one shape (its box corners: width, height) scales the shape about the
            // first end (it stays), along the direction of the distance
            let Some(m) = self.measure(items) else { return false };
            let Some((ax, ay)) = self.scale_factors(&m) else { return false };
            let s = value / m.d.abs();
            if (s - 1.0).abs() < 1e-9 {
                return false;
            }
            let (sx, sy) = if ax == 1.0 && ay == 1.0 { (s, s) } else { (1.0 + (s - 1.0) * ax, 1.0 + (s - 1.0) * ay) };
            let Some(item) = items.iter_mut().find(|it| it.id == self.from.shape()) else { return false };
            *item = item.scaled(m.a, sx, sy);
            return true;
        }
        let Some(m) = self.measure(items) else { return false };
        // keep the side the second end is on
        let target = if m.d < 0.0 { -value } else { value };
        let shift = target - m.d;
        if shift.abs() < 1e-9 {
            return false;
        }
        let Some(item) = items.iter_mut().find(|it| it.id == self.to.shape()) else { return false };
        *item = item.translated(m.dir[0] * shift, m.dir[1] * shift);
        true
    }
}
