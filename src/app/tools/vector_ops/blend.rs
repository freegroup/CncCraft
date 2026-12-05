//! Übergang (blend): like Verbinden, two points clicked one after the other are joined, but by a
//! soft curve that leaves the first line the way it runs and arrives at the second the way that one
//! goes on. The first point must be an open end; the second is another end (the lines become one
//! spline), the other end of the same line (it closes smoothly) or any point. The points snap like
//! when drawing.

use super::super::App;
use shape_edit::vector::blend;
use shape_edit::vector::connect::End;
use shape_edit::{Pt, Shape};

impl App {
    /// The open, blendable line with an end at `p`: its index and which end.
    fn blend_end_at(&self, p: Pt) -> Option<(usize, End)> {
        let tol = self.pick_tolerance() / 4.0;
        self.doc.shapes.iter().enumerate().rev().filter(|(_, s)| !s.hidden && !s.frozen).find_map(|(i, s)| blend::end_at(&s.shape, p, tol).map(|e| (i, e)))
    }

    /// A click with the blend tool: the first end, then where the curve goes.
    pub(super) fn blend_click(&mut self, m: Pt) {
        let from_now = self.vops.connect_from;
        // WHY: a line end in reach wins over snapping, so ends are hit even with snapping off
        let p = match self.line_end_near(m, true, from_now) {
            Some(e) => e,
            None if from_now.is_none() => m,
            None => self.snap(m),
        };
        let Some(from) = from_now else {
            if self.blend_end_at(p).is_none() {
                self.status = t!("Übergang beginnt an einem offenen Ende: das Ende eines Linienzugs (ohne Rundungen) oder Splines anklicken");
                return;
            }
            self.vops.connect_from = Some(p);
            self.status = t!("Ende gewählt – jetzt das andere Ende oder einen Punkt anklicken (Esc bricht ab)");
            return;
        };
        if shape_edit::geometry::dist(from, p) < 1e-6 {
            return;
        }
        self.vops.connect_from = None;
        let Some((i, a_end)) = self.blend_end_at(from) else { return };
        let Some(a) = blend::open_nodes(&self.doc.shapes[i].shape) else { return };
        let target = self.blend_end_at(p);
        let (made, gone, status) = match target {
            Some((j, _)) if j == i => (blend::closing(&a), None, t!("Linienzug weich geschlossen")),
            Some((j, b_end)) => {
                let Some(b) = blend::open_nodes(&self.doc.shapes[j].shape) else { return };
                (blend::between(&a, a_end, &b, b_end), Some(self.doc.shapes[j].id), t!("Linien mit einem Übergang verbunden"))
            }
            None => (blend::to_point(&a, a_end, p), None, t!("Linie mit einem Übergang verlängert")),
        };
        let Some(spline) = made else {
            self.status = t!("Hier passt kein Übergang");
            return;
        };
        self.push_undo();
        self.doc.shapes[i].shape = Shape::Spline(spline);
        // WHY: a curve has no width/height of its own to keep, as with a rounded corner
        self.doc.shapes[i].bound.clear();
        if let Some(id) = gone {
            self.doc.shapes.retain(|s| s.id != id);
            self.edit.retain_existing(&self.doc.shapes);
        }
        self.status = status;
        self.recompute_all();
    }

    /// The curve the blend would make from the first end to `to`, for drawing it on the way.
    pub(super) fn blend_preview(&self, from: Pt, to: Pt) -> Option<Vec<Pt>> {
        let (i, a_end) = self.blend_end_at(from)?;
        let a = blend::open_nodes(&self.doc.shapes[i].shape)?;
        let spline = match self.blend_end_at(to) {
            Some((j, _)) if j == i => blend::closing(&a)?,
            Some((j, b_end)) => blend::between(&a, a_end, &blend::open_nodes(&self.doc.shapes[j].shape)?, b_end)?,
            None => blend::to_point(&a, a_end, to)?,
        };
        // only the new curve: between the joint nodes
        let k = a.len() - 1;
        let n = spline.nodes.len();
        let (s, e) = (spline.nodes[k], spline.nodes[(k + 1) % n]);
        let at = |t: f64| {
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let c = [s.pos, s.cp_out, e.cp_in, e.pos];
            [(0..4).map(|k| w[k] * c[k][0]).sum(), (0..4).map(|k| w[k] * c[k][1]).sum()]
        };
        Some((0..=24).map(|t| at(t as f64 / 24.0)).collect())
    }
}
