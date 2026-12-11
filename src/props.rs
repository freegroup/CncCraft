//! The properties panel: editable fields for one selected shape, one block per shape class.

use crate::theme::ink;
use crate::widgets::FontPicker;
use shape_edit::{Circle, Compound, Ellipse, Path, Polygon, Pt, Rect, Shape, Slot, Text};

/// The heading of the first group of the panel.
pub fn heading(ui: &mut egui::Ui, title: &str) {
    ui.label(egui::RichText::new(title).strong().color(ink()));
}

/// A further group of the panel (a plugin's values, the envelope, the import): set apart from the
/// one above by a line, with its heading.
pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(6.0);
    heading(ui, title);
}

/// A length field from `min` to `max` mm, in the document's unit.
fn mm(v: &mut f64, min: f64, max: f64) -> egui::DragValue<'_> {
    crate::widgets::unit_field::length(v, min, max)
}

/// The room between one field of the panel and the next one's label.
pub const FIELD_GAP: f32 = 10.0;

/// The label of a field, over it: small room above, cut at the panel's edge.
pub fn label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add_space(FIELD_GAP);
    ui.add(egui::Label::new(egui::RichText::new(text).color(crate::theme::muted())).truncate())
}

// WHY label over field: the fields line up in the panel's full width whatever their labels say
fn row(ui: &mut egui::Ui, text: &str, add: impl FnOnce(&mut egui::Ui)) {
    label(ui, text);
    ui.scope(|ui| {
        // a value field takes the whole width
        ui.spacing_mut().interact_size.x = ui.available_width();
        add(ui);
    });
}

fn center(ui: &mut egui::Ui, c: &mut Pt) {
    row(ui, &t!("Mitte X"), |ui| {
        ui.add(mm(&mut c[0], -1.0e6, 1.0e6));
    });
    row(ui, &t!("Mitte Y"), |ui| {
        ui.add(mm(&mut c[1], -1.0e6, 1.0e6));
    });
}

/// A length shown as twice its value (a diameter or width for a stored radius).
fn doubled(ui: &mut egui::Ui, label: &str, half: &mut f64) {
    let mut full = *half * 2.0;
    row(ui, label, |ui| {
        if ui.add(mm(&mut full, 0.1, 10000.0)).changed() {
            *half = full / 2.0;
        }
    });
}

fn rect(ui: &mut egui::Ui, r: &mut Rect) {
    center(ui, &mut r.center);
    row(ui, &t!("Breite"), |ui| {
        ui.add(mm(&mut r.width, 0.1, 10000.0));
    });
    row(ui, &t!("Höhe"), |ui| {
        ui.add(mm(&mut r.height, 0.1, 10000.0));
    });
    row(ui, &t!("Eckradius"), |ui| {
        ui.add(mm(&mut r.corner_radius, 0.0, 1000.0));
    });
}

fn circle(ui: &mut egui::Ui, c: &mut Circle) {
    center(ui, &mut c.center);
    doubled(ui, &t!("Durchmesser"), &mut c.radius);
}

fn arc(ui: &mut egui::Ui, a: &mut shape_edit::Arc) {
    center(ui, &mut a.center);
    row(ui, &t!("Radius"), |ui| {
        ui.add(mm(&mut a.radius, 0.1, 10000.0));
    });
    // the two angles that bound the segment, shown and edited in degrees
    for (label, angle) in [(t!("Startwinkel"), &mut a.start), (t!("Endwinkel"), &mut a.end)] {
        let mut d = angle.to_degrees();
        row(ui, &label, |ui| {
            if ui.add(egui::DragValue::new(&mut d).speed(1.0).max_decimals(1).suffix(" °")).changed() {
                *angle = d.to_radians();
            }
        });
    }
}

fn ellipse(ui: &mut egui::Ui, e: &mut Ellipse) {
    center(ui, &mut e.center);
    doubled(ui, &t!("Breite"), &mut e.rx);
    doubled(ui, &t!("Höhe"), &mut e.ry);
}

