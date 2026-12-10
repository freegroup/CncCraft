//! The post-processor manager: the list, and the texts a post-processor puts into the file.

use crate::app::App;
use crate::theme::muted;
use egui::Vec2;
use crate::app::tooltip::{Tip, WithTip};

impl App {
    /// The post-processors from their folder; the shipped ones are put there when they are missing.
    pub(in crate::app) fn read_postprocs(&mut self) {
        let Some(dir) = self.postproc_dir.clone() else { return };
        let (list, problems) = crate::postprocs::read(&dir);
        self.postprocs = list;
        if let Some(first) = problems.first() {
            self.status = t!("Nicht gelesen: %{file}", file = first);
        }
        self.write_postprocs();
    }

    /// Put the post-processors into their folder.
    pub(in crate::app) fn write_postprocs(&mut self) {
        let Some(dir) = self.postproc_dir.clone() else { return };
        if let Err(e) = crate::postprocs::write(&dir, &self.postprocs) {
            self.status = t!("Postprozessoren nicht gespeichert: %{e}", e = e);
        }
    }

    /// Take post-processor files in from elsewhere.
    fn import_postprocs(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter(t!("Postprozessor"), &["json"]);
        self.ask_files(dialog, crate::app::file_ask::Ask::Many, |app, paths| app.take_postprocs(paths));
    }

