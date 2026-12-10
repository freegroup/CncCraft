//! The window shown when a project could not be opened (the file is gone, or it could not be
//! read) or saved, or when an export could not be written.

use crate::app::*;
use crate::app::project_io::Doing;

impl App {
    pub(in crate::app) fn open_failed_ui(&mut self, ctx: &egui::Context) {
        let Some(failure) = self.open_failed.clone() else { return };
        let name = failure.path.file_name().map_or_else(|| failure.path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let title = failure.title();
        let mut close = false;
        dialogs::window("open_failed", ctx).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.set_width(380.0);
            if dialogs::header(ui, &title) {
                close = true;
            }
            if failure.doing == Doing::Exporting {
                ui.label(egui::RichText::new(t!("„%{name}“ ließ sich nicht schreiben.", name = name)).strong().color(ink()));
                ui.add_space(4.0);
                ui.label(&failure.reason);
                ui.add_space(4.0);
                ui.label(t!("Eine schon vorhandene Datei dieses Namens ist unverändert."));
            } else if failure.doing == Doing::Saving {
                ui.label(egui::RichText::new(t!("Das Projekt ließ sich nicht als „%{name}“ speichern.", name = name)).strong().color(ink()));
                ui.add_space(4.0);
                ui.label(&failure.reason);
                ui.add_space(4.0);
                ui.label(t!("Die Datei auf der Festplatte ist unverändert. Die Änderungen sind noch nicht gespeichert."));
            } else if failure.missing {
                ui.label(egui::RichText::new(t!("Die Datei „%{name}“ ist nicht mehr vorhanden.", name = name)).strong().color(ink()));
                ui.add_space(4.0);
                ui.label(t!("Sie wurde vielleicht verschoben, umbenannt oder gelöscht. Sie steht nicht mehr in der Liste der zuletzt geöffneten Dateien."));
            } else {
                ui.label(egui::RichText::new(t!("Die Datei „%{name}“ ließ sich nicht öffnen.", name = name)).strong().color(ink()));
                ui.add_space(4.0);
                ui.label(&failure.reason);
            }
            ui.add_space(4.0);
            ui.label(egui::RichText::new(failure.path.display().to_string()).small().color(muted()));
            dialog_buttons(ui, |ui| {
                if ui.button(t!("Schließen")).clicked() {
                    close = true;
                }
            });
        });
        if close {
            self.open_failed = None;
        }
    }
}
