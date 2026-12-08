//! The notice shown when a project opened uses plugins that are not installed here. It looks
//! them up in the gallery and offers to install the ones found and open the project again.

use crate::app::plugin_gallery::{fetch, poll, sources_for, Pending};
use crate::app::*;
use std::path::PathBuf;

/// The plugins found in the gallery: each by its key, with its source.
type Found = Vec<(String, String)>;

/// The gallery lookup for the missing plugins.
enum Lookup {
    Loading(Pending<Found>),
    Done(Found),
    Failed,
}

/// A project opened without some of its plugins.
pub(in crate::app) struct PluginsMissing {
    missing: Vec<String>,
    /// Shapes that could not be freed from their plugin.
    kept: usize,
    /// The project, to open again once the plugins are there (its file still has the plugin
    /// shapes: only what is in memory was turned into polygons).
    path: PathBuf,
    lookup: Lookup,
}

impl PluginsMissing {
    pub(in crate::app) fn new(missing: Vec<String>, kept: usize, path: PathBuf, ctx: Option<egui::Context>) -> Self {
        let keys = missing.clone();
        let lookup = Lookup::Loading(fetch(ctx, move |data| Ok(sources_for(data, &keys))));
        PluginsMissing { missing, kept, path, lookup }
    }

    fn found(&self) -> &[(String, String)] {
        match &self.lookup {
            Lookup::Done(found) => found,
            _ => &[],
        }
    }
}

impl App {
    /// The notice shown when a project opened uses plugins that are not installed here: their
    /// shapes were turned into polygons; those in the gallery can be installed and the project
    /// opened again.
    pub(in crate::app) fn plugins_missing_ui(&mut self, ctx: &egui::Context) {
        let Some(pm) = self.plugins_missing.as_mut() else { return };
        if let Lookup::Loading(pending) = &pm.lookup {
            match poll(pending) {
                Some(Ok(found)) => pm.lookup = Lookup::Done(found),
                Some(Err(_)) => pm.lookup = Lookup::Failed,
                None => {}
            }
        }
        let (mut close, mut install) = (false, false);
        dialogs::window("Plugins nicht gefunden", ctx).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.set_width(400.0);
            if dialogs::header(ui, &t!("Plugins nicht gefunden")) {
                close = true;
            }
            ui.label(egui::RichText::new(t!("Dieses Dokument verwendet Plugins, die nicht installiert sind:")).strong().color(ink()));
            ui.add_space(4.0);
            for key in &pm.missing {
                let state = match &pm.lookup {
                    Lookup::Loading(_) => t!("wird in der Galerie gesucht …"),
                    Lookup::Done(found) if found.iter().any(|(k, _)| k == key) => t!("in der Galerie"),
                    Lookup::Done(_) => t!("nicht in der Galerie"),
                    Lookup::Failed => t!("Galerie nicht erreichbar"),
                };
                ui.horizontal(|ui| {
                    ui.label(format!("• {key}"));
                    ui.label(egui::RichText::new(state).small().color(muted()));
                });
            }
            ui.add_space(4.0);
            ui.label(t!("Ihre Formen wurden in Polygone umgewandelt und lassen sich wie normale Formen bearbeiten."));
            if pm.kept > 0 {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(t!("%{n} Form(en) ließen sich nicht lösen, weil ein Werkzeugweg nur einen Teil ihrer Umrisse fräst. Sie bleiben, wie sie zuletzt gezeichnet wurden.", n = pm.kept)).color(muted()));
            }
            if !pm.found().is_empty() {
                ui.add_space(8.0);
                ui.label(t!("Die Plugins aus der Galerie können installiert werden; das Dokument wird dann neu geöffnet, mit seinen Plugin-Formen."));
            }
            dialog_buttons(ui, |ui| {
                if ui.button(t!("Schließen")).clicked() {
                    close = true;
                }
                if !pm.found().is_empty() {
                    let tip = Tip::new(t!("Installieren und neu öffnen"), t!("Legt die gefundenen Plugins in Ihren Plugin-Ordner und öffnet das Dokument erneut aus der Datei."));
                    if ui.button(t!("Installieren und neu öffnen")).tip(&tip).clicked() {
                        install = true;
                    }
                }
            });
        });
        if install {
            let Some(pm) = self.plugins_missing.take() else { return };
            let failed = self.install_plugins(pm.found());
            // WHY: the file on disk still has the plugin shapes; opening it again brings them back,
            // drawn by the plugins now installed (a plugin still missing is noticed again)
            self.open_path(pm.path);
            if !failed.is_empty() {
                self.status = failed.join(" · ");
            }
        } else if close {
            self.plugins_missing = None;
        }
    }
}