    fn take_postprocs(&mut self, paths: Vec<std::path::PathBuf>) {
        let mut found = vec![];
        let mut problems = vec![];
        for path in paths {
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| crate::gcode::PostProcessor::from_file(&t)) {
                Ok(p) => found.push(p),
                Err(e) => problems.push(e),
            }
        }
        let taken = crate::gcode::adopt_postprocs(&mut self.postprocs, found);
        self.postprocs = crate::gcode::with_builtins(std::mem::take(&mut self.postprocs));
        self.write_postprocs();
        self.status = match problems.first() {
            Some(e) => e.clone(),
            None => t!("%{n} Postprozessor(en) importiert", n = taken),
        };
    }

    /// Give the post-processor `p` away as a file.
    fn export_postproc(&mut self, p: &crate::gcode::PostProcessor) {
        let dialog = rfd::FileDialog::new().add_filter(t!("Postprozessor"), &["json"]).set_file_name(crate::postprocs::file_name(p));
        let given = crate::gcode::PostProcessor { builtin: false, ..p.clone() };
        self.ask_file(dialog, crate::app::file_ask::Ask::Save, move |app, path| {
            app.status = match crate::safefile::write(&path, given.to_file().as_bytes()) {
                Ok(()) => t!("Exportiert: %{file}", file = path.display()),
                Err(e) => t!("Nicht exportiert: %{e}", e = e),
            };
        });
    }

    pub(in crate::app) fn pp_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(dlg) = &mut self.pp_dialog else { return };
        let title = if dlg.index.is_some() { t!("Postprozessor-Verwaltung") } else { t!("Neuer Postprozessor") };
        let mut save = false;
        let mut delete = false;
        let mut pick: Option<usize> = None;
        let mut close = false;
        let (mut import, mut export) = (false, false);
        let is_builtin = dlg.editing.builtin;
        let folder = self.postproc_dir.as_ref().map(|d| d.display().to_string());

        let mut open = true;
        let screen = ctx.screen_rect();
        super::window("pp_dialog_win", ctx)
            .resizable(true)
            .default_width(560.0)
            .min_width(400.0)
            .default_height((screen.height() - 120.0).clamp(300.0, 520.0))
            .max_height(screen.height() - 60.0)
            .show(ctx, |ui| {
                if super::header(ui, &title) {
                    open = false;
                }
                // Bottom buttons first so they are always visible
                egui::TopBottomPanel::bottom("pp_buttons").frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 6.0, bottom: 4.0 })).show_separator_line(true).show_inside(ui, |ui| {
                    ui.horizontal(|ui| {
                    let mut tip = t!("Postprozessor-Dateien (JSON) übernehmen");
                    if let Some(folder) = &folder {
                        tip = format!("{tip}\n{}", t!("Ordner: %{dir}", dir = folder));
                    }
                    import = ui.add(egui::Button::new(t!("Importieren…")).min_size(Vec2::new(0.0, 30.0)).rounding(4.0)).tip(&Tip::new(t!("Importieren…"), tip)).clicked();
                    export = ui.add_enabled(dlg.index.is_some(), egui::Button::new(t!("Exportieren…")).min_size(Vec2::new(0.0, 30.0)).rounding(4.0)).tip(&Tip::new(t!("Exportieren…"), t!("Den gewählten Postprozessor als Datei speichern, z. B. zum Weitergeben"))).clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let unknown = dlg.editing.unknown_placeholders();
                        let why_not = if crate::gcode::clean_ext(&dlg.editing.ext).is_none() {
                            Some(t!("Die Dateiendung ist ungültig"))
                        } else if !unknown.is_empty() {
                            Some(t!("Unbekannte Platzhalter: %{list}", list = unknown.join(" ")))
                        } else {
                            None
                        };
                        if ui.add_enabled(why_not.is_none(), egui::Button::new(egui::RichText::new(t!("Speichern")).strong().color(crate::app::INK)).fill(crate::app::ACCENT).min_size(Vec2::new(100.0, 30.0)).rounding(4.0)).tip(&Tip::new(t!("Speichern"), "").when_disabled(why_not.unwrap_or_default())).clicked() {
                            save = true;
                        }
                        ui.add_space(4.0);
                        if ui.add(egui::Button::new(t!("Abbrechen")).min_size(Vec2::new(90.0, 30.0)).rounding(4.0)).clicked() {
                            close = true;
                        }
                    });
                    });
                });

                // Left list panel
                egui::SidePanel::left("pp_list_panel").exact_width(150.0).resizable(false).frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 4.0, top: 0.0, bottom: 0.0 })).show_inside(ui, |ui| {
                    ui.label(egui::RichText::new(t!("Postprozessoren")).strong());
                    // +/- buttons pinned at the bottom
                    egui::TopBottomPanel::bottom("pp_list_buttons").frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 4.0, bottom: 0.0 })).show_separator_line(false).show_inside(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.small_button("+").tip(&Tip::new(t!("Neuen Postprozessor anlegen"), "")).clicked() {
                                pick = Some(usize::MAX);
                            }
                            let can_delete = dlg.index.is_some() && !is_builtin;
                            if ui.add_enabled(can_delete, egui::Button::new("−").small()).tip(&Tip::new(t!("Ausgewählten Postprozessor löschen"), "")).clicked() {
                                delete = true;
                            }
                        });
                    });
                    // List fills the rest and scrolls
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        for (i, pp) in self.postprocs.iter().enumerate() {
                            let selected = dlg.index == Some(i);
                            if ui.selectable_label(selected, &pp.name).clicked() {
                                pick = Some(i);
                            }
                        }
                    });
                });

                // Right side: editor fills the rest
                Self::pp_editor(ui, dlg);
            });

        if import {
            self.import_postprocs();
            return;
        }
        if export {
            // what is saved, not what is being typed
            if let Some(p) = self.pp_dialog.as_ref().and_then(|d| d.index).and_then(|i| self.postprocs.get(i)).cloned() {
                self.export_postproc(&p);
            }
            return;
        }
        if let Some(p) = pick {
            if p == usize::MAX {
                self.pp_dialog = Some(crate::app::PpDialog {
                    editing: crate::gcode::PostProcessor {
                        name: t!("Neuer Postprozessor"),
                        ext: "nc".into(), tool_change: true,
                        job_start: crate::gcode::INIT_BLOCK_EXPLAINED.into(), job_end: String::new(),
                        on_tool_change: "G0 Z{safe_z}\nM5\nT{tool_number} M6\nM0 ; Werkzeugwechsel – weiter mit Cycle Start".into(),
                        before_path: String::new(), after_path: String::new(),
                        builtin: false,
                        document: true,
                        compress: false,
                        version: crate::gcode::VERSION,
                    },
                    index: None,
                    hook_tab: 0,
                });
                return;
            } else if p < self.postprocs.len() {
                if let Some(dlg) = &mut self.pp_dialog {
                    dlg.editing = self.postprocs[p].clone();
                    dlg.index = Some(p);
                }
            }
            return;
        }

        if save {
            if let Some(mut dlg) = self.pp_dialog.take() {
                if let Some(ext) = crate::gcode::clean_ext(&dlg.editing.ext) {
                    dlg.editing.ext = ext;
                }
                if let Some(idx) = dlg.index {
                    if idx < self.postprocs.len() {
                        self.postprocs[idx] = dlg.editing;
                    }
                } else {
                    self.postprocs.push(dlg.editing);
                    self.post_idx = self.postprocs.len() - 1;
                }
                self.write_postprocs();
                self.status = "Postprozessor gespeichert".into();
            }
            return;
        }

        if delete {
            if let Some(dlg) = self.pp_dialog.take() {
                if let Some(idx) = dlg.index {
                    if idx < self.postprocs.len() && !self.postprocs[idx].builtin {
                        self.postprocs.remove(idx);
                        if self.post_idx >= self.postprocs.len() {
                            self.post_idx = self.postprocs.len().saturating_sub(1);
                        }
                        self.write_postprocs();
                        self.status = "Postprozessor gelöscht".into();
                    }
                }
            }
            return;
        }

        if close {
            self.pp_dialog = None;
        }
    }

    fn pp_editor(ui: &mut egui::Ui, dlg: &mut crate::app::PpDialog) {
        let pp = &mut dlg.editing;
        ui.label(egui::RichText::new(t!("Name")).small().strong());
        ui.text_edit_singleline(&mut pp.name);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(t!("Dateiendung:"));
            let field = egui::TextEdit::singleline(&mut pp.ext).desired_width(60.0).show(ui).response;
            let problem = if pp.ext.trim().trim_start_matches(['*', '.']).is_empty() {
                Some(t!("Pflichtfeld"))
            } else if crate::gcode::clean_ext(&pp.ext).is_none() {
                Some(t!("Nur Buchstaben, Ziffern, _ und -"))
            } else {
                None
            };
            if let Some(problem) = problem {
                ui.painter().rect_stroke(field.rect, 3.0, egui::Stroke::new(1.5_f32, crate::theme::error()));
                ui.label(egui::RichText::new(problem).small().color(crate::theme::error()));
            }
        });
        ui.checkbox(&mut pp.tool_change, t!("Werkzeugwechsel unterstützt"));
        ui.checkbox(&mut pp.document, t!("G-Code dokumentieren")).tip(&Tip::new(
            t!("G-Code dokumentieren"),
            t!("Kopf mit Werkstück, Werkzeugen und Werkzeugwegen, Kommentare und Leerzeilen. Aus: nur Befehle, für Steuerungen, die über alles andere stolpern."),
        ));
        // WHY the example follows the box: it shows a line as it is written now
        let example = if pp.compress { "G0X0.000Y0.000" } else { "G0 X0.000 Y0.000" };
        ui.checkbox(&mut pp.compress, t!("Zeilen komprimieren (z. B. %{line})", line = example)).tip(&Tip::new(
            t!("Zeilen komprimieren"),
            t!("Schreibt jede Zeile ohne Leerzeichen, wie es manche Steuerungen erwarten."),
        ));
        ui.add_space(6.0);

        const TABS: &[(crate::lang::Tr, crate::lang::Tr)] = &[
            (tr!("Job Start"), tr!("Wird einmal am Anfang eingefügt.\nPlatzhalter: {safe_z} {home_z} {tool_number} {rpm}")),
            (tr!("Vor Werkzeugweg"), tr!("Vor jedem Werkzeugweg (nach S/M3).")),
            (tr!("Werkzeugwechsel"), tr!("Zwischen zwei Werkzeugwegen mit unterschiedlichem Werkzeug.")),
            (tr!("Nach Werkzeugweg"), tr!("Am Ende jedes Werkzeugwegs.")),
            (tr!("Job Ende"), tr!("Wird einmal am Ende eingefügt.")),
        ];

        ui.horizontal(|ui| {
            let filled = [
                !pp.job_start.trim().is_empty(),
                !pp.before_path.trim().is_empty(),
                !pp.on_tool_change.trim().is_empty(),
                !pp.after_path.trim().is_empty(),
                !pp.job_end.trim().is_empty(),
            ];
            for (i, &(label, _)) in TABS.iter().enumerate() {
                let text = if filled[i] {
                    egui::RichText::new(label).color(crate::app::ACCENT)
                } else {
                    egui::RichText::new(label)
                };
                if ui.selectable_label(dlg.hook_tab == i, text).clicked() {
                    dlg.hook_tab = i;
                }
            }
        });
        ui.add_space(2.0);

        let (_, tip) = TABS[dlg.hook_tab];
        ui.label(egui::RichText::new(tip).small().color(muted()));

        let val = match dlg.hook_tab {
            0 => &mut pp.job_start,
            1 => &mut pp.before_path,
            2 => &mut pp.on_tool_change,
            3 => &mut pp.after_path,
            _ => &mut pp.job_end,
        };

        let remaining = (ui.available_height() - 24.0).max(80.0);
        let layouter = |ui: &egui::Ui, text: &str, wrap_width: f32| {
            crate::app::gcode_highlight::layout_gcode(ui, text, wrap_width)
        };
        let output = egui::TextEdit::multiline(val)
            .font(egui::FontId::monospace(12.0))
            .desired_width(f32::INFINITY)
            .hint_text(t!("(leer = kein Einfügen)"))
            .layouter(&mut layouter.clone())
            .min_size(Vec2::new(0.0, remaining))
            .show(ui);
        crate::app::gcode_highlight::gcode_tooltips(val, &output.response, &output.galley, output.galley_pos);

        ui.add_space(2.0);
        ui.label(egui::RichText::new(t!("Platzhalter: {safe_z} {home_z} {tool_number} {rpm}")).small().color(muted()));
        // WHY: an unknown placeholder would stay in the file as it is and stop the controller (#36);
        // all hooks are named here, the one on screen may not be the one with the mistake
        let unknown = pp.unknown_placeholders();
        if !unknown.is_empty() {
            ui.label(egui::RichText::new(t!("Unbekannte Platzhalter: %{list}", list = unknown.join(" "))).small().color(crate::theme::error()));
        }
    }
}
