//! The **circular pattern** tool ("Kreismuster"): copies of one shape turned round a centre. A
//! click on the shape, then a click on the centre, makes the pattern; its count and angle are
//! then changed under "Eigenschaften". The centre is taken from what it is clicked on:
//!
//! - the middle of another shape (a hole, a hub): the pattern follows that shape when it moves,
//! - the crossing of a vertical and a horizontal construction line: it follows the lines,
//! - anywhere else: a free centre, which its marker (a ring with a cross) drags.
//!
//! A moving centre takes the source along (and so the copies), the radius stays. Moving the
//! source alone changes the radius for every copy, as the copies are always the source
//! turned about the centre (see [`cnc_core::pattern::Circular`]). The rest — group, ghost copies,
//! toolpaths, undo — is every pattern's (see `pattern`).

use super::*;
use cnc_core::pattern::{CenterOn, Circular};
use crate::theme::{ACCENT, CONSTRAINT, SELECT};

/// Radius of a centre marker, in screen points.
const CENTER_MARK: f32 = 7.0;

impl App {
    /// Where a centre clicked at `m` would be and what it sits on: the crossing of two guides in
    /// reach, else the middle of a shape in reach (not the source), else the snapped point itself
    /// (on a guide in reach, if there is one).
    pub(super) fn circle_center_at(&self, m: Pt, source: Guid) -> (Pt, Option<CenterOn>) {
        let tol = self.pick_tolerance();
        // the guides in reach on each axis (only while they are shown)
        let mut on_guide: [Option<(Guid, f64)>; 2] = [None, None];
        if self.rulers_shown() {
            use cnc_core::guides::GuideAxis;
            let near = |axis: GuideAxis, v: f64| self.doc.guides.iter().filter(|g| g.axis == axis).map(|g| (g.id, g.offset)).filter(|(_, o)| (o - v).abs() <= tol).min_by(|a, b| (a.1 - v).abs().total_cmp(&(b.1 - v).abs()));
            on_guide = [near(GuideAxis::Vertical, m[0]), near(GuideAxis::Horizontal, m[1])];
            if let [Some((vid, x)), Some((hid, y))] = on_guide {
                return ([x, y], Some(CenterOn::Guides(vid, hid)));
            }
        }
        let shape = self
            .doc
            .shapes
            .iter()
            .filter(|s| s.id != source && !s.hidden && !s.groups.iter().any(|g| self.doc.patterns.iter().any(|p| p.group == *g && p.source == source)))
            .filter_map(|s| Some((s.id, self.doc.center_at(CenterOn::Shape(s.id))?)))
            .filter(|(_, c)| shape_edit::geometry::dist(*c, m) <= tol)
            .min_by(|a, b| shape_edit::geometry::dist(a.1, m).total_cmp(&shape_edit::geometry::dist(b.1, m)));
        if let Some((id, at)) = shape {
            return (at, Some(CenterOn::Shape(id)));
        }
        // a free centre; next to one guide it sits on that line all the same (but stays free)
        let mut at = self.edit.snap_free(&self.doc.shapes, m).0;
        for (k, g) in on_guide.iter().enumerate() {
            if let Some((_, v)) = g {
                at[k] = *v;
            }
        }
        (at, None)
    }

    /// A click with the circular pattern tool: the shape first, then its centre (which makes the
    /// pattern and shows its values under "Eigenschaften"). Returns whether the click was taken.
    pub(super) fn circle_pattern_click(&mut self, m: Pt) -> bool {
        let Some(source) = self.circ_source else { return false };
        if !self.doc.shapes.iter().any(|s| s.id == source) {
            self.circ_source = None;
            return false;
        }
        let (center, around) = self.circle_center_at(m, source);
        self.circ_source = None;
        let circular = Circular { count: "6".into(), angle: "360".into(), center, around };
        // made at once (6 round the full circle), its values then under "Eigenschaften"
        self.apply_pattern_form(&PatternForm { source, group: None, cols: "1".into(), rows: "1".into(), dist_x: "0".into(), dist_y: "0".into(), circular: Some(circular), error: None });
        true
    }

