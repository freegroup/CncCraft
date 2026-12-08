//! Shape plugins in the window: their tools in the column on the left, placing a shape, and its
//! fields in the properties. What they draw is worked out in the document (`cnc_core`).

use super::input::{ConstraintInput, Keys};
use super::*;
use crate::theme::{ink, muted};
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

/// A value as it is typed.
fn written(value: &Value) -> String {
    match value {
        Value::Number(n) => super::fields::fmt(*n),
        Value::Formula { formula } => formula.clone(),
        Value::Text(t) => t.clone(),
        Value::Bool(_) => String::new(),
    }
}

/// A typed number: plain, or a formula that is kept.
fn typed(text: &str) -> Value {
    let t = text.trim().trim_end_matches('=').trim();
    t.replace(',', ".").parse().map_or_else(|_| Value::formula(t), Value::Number)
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
                let name = self.doc.derived.plugins.get(&key).map(|p| t!(p.name.as_str())).unwrap_or_default();
                self.status = t!("%{name} eingefügt – die Werte stehen unter „Eigenschaften“", name = name);
            }
            Err(problem) => self.status = problem.message,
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
        // WHY: a refusal must be seen, the status line alone is not shown (#10)
        if let (Some(why), Some(ctx)) = (&refused, &self.egui_ctx) {
            crate::widgets::toast::post(ctx, why.clone());
        }
        self.status = refused.unwrap_or_else(|| t!("Vom Plugin gelöst – jetzt normale Formen"));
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
            ui.add_space(4.0);
            ui.label(egui::RichText::new(t!("Das Plugin „%{name}“ ist nicht da. Die Form bleibt, wie sie ist.", name = key)).color(muted()));
            self.unlink_button(ui);
            return;
        };
        if self.plugin_fields.as_ref().is_none_or(|f| f.id != id || f.values != values) {
            let texts = plugin.params.iter().map(|p| (p.id.clone(), written(values.get(&p.id).unwrap_or(&p.default)))).collect();
            self.plugin_fields = Some(PluginFields { id, values: values.clone(), texts, input: ConstraintInput::default(), error: None });
        }
        let Some(mut fields) = self.plugin_fields.take() else { return };
        ui.add_space(4.0);
        ui.label(egui::RichText::new(t!(plugin.name.as_str())).strong().color(ink()));
        if let Some((f, name)) = fields.input.click(ui.ctx()) {
            if let Some(text) = plugin.params.get(f).and_then(|p| fields.texts.get_mut(&p.id)) {
                *text = shape_edit::vars::apply_completion(text, &name);
            }
        }
        let mut changed: Option<(String, Value)> = None;
        // Every row fits the panel, whatever the plugin calls its fields: the labels take what the
        // longest needs, but at most a share of the width (a longer one is cut, its tooltip has it
        // whole); the fields take the rest, with room kept for the unit after them.
        let full = ui.available_width();
        let font = egui::TextStyle::Body.resolve(ui.style());
        let widest = plugin.params.iter().map(|p| ui.fonts(|f| f.layout_no_wrap(t!(p.label.as_str()), font.clone(), ink()).size().x)).fold(0.0, f32::max);
        let label_width = widest.min(full * LABEL_SHARE).ceil();
        let gap = ui.spacing().item_spacing.x;
        let field_width = (full - label_width - UNIT_WIDTH - 2.0 * gap).max(40.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        for (i, p) in plugin.params.iter().enumerate() {
            ui.horizontal(|ui| {
                // the label in a box of its own, from its left edge: cut at the box's end, never moved
                let (rect, _) = ui.allocate_exact_size(Vec2::new(label_width, ui.spacing().interact_size.y), Sense::hover());
                let place = egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center));
                let label = ui.allocate_new_ui(place, |ui| ui.add(egui::Label::new(t!(p.label.as_str())).truncate())).inner;
                label.tip(&Tip::new(t!(p.label.as_str()), t!(p.help.as_str())));
                let value = values.get(&p.id).unwrap_or(&p.default);
                if let Some(new) = self.plugin_field(ui, (id, i), p, value, &mut fields, field_width) {
                    changed = Some((p.id.clone(), new));
                }
            });
            // a formula's worked out value, small, under its field
            if let (true, Some(Value::Formula { .. })) = (p.kind.is_number(), values.get(&p.id).or(Some(&p.default))) {
                if let Some(Value::Number(n)) = self.doc.generated(id).and_then(|g| g.drawn.get(&p.id)) {
                    ui.horizontal(|ui| {
                        ui.add_space(label_width + gap);
                        ui.label(egui::RichText::new(format!("= {}", super::fields::fmt(*n))).small().color(muted()));
                    });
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
            (Kind::Bool, _) => {
                let mut on = *value == Value::Bool(true);
                return ui.checkbox(&mut on, "").changed().then_some(Value::Bool(on));
            }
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
        let resp = ui.horizontal(|ui| {
            let resp = ui.add(egui::TextEdit::singleline(text).id(field).desired_width(width));
            match p.kind {
                Kind::Length => drop(ui.label("mm")),
                Kind::Angle => drop(ui.label("°")),
                _ => {}
            }
            resp
        });
        let resp = resp.inner;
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
            *text = written(value);
            fields.error = None;
            return None;
        }
        let new = if p.kind.is_number() { typed(text) } else { Value::Text(text.clone()) };
        // the same number, however it is written, is no change
        (written(&new) != written(value)).then_some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_number_is_plain_and_anything_else_a_formula() {
        assert_eq!(typed(" 12,5 "), Value::Number(12.5));
        assert_eq!(typed("12.5="), Value::Number(12.5));
        assert_eq!(typed("platte_d / 2"), Value::formula("platte_d / 2"));
        assert_eq!(typed(""), Value::formula(""));
        for v in [Value::Number(12.5), Value::formula("a + 1")] {
            assert_eq!(typed(&written(&v)), v);
        }
    }
}

/// The most of the panel's width the labels of a plugin's fields take.
const LABEL_SHARE: f32 = 0.45;
/// The room kept after a field for its unit ("mm", "°").
const UNIT_WIDTH: f32 = 24.0;
