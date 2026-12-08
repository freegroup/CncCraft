//! The notice shown when a project opened uses plugins that are not installed here.

use crate::app::*;

impl App {
    /// The notice shown when a project opened uses plugins that are not installed here: their
    /// shapes were freed from them and are ordinary shapes now.
    pub(in crate::app) fn plugins_missing_ui(&mut self, ctx: &egui::Context) {
        let Some((missing, kept)) = self.plugins_missing.clone() else { return };
        let mut close = false;
        dialogs::window("Plugins nicht gefunden", ctx).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.set_width(380.0);
            if dialogs::header(ui, &t!("Plugins nicht gefunden")) {
                close = true;
            }
            ui.label(egui::RichText::new(t!("Dieses Dokument verwendet Plugins, die nicht installiert sind:")).strong().color(ink()));
            ui.add_space(4.0);
            for key in &missing {
                ui.label(format!("• {key}"));
            }
            ui.add_space(4.0);
            ui.label(t!("Ihre Formen wurden in Polygone umgewandelt und lassen sich wie normale Formen bearbeiten."));
            if kept > 0 {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(t!("%{n} Form(en) ließen sich nicht lösen, weil ein Werkzeugweg nur einen Teil ihrer Umrisse fräst. Sie bleiben, wie sie zuletzt gezeichnet wurden.", n = kept)).color(muted()));
            }
            dialog_buttons(ui, |ui| {
                if ui.button(t!("Schließen")).clicked() {
                    close = true;
                }
            });
        });
        if close {
            self.plugins_missing = None;
        }
    }
}
