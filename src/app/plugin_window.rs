//! The plugin window (Help › Plugins…): the plugins on the left, the code in the middle, what it
//! draws and its fields on the right, what is wrong below. The text is checked in the background
//! while it is typed; saving makes the plugin the one in the tool column.

use super::*;
use crate::plugin_editor::{code_ui, Code};
use crate::theme::{ink, muted};
use cnc_plugins::library::{self, Checked, Own};
use cnc_plugins::{Kind, Outline, Param, Plugin, Value, Values};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How long after the last key the text is checked.
const PAUSE: Duration = Duration::from_millis(250);
/// How often the folder is looked at for changes by another program.
const LOOK: Duration = Duration::from_millis(1500);
/// The key of a text that was never saved.
const NEW: &str = "";

pub(super) struct PluginWindow {
    pub(super) open: bool,
    /// Where the person's own plugins are. None where there is no such place (the tests, the reviews).
    dir: Option<PathBuf>,
    own: Vec<Own>,
    looked: Instant,
    /// The plugin in the editor, and the texts that were changed and not saved, by key.
    key: Option<String>,
    drafts: BTreeMap<String, String>,
    text: String,
    code: Code,
    /// The values the preview is drawn with, where they are not the defaults.
    values: Values,
    /// What the last check found, and the one under way.
    plugin: Option<Plugin>,
    drawn: Vec<Outline>,
    problem: Option<cnc_plugins::Problem>,
    stale: Option<Instant>,
    checking: Option<mpsc::Receiver<Checked>>,
    /// The plugin that is deleted when the button is clicked once more.
    doomed: Option<String>,
    message: String,
}

impl PluginWindow {
    pub(super) fn new(dir: Option<PathBuf>) -> PluginWindow {
        let own = dir.as_deref().map(library::read).unwrap_or_default();
        PluginWindow { open: false, dir, own, looked: Instant::now(), key: None, drafts: BTreeMap::new(), text: String::new(), code: Code::default(), values: Values::new(), plugin: None, drawn: vec![], problem: None, stale: None, checking: None, doomed: None, message: String::new() }
    }

    /// The plugins there are: those that come along, and the person's own that load.
    pub(super) fn plugins(&self) -> cnc_core::document::Plugins {
        let own = self.own.iter().filter_map(|o| Some((o.key.clone(), Plugin::load(&o.source).ok()?)));
        // what comes along is never replaced by a file of the same name
        own.chain(cnc_plugins::builtin()).collect()
    }

    fn is_own(&self, key: &str) -> bool {
        key == NEW || self.own.iter().any(|o| o.key == key)
    }

    /// The text as it is saved.
    fn saved(&self, key: &str) -> Option<String> {
        self.own.iter().find(|o| o.key == key).map(|o| o.source.clone()).or_else(|| cnc_plugins::builtin().get(key).map(|p| p.source().to_string()))
    }

    /// Show plugin `key`; what was typed in another one is kept.
    fn show(&mut self, key: &str) {
        self.keep();
        let Some(text) = self.drafts.get(key).cloned().or_else(|| self.saved(key)) else { return };
        self.key = Some(key.to_string());
        self.text = text;
        self.code.close_list();
        self.values.clear();
        (self.plugin, self.problem, self.doomed) = (None, None, None);
        self.drawn.clear();
        self.message.clear();
        self.stale = Some(Instant::now() - PAUSE);
    }

    /// Keep the text in the editor when it is not the saved one.
    fn keep(&mut self) {
        let Some(key) = self.key.clone() else { return };
        if self.saved(&key).as_ref() == Some(&self.text) {
            self.drafts.remove(&key);
        } else if self.is_own(&key) {
            self.drafts.insert(key, self.text.clone());
        }
    }

    /// A new plugin with this text, not saved yet.
    fn start(&mut self, text: String) {
        self.keep();
        self.drafts.insert(NEW.into(), text);
        self.key = None;
        self.show(NEW);
    }

