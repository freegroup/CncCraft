//! The window with what is wrong with a toolpath, opened from the red badge in its row.

use crate::app::*;

impl App {
    pub(in crate::app) fn problems_ui(&mut self, ctx: &egui::Context) {
        let Some(i) = self.tp_problems else { return };
        // WHY: the toolpath may have gone (deleted, undone) or been mended while the window was open
        let Some(tp) = self.doc.toolpaths.get(i).filter(|tp| !tp.problems.is_empty()) else {
            self.tp_problems = None;
            return;
        };
        let (name, strategy, problems) = (tp.name.clone(), tp.strategy.clone(), tp.problems.clone());
        let mut close = false;
        dialogs::window("toolpath_problems", ctx).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.set_width(420.0);
            if dialogs::header_with_strategy(ui, &name, &strategy) {
                close = true;
            }
            for p in &problems {
                ui.horizontal_top(|ui| {
                    // WHY drawn: the interface font has no bullet glyph and shows a box instead
                    let height = ui.text_style_height(&egui::TextStyle::Body);
                    let (dot, _) = ui.allocate_exact_size(Vec2::new(10.0, height), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.5, crate::theme::error());
                    ui.add(egui::Label::new(egui::RichText::new(p).color(ink())).wrap());
                });
                ui.add_space(2.0);
            }
            dialog_buttons(ui, |ui| {
                if ui.button(t!("Schließen")).clicked() {
                    close = true;
                }
            });
        });
        if close {
            self.tp_problems = None;
        }
    }
}
