//! The plugin window (Help › Plugins…): the plugins on the left, the code in the middle, what it
//! draws and its fields on the right, what is wrong below. The text is checked in the background
//! while it is typed; saving makes the plugin the one in the tool column.

use super::*;
use crate::plugin_editor::{code_ui, Code};
use crate::theme::{ink, muted};
use cnc_plugins::library::{self, Checked, File};
use cnc_plugins::{Kind, Outline, Param, Plugin, Value, Values};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use crate::app::tooltip::{Tip, WithTip};

/// How long after the last key the text is checked.
const PAUSE: Duration = Duration::from_millis(250);
/// How often the folder is looked at for changes by another program.
const LOOK: Duration = Duration::from_millis(1500);
/// The key of a text that was never saved.
const NEW: &str = "";

pub(super) struct PluginWindow {
    pub(super) open: bool,
    /// Where the plugins are. None where there is no such place (the tests, the reviews).
    dir: Option<PathBuf>,
    files: Vec<File>,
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
    /// The question what to do with unsaved changes, while it is open.
    asking: Option<Asking>,
    /// The little window on writing plugins with an AI assistant, and when its guide was copied.
    guide_open: bool,
    guide_copied: Option<f64>,
    /// Importing a plugin from the gallery on the website.
    import: super::plugin_gallery::Import,
}

/// What waits for the answer about unsaved changes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asking {
    /// The plugin window is to be closed.
    Close,
    /// The program is to be ended.
    Quit,
}

impl PluginWindow {
    pub(super) fn new(dir: Option<PathBuf>) -> PluginWindow {
        // a folder that can't be written leaves the first plugins usable all the same
        let dir = dir.filter(|d| library::place_first(d).is_ok());
        let files = dir.as_deref().map_or_else(library::first, library::read);
        PluginWindow { open: false, dir, files, looked: Instant::now(), key: None, drafts: BTreeMap::new(), text: String::new(), code: Code::default(), values: Values::new(), plugin: None, drawn: vec![], problem: None, stale: None, checking: None, doomed: None, message: String::new(), asking: None, guide_open: false, guide_copied: None, import: Default::default() }
    }

    /// The plugins that load.
    pub(super) fn plugins(&self) -> cnc_core::document::Plugins {
        self.files.iter().filter_map(|f| Some((f.key.clone(), Plugin::load(&f.source).ok()?))).collect()
    }