    /// Check the text once the typing pauses, away from the window: a plugin may take long.
    fn check(&mut self, ctx: &egui::Context, vars: &shape_edit::Resolved) {
        if let Some(found) = self.checking.as_ref().map(|rx| rx.try_recv()) {
            match found {
                Ok(found) => {
                    self.checking = None;
                    // a text that does not load keeps the last good picture
                    if found.plugin.is_some() {
                        self.plugin = found.plugin;
                    }
                    if found.problem.is_none() {
                        self.drawn = found.drawn;
                    }
                    self.problem = found.problem;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.checking = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let Some(since) = self.stale else { return };
        if since.elapsed() < PAUSE || self.checking.is_some() {
            return ctx.request_repaint_after(PAUSE);
        }
        self.stale = None;
        let (tx, rx) = mpsc::channel();
        let (text, values, vars, ctx) = (self.text.clone(), self.values.clone(), vars.clone(), ctx.clone());
        self.checking = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(library::check(&text, &values, &vars));
            ctx.request_repaint();
        });
    }

    /// Whether the list changed: a file was written or taken away by another program.
    fn look(&mut self) -> Vec<String> {
        let Some(dir) = self.dir.clone().filter(|_| self.looked.elapsed() > LOOK) else { return vec![] };
        self.looked = Instant::now();
        let now = library::read(&dir);
        let mut changed: Vec<String> = now.iter().filter(|n| self.own.iter().all(|o| o.key != n.key || o.written != n.written)).map(|n| n.key.clone()).collect();
        changed.extend(self.own.iter().filter(|o| now.iter().all(|n| n.key != o.key)).map(|o| o.key.clone()));
        if !changed.is_empty() {
            self.keep();
            self.own = now;
            // what is open and was not changed here shows the new text
            if let Some(key) = self.key.clone().filter(|k| changed.contains(k) && !self.drafts.contains_key(k)) {
                self.key = None;
                self.show(&key);
            }
        }
        changed
    }
}

impl App {
    /// Open the plugin window, with plugin `key` when one is asked for.
    pub(super) fn open_plugins(&mut self, key: Option<&str>) {
        self.plugin_window.open = true;
        let first = self.doc.plugins.keys().next().cloned();
        match key.map(str::to_string).or(if self.plugin_window.key.is_none() { first } else { None }) {
            Some(key) if self.plugin_window.key.as_deref() != Some(&key) => self.plugin_window.show(&key),
            _ => {}
        }
    }