    /// The circular pattern tool's look: the shape picked, and where the centre would go with a
    /// word on what it sits on.
    pub(super) fn draw_circle_pattern_tool(&self, painter: &egui::Painter, mouse: Option<Pt>) {
        if self.tool != DrawTool::ArrayCircle {
            return;
        }
        let Some(source) = self.circ_source else { return };
        if let Some(s) = self.doc.shapes.iter().find(|s| s.id == source) {
            for c in s.outlines() {
                let mut pts: Vec<egui::Pos2> = c.pts.iter().map(|p| self.to_screen(*p)).collect();
                if c.closed && !pts.is_empty() {
                    pts.push(pts[0]);
                }
                painter.add(egui::Shape::line(pts, Stroke::new(3.0_f32, SELECT)));
            }
        }
        let Some(m) = mouse else { return };
        let (at, on) = self.circle_center_at(m, source);
        let c = self.to_screen(at);
        painter.circle_stroke(c, CENTER_MARK + 1.0, Stroke::new(2.0_f32, ACCENT));
        let label = match on {
            Some(CenterOn::Guides(..)) => t!("Kreuzung der Hilfslinien"),
            Some(CenterOn::Shape(_)) => t!("Mitte der Form"),
            None => t!("Mittelpunkt"),
        };
        painter.text(c + egui::vec2(12.0, -12.0), egui::Align2::LEFT_BOTTOM, label, egui::FontId::proportional(12.0), ACCENT);
        // the radius the copies would turn on
        if let Some((lo, hi)) = self.doc.shapes.iter().find(|s| s.id == source).and_then(|s| s.bounds()) {
            let mid = self.to_screen([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
            painter.extend(egui::Shape::dashed_line(&[c, mid], Stroke::new(1.2_f32, ACCENT), 5.0, 3.0));
        }
    }

    /// The centre of every circular pattern: a ring with a cross, and a faint line to its source.
    /// Remembers where each is, for dragging a free centre.
    pub(super) fn draw_circle_centers(&mut self, painter: &egui::Painter, hover: Option<egui::Pos2>) {
        let mut marks = vec![];
        for p in &self.doc.patterns {
            let Some(c) = &p.circular else { continue };
            let Some(src) = self.doc.shapes.iter().find(|s| s.id == p.source).filter(|s| !s.hidden) else { continue };
            let at = self.to_screen(c.center);
            let hot = hover.is_some_and(|h| h.distance(at) <= CENTER_MARK + 3.0) || self.circ_center_drag == Some(p.group);
            let chosen = matches!(self.selected_constraint, Some(super::distance::LabelTarget::Pattern(g)) if g == p.group);
            let tone = if chosen { SELECT } else if hot { ACCENT } else { CONSTRAINT };
            if let Some((lo, hi)) = src.bounds() {
                let mid = self.to_screen([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
                painter.extend(egui::Shape::dashed_line(&[at, mid], Stroke::new(1.0_f32, tone.gamma_multiply(0.5)), 4.0, 3.0));
            }
            painter.circle(at, CENTER_MARK, crate::theme::SHEET_LABEL, Stroke::new(1.4_f32, tone));
            let k = CENTER_MARK - 2.0;
            painter.line_segment([at - egui::vec2(k, 0.0), at + egui::vec2(k, 0.0)], Stroke::new(1.2_f32, tone));
            painter.line_segment([at - egui::vec2(0.0, k), at + egui::vec2(0.0, k)], Stroke::new(1.2_f32, tone));
            marks.push((p.group, at));
        }
        self.circ_center_marks = marks;
    }

    /// A press on a circular pattern's centre marker drags the centre; it lands where a placed
    /// centre would (two guides' crossing, a shape's middle, else free). The source goes along, so the whole pattern follows at the same radius. Returns whether the marker took the event.
    pub(super) fn circle_center_interact(&mut self, resp: &egui::Response) -> bool {
        if let Some(group) = self.circ_center_drag {
            if resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    // it lands as a placed centre does: on two guides' crossing, a shape's middle,
                    // else free (snapped as any point) — and then follows what it lands on
                    let source = self.doc.patterns.iter().find(|p| p.group == group).map(|p| p.source).unwrap_or(group);
                    let (at, around) = self.circle_center_at(self.to_mm(pos), source);
                    if let Some(c) = self.doc.patterns.iter_mut().find(|p| p.group == group).and_then(|p| p.circular.as_mut()) {
                        c.around = around;
                    }
                    // the source goes along, so the whole pattern moves with its centre
                    self.doc.move_pattern_center(group, at);
                    self.regenerate_pattern(group);
                }
                resp.ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                return true;
            }
            self.circ_center_drag = None;
            self.recompute_all();
            return true;
        }
        // WHY: while dimensioning the centre is a point to measure from, not a handle
        if self.dim_mode.is_some() {
            return false;
        }
        let Some(p) = resp.interact_pointer_pos().or_else(|| resp.hover_pos()) else { return false };
        let Some(group) = self.circ_center_marks.iter().find(|(_, at)| at.distance(p) <= CENTER_MARK + 3.0).map(|(g, _)| *g) else { return false };
        resp.ctx.set_cursor_icon(egui::CursorIcon::Grab);
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.push_undo();
            self.circ_center_drag = Some(group);
            self.status = t!("Mittelpunkt verschieben: das ganze Muster folgt");
            return true;
        }
        // a click chooses the pattern, as on its other marker: Entf then takes it away
        if resp.clicked() {
            self.selected_constraint = Some(super::distance::LabelTarget::Pattern(group));
            self.status = t!("Muster gewählt: Entf löscht die Kopien, die Form selbst bleibt · Doppelklick zeigt es unter „Eigenschaften“");
            return true;
        }
        if resp.double_clicked() {
            if let Some(source) = self.doc.patterns.iter().find(|p| p.group == group).map(|p| p.source) {
                self.show_pattern_form(source);
            }
            return true;
        }
        false
    }
}