    /// The text as it is saved.
    fn saved(&self, key: &str) -> Option<String> {
        self.files.iter().find(|f| f.key == key).map(|f| f.source.clone())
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
        } else {
            self.drafts.insert(key, self.text.clone());
        }
    }

    /// The little window on writing a plugin with an AI assistant: what to do, step by step, and the
    /// guide (`agent.md`) to copy.
    fn guide_ui(&mut self, ctx: &egui::Context) {
        let w = self;
        if !w.guide_open {
            return;
        }
        let now = ctx.input(|i| i.time);
        let copied = w.guide_copied.is_some_and(|t| now - t < 3.0);
        dialogs::window("plugin_guide", ctx).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.set_width(440.0);
            if dialogs::header(ui, &t!("Plugins mit KI schreiben")) {
                w.guide_open = false;
            }
            let text = |ui: &mut egui::Ui, s: String| drop(ui.add(egui::Label::new(egui::RichText::new(s).color(ink())).wrap()));
            text(ui, t!("Ein KI-Assistent wie Claude oder ChatGPT schreibt Ihnen ein Plugin nach Ihrer Beschreibung. agent.md gibt ihm alles, was er dafür braucht: das Format, alle Befehle, die Regeln und Beispiele."));
            ui.add_space(8.0);
            for (n, step) in [
                t!("agent.md in die Zwischenablage kopieren."),
                t!("In den Chat des Assistenten einfügen und beschreiben, was das Plugin zeichnen soll – zum Beispiel: „Eine runde Kabeldurchführung, 60 mm, mit drei Schraublöchern.“"),
                t!("Den Code, den er schreibt, hier unter „Neues Plugin“ einfügen und speichern."),
                t!("Das Plugin steht in der Palette. Meldet es einen Fehler, die Meldung mit der Zeile an den Assistenten zurückgeben."),
            ]
            .into_iter()
            .enumerate()
            {
                ui.horizontal_top(|ui| {
                    ui.label(egui::RichText::new(format!("{}.", n + 1)).strong().color(ink()));
                    text(ui, step);
                });
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let copy = egui::Button::new(egui::RichText::new(t!("agent.md kopieren")).strong().color(INK)).fill(ACCENT).min_size(Vec2::new(150.0, 28.0)).rounding(4.0);
                if ui.add(copy).tip(&Tip::new(t!("agent.md kopieren"), t!("Legt die Anleitung für den KI-Assistenten in die Zwischenablage."))).clicked() {
                    ctx.copy_text(cnc_plugins::AGENT_GUIDE.to_string());
                    w.guide_copied = Some(now);
                }
                if copied {
                    crate::widgets::done_note(ui, &t!("In der Zwischenablage"), 14.0, ink());
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                }
            });
            ui.add_space(6.0);
            ui.hyperlink_to(t!("Vorher im Browser ausprobieren: Playground ↗"), PLAYGROUND_URL).tip(&Tip::new(t!("Playground"), PLAYGROUND_URL));
        });
    }

    /// Whether a text was changed and not saved.
    pub(super) fn unsaved(&self) -> bool {
        let here = self.key.as_ref().is_some_and(|k| self.saved(k).as_ref() != Some(&self.text));
        here || self.drafts.keys().any(|k| Some(k) != self.key.as_ref())
    }

    /// Save every changed text; a text with a mistake too. Returns the keys of what was saved, also
    /// when the rest could not be.
    fn save_all(&mut self) -> Vec<String> {
        self.keep();
        self.doomed = None;
        let Some(dir) = self.dir.clone() else { return vec![] };
        let mut done = vec![];
        for (key, text) in self.drafts.clone() {
            let name = Plugin::load(&text).map(|p| p.name).unwrap_or_default();
            let to = if key == NEW { library::key_for(&name, &|k| library::file(&dir, k).exists()) } else { key.clone() };
            let saved = std::fs::create_dir_all(&dir).and_then(|()| crate::safefile::write(&library::file(&dir, &to), text.as_bytes()));
            if let Err(e) = saved {
                self.message = t!("Speichern fehlgeschlagen: %{e}", e = e);
                break;
            }
            self.drafts.remove(&key);
            if self.key.as_ref() == Some(&key) {
                self.key = Some(to.clone());
            }
            self.message = t!("Gespeichert: %{file}", file = library::file(&dir, &to).display());
            done.push(to);
        }
        self.files = library::read(&dir);
        done
    }

    /// Forget every change that was not saved.
    fn discard(&mut self) {
        self.drafts.clear();
        match self.key.take() {
            Some(key) if self.saved(&key).is_some() => {
                // what is shown is the saved text again
                self.text = self.saved(&key).unwrap_or_default();
                self.show(&key);
            }
            _ => self.clear(),
        }
    }

    /// Nothing in the editor.
    fn clear(&mut self) {
        (self.key, self.doomed, self.plugin, self.problem) = (None, None, None, None);
        self.text.clear();
        self.drawn.clear();
    }

    /// One plugin: its icon and name, a mark when it is changed or does not load, and under the
    /// pointer the buttons to copy and to delete it.
    fn row(&self, ui: &mut egui::Ui, plugins: &cnc_core::document::Plugins, key: &str, name: &str) -> Option<Wish> {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
        let over = ui.rect_contains_pointer(rect);
        // What is in the row is in a place of its own, there under the pointer or not: put into the
        // list itself, the buttons would move the rows below and change their ids.
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(key));
        paint_row(ui, rect, self.key.as_deref() == Some(key), over);
        let mut wish = resp.clicked().then_some(Wish::Show);
        let right = rect.right() - 6.0;
        if self.doomed.as_deref() == Some(key) {
            ui.painter().text(Pos2::new(rect.left() + 10.0, rect.center().y), egui::Align2::LEFT_CENTER, t!("Löschen?"), FontId::proportional(14.0), crate::theme::warning());
            // each button as wide as its word (in every language) needs, so it never breaks
            let (yes_text, no_text) = (t!("Ja"), t!("Nein"));
            let wide = |text: &str| {
                let font = egui::TextStyle::Button.resolve(ui.style());
                ui.fonts(|f| f.layout_no_wrap(text.to_string(), font, ink()).size().x) + 2.0 * ui.spacing().button_padding.x + 4.0
            };
            let (top, bottom) = (rect.top() + 6.0, rect.bottom() - 6.0);
            let yes = Rect::from_min_max(Pos2::new(right - wide(&yes_text).max(40.0), top), Pos2::new(right, bottom));
            let no = Rect::from_min_max(Pos2::new(yes.left() - 6.0 - wide(&no_text).max(40.0), top), Pos2::new(yes.left() - 6.0, bottom));
            if ui.put(yes, egui::Button::new(yes_text)).clicked() {
                wish = Some(Wish::Delete);
            }
            if ui.put(no, egui::Button::new(no_text)).clicked() {
                wish = Some(Wish::Spare);
            }
            return wish;
        }
        let broken = !plugins.contains_key(key) && key != NEW;
        let mid = |x: f32| Pos2::new(rect.left() + x, rect.center().y);
        match plugins.get(key) {
            Some(p) => icons::paint_plugin_icon(ui.painter(), mid(ICON_X), &p.icon, 26.0),
            None => drop(ui.painter().text(mid(ICON_X), egui::Align2::CENTER_CENTER, if broken { "⚠" } else { "" }, FontId::proportional(15.0), crate::theme::warning())),
        }
        // what is to the right takes its place from the name
        let room = right - if over { 56.0 } else { 14.0 } - (rect.left() + TEXT_X);
        let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), FontId::proportional(14.0), ink());
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(10.0));
        let galley = ui.fonts(|f| f.layout_job(job));
        ui.painter().galley(Pos2::new(rect.left() + TEXT_X, rect.center().y - galley.size().y / 2.0), galley, ink());
        if over {
            let bin = Rect::from_center_size(Pos2::new(right - 11.0, rect.center().y), Vec2::splat(22.0));
            if ui.put(bin, egui::Button::new("🗑").small().frame(false)).tip(&Tip::new(t!("Löschen"), "")).clicked() {
                wish = Some(Wish::Ask);
            }
            let twin = bin.translate(Vec2::new(-26.0, 0.0));
            let resp = ui.interact(twin, ui.id().with(("plugin_copy", key)), Sense::click()).tip(&Tip::new(t!("Kopieren"), ""));
            let stroke = Stroke::new(1.3_f32, if resp.hovered() { ink() } else { muted() });
            let sheet = |d: f32| Rect::from_center_size(twin.center() + Vec2::splat(d), Vec2::new(8.0, 10.0));
            ui.painter().rect_stroke(sheet(-2.0), 1.5, stroke);
            ui.painter().rect(sheet(2.0), 1.5, crate::theme::hover(), stroke);
            if resp.clicked() {
                wish = Some(Wish::Copy);
            }
        } else if self.drafts.contains_key(key) {
            ui.painter().circle_filled(Pos2::new(right - 6.0, rect.center().y), 4.0, ACCENT);
        }
        wish
    }

    /// A new plugin from the text of `key`, with a name of its own.
    fn copy(&mut self, key: &str) {
        self.keep();
        let Some(text) = self.drafts.get(key).cloned().or_else(|| self.saved(key)) else { return };
        let name = Plugin::load(&text).map(|p| p.name).unwrap_or_default();
        let copy = t!("%{name} (Kopie)", name = name);
        let text = ['"', '\''].iter().fold(text, |t, q| if name.is_empty() { t } else { t.replacen(&format!("{q}{name}{q}"), &format!("{q}{copy}{q}"), 1) });
        self.start(text);
    }

    /// Take a plugin over from the gallery: saved at once under a key of its own, then shown.
    /// Returns its key. Where there is no folder it is a new text, not saved.
    fn import(&mut self, text: String) -> Option<String> {
        let Some(dir) = self.dir.clone() else {
            self.start(text);
            return None;
        };
        self.keep();
        let name = Plugin::load(&text).map(|p| p.name).unwrap_or_default();
        let key = library::key_for(&name, &|k| library::file(&dir, k).exists());
        if let Err(e) = self.install(&key, &text) {
            self.message = t!("Importieren fehlgeschlagen: %{e}", e = e);
            return None;
        }
        self.key = None;
        self.show(&key);
        self.message = t!("Importiert: %{file}", file = library::file(&dir, &key).display());
        Some(key)
    }

    /// The one way a plugin from outside gets into the plugin folder: saved under exactly `key`
    /// (the one documents name it by). One that is there already stays as it is: nothing a person
    /// wrote or changed is written over.
    pub(super) fn install(&mut self, key: &str, text: &str) -> Result<(), String> {
        if self.has(key) {
            return Ok(());
        }
        self.put(key, text)
    }

    /// Save `text` as plugin `key`, over one that is there: for a plugin the person makes in
    /// another way than by writing it (a scanned tool), after asking.
    pub(super) fn put(&mut self, key: &str, text: &str) -> Result<(), String> {
        let Some(dir) = self.dir.clone() else { return Err(t!("Kein Plugin-Ordner")) };
        std::fs::create_dir_all(&dir).and_then(|()| crate::safefile::write(&library::file(&dir, key), text.as_bytes())).map_err(|e| e.to_string())?;
        self.files = library::read(&dir);
        Ok(())
    }

    /// Whether plugin `key` is in the folder.
    pub(super) fn has(&self, key: &str) -> bool {
        self.dir.as_ref().is_some_and(|dir| library::file(dir, key).exists())
    }

    /// Whether plugins can be saved (there is a plugin folder).
    pub(super) fn can_save(&self) -> bool {
        self.dir.is_some()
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
        let mut changed: Vec<String> = now.iter().filter(|n| self.files.iter().all(|o| o.key != n.key || o.written != n.written)).map(|n| n.key.clone()).collect();
        changed.extend(self.files.iter().filter(|o| now.iter().all(|n| n.key != o.key)).map(|o| o.key.clone()));
        if !changed.is_empty() {
            self.keep();
            self.files = now;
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
        let first = self.doc.derived.plugins.keys().next().cloned();
        match key.map(str::to_string).or(if self.plugin_window.key.is_none() { first } else { None }) {
            Some(key) if self.plugin_window.key.as_deref() != Some(&key) => self.plugin_window.show(&key),
            _ => {}
        }
    }

    pub(super) fn plugin_window_ui(&mut self, ctx: &egui::Context) {
        // the folder is watched whether the window is open or not: a plugin put there or taken away
        // shows in the palette (when the program has nothing to do, at its next frame)
        let changed = self.plugin_window.look();
        if !changed.is_empty() {
            self.plugins_changed(&changed);
        }
        if !self.plugin_window.open {
            return;
        }
        self.plugin_window.check(ctx, &self.doc.derived.vars_resolved);
        ctx.request_repaint_after(LOOK);
        let builder = egui::ViewportBuilder::default().with_title(t!("Plugins")).with_inner_size([1180.0, 720.0]).with_min_inner_size([760.0, 420.0]);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("plugin_window"), builder, |ctx, class| {
            if class == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new(t!("Plugins")).id(egui::Id::new("plugin_window_embedded")).open(&mut open).default_size([1000.0, 620.0]).show(ctx, |ui| self.plugin_window_body(ui));
                if !open {
                    self.close_plugins();
                }
            } else {
                egui::CentralPanel::default().frame(egui::Frame::none().fill(crate::theme::panel()).inner_margin(8.0)).show(ctx, |ui| self.plugin_window_body(ui));
                if ctx.input(|i| i.viewport().close_requested()) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.close_plugins();
                }
            }
        });
    }

    fn plugin_window_body(&mut self, ui: &mut egui::Ui) {
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save_plugins();
        }
        self.plugin_window.guide_ui(ui.ctx());
        // WHY: the import takes the window's place rather than opening a dialog of its own, so it
        // moves and resizes with the window
        if self.plugin_window.import.open {
            let have: Vec<String> = self.plugin_window.files.iter().map(|f| f.source.clone()).collect();
            if let Some(source) = self.plugin_window.import.ui(ui, &have) {
                if let Some(key) = self.plugin_window.import(source) {
                    self.plugins_changed(&[key]);
                }
            }
            return;
        }
        // first, so it runs under everything else
        egui::TopBottomPanel::bottom("plugins_bar").frame(egui::Frame::none()).show_separator_line(false).show_inside(ui, |ui| self.plugin_bar(ui));
        egui::SidePanel::left("plugins_list").resizable(true).default_width(280.0).width_range(200.0..=420.0).frame(egui::Frame::none().inner_margin(egui::Margin { right: 8.0, ..Default::default() })).show_inside(ui, |ui| self.plugin_list(ui));
        egui::SidePanel::right("plugins_preview").resizable(true).default_width(300.0).frame(egui::Frame::none().inner_margin(egui::Margin { left: 8.0, ..Default::default() })).show_inside(ui, |ui| self.plugin_preview(ui));
        let w = &mut self.plugin_window;
        if w.key.is_none() {
            ui.label(egui::RichText::new(t!("Links ein Plugin wählen oder ein neues anlegen.")).color(muted()));
            return;
        }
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
                None => drop(ui.label(egui::RichText::new(t!("Keine Fehler")).color(muted()))),
            }
            if !w.message.is_empty() {
                ui.label(egui::RichText::new(&w.message).small().color(muted()));
            }
        });
        let error = w.problem.as_ref().and_then(|p| p.line).map(|l| l as usize);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(crate::theme::field_bg())).show_inside(ui, |ui| {
            if code_ui(ui, egui::Id::new("plugin_code"), &mut w.text, &mut w.code, error) {
                w.stale = Some(Instant::now());
                w.message.clear();
                w.doomed = None;
            }
        });
    }

    /// The plugins, one row each over the whole width; the last row makes a new one.
    fn plugin_list(&mut self, ui: &mut egui::Ui) {
        self.plugin_window.keep();
        if let Some(dir) = &self.plugin_window.dir {
            let path = dir.display().to_string();
            egui::TopBottomPanel::bottom("plugins_folder").frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(4.0, 6.0))).show_separator_line(false).show_inside(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(&path).small().color(muted())).truncate()).tip(&Tip::new(t!("Plugin-Ordner"), path.clone()));
            });
        }
        let w = &self.plugin_window;
        // by name; one that does not load is there to be put right
        let name = |key: &str| self.doc.derived.plugins.get(key).map_or_else(|| key.to_string(), |p| t!(p.name.as_str()));
        let mut rows: Vec<(String, String)> = w.files.iter().map(|f| (f.key.clone(), name(&f.key))).collect();
        rows.sort_by_key(|(_, name)| name.to_lowercase());
        if w.drafts.contains_key(NEW) {
            rows.push((NEW.into(), t!("Neu, nicht gespeichert")));
        }
        let mut wish = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (key, name) in &rows {
                if let Some(w) = self.plugin_window.row(ui, &self.doc.derived.plugins, key, name) {
                    wish = Some((key.clone(), w));
                }
            }
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
            let color = if resp.hovered() { ink() } else { muted() };
            paint_row(ui, rect, false, resp.hovered());
            let c = Pos2::new(rect.left() + ICON_X, rect.center().y);
            for d in [Vec2::new(6.0, 0.0), Vec2::new(0.0, 6.0)] {
                ui.painter().line_segment([c - d, c + d], Stroke::new(1.6_f32, color));
            }
            ui.painter().text(Pos2::new(rect.left() + TEXT_X, rect.center().y), egui::Align2::LEFT_CENTER, t!("Neues Plugin"), FontId::proportional(14.0), color);
            if resp.clicked() {
                wish = Some((String::new(), Wish::New));
            }
            // the gallery on the website, to take a plugin over from
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
            let resp = resp.tip(&Tip::new(t!("Plugin importieren"), t!("Zeigt die Plugins der Galerie auf der Website; ein Klick übernimmt eines in Ihre Plugins.")));
            let color = if resp.hovered() { ink() } else { muted() };
            paint_row(ui, rect, false, resp.hovered());
            let c = Pos2::new(rect.left() + ICON_X, rect.center().y);
            let stroke = Stroke::new(1.6_f32, color);
            // an arrow down into a tray
            for (a, b) in [((0.0, -7.0), (0.0, 3.0)), ((-4.0, -1.0), (0.0, 3.0)), ((4.0, -1.0), (0.0, 3.0)), ((-7.0, 2.0), (-7.0, 7.0)), ((-7.0, 7.0), (7.0, 7.0)), ((7.0, 7.0), (7.0, 2.0))] {
                ui.painter().line_segment([c + Vec2::new(a.0, a.1), c + Vec2::new(b.0, b.1)], stroke);
            }
            ui.painter().text(Pos2::new(rect.left() + TEXT_X, rect.center().y), egui::Align2::LEFT_CENTER, t!("Plugin importieren…"), FontId::proportional(14.0), color);
            if resp.clicked() {
                wish = Some((String::new(), Wish::Import));
            }
        });
        let w = &mut self.plugin_window;
        match wish {
            Some((key, Wish::Show)) => w.show(&key),
            Some((_, Wish::New)) => w.start(library::TEMPLATE.to_string()),
            Some((_, Wish::Import)) => w.import.open(ui.ctx()),
            Some((key, Wish::Copy)) => w.copy(&key),
            Some((key, Wish::Ask)) => w.doomed = Some(key),
            Some((_, Wish::Spare)) => w.doomed = None,
            Some((key, Wish::Delete)) => self.delete_plugin(&key),
            None => {}
        }
    }

    fn plugin_preview(&mut self, ui: &mut egui::Ui) {
        let w = &mut self.plugin_window;
        let size = Vec2::new(ui.available_width(), (ui.available_height() * 0.45).min(ui.available_width()));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect(rect, 4.0, crate::theme::field_bg(), Stroke::new(1.0_f32, crate::theme::separator()));
        paint_outlines(&ui.painter().with_clip_rect(rect), rect.shrink(14.0), &w.drawn, true);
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
                    ui.label(t!(p.label.as_str())).tip(&Tip::new(t!(p.label.as_str()), t!(p.help.as_str())));
                    changed |= preview_field(ui, p, &mut w.values, &self.doc.derived.vars_resolved);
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

    /// Save all changes. A plugin with a mistake is saved too, but the one in use and its shapes stay
    /// as they are. Returns whether everything could be saved.
    fn save_plugins(&mut self) -> bool {
        let saved = self.plugin_window.save_all();
        if !saved.is_empty() {
            self.plugins_changed(&saved);
        }
        !self.plugin_window.unsaved()
    }

    /// Close the plugin window, asking first when something is not saved.
    fn close_plugins(&mut self) {
        if self.plugin_window.unsaved() {
            self.plugin_window.asking = Some(Asking::Close);
        } else {
            self.plugin_window.open = false;
        }
    }

    /// The program is to be ended: whether changed plugins have to be asked about first. The question
    /// is put then, and the program goes on ending once it is answered.
    pub(super) fn plugins_hold_quit(&mut self) -> bool {
        if !self.plugin_window.unsaved() {
            return false;
        }
        self.plugin_window.open = true;
        self.plugin_window.asking = Some(Asking::Quit);
        true
    }

    /// The bar at the bottom: save, or go without the changes; or the question about them.
    fn plugin_bar(&mut self, ui: &mut egui::Ui) {
        let main = |text: String| egui::Button::new(egui::RichText::new(text).strong().color(INK)).fill(ACCENT).min_size(Vec2::new(110.0, 28.0)).rounding(4.0);
        let plain = |text: String| egui::Button::new(text).min_size(Vec2::new(110.0, 28.0)).rounding(4.0);
        let can_save = self.plugin_window.dir.is_some();
        let mut answered = None;
        dialogs::dialog_buttons(ui, |ui| match self.plugin_window.asking {
            Some(asking) => {
                if ui.add_enabled(can_save, main(t!("Speichern"))).clicked() && self.save_plugins() {
                    answered = Some(asking);
                }
                if ui.add(plain(t!("Nicht speichern"))).clicked() {
                    self.plugin_window.discard();
                    answered = Some(asking);
                }
                if ui.add(plain(t!("Weiter bearbeiten"))).clicked() {
                    self.plugin_window.asking = None;
                }
                ui.label(egui::RichText::new(t!("Es gibt ungespeicherte Änderungen.")).color(crate::theme::warning()));
            }
            None => {
                // Save saves and closes; Close only closes, what was typed stays for the next time
                if ui.add_enabled(can_save, main(t!("Speichern"))).tip(&Tip::new(t!("Speichern"), t!("Speichert alle Änderungen und schließt das Fenster")).shortcut("⌘S")).clicked() && self.save_plugins() {
                    self.plugin_window.open = false;
                }
                if ui.add(plain(t!("Schließen"))).tip(&Tip::new(t!("Schließen"), "")).clicked() {
                    self.plugin_window.open = false;
                }
                // on the left: writing a plugin with an AI assistant, and where to see what plugins can do
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let tip = Tip::new(t!("Mit KI schreiben"), t!("Ein KI-Assistent schreibt ein Plugin nach Ihrer Beschreibung: agent.md gibt ihm alles, was er dafür braucht."));
                    if ui.add(plain(t!("Mit KI schreiben…"))).tip(&tip).clicked() {
                        self.plugin_window.guide_open = true;
                    }
                    ui.add_space(8.0);
                    let url = gallery_url();
                    ui.hyperlink_to(t!("Galerie, Beispiele und Hilfe zu Plugins ↗"), &url).tip(&Tip::new(t!("Plugin-Galerie"), &url));
                });
            }
        });
        if let Some(asking) = answered {
            self.plugin_window.asking = None;
            self.plugin_window.open = false;
            if asking == Asking::Quit {
                ui.ctx().send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
            }
        }
    }

    fn delete_plugin(&mut self, key: &str) {
        let w = &mut self.plugin_window;
        w.drafts.remove(key);
        if let Some(dir) = w.dir.clone().filter(|_| key != NEW) {
            if let Err(e) = std::fs::remove_file(library::file(&dir, key)) {
                w.message = t!("Löschen fehlgeschlagen: %{e}", e = e);
                return;
            }
            w.files = library::read(&dir);
        }
        w.clear();
        self.plugins_changed(&[key.to_string()]);
    }

    /// The files of these plugins changed: take them over, and draw their shapes again.
    /// Install plugins from outside (`(key, source)`, e.g. from the gallery) and put them to use.
    /// Returns what went wrong, one line per plugin that could not be installed.
    pub(in crate::app) fn install_plugins(&mut self, plugins: &[(String, String)]) -> Vec<String> {
        let mut done = vec![];
        let mut failed = vec![];
        for (key, source) in plugins {
            match self.plugin_window.install(key, source) {
                Ok(()) => done.push(key.clone()),
                Err(e) => failed.push(t!("Plugin %{key} nicht installiert: %{e}", key = key, e = e)),
            }
        }
        self.plugins_changed(&done);
        failed
    }

    /// Plugins of the folder were added, changed or removed: put the folder's plugins to use and
    /// draw the shapes of those again.
    pub(in crate::app) fn plugins_changed(&mut self, keys: &[String]) {
        let mut now = self.plugin_window.plugins();
        for key in keys {
            // a file with a mistake in it: the last good one stays in use
            if !now.contains_key(key) && self.plugin_window.files.iter().any(|o| o.key == *key) {
                if let Some(old) = self.doc.derived.plugins.get(key) {
                    now.insert(key.clone(), old.clone());
                }
            }
        }
        self.doc.derived.plugins = std::sync::Arc::new(now);
        self.plugin_fields = None;
        let before = self.snapshot();
        for key in keys {
            if self.doc.derived.plugins.contains_key(key) {
                self.doc.redraw_plugin(key);
            }
        }
        if before.shapes != self.doc.shapes {
            self.push_undo_from(before);
        }
        if self.tool == DrawTool::Plugin && !self.doc.derived.plugins.contains_key(&self.plugin_tool) {
            self.tool = DrawTool::Select;
        }
    }
}