fn polygon(ui: &mut egui::Ui, p: &mut Polygon) {
    center(ui, &mut p.center);
    row(ui, &t!("Radius"), |ui| {
        ui.add(mm(&mut p.radius, 0.1, 10000.0));
    });
    row(ui, &t!("Ecken"), |ui| {
        // at least 3 sides: fewer is no polygon
        ui.add(egui::DragValue::new(&mut p.sides).range(3..=1000));
    });
}

fn text(ui: &mut egui::Ui, t: &mut Text, fonts: &mut FontPicker) {
    center(ui, &mut t.center);
    row(ui, &t!("Text"), |ui| {
        ui.add(egui::TextEdit::multiline(&mut t.text).desired_rows(2).desired_width(f32::INFINITY));
    });
    row(ui, &t!("Schrift"), |ui| {
        fonts.show(ui, &mut t.font, &t.text);
    });
    row(ui, &t!("Höhe"), |ui| {
        ui.add(mm(&mut t.height, 1.0, 2000.0));
    });
}

fn path(ui: &mut egui::Ui, p: &mut Path) {
    // a checkbox carries its label beside it
    ui.add_space(FIELD_GAP);
    ui.checkbox(&mut p.closed, t!("Geschlossen"));
}

/// A slot shows its radius; the centre line itself is edited on the canvas, node by node, like a
/// polyline.
fn slot(ui: &mut egui::Ui, s: &mut Slot) {
    row(ui, &t!("Radius"), |ui| {
        ui.add(mm(&mut s.radius, 0.1, 10000.0));
    });
}

fn compound(ui: &mut egui::Ui, c: &Compound) {
    row(ui, &t!("Konturen"), |ui| {
        ui.label(c.paths.len().to_string());
    });
}

/// Curves have no stored centre: edit the middle of their bounds and move them with it.
fn curves_center(ui: &mut egui::Ui, shape: &mut Shape) {
    let before = shape.center();
    let mut c = before;
    center(ui, &mut c);
    if c != before {
        *shape = shape.translated(c[0] - before[0], c[1] - before[1]);
    }
}

/// Fields for several shapes together (a group): the middle of their bounds and their size. Returns
/// the middle and size typed, when one of them changed.
pub fn bounds(ui: &mut egui::Ui, lo: Pt, hi: Pt) -> Option<(Pt, [f64; 2])> {
    let (was_c, was_size) = ([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0], [hi[0] - lo[0], hi[1] - lo[1]]);
    let (mut c, mut size) = (was_c, was_size);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        center(ui, &mut c);
        // a side without extent (a straight line) has no size to type
        let [w, h] = &mut size;
        for (label, v) in [(t!("Breite"), w), (t!("Höhe"), h)] {
            row(ui, &label, |ui| {
                ui.add_enabled(*v > 1e-9, mm(v, 0.1, 10000.0));
            });
        }
    });
    (c != was_c || size != was_size).then_some((c, size))
}

/// Fields for `shape`; a text's font is chosen with `fonts`. Returns whether anything changed.
pub fn edit(ui: &mut egui::Ui, shape: &mut Shape, fonts: &mut FontPicker) -> bool {
    let before = shape.clone();
    heading(ui, &t!(shape.label()));
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if matches!(shape, Shape::Path(_) | Shape::Compound(_) | Shape::Spline(_)) {
            curves_center(ui, shape);
        }
        match shape {
            Shape::Rect(r) => rect(ui, r),
            Shape::Circle(c) => circle(ui, c),
            Shape::Arc(a) => arc(ui, a),
            Shape::Ellipse(e) => ellipse(ui, e),
            Shape::Polygon(p) => polygon(ui, p),
            Shape::Text(t) => text(ui, t, fonts),
            Shape::Path(p) => path(ui, p),
            Shape::Compound(c) => compound(ui, c),
            Shape::Slot(s) => slot(ui, s),
            Shape::Generated(g) => center(ui, &mut g.origin),
            Shape::Spline(_) | Shape::RefImage(_) => {}
        }
    });
    *shape != before
}
