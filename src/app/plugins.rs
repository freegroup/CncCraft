//! Shape plugins in the window: their tools in the column on the left, placing a shape, and its
//! fields in the properties. What they draw is worked out in the document (`cnc_core`).

use super::input::{ConstraintInput, Keys};
use super::*;
use crate::theme::muted;
use cnc_plugins::{Kind, Param, Value, Values};
use crate::app::tooltip::{Tip, WithTip};

/// The fields of the plugin shape in the properties panel, as they are typed.
pub(super) struct PluginFields {
    id: Guid,
    /// The values the fields were filled from: others (an undo) fill them again.
    values: Values,
    texts: std::collections::BTreeMap<String, String>,
    input: ConstraintInput,
    /// What was wrong with the last value typed.
    error: Option<String>,
}

/// A value as it is typed: a length (kept in mm, as a plugin works) in the document's unit.
fn written(value: &Value, kind: Kind) -> String {
    match value {
        Value::Number(n) if kind == Kind::Length => shape_edit::units::num(*n),
        Value::Number(n) => super::fields::fmt(*n),
        Value::Formula { formula } => formula.clone(),
        Value::Text(t) => t.clone(),
        Value::Bool(_) => String::new(),
    }
}

/// A typed number: plain (a length typed in the document's unit, kept in mm), or a formula
/// that is kept.
fn typed(text: &str, kind: Kind) -> Value {
    let t = text.trim().trim_end_matches('=').trim();
    let unit = if kind == Kind::Length { shape_edit::units::current() } else { shape_edit::units::Unit::Mm };
    t.replace(',', ".").parse().map_or_else(|_| Value::formula(t), |n: f64| Value::Number(unit.stored(n)))
}

impl App {
    /// Take the plugin `key` as the tool: the next click in the drawing places its shape.
    pub(super) fn pick_plugin(&mut self, key: &str) {
        self.column_click(Icon::Draw(DrawTool::Plugin));
        self.plugin_tool = key.to_string();
    }

    /// Place the chosen plugin's shape at `at`, and open its properties.
    pub(super) fn place_plugin(&mut self, at: Pt) {
        let before = self.snapshot();
        let key = self.plugin_tool.clone();
        match self.doc.add_generated(&key, Values::new(), at) {
            Ok(id) => {
                self.doc.layers.set_visible(self.doc.layers.active, true);
                self.push_undo_from(before);
                self.edit.selection = vec![id];
                self.tool_form = Some(ToolForm::Transform);
            }
            Err(_) => {}
        }
        self.tool = DrawTool::Select;
    }

    /// Free the selected plugin shapes from their plugins: ordinary shapes from now on.
    pub(super) fn unlink_plugin_shapes(&mut self) {
        self.unlink_shapes(self.edit.selection.clone());
    }

    /// Free the plugin shapes `ids` from their plugins: ordinary shapes from now on, and selected.
    /// One undo step.
    pub(in crate::app) fn unlink_shapes(&mut self, ids: Vec<Guid>) {
        let before = self.snapshot();
        let mut chosen = vec![];
        let mut refused = None;
        for id in ids {
            match self.doc.unlink_generated(id) {
                Ok(ids) => chosen.extend(ids),
                Err(why) => (chosen.push(id), refused = Some(why)).1,
            }
        }
        self.edit.selection = chosen;
        self.parts.clear();
        self.plugin_fields = None;
        if self.doc.shapes != before.shapes {
            // the toolpaths now cut other shapes
            self.push_undo_from(before);
            self.recompute_all();
        }
        // WHY a toast: a refusal must be seen, and there is no status line to say it (#10)
        if let (Some(why), Some(ctx)) = (&refused, &self.egui_ctx) {
            crate::widgets::toast::post(ctx, why.clone());
        }
    }