/// What a click in the list asks for.
enum Wish {
    Show,
    New,
    /// Take one over from the gallery on the website.
    Import,
    Copy,
    /// Delete it, once that is confirmed in the row; and the two answers.
    Ask,
    Delete,
    Spare,
}

const ROW_HEIGHT: f32 = 38.0;
/// Where a row's icon has its middle, and where its name starts.
const ICON_X: f32 = 22.0;
const TEXT_X: f32 = 44.0;

/// The plugin gallery on the website, in the language of the interface: many examples, live,
/// with the help on writing plugins.
pub(in crate::app) fn gallery_url() -> String {
    crate::lang::Lang::current().site_url("hilfe/Help/page/plugin-galerie/index.html")
}
/// The playground on the website: a plugin's code, its fields and a live picture, in the browser.
const PLAYGROUND_URL: &str = "https://freegroup.github.io/CncCraft/playground/index.html";

fn paint_row(ui: &egui::Ui, rect: Rect, chosen: bool, over: bool) {
    let fill = match (chosen, over) {
        (true, _) => crate::theme::row_active(),
        (_, true) => crate::theme::hover(),
        _ => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, 4.0, fill);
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
            egui::ComboBox::from_id_salt(("plugins_choice", &p.id)).selected_text(t!(p.option(&v).unwrap_or(v.as_str()))).show_ui(ui, |ui| {
                for (key, label) in &p.options {
                    ui.selectable_value(&mut v, key.clone(), t!(label.as_str()));
                }
            });
            Value::Text(v)
        }
        (k, v) if k.is_number() => {
            let Ok(Value::Number(mut n)) = p.worked_out(v, vars) else { return false };
            let before = n;
            let (lo, hi) = (p.min.unwrap_or(f64::MIN), p.max.unwrap_or(f64::MAX));
            if k == Kind::Length {
                // the plugin gets mm; the field speaks the document's unit
                ui.add(crate::widgets::unit_field::length(&mut n, lo, hi));
            } else {
                let drag = egui::DragValue::new(&mut n).speed(if k == Kind::Int { 0.2 } else { 0.5 }).range(lo..=hi).max_decimals(if k == Kind::Int { 0 } else { 3 });
                ui.add(drag.suffix(if k == Kind::Angle { " °" } else { "" }));
            }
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
/// What a plugin draws, fitted into `rect`; with `nodes` its points marked as well.
pub(super) fn paint_outlines(painter: &egui::Painter, rect: Rect, outlines: &[Outline], nodes: bool) {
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
        for v in outline.points.iter().take(if nodes { 400 } else { 0 }) {
            painter.circle_filled(at(v.pos), 2.0, crate::theme::icon_line());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "export default { name: 'Erstes', draw(v, cad) { cad.circle('c', 0, 0, 5); } };";

    /// A window on a folder of its own with two plugins, a and b.
    fn window(name: &str) -> (PluginWindow, PathBuf) {
        let dir = std::env::temp_dir().join(format!("cnccraft-window-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for key in ["a", "b"] {
            std::fs::write(library::file(&dir, key), A).unwrap();
        }
        (PluginWindow::new(Some(dir.clone())), dir)
    }

    #[test]
    fn a_plugin_from_outside_is_installed_under_its_key_and_never_over_one_that_is_there() {
        let (mut w, dir) = window("install");
        let gear = "export default { name: 'Zahnrad', draw(v, cad) { cad.circle('c', 0, 0, 9); } };";
        w.install("gear-x", gear).unwrap();
        assert_eq!(std::fs::read_to_string(library::file(&dir, "gear-x")).unwrap(), gear);
        assert!(w.plugins().contains_key("gear-x"), "in use at once");
        w.install("a", gear).unwrap();
        assert_eq!(std::fs::read_to_string(library::file(&dir, "a")).unwrap(), A, "a plugin that is there stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_writes_every_changed_text_and_a_new_one_gets_a_name() {
        let (mut w, dir) = window("save");
        w.show("a");
        assert!(!w.unsaved() && w.save_all().is_empty(), "nothing to save");
        w.text.push_str("// a");
        assert!(w.unsaved());
        w.show("b");
        w.text = "export default {".into();
        w.start(A.replace("Erstes", "Mein Neues"));
        assert!(w.unsaved());
        let mut saved = w.save_all();
        saved.sort();
        assert_eq!(saved, ["a", "b", "mein-neues"]);
        assert!(!w.unsaved() && w.key.as_deref() == Some("mein-neues"));
        assert_eq!(std::fs::read_to_string(library::file(&dir, "a")).unwrap(), format!("{A}// a"));
        assert_eq!(std::fs::read_to_string(library::file(&dir, "b")).unwrap(), "export default {", "one with a mistake too");
        assert!(w.plugins().contains_key("mein-neues") && !w.plugins().contains_key("b"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_plugin_put_into_the_folder_or_taken_away_is_seen_with_the_window_closed() {
        let (mut w, dir) = window("watch");
        assert!(!w.open && w.look().is_empty(), "not looked again too soon");
        std::fs::write(library::file(&dir, "c"), A).unwrap();
        std::fs::remove_file(library::file(&dir, "b")).unwrap();
        w.looked -= LOOK * 2;
        let mut changed = w.look();
        changed.sort();
        assert_eq!(changed, ["b", "c"]);
        assert_eq!(w.plugins().keys().collect::<Vec<_>>(), ["a", "c", "gear"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_guide_window_copies_agent_md_with_one_click() {
        let (mut w, dir) = window("guide");
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx, false);
        w.guide_open = true;
        let frame = |w: &mut PluginWindow, events: Vec<egui::Event>| {
            let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))), ..Default::default() };
            ctx.run(input, |ctx| w.guide_ui(ctx))
        };
        // where the button is, from the text drawn on it
        let mut button = None;
        for _ in 0..3 {
            let out = frame(&mut w, vec![]);
            button = out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == t!("agent.md kopieren") => Some(t.pos + t.galley.size() / 2.0),
                _ => None,
            });
        }
        let at = button.expect("the copy button is there");
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut w, vec![egui::Event::PointerMoved(at), press(true)]);
        let out = frame(&mut w, vec![press(false)]);
        assert_eq!(out.platform_output.copied_text, cnc_plugins::AGENT_GUIDE);
        assert!(w.guide_copied.is_some() && w.guide_open);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancelling_takes_over_nothing() {
        let (mut w, dir) = window("cancel");
        w.show("a");
        w.text.push_str("// a");
        w.show("b");
        w.text.push_str("// b");
        w.discard();
        assert!(!w.unsaved() && w.text == A && w.key.as_deref() == Some("b"));
        w.show("a");
        assert_eq!(w.text, A);
        w.start("new".into());
        w.discard();
        assert!(!w.unsaved() && w.key.is_none() && w.text.is_empty(), "a new one is gone");
        assert!(["a", "b"].iter().all(|k| std::fs::read_to_string(library::file(&dir, k)).unwrap() == A));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_rows_stay_where_they_are_under_the_pointer() {
        let (mut w, dir) = window("rows");
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx, false); // the rows take their colours from the theme
        // where the rows below land, and the id the next one would have
        let lay = |w: &PluginWindow, pointer: Pos2| {
            let mut found = None;
            for _ in 0..3 {
                let input = egui::RawInput { events: vec![egui::Event::PointerMoved(pointer)], ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let top = ui.cursor().top();
                        for key in ["a", "b"] {
                            w.row(ui, &Default::default(), key, key);
                        }
                        found = Some((top, ui.cursor(), ui.next_auto_id()));
                    });
                });
            }
            found.unwrap()
        };
        let away = lay(&w, Pos2::new(500.0, 500.0));
        assert_eq!(away.1.top() - away.0, 2.0 * (ROW_HEIGHT + 2.0));
        let over = Pos2::new(60.0, away.0 + ROW_HEIGHT / 2.0);
        assert_eq!(lay(&w, over), away, "buttons");
        w.doomed = Some("a".into());
        assert_eq!(lay(&w, over), away, "question");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_question_in_a_row_keeps_every_word_on_one_line() {
        let (mut w, dir) = window("question");
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx, false);
        w.doomed = Some("a".into());
        let mut lines = vec![];
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::SidePanel::left("list").exact_width(230.0).show(ctx, |ui| drop(w.row(ui, &Default::default(), "a", "a")));
            });
            lines = out.shapes.iter().filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.galley.rows.len())),
                _ => None,
            }).collect();
        }
        assert!(lines.iter().any(|(text, _)| *text == t!("Nein")), "{lines:?}");
        assert!(lines.iter().all(|(_, rows)| *rows == 1), "{lines:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_import_is_saved_at_once_under_a_name_of_its_own() {
        let (mut w, dir) = window("import");
        let key = w.import(A.to_string()).expect("saved");
        assert!(library::file(&dir, &key).exists() && !w.unsaved() && w.key.as_deref() == Some(key.as_str()));
        let again = w.import(A.to_string()).expect("saved");
        assert_ne!(key, again, "a second import does not write over the first");
    }

    #[test]
    fn a_copy_has_a_name_of_its_own_and_leaves_the_original() {
        let (mut w, dir) = window("copy");
        w.show("b");
        w.text.push_str("// b");
        w.copy("a");
        let copy = Plugin::load(&w.text).unwrap();
        assert!(copy.name != "Erstes" && copy.name.starts_with("Erstes"), "{}", copy.name);
        assert!(w.key.as_deref() == Some(NEW) && w.drafts["b"].ends_with("// b"), "what was typed elsewhere is kept");
        assert_eq!(w.saved("a").as_deref(), Some(A));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_taken_back_is_no_change() {
        let (mut w, dir) = window("back");
        w.show("a");
        w.text.push('x');
        w.keep();
        assert!(w.unsaved());
        w.text.pop();
        assert!(!w.unsaved(), "also before the list has noticed");
        w.keep();
        assert!(w.drafts.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
