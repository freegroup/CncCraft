//! The window shown when the clipboard can't be pasted into this document: it was copied in a
//! document of the other unit (#40).

use crate::app::*;

impl App {
    pub(in crate::app) fn paste_refused_ui(&mut self, ctx: &egui::Context) {
        let Some(why) = self.paste_refused.clone() else { return };
        let mut close = false;
        dialogs::window("paste_refused", ctx).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.set_width(380.0);
            if dialogs::header(ui, &t!("Einfügen nicht möglich")) {
                close = true;
            }
            ui.label(egui::RichText::new(&why).color(ink()));
            dialog_buttons(ui, |ui| {
                if ui.button(t!("Schließen")).clicked() {
                    close = true;
                }
            });
        });
        if close {
            self.paste_refused = None;
        }
    }
}