    /// The plugins' buttons in the tool column; returns the one clicked.
    pub(super) fn plugin_buttons(&mut self, ui: &mut egui::Ui, per_row: usize) -> Option<String> {
        if !self.doc.layers.active_can_place_vectors() {
            return None;
        }
        let mut clicked = None;
        ui.add_space(6.0);
        ui.separator();
        if per_row > 1 {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t!("Plugins")).small().color(muted()));
                if ui.small_button("+").tip(&Tip::new(t!("Plugins"), t!("Plugins ansehen, ändern und anlegen"))).clicked() {
                    self.open_plugins(None);
                }
            });
        }
        let all: Vec<_> = self.doc.derived.plugins.iter().collect();
        for row in all.chunks(per_row) {
            ui.horizontal(|ui| {
                for (key, plugin) in row {
                    let on = self.tool == DrawTool::Plugin && self.plugin_tool == **key && !self.picking_mode();
                    let tip = Tip::new(t!(plugin.name.as_str()), t!(plugin.help.as_str()));
                    if icons::plugin_button(ui, &plugin.icon, on).tip(&tip).clicked() {
                        clicked = Some(key.to_string());
                    }
                }
            });
        }
        clicked
    }

    /// The fields of plugin shape `id` in the properties panel.
    pub(super) fn plugin_section(&mut self, ui: &mut egui::Ui, id: Guid) {
        let Some((key, values)) = self.doc.generated(id).map(|g| (g.plugin.clone(), g.values.clone())) else { return };
        let Some(plugin) = self.doc.derived.plugins.get(&key).cloned() else {
            crate::props::section(ui, &key);
            ui.label(egui::RichText::new(t!("Das Plugin „%{name}“ ist nicht da. Die Form bleibt, wie sie ist.", name = key)).color(muted()));
            self.unlink_button(ui);
            return;
        };
        if self.plugin_fields.as_ref().is_none_or(|f| f.id != id || f.values != values) {
            let texts = plugin.params.iter().map(|p| (p.id.clone(), written(values.get(&p.id).unwrap_or(&p.default), p.kind))).collect();
            self.plugin_fields = Some(PluginFields { id, values: values.clone(), texts, input: ConstraintInput::default(), error: None });
        }
        let Some(mut fields) = self.plugin_fields.take() else { return };
        crate::props::section(ui, &t!(plugin.name.as_str()));
        if let Some((f, name)) = fields.input.click(ui.ctx()) {
            if let Some(text) = plugin.params.get(f).and_then(|p| fields.texts.get_mut(&p.id)) {
                *text = shape_edit::vars::apply_completion(text, &name);
            }
        }
        let mut changed: Option<(String, Value)> = None;
        // WHY: label above, field below in the panel's full width: the rows line up whatever the
        // plugin calls its fields, and the unit sits inside the field as in every other one
        let width = ui.available_width();
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, p) in plugin.params.iter().enumerate() {
            let tip = Tip::new(t!(p.label.as_str()), t!(p.help.as_str()));
            if p.kind == Kind::Bool {
                // a checkbox carries its label beside it
                ui.add_space(crate::props::FIELD_GAP);
                let mut on = *values.get(&p.id).unwrap_or(&p.default) == Value::Bool(true);
                if ui.checkbox(&mut on, t!(p.label.as_str())).tip(&tip).changed() {
                    changed = Some((p.id.clone(), Value::Bool(on)));
                }
                continue;
            }
            crate::props::label(ui, &t!(p.label.as_str())).tip(&tip);
            let value = values.get(&p.id).unwrap_or(&p.default);
            if let Some(new) = self.plugin_field(ui, (id, i), p, value, &mut fields, width) {
                changed = Some((p.id.clone(), new));
            }
            // a formula's worked out value, small, under its field
            if let (true, Some(Value::Formula { .. })) = (p.kind.is_number(), values.get(&p.id).or(Some(&p.default))) {
                if let Some(Value::Number(n)) = self.doc.generated(id).and_then(|g| g.drawn.get(&p.id)) {
                    let n = if p.kind == Kind::Length { shape_edit::units::len(*n) } else { super::fields::fmt(*n) };
                    ui.label(egui::RichText::new(format!("= {n}")).small().color(muted()));
                }
            }
        }
        if let Some((field, new)) = changed {
            let before = self.snapshot();
            let mut next = values.clone();
            next.insert(field, new);
            match self.doc.set_generated_values(id, next.clone()) {
                Ok(()) => {
                    (fields.values, fields.error) = (next, None);
                    self.push_undo_from(before);
                }
                // the shape stays as it was; the text stays too, to be put right
                Err(problem) => fields.error = Some(problem.message),
            }
        }
        let problem = fields.error.clone().or_else(|| self.doc.derived.plugin_problems.get(&id).map(|(_, p)| p.message.clone()));
        if let Some(message) = problem {
            ui.label(egui::RichText::new(format!("⚠ {message}")).color(crate::theme::error()));
        }
        self.plugin_fields = Some(fields);
        // under the values: make ordinary shapes of it
        ui.add_space(8.0);
        self.unlink_button(ui);
    }

    fn unlink_button(&mut self, ui: &mut egui::Ui) {
        let tip = Tip::new(t!("Vom Plugin lösen"), t!("Macht aus der Plugin-Form normale Formen: Sie lassen sich danach wie jede andere bearbeiten – Knoten verschieben, schneiden, verbinden. Die Werte des Plugins gehen dabei verloren, und das Plugin zeichnet die Form nicht mehr neu. Rückgängig machen geht jederzeit."));
        if ui.add_sized([ui.available_width(), 24.0], egui::Button::new(t!("Vom Plugin lösen"))).tip(&tip).clicked() {
            self.unlink_plugin_shapes();
        }
    }

    /// One field, `width` wide; returns its new value once it is taken (Enter, or the field is left).
    fn plugin_field(&self, ui: &mut egui::Ui, (id, i): (Guid, usize), p: &Param, value: &Value, fields: &mut PluginFields, width: f32) -> Option<Value> {
        match (p.kind, value) {
            // the panel shows a checkbox with its label itself
            (Kind::Bool, _) => return None,
            (Kind::Choice, Value::Text(now)) => {
                let shown = |key: &str| t!(p.option(key).unwrap_or(key));
                let mut picked = None;
                egui::ComboBox::from_id_salt(("plugin_choice", id, i)).selected_text(shown(now)).width(width).truncate().show_ui(ui, |ui| {
                    for (key, _) in &p.options {
                        if ui.selectable_label(key == now, shown(key)).clicked() && key != now {
                            picked = Some(Value::Text(key.clone()));
                        }
                    }
                });
                return picked;
            }
            _ => {}
        }
        let text = fields.texts.entry(p.id.clone()).or_default();
        let field = egui::Id::new(("plugin_field", id, i));
        let unit = match p.kind {
            Kind::Length => shape_edit::units::current().label(),
            Kind::Angle => "°",
            _ => "",
        };
        // the unit inside the field, at its right end; the text keeps clear of it
        let font = egui::TextStyle::Body.resolve(ui.style());
        let unit_width = if unit.is_empty() { 0.0 } else { ui.fonts(|f| f.layout_no_wrap(unit.to_string(), font.clone(), muted()).size().x) + 6.0 };
        let margin = ui.spacing().button_padding;
        let resp = ui.add(egui::TextEdit::singleline(text).id(field).desired_width(width - 2.0 * margin.x).margin(egui::Margin { left: margin.x, right: margin.x + unit_width, top: margin.y, bottom: margin.y }));
        if !unit.is_empty() {
            ui.painter().text(resp.rect.right_center() - Vec2::new(margin.x, 0.0), egui::Align2::RIGHT_CENTER, unit, font, muted());
        }
        let enter = ui.input(|inp| inp.key_pressed(egui::Key::Enter));
        let mut taken = false;
        if p.kind.is_number() {
            fields.input.cursor(ui.ctx(), i, field, text);
            let focused = resp.has_focus() || (resp.lost_focus() && enter);
            // Enter or a click takes a name from the list; Tab goes on to the next field
            let mut keys = Keys::read(ui.ctx(), false);
            let value_of = |name: &str| shape_edit::calc::eval(name, &self.doc.derived.vars_resolved).ok();
            taken = fields.input.suggest(ui.ctx(), i, field, resp.rect, text, &self.var_names(), &value_of, &mut keys, focused, 4.0).taken;
        }
        let picking = fields.input.refocus.is_some();
        if !resp.lost_focus() || taken || picking {
            return None;
        }
        if ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
            *text = written(value, p.kind);
            fields.error = None;
            return None;
        }
        let new = if p.kind.is_number() { typed(text, p.kind) } else { Value::Text(text.clone()) };
        // the same number, however it is written, is no change
        (written(&new, p.kind) != written(value, p.kind)).then_some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_number_is_plain_and_anything_else_a_formula() {
        assert_eq!(typed(" 12,5 ", Kind::Number), Value::Number(12.5));
        assert_eq!(typed("12.5=", Kind::Length), Value::Number(12.5));
        assert_eq!(typed("platte_d / 2", Kind::Length), Value::formula("platte_d / 2"));
        assert_eq!(typed("", Kind::Number), Value::formula(""));
        for v in [Value::Number(12.5), Value::formula("a + 1")] {
            assert_eq!(typed(&written(&v, Kind::Length), Kind::Length), v);
        }
    }

    #[test]
    fn a_plugins_length_is_typed_in_inches_in_an_inch_document_and_kept_in_mm() {
        shape_edit::units::set(shape_edit::units::Unit::Inch);
        let typed_in = typed("0.5", Kind::Length);
        let shown = written(&Value::Number(12.7), Kind::Length);
        let count = typed("4", Kind::Int);
        shape_edit::units::set(shape_edit::units::Unit::Mm);
        assert_eq!(typed_in, Value::Number(12.7));
        assert_eq!(shown, "0.5");
        assert_eq!(count, Value::Number(4.0), "a count is no length");
    }
}