    pub(super) fn plugin_window_ui(&mut self, ctx: &egui::Context) {
        if !self.plugin_window.open {
            return;
        }
        let changed = self.plugin_window.look();
        if !changed.is_empty() {
            self.plugins_changed(&changed);
        }
        self.plugin_window.check(ctx, &self.doc.vars_resolved);
        ctx.request_repaint_after(LOOK);
        let builder = egui::ViewportBuilder::default().with_title(t!("Plugins")).with_inner_size([1180.0, 720.0]).with_min_inner_size([760.0, 420.0]);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("plugin_window"), builder, |ctx, class| {
            if class == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new(t!("Plugins")).id(egui::Id::new("plugin_window_embedded")).open(&mut open).default_size([1000.0, 620.0]).show(ctx, |ui| self.plugin_window_body(ui));
                self.plugin_window.open = open;
            } else {
                egui::CentralPanel::default().frame(egui::Frame::none().fill(crate::theme::panel()).inner_margin(8.0)).show(ctx, |ui| self.plugin_window_body(ui));
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.plugin_window.keep();
                    self.plugin_window.open = false;
                }
            }
        });
    }

    fn plugin_window_body(&mut self, ui: &mut egui::Ui) {
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save_plugin();
        }
        egui::SidePanel::left("plugins_list").resizable(true).default_width(190.0).frame(egui::Frame::none()).show_inside(ui, |ui| self.plugin_list(ui));
        egui::SidePanel::right("plugins_preview").resizable(true).default_width(300.0).frame(egui::Frame::none().inner_margin(egui::Margin { left: 8.0, ..Default::default() })).show_inside(ui, |ui| self.plugin_preview(ui));
        let w = &mut self.plugin_window;
        let Some(key) = w.key.clone() else {
            ui.label(egui::RichText::new(t!("Links ein Plugin wählen oder ein neues anlegen.")).color(muted()));
            return;
        };
        let own = w.is_own(&key);
        egui::TopBottomPanel::bottom("plugins_problems").frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(0.0, 6.0))).show_inside(ui, |ui| {
            ui.label(egui::RichText::new(w.code.hint.as_deref().unwrap_or(" ")).monospace().small().color(muted()));
            match &w.problem {
                Some(p) => {
                    let place = p.line.map(|l| t!("Zeile %{n}: ", n = l)).unwrap_or_default();
                    let text = egui::RichText::new(format!("⚠ {place}{}", p.message)).color(crate::theme::error());
                    if ui.add(egui::Label::new(text).wrap().sense(Sense::click())).clicked() {
                        if let Some(l) = p.line {
                            w.code.jump_to(l as usize);
                        }
                    }
                }
                None if w.stale.is_some() || w.checking.is_some() => drop(ui.label(egui::RichText::new(t!("Wird geprüft …")).color(muted()))),
                None => drop(ui.label(egui::RichText::new(t!("✓ Keine Fehler")).color(muted()))),
            }
            if !w.message.is_empty() {
                ui.label(egui::RichText::new(&w.message).small().color(muted()));
            }
        });
        if !own {
            egui::TopBottomPanel::top("plugins_note").frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(0.0, 4.0))).show_inside(ui, |ui| {
                ui.label(egui::RichText::new(t!("Dieses Plugin gehört zu CncCraft und ist schreibgeschützt. „Kopieren“ legt ein eigenes davon an.")).color(muted()));
            });
        }
        let error = w.problem.as_ref().and_then(|p| p.line).map(|l| l as usize);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(crate::theme::field_bg())).show_inside(ui, |ui| {
            if code_ui(ui, egui::Id::new("plugin_code"), &mut w.text, &mut w.code, error, own) {
                w.stale = Some(Instant::now());
                w.message.clear();
                w.doomed = None;
            }
        });
    }

    fn plugin_list(&mut self, ui: &mut egui::Ui) {
        let has_folder = self.plugin_window.dir.is_some();
        let current = self.plugin_window.key.clone();
        self.plugin_window.keep();
        ui.horizontal_wrapped(|ui| {
            if ui.button(t!("Neu")).clicked() {
                self.plugin_window.start(library::TEMPLATE.to_string());
            }
            if ui.add_enabled(current.is_some(), egui::Button::new(t!("Kopieren"))).clicked() {
                let name = self.plugin_window.plugin.as_ref().map(|p| p.name.clone()).unwrap_or_default();
                let copy = t!("%{name} (Kopie)", name = name);
                let text = self.plugin_window.text.replacen(&format!("\"{name}\""), &format!("\"{copy}\""), 1);
                self.plugin_window.start(text);
            }
            let own = current.as_deref().is_some_and(|k| self.plugin_window.is_own(k));
            let dirty = current.as_deref().is_some_and(|k| self.plugin_window.drafts.contains_key(k));
            if ui.add_enabled(own && dirty && has_folder, egui::Button::new(t!("Speichern"))).clicked() {
                self.save_plugin();
            }
            let sure = current.is_some() && self.plugin_window.doomed == current;
            let label = if sure { t!("Wirklich löschen?") } else { t!("Löschen") };
            if ui.add_enabled(own, egui::Button::new(label)).clicked() {
                match current.clone() {
                    Some(key) if sure => self.delete_plugin(&key),
                    key => self.plugin_window.doomed = key,
                }
            }
        });
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let builtin = cnc_plugins_keys();
            let mut pick = None;
            let w = &self.plugin_window;
            let mut row = |ui: &mut egui::Ui, key: &str, name: String| {
                let mark = if w.drafts.contains_key(key) { "● " } else { "" };
                if ui.selectable_label(current.as_deref() == Some(key), format!("{mark}{name}")).clicked() {
                    pick = Some(key.to_string());
                }
            };
            ui.label(egui::RichText::new(t!("Eigene")).small().color(muted()));
            if w.drafts.contains_key(NEW) {
                row(ui, NEW, t!("Neu, nicht gespeichert"));
            }
            for o in &w.own {
                // one that does not load is there to be put right
                row(ui, &o.key, self.doc.plugins.get(&o.key).map_or_else(|| format!("⚠ {}", o.key), |p| t!(p.name.as_str())));
            }
            ui.add_space(6.0);
            ui.label(egui::RichText::new(t!("Mitgeliefert")).small().color(muted()));
            for key in builtin {
                row(ui, &key, self.doc.plugins.get(&key).map_or_else(|| key.clone(), |p| t!(p.name.as_str())));
            }
            if let Some(key) = pick {
                self.plugin_window.show(&key);
            }
            if let Some(dir) = &self.plugin_window.dir {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(t!("Ordner: %{dir}", dir = dir.display())).small().color(muted()));
            }
        });
    }

    fn plugin_preview(&mut self, ui: &mut egui::Ui) {
        let w = &mut self.plugin_window;
        let size = Vec2::new(ui.available_width(), (ui.available_height() * 0.45).min(ui.available_width()));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect(rect, 4.0, crate::theme::field_bg(), Stroke::new(1.0_f32, crate::theme::separator()));
        paint_outlines(&ui.painter().with_clip_rect(rect), rect.shrink(14.0), &w.drawn);
        ui.add_space(6.0);
        let Some(plugin) = w.plugin.clone() else { return };
        ui.horizontal(|ui| {
            icons::plugin_icon(ui, &plugin.icon, 38.0);
            icons::plugin_icon(ui, &plugin.icon, 24.0);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(&plugin.name).strong().color(ink()));
                ui.label(egui::RichText::new(&plugin.help).small().color(muted()));
            });
        });
        ui.separator();
        let mut changed = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("plugins_fields").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                for p in &plugin.params {
                    ui.label(t!(p.label.as_str())).on_hover_text(&p.help);
                    changed |= preview_field(ui, p, &mut w.values, &self.doc.vars_resolved);
                    ui.end_row();
                }
            });
            if !w.values.is_empty() && ui.button(t!("Auf Vorgaben zurücksetzen")).clicked() {
                w.values.clear();
                changed = true;
            }
        });
        if changed {
            w.stale = Some(Instant::now() - PAUSE);
        }
    }

    /// Save the text in the editor. A text with a mistake is saved too, but the plugin in use and its
    /// shapes stay as they are.
    fn save_plugin(&mut self) {
        let w = &mut self.plugin_window;
        let (Some(dir), Some(key)) = (w.dir.clone(), w.key.clone()) else { return };
        if !w.is_own(&key) {
            return;
        }
        let name = Plugin::load(&w.text).map(|p| p.name).unwrap_or_default();
        let builtin = cnc_plugins_keys();
        let to = if key == NEW { library::key_for(&name, &|k| builtin.iter().any(|b| b == k) || library::file(&dir, k).exists()) } else { key.clone() };
        let done = std::fs::create_dir_all(&dir).and_then(|()| crate::safefile::write(&library::file(&dir, &to), w.text.as_bytes()));
        if let Err(e) = done {
            w.message = t!("Speichern fehlgeschlagen: %{e}", e = e);
            return;
        }
        w.drafts.remove(&key);
        w.own = library::read(&dir);
        w.key = Some(to.clone());
        w.doomed = None;
        w.message = t!("Gespeichert: %{file}", file = library::file(&dir, &to).display());
        self.plugins_changed(&[to]);
    }

    fn delete_plugin(&mut self, key: &str) {
        let w = &mut self.plugin_window;
        w.drafts.remove(key);
        if let Some(dir) = w.dir.clone().filter(|_| key != NEW) {
            if let Err(e) = std::fs::remove_file(library::file(&dir, key)) {
                w.message = t!("Löschen fehlgeschlagen: %{e}", e = e);
                return;
            }
            w.own = library::read(&dir);
        }
        (w.key, w.doomed) = (None, None);
        w.text.clear();
        w.drawn.clear();
        (w.plugin, w.problem) = (None, None);
        self.plugins_changed(&[key.to_string()]);
    }

    /// The files of these plugins changed: take them over, and draw their shapes again.
    fn plugins_changed(&mut self, keys: &[String]) {
        let mut now = self.plugin_window.plugins();
        for key in keys {
            // a file with a mistake in it: the last good one stays in use
            if !now.contains_key(key) && self.plugin_window.own.iter().any(|o| o.key == *key) {
                if let Some(old) = self.doc.plugins.get(key) {
                    now.insert(key.clone(), old.clone());
                }
            }
        }
        self.doc.plugins = now;
        self.plugin_fields = None;
        let before = self.snapshot();
        for key in keys {
            if self.doc.plugins.contains_key(key) {
                self.doc.redraw_plugin(key);
            }
        }
        if before.0 != self.doc.shapes {
            self.push_undo_from(before);
        }
        if self.tool == DrawTool::Plugin && !self.doc.plugins.contains_key(&self.plugin_tool) {
            self.tool = DrawTool::Select;
        }
    }
}

