//! The one window with everything that is wrong in the document. Every red or yellow badge opens
//! it, always with all entries; the ones about the part whose badge was clicked are marked. The
//! pointer on an entry lights up what it is about in the drawing.
//!
//! WHY one window: a list of one toolpath's problems, another of one shape's … hides that the
//! cause is often somewhere else (a variable); here everything is in one place.

use crate::app::*;
use crate::widgets::issue_badge;

impl App {
    /// Open the window, its entries about `about` marked (all of them are shown anyway).
    pub(in crate::app) fn open_issues(&mut self, about: Option<cnc_core::issues::Subject>) {
        self.issues_open = true;
        self.issues_focus = about.map(|s| (s, true));
    }

    pub(in crate::app) fn problems_ui(&mut self, ctx: &egui::Context) {
        self.issue_hovered = None;
        if !self.issues_open {
            return;
        }
        let mut close = false;
        let mut hovered = None;
        let issues = self.issues.clone();
        let focus = self.issues_focus.clone();
        let mut scrolled = false;
        // WHY not anchored: it stays open while the drawing is mended, so it may be moved aside
        // and made bigger; it first comes up in the middle of the window
        let middle = ctx.screen_rect().center();
        dialogs::window("document_problems", ctx)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(middle)
            .resizable(true)
            .default_size([460.0, 260.0])
            .min_width(320.0)
            .min_height(160.0)
            .show(ctx, |ui| {
            let all: Vec<&cnc_core::issues::Issue> = issues.iter().collect();
            let title = if all.is_empty() { t!("Keine Probleme") } else { issue_badge::title_of(&all) };
            if dialogs::header(ui, &title) {
                close = true;
            }
            if issues.is_empty() {
                ui.label(egui::RichText::new(t!("Im Dokument ist alles in Ordnung.")).color(muted()));
            } else if cnc_core::issues::any_error(&issues) {
                ui.label(egui::RichText::new(t!("Solange es Fehler gibt, entsteht kein G-Code: Export und Simulation warten, bis sie behoben sind.")).color(muted()));
                ui.add_space(4.0);
            }
            // WHY panels: the buttons at the bottom, the list in the room left above them. Sizing
            // the list from the height available made the window a little taller every frame
            egui::TopBottomPanel::bottom("problems_buttons").frame(egui::Frame::none()).show_separator_line(false).show_inside(ui, |ui| {
                dialog_buttons(ui, |ui| {
                    if ui.button(t!("Schließen")).clicked() {
                        close = true;
                    }
                });
            });
            egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // errors first, each kind in the order the document has them
                let mut order: Vec<usize> = (0..issues.len()).collect();
                order.sort_by_key(|&i| std::cmp::Reverse(issues[i].severity));
                for i in order {
                    let issue = &issues[i];
                    let row = ui.horizontal_top(|ui| {
                        let height = ui.text_style_height(&egui::TextStyle::Body);
                        let (mark, _) = ui.allocate_exact_size(Vec2::new(issue_badge::SIZE + 4.0, height), egui::Sense::hover());
                        issue_badge::paint(ui.painter(), mark.center(), issue.severity);
                        ui.add(egui::Label::new(egui::RichText::new(&issue.text).color(ink())).wrap());
                    });
                    // the entries about the part whose badge opened the window: marked, and in view
                    if let Some((subject, scroll)) = &focus {
                        if issue.about.contains(subject) {
                            ui.painter().rect_stroke(row.response.rect.expand(3.0), 4.0, Stroke::new(1.5_f32, crate::theme::ACCENT_DEEP));
                            if *scroll && !scrolled {
                                ui.scroll_to_rect(row.response.rect, Some(egui::Align::Center));
                                scrolled = true;
                            }
                        }
                    }
                    if ui.rect_contains_pointer(row.response.rect) {
                        hovered = Some(i);
                    }
                    ui.add_space(3.0);
                }
            });
            });
        });
        self.issue_hovered = hovered;
        if let Some((_, scroll)) = &mut self.issues_focus {
            *scroll = false;
        }
        if close {
            self.issues_open = false;
            self.issues_focus = None;
        }
    }

    /// Why no G-code can be made of the toolpaths `indices` now, if it can't: errors in the
    /// document, or nothing among them that cuts. Export and simulation both ask this.
    pub(in crate::app) fn no_gcode_why(&self, indices: &[usize]) -> Option<String> {
        let errors = self.issues.iter().filter(|i| i.severity == cnc_core::issues::Severity::Error).count();
        if errors > 0 {
            let n = if errors == 1 { t!("1 Fehler") } else { t!("%{n} Fehler", n = errors) };
            return Some(t!("Kein gültiger G-Code: %{n} im Dokument. Ein Klick auf das rote Zeichen zeigt, was zu beheben ist.", n = n));
        }
        let cuts = indices.iter().any(|&i| self.doc.toolpaths[i].moves.iter().any(|m| !m.rapid));
        (!cuts).then(|| t!("Kein G-Code: kein Werkzeugweg fräst etwas"))
    }
}
