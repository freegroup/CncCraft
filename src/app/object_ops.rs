//! The tools that work on one object at a time: the tool is chosen, then each object clicked
//! takes it (mirror, turn into curves, make a pattern, take a group apart).
//! An object is a shape, or the whole group a shape is in, as picking it selects it. One that the
//! tool can't take (a text can't be mirrored) can't be clicked. Operations on several objects
//! work on the selection instead.

use super::{App, DrawTool};
use crate::theme::ACCENT;
use egui::{Pos2, Response, Stroke};
use shape_edit::{Editable, Flip, Guid, Pt, Shape};

impl DrawTool {
    /// A tool that works on the one object clicked.
    pub(super) fn is_object_op(self) -> bool {
        matches!(self, DrawTool::MirrorH | DrawTool::MirrorV | DrawTool::RotateLeft | DrawTool::RotateRight | DrawTool::Curves | DrawTool::Array | DrawTool::ArrayCircle | DrawTool::Ungroup)
    }
}

impl App {
    /// The object under `p`: the shape on top there and the rest of its outermost group.
    fn object_at(&self, p: Pt) -> Option<Vec<Guid>> {
        let tol = self.pick_tolerance();
        let hit = self.doc.shapes.iter().rev().find(|s| s.hit(p, tol))?;
        Some(match hit.groups.last() {
            Some(g) => self.doc.shapes.iter().filter(|s| s.groups.last() == Some(g)).map(|s| s.id).collect(),
            None => vec![hit.id],
        })
    }

    /// Whether the tool can take the object `ids`.
    fn takes(&self, ids: &[Guid]) -> bool {
        let shapes = || self.doc.shapes.iter().filter(|s| ids.contains(&s.id));
        match self.tool {
            // mirrored writing is no text: turned into curves first, it can be mirrored
            DrawTool::MirrorH | DrawTool::MirrorV => shapes().all(|s| !matches!(s.shape, Shape::Text(_))),
            DrawTool::Curves => shapes().any(|s| s.fitted.is_some() || s.shape.to_curves() != s.shape),
            DrawTool::Array | DrawTool::ArrayCircle => ids.len() == 1 && self.pattern_of_child(ids[0]).is_none(),
            DrawTool::Ungroup => shapes().any(|s| !s.groups.is_empty()),
            _ => true,
        }
    }

    /// A click while one of these tools is on: the object there takes it, as one undo step.
    pub(super) fn object_op_input(&mut self, resp: &Response, mouse: Option<Pt>) {
        if resp.ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.circ_source = None;
        }
        if !resp.clicked() {
            return;
        }
        // the circular pattern's second click is its centre, wherever it is
        if self.tool == DrawTool::ArrayCircle && mouse.is_some_and(|m| self.circle_pattern_click(m)) {
            return;
        }
        let Some(ids) = mouse.and_then(|m| self.object_at(m)).filter(|ids| self.takes(ids)) else { return };
        // the operations work on the selection: the object clicked is it
        self.edit.selection = ids.clone();
        match self.tool {
            DrawTool::MirrorH => self.mirror(Flip::Horizontal),
            DrawTool::MirrorV => self.mirror(Flip::Vertical),
            // every click a quarter turn; finer angles by hand (a second click on the selection)
            DrawTool::RotateLeft => self.rotate(90.0),
            DrawTool::RotateRight => self.rotate(-90.0),
            DrawTool::Curves => self.to_curves(),
            DrawTool::Array => self.open_pattern_dialog(ids[0]),
            DrawTool::ArrayCircle => {
                self.circ_source = Some(ids[0]);
                self.status = t!("Form gewählt – jetzt den Mittelpunkt anklicken: eine Form, die Kreuzung zweier Hilfslinien oder ein freier Punkt (Esc bricht ab)");
                return;
            }
            DrawTool::Ungroup => self.ungroup_selection(),
            _ => {}
        }
        self.recompute_all();
    }

    /// The object the tool would take, outlined under the pointer; over one it can't take, the
    /// pointer says so.
    pub(super) fn draw_object_op(&self, ctx: &egui::Context, painter: &egui::Painter, mouse: Option<Pt>) {
        // once the circular pattern has its shape, the pointer looks for the centre instead
        if !self.tool.is_object_op() || (self.tool == DrawTool::ArrayCircle && self.circ_source.is_some()) {
            return;
        }
        let Some(ids) = mouse.and_then(|m| self.object_at(m)) else { return };
        if !self.takes(&ids) {
            ctx.set_cursor_icon(egui::CursorIcon::NotAllowed);
            return;
        }
        for s in self.doc.shapes.iter().filter(|s| ids.contains(&s.id)) {
            for c in s.outlines() {
                let mut pts: Vec<Pos2> = c.pts.iter().map(|p| self.to_screen(*p)).collect();
                if c.closed && !pts.is_empty() {
                    pts.push(pts[0]);
                }
                painter.add(egui::Shape::line(pts, Stroke::new(3.0_f32, ACCENT.gamma_multiply(0.8))));
            }
        }
    }
}