fn cnc_plugins_keys() -> Vec<String> {
    cnc_plugins::BUILTIN.iter().map(|(k, _)| k.to_string()).collect()
}

/// One field of the preview; returns whether its value changed.
fn preview_field(ui: &mut egui::Ui, p: &Param, values: &mut Values, vars: &shape_edit::Resolved) -> bool {
    let now = values.get(&p.id).unwrap_or(&p.default).clone();
    let new = match (p.kind, &now) {
        (Kind::Bool, v) => {
            let mut on = *v == Value::Bool(true);
            ui.checkbox(&mut on, "");
            Value::Bool(on)
        }
        (Kind::Choice, Value::Text(v)) => {
            let mut v = v.clone();
            egui::ComboBox::from_id_salt(("plugins_choice", &p.id)).selected_text(t!(p.options.get(&v).map_or(v.as_str(), String::as_str))).show_ui(ui, |ui| {
                for (key, label) in &p.options {
                    ui.selectable_value(&mut v, key.clone(), t!(label.as_str()));
                }
            });
            Value::Text(v)
        }
        (k, v) if k.is_number() => {
            let Ok(Value::Number(mut n)) = p.worked_out(v, vars) else { return false };
            let before = n;
            let drag = egui::DragValue::new(&mut n).speed(if k == Kind::Int { 0.2 } else { 0.5 }).range(p.min.unwrap_or(f64::MIN)..=p.max.unwrap_or(f64::MAX)).max_decimals(if k == Kind::Int { 0 } else { 3 });
            ui.add(drag.suffix(match k {
                Kind::Length => " mm",
                Kind::Angle => " °",
                _ => "",
            }));
            if n == before { now.clone() } else { Value::Number(n) }
        }
        (_, Value::Text(v)) => {
            let mut v = v.clone();
            ui.add(egui::TextEdit::singleline(&mut v).desired_width(120.0));
            Value::Text(v)
        }
        _ => now.clone(),
    };
    let changed = new != now;
    if changed {
        values.insert(p.id.clone(), new);
    }
    changed
}

