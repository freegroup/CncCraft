//! The notice shown when a project opened uses plugins that are not installed here. Their shapes
//! stay as they were last drawn; plugin by plugin the person decides what becomes of them: load
//! the plugin from the gallery (when it is there), turn its shapes into polygons, or remove them.

use crate::app::plugin_gallery::{fetch, poll, sources_for, Pending};
use crate::app::*;

/// The plugins found in the gallery: each by its key, with its source.
type Found = Vec<(String, String)>;

/// The gallery lookup for the missing plugins.
enum Lookup {
    Loading(Pending<Found>),
    Done(Found),
    Failed,
}

/// A project opened without some of its plugins: each plugin, with what became of it once it is
/// decided on.
pub(in crate::app) struct PluginsMissing {
    rows: Vec<(String, Option<String>)>,
    lookup: Lookup,
}

impl PluginsMissing {
    pub(in crate::app) fn new(missing: Vec<String>, ctx: Option<egui::Context>) -> Self {
        let keys = missing.clone();
        let lookup = Lookup::Loading(fetch(ctx, move |data| Ok(sources_for(data, &keys))));
        PluginsMissing { rows: missing.into_iter().map(|key| (key, None)).collect(), lookup }
    }

    /// The source of `key` in the gallery, once it is found there.
    fn source(&self, key: &str) -> Option<&str> {
        match &self.lookup {
            Lookup::Done(found) => found.iter().find(|(k, _)| k == key).map(|(_, s)| s.as_str()),
            _ => None,
        }
    }
}

/// What the person chose for one plugin.
enum Choice {
    Load(String),
    Polygons,
    Remove,
}

impl App {
    /// The notice listing the plugins a project needs but that are not installed, each with what
    /// can be done about its shapes.
    pub(in crate::app) fn plugins_missing_ui(&mut self, ctx: &egui::Context) {
        let Some(pm) = self.plugins_missing.as_mut() else { return };
        if let Lookup::Loading(pending) = &pm.lookup {
            match poll(pending) {
                Some(Ok(found)) => pm.lookup = Lookup::Done(found),
                Some(Err(_)) => pm.lookup = Lookup::Failed,
                None => {}
            }
        }
        let pm = self.plugins_missing.as_ref().expect("checked above");
        let counts: Vec<usize> = pm.rows.iter().map(|(k, _)| self.doc.shapes_of_plugin(k).len()).collect();
        let mut close = false;
        let mut chosen: Option<(String, Choice)> = None;
        dialogs::window("Plugins nicht gefunden", ctx).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.set_width(520.0);
            if dialogs::header(ui, &t!("Plugins nicht gefunden")) {
                close = true;
            }
            ui.label(egui::RichText::new(t!("Manche Elemente werden von Plugins gesteuert und gezeichnet. Leider fehlen Ihnen eines oder mehrere dieser Plugins.")).strong().color(ink()));
            ui.label(t!("Sie können sie entweder nachladen oder nur noch die erzeugten Polygone verwenden – ihre Parameter lassen sich dann allerdings nicht mehr ändern."));
            ui.add_space(8.0);
            for ((key, done), n) in pm.rows.iter().zip(&counts) {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(key).strong().color(ink()));
                        let place = match &pm.lookup {
                            Lookup::Loading(_) => t!("wird in der Galerie gesucht …"),
                            Lookup::Done(_) if pm.source(key).is_some() => t!("in der Galerie"),
                            Lookup::Done(_) => t!("nicht in der Galerie"),
                            Lookup::Failed => t!("Galerie nicht erreichbar"),
                        };
                        if done.is_none() {
                            ui.label(egui::RichText::new(t!("%{n} Element(e) · %{place}", n = n, place = place)).small().color(muted()));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // WHY: once decided the row stays, with what happened, and its buttons go:
                        // the plugins are taken one by one, "Weiter" closes when the person is done
                        if let Some(done) = done {
                            ui.label(egui::RichText::new(done).color(ink()));
                            check_mark(ui);
                            return;
                        }
                        let tip = Tip::new(t!("Elemente entfernen"), t!("Löscht die Elemente dieses Plugins aus dem Dokument."));
                        if ui.button(t!("Entfernen")).tip(&tip).clicked() {
                            chosen = Some((key.clone(), Choice::Remove));
                        }
                        let tip = Tip::new(t!("In Polygone umwandeln"), t!("Löst die Elemente vom Plugin: Sie bleiben, wie sie zuletzt gezeichnet wurden, und lassen sich wie normale Elemente bearbeiten; ihre Parameter gibt es dann nicht mehr."));
                        if ui.button(t!("In Polygone umwandeln")).tip(&tip).clicked() {
                            chosen = Some((key.clone(), Choice::Polygons));
                        }
                        // WHY: only offered when the gallery has the plugin
                        if let Some(source) = pm.source(key) {
                            let tip = Tip::new(t!("Plugin nachladen"), t!("Holt das Plugin aus der Galerie in Ihre Plugins; die Elemente werden wieder von ihm gezeichnet."));
                            if ui.button(t!("Nachladen")).tip(&tip).clicked() {
                                chosen = Some((key.clone(), Choice::Load(source.to_string())));
                            }
                        }
                    });
                });
            }
            let open = pm.rows.iter().any(|(_, done)| done.is_none());
            dialog_buttons(ui, |ui| {
                let tip = if open { t!("Die übrigen Elemente bleiben, wie sie zuletzt gezeichnet wurden.") } else { String::new() };
                if ui.button(t!("Weiter")).tip(&Tip::new(t!("Weiter"), tip)).clicked() {
                    close = true;
                }
            });
        });
        if let Some((key, choice)) = chosen {
            let shapes = self.doc.shapes_of_plugin(&key);
            let done = match choice {
                Choice::Load(source) => match self.install_plugins(&[(key.clone(), source)]).first() {
                    Some(failed) => {
                        self.status = failed.clone();
                        None
                    }
                    None => Some(t!("Plugin geladen")),
                },
                Choice::Polygons => {
                    self.unlink_shapes(shapes);
                    Some(t!("in Polygone umgewandelt"))
                }
                Choice::Remove => {
                    self.delete_shapes(&shapes);
                    Some(t!("entfernt"))
                }
            };
            if let Some(row) = self.plugins_missing.as_mut().and_then(|pm| pm.rows.iter_mut().find(|(k, _)| *k == key)) {
                row.1 = done;
            }
        }
        if close {
            self.plugins_missing = None;
        }
    }
}

/// A tick, drawn: the font has no glyph for one.
fn check_mark(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
    let at = |x: f32, y: f32| rect.left_top() + Vec2::new(x, y) * rect.width();
    let stroke = egui::Stroke::new(2.0, crate::theme::ACCENT);
    ui.painter().line_segment([at(0.15, 0.55), at(0.42, 0.8)], stroke);
    ui.painter().line_segment([at(0.42, 0.8), at(0.88, 0.22)], stroke);
}
