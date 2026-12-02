//! Choosing single outlines of a plugin shape: a click takes the outline under the pointer, Shift
//! adds another. Only choosing works on one outline — moving always takes the whole shape. A toolpath
//! made then cuts just the chosen ones.

use super::*;
use cnc_core::toolpath::Part;

impl App {
    /// After a click in the drawing at `p`: choose the outline there. Returns whether there was one.
    pub(super) fn click_outline(&mut self, p: Pt, reach: f64, additive: bool, before: &[Guid]) -> bool {
        // what lies on top comes first
        let hit = self.doc.shapes.iter().rev().filter(|s| !s.hidden && !s.frozen).find_map(|s| {
            let g = self.doc.generated(s.id)?;
            Some(Part { shape: s.id, outline: g.outline_at(p, reach)?.to_string() })
        });
        let Some(part) = hit else {
            if !additive {
                self.parts.clear();
            }
            return false;
        };
        if additive {
            // the editor took Shift as "this shape on or off": what was selected stays so
            self.edit.selection = before.to_vec();
            match self.parts.iter().position(|q| *q == part) {
                Some(i) => drop(self.parts.remove(i)),
                None => self.parts.push(part.clone()),
            }
            if !self.edit.selection.contains(&part.shape) {
                self.edit.selection.push(part.shape);
            }
        } else {
            self.edit.selection = vec![part.shape];
            self.parts = vec![part];
        }
        true
    }

    /// The chosen outlines of the selected shapes; the others were chosen before something else was.
    pub(super) fn chosen_parts(&self) -> Vec<Part> {
        self.parts.iter().filter(|p| self.edit.selection.contains(&p.shape) && self.doc.generated(p.shape).is_some_and(|g| g.outlines.iter().any(|o| o.name == p.outline))).cloned().collect()
    }

    /// Draw the chosen outlines, so they stand out from the rest of their shape.
    pub(super) fn draw_chosen_parts(&self, painter: &egui::Painter) {
        for part in self.chosen_parts() {
            let Some(g) = self.doc.generated(part.shape) else { continue };
            for c in g.contours_of(&part.outline) {
                let mut pts: Vec<Pos2> = c.pts.iter().map(|p| self.to_screen(*p)).collect();
                if c.closed && !pts.is_empty() {
                    pts.push(pts[0]);
                }
                painter.add(egui::Shape::line(pts, Stroke::new(3.0_f32, ACCENT)));
            }
        }
    }
}