/// The outlines as large as fits, with their corners.
fn paint_outlines(painter: &egui::Painter, rect: Rect, outlines: &[Outline]) {
    let g = shape_edit::Generated { plugin: String::new(), values: Values::new(), drawn: Values::new(), outlines: outlines.to_vec(), origin: [0.0, 0.0], rotation: 0.0, mirrored: false };
    let Some((lo, hi)) = Shape::from(g.clone()).bounds() else { return };
    let (w, h) = ((hi[0] - lo[0]).max(1e-6) as f32, (hi[1] - lo[1]).max(1e-6) as f32);
    let k = (rect.width() / w).min(rect.height() / h);
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let at = |p: Pt| rect.center() + Vec2::new((p[0] - mid[0]) as f32 * k, -(p[1] - mid[1]) as f32 * k);
    for (shape, outline) in g.shapes().iter().zip(outlines) {
        for c in shape.contours() {
            let mut pts: Vec<Pos2> = c.pts.iter().map(|p| at(*p)).collect();
            if c.closed && !pts.is_empty() {
                pts.push(pts[0]);
            }
            painter.add(egui::Shape::line(pts, Stroke::new(1.5_f32, crate::theme::icon_line())));
        }
        for v in outline.points.iter().take(400) {
            painter.circle_filled(at(v.pos), 2.0, crate::theme::icon_line());
        }
    }
}
