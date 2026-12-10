//! The window that creates or edits one toolpath: name, vectors and depths on top, then the
//! tool, the strategy and the travel heights.

use crate::app::*;
use crate::widgets::combo_with_manage;
use egui::Pos2;
use crate::app::tooltip::{Tip, WithTip};

/// The editor's width: wide rather than tall.
const EDITOR_WIDTH: f32 = 760.0;

impl App {
    /// The editor of a toolpath as its own small window (a double click on a path, or the pencil
    /// on its row, or one of the operation buttons), so the list stays short.
    pub(in crate::app) fn editor_window(&mut self, ctx: &egui::Context) {
        if self.editor.is_none() {
            self.editor_layer = None;
            return;
        }
        // WHY: with the form open a click in the drawing takes a shape in or out, which is what
        // the select tool (S) does; a drawing tool or a picking mode left on would only confuse
        if self.tool != DrawTool::Select || self.picking_mode() {
            self.pick_tool(DrawTool::Select);
        }
        let screen = ctx.screen_rect();
        // a title like every dialog's: new or edited, and which kind of toolpath
        let title = self.editor.as_ref().map(|ed| {
            let kind = if ed.kind == "cutout" { t!("Ausschnitt") } else { ed.tp.strategy.label() };
            if ed.index.is_some() { t!("Werkzeugweg bearbeiten – %{kind}", kind = kind) } else { t!("Neuer Werkzeugweg – %{kind}", kind = kind) }
        });
        let title = title.unwrap_or_default();
        let mut close = false;
        let shown = dialogs::window("toolpath_editor_window", ctx)
            .default_pos(Pos2::new((screen.right() - 360.0 - 800.0).max(40.0), 80.0))
            .show(ctx, |ui| {
                // the width first, so the header's line ends where the contents do
                ui.set_width(EDITOR_WIDTH);
                close = self.editor_header(ui, &title);
                self.editor_ui(ui);
            });
        // the cross does what "Schließen" does: the window goes, nothing is computed
        if close {
            self.editor = None;
            return;
        }
        if let Some(shown) = shown {
            self.editor_layer = Some(shown.response.layer_id);
            // WHY: only while it is the top dialog; a tool manager opened from it must stay in front
            if dialogs::is_top(ctx, shown.response.layer_id.id) {
                ctx.move_to_top(shown.response.layer_id);
            }
        }
    }

    /// The header of the form: its title with the operation's own icon (not the app icon), and the
    /// cross; true when it was clicked or Esc closed it.
    fn editor_header(&mut self, ui: &mut egui::Ui, title: &str) -> bool {
        let strategy = self.editor.as_ref().map(|ed| ed.tp.strategy.clone());
        match &strategy {
            Some(s) => dialogs::header_with_strategy(ui, title, s),
            None => dialogs::header(ui, title),
        }
    }

    pub(in crate::app) fn editor_ui(&mut self, ui: &mut egui::Ui) {
        let mut close = false;
        let mut open_tool_dlg = false;
        // where the Anwenden button is drawn this frame, so add_toolpath can click it by its rect
        // (never a guessed position) — set inside the button row below, applied after
        let mut apply_rect: Option<egui::Rect> = None;
        // likewise the cut-depth field and the per-pass depth ("Zustellung"/"Bohrtiefe je Hub"), so
        // add_toolpath can type into them through the UI
        let mut cut_depth_rect: Option<egui::Rect> = None;
        let mut stepdown_rect: Option<egui::Rect> = None;
        let tools: Vec<Tool> = self.lib.tools_for(&self.doc.job.material).into_iter().cloned().collect();
        // the job's material: the cutting values are checked against its limits
        let material = self.materials.get(&self.doc.job.material).cloned();
        let thickness = self.doc.job.thickness;
        // for the depth fields: the variables they may use, and their values
        let names = self.var_names();
        let resolved = self.doc.derived.vars_resolved.clone();
        // the job's travel heights, shown here too (they hold for every toolpath)
        let (mut safe_z, mut home_z) = (self.doc.job.safe_z, self.doc.job.home_z);
        let Some(ed) = &mut self.editor else { return };
        ui.vertical(|ui| {
            // wide rather than tall: the essentials on top, then two columns of groups
            ui.set_width(EDITOR_WIDTH);
            let tp = &mut ed.tp;
            let (depth_text, depth_input) = (&mut ed.depth_text, &mut ed.depth_input);
            // a click on a suggestion of last frame's list goes into its field
            if let Some((field, name)) = depth_input.click(ui.ctx()) {
                depth_text[field] = shape_edit::vars::apply_completion(&depth_text[field], &name);
            }
            fn mm(v: &mut f64, max: f64) -> egui::DragValue<'_> {
                egui::DragValue::new(v).speed(0.05).range(0.0..=max).max_decimals(3).suffix(" mm")
            }
            // one heading per group of fields, all groups with the same label column
            fn group(ui: &mut egui::Ui, title: &str, id: &str, add: impl FnOnce(&mut egui::Ui)) {
                group_down_to(ui, title, id, None, add);
            }
            // a group whose frame reaches down to `bottom` (a screen position), if given
            fn group_down_to(ui: &mut egui::Ui, title: &str, id: &str, bottom: Option<f32>, add: impl FnOnce(&mut egui::Ui)) {
                dialog_group(ui, title, |ui| {
                    if let Some(b) = bottom {
                        ui.set_min_height(b - ui.min_rect().top());
                    }
                    egui::Grid::new(id).num_columns(2).spacing([8.0, 4.0]).min_col_width(LABELS).show(ui, add);
                });
            }
            // the label column of every group the same width, so all fields line up (the groups'
            // frames indent their content by 13 px, the top rows have no frame)
            const LABELS: f32 = 104.0;
            const COLUMN_GAP: f32 = 16.0;
            let column = (EDITOR_WIDTH - COLUMN_GAP) / 2.0;
            let gap = |ui: &mut egui::Ui| ui.add_space(COLUMN_GAP - ui.spacing().item_spacing.x);

            // on top, without a frame: what the toolpath is called, which vectors it cuts and how deep
            let cut_label = if matches!(tp.strategy, Strategy::VCarve { .. }) { t!("Max. Tiefe") } else { t!("Zieltiefe") };
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(column);
                    egui::Grid::new("tp_top_left").num_columns(2).spacing([8.0, 6.0]).min_col_width(LABELS + 13.0).show(ui, |ui| {
                        ui.label(t!("Name"));
                        ui.add(egui::TextEdit::singleline(&mut tp.name).desired_width(200.0));
                        ui.end_row();
                        ui.label(t!("Vektoren"));
                        ui.horizontal(|ui| {
                            ui.label(tp.shape_ids.len().to_string());
                            if !tp.parts.is_empty() {
                                let names: Vec<&str> = tp.parts.iter().map(|p| p.outline.as_str()).collect();
                                ui.label(t!("(%{n} Umrisse)", n = names.len())).tip(&Tip::new(t!("Umrisse"), names.join(", ")));
                            }
                            let tip = Tip::new(t!("Vektoren"), t!("Solange dieses Fenster offen ist, nimmt ein Klick in der Zeichnung eine Form in den Werkzeugweg auf oder wieder heraus. Ausgewählt ist, was er fräst."));
                            ui.label(egui::RichText::new(t!("Klick in der Zeichnung: hinein / heraus")).small().color(muted())).tip(&tip);
                        });
                        ui.end_row();
                    });
                });
                gap(ui);
                ui.vertical(|ui| {
                    ui.set_width(column);
                    // the depths take a number, a formula or variables ("platte_d/2"): a formula
                    // is kept on the toolpath and follows the variables
                    // start above target: read top to bottom the way the cutter goes down (#22),
                    // with a sketch of both depths beside the two fields
                    ui.horizontal_top(|ui| {
                        let grid = egui::Grid::new("tp_top_right").num_columns(2).spacing([8.0, 6.0]).min_col_width(LABELS + 13.0).show(ui, |ui| {
                            depth_row(ui, &t!("Starttiefe"), 0, &mut tp.start_depth, &mut tp.start_expr, thickness, depth_text, depth_input, &names, &resolved);
                            cut_depth_rect = Some(depth_row(ui, &cut_label, 1, &mut tp.cut_depth, &mut tp.cut_expr, thickness + 5.0, depth_text, depth_input, &names, &resolved));
                        });
                        depth_sketch(ui, grid.response.rect.height(), tp.start_depth >= tp.cut_depth - 1e-9);
                    });
                });
            });
            ui.add_space(4.0);

            // left: the tool and how it cuts; right: the strategy over the travel moves. The left
            // frame reaches down as far as the right column (measured the frame before): the
            // column's end, less the space after a group (6), the frame's bottom margin (10), its
            // line and the spacing below the grid (6)
            let right_end = egui::Id::new("tp_right_column_bottom");
            let right_bottom: Option<f32> = ui.ctx().data(|d| d.get_temp(right_end));
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(column);
                    group_down_to(ui, &t!("Werkzeug"), "tp_tool", right_bottom.map(|b| b - 6.0 - 10.0 - 1.0 - 5.0), |ui| {
                        let tool_tip = Tip::new(t!("Fräser"), t!("Das Werkzeug aus der Bibliothek für das gewählte Material. Verwalten… öffnet die Werkzeugbibliothek."));
                        ui.label(t!("Fräser")).tip(&tool_tip);
                        let allowed: Vec<&Tool> = tools
                            .iter()
                            .filter(|t| match tp.strategy {
                                Strategy::Drill => t.kind == ToolKind::Drill,
                                Strategy::VCarve { .. } => t.kind == ToolKind::VBit,
                                _ => t.kind != ToolKind::Drill,
                            })
                            .collect();
                        let tool_label = crate::tools::shown_name(&tp.tool.name);
                        if combo_with_manage(ui, "tool", 160.0, &tool_label, Some(&tool_tip), |ui| {
                            for t in &allowed {
                                if ui.selectable_label(tp.tool.name == t.name && tp.tool.diameter == t.diameter, crate::tools::shown_name(&t.name)).clicked() {
                                    tp.tool = (*t).clone();
                                }
                            }
                        }) {
                            open_tool_dlg = true;
                        }
                        ui.end_row();
                        if matches!(tp.strategy, Strategy::Drill) {
                            let tip = Tip::new(t!("Bohrtiefe je Hub"), t!("So tief bohrt der Bohrer auf einmal, dann fährt er ganz aus dem Loch, damit die Späne herauskommen. Die Tiefe wird in gleich große Hübe geteilt.")).icon(Icon::Drill);
                            ui.label(t!("Bohrtiefe je Hub")).tip(&tip);
                            // WHY a floor: a tiny peck hangs the calculation (#5); the field shows the least it takes
                            stepdown_rect = Some(ui.add(mm(&mut tp.tool.stepdown, 50.0).range(cnc_core::toolpath::MIN_PECK..=50.0)).tip(&tip).rect);
                        } else {
                            let tip = Tip::new(t!("Zustellung"), t!("So tief schneidet der Fräser je Durchgang. Die Zieltiefe wird in gleich große Durchgänge geteilt."));
                            ui.label(t!("Zustellung")).tip(&tip);
                            ui.vertical(|ui| {
                                stepdown_rect = Some(ui.add(mm(&mut tp.tool.stepdown, 50.0).range(cnc_core::toolpath::MIN_STEPDOWN..=50.0)).tip(&tip).rect);
                                if let Some(m) = &material {
                                    if let Some(max) = m.depth_exceeded(tp.tool.stepdown, tp.tool.diameter) {
                                        limit_note(
                                            ui,
                                            t!(
                                                "Tiefer als für %{material} empfohlen: höchstens %{max} mm je Durchgang (%{pct} % von Ø %{dia} mm).",
                                                material = m.shown_name(),
                                                max = format!("{max:.1}"),
                                                pct = format!("{:.0}", m.depth_ratio * 100.0),
                                                dia = format!("{}", tp.tool.diameter)
                                            ),
                                        );
                                    }
                                }
                            });
                        }
                        ui.end_row();
                        if !matches!(tp.strategy, Strategy::Drill | Strategy::Slot { .. }) {
                            ui.label(t!("Querzustellung"));
                            let pct = if tp.tool.diameter > 0.0 { tp.tool.stepover / tp.tool.diameter * 100.0 } else { 0.0 };
                            ui.horizontal(|ui| {
                                ui.add(mm(&mut tp.tool.stepover, 50.0));
                                ui.label(egui::RichText::new(format!("{pct:.0} %")).small().color(muted()));
                            });
                            ui.end_row();
                        }
                        ui.label(t!("Drehzahl"));
                        ui.vertical(|ui| {
                            ui.add(egui::DragValue::new(&mut tp.tool.rpm).speed(100).range(1000..=60000).suffix(t!(" U/min")));
                            if let Some((lo, hi)) = material.as_ref().and_then(|m| m.rpm_outside(tp.tool.rpm)) {
                                let name = material.as_ref().map_or_else(String::new, |m| m.shown_name());
                                limit_note(ui, t!("Für %{material} werden %{lo} – %{hi} U/min empfohlen.", material = name, lo = lo, hi = hi));
                            }
                        });
                        ui.end_row();
                        // WHY: drilling only plunges, so the sideways feed is never used there
                        let drilling = matches!(tp.strategy, Strategy::Drill);
                        for (label, value) in [(t!("Vorschub"), &mut tp.tool.feed), (t!("Eintauchen"), &mut tp.tool.plunge)].into_iter().skip(usize::from(drilling)) {
                            ui.label(label);
                            ui.vertical(|ui| {
                                ui.add(egui::DragValue::new(value).speed(10).range(1.0..=20000.0).suffix(" mm/min"));
                                if let Some(m) = &material {
                                    if let Some(max) = m.feed_exceeded(*value) {
                                        limit_note(ui, t!("Schneller als für %{material} empfohlen: höchstens %{max} mm/min.", material = m.shown_name(), max = format!("{max:.0}")));
                                    }
                                }
                            });
                            ui.end_row();
                        }
                    });
                });
                gap(ui);
                let right = ui.vertical(|ui| {
                    ui.set_width(column);
                    // Strategie: where the cutter goes, in which order and direction, and how it
                    // enters the material. Drilling has no choices here (centre of each contour, in
                    // pecks), so the section is left out and Travel moves up into its place.
                    if !matches!(tp.strategy, Strategy::Drill) {
                    group(ui, &t!("Strategie"), "tp_strategy", |ui| {
                        match &mut tp.strategy {
                            Strategy::Profile { side, climb, tabs, tab_count } => {
                                ui.label(t!("Seite"));
                                ui.horizontal(|ui| {
                                    ui.radio_value(side, Side::Outside, t!("Außen"));
                                    ui.radio_value(side, Side::Inside, t!("Innen"));
                                    ui.radio_value(side, Side::On, t!("Auf der Linie"));
                                });
                                ui.end_row();
                                ui.label(t!("Haltestege"));
                                ui.horizontal(|ui| {
                                    ui.checkbox(tabs, "");
                                    let tip = Tip::new(t!("Haltestege"), t!("So viele Stege bleiben stehen und halten das Teil, gleichmäßig um die Kontur verteilt.")).when_disabled(t!("Erst das Häkchen bei Haltestege setzen."));
                                    ui.add_enabled(*tabs, egui::DragValue::new(tab_count).range(1..=12).suffix(t!(" Stück"))).tip(&tip);
                                });
                                ui.end_row();
                                ui.label(t!("Fräsrichtung"));
                                ui.horizontal(|ui| {
                                    ui.radio_value(climb, true, t!("Gleichlauf")).tip(&Tip::new(t!("Gleichlauf"), t!("Die Schneide greift dick ein und läuft dünn aus: glattere Kante, weniger Ausfransen.")).icon(Icon::ClimbMilling).big());
                                    ui.radio_value(climb, false, t!("Gegenlauf")).tip(&Tip::new(t!("Gegenlauf"), t!("Die Schneide greift dünn ein und läuft dick aus: ruhiger auf wackligen Maschinen.")).icon(Icon::ConventionalMilling).big());
                                });
                                ui.end_row();
                            }
                            Strategy::Pocket { raster, climb, raster_angle, spiral } => {
                                ui.label(t!("Ausräumen"));
                                let mut clearing = Clearing::of(*raster, *spiral);
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut clearing, Clearing::Offset, t!("Versatz")).tip(&Tip::new(t!("Versatz"), t!("Ringe von innen nach außen. Zwischen benachbarten Ringen bleibt der Fräser unten.")).icon(Icon::ClearOffset).big());
                                    ui.radio_value(&mut clearing, Clearing::Raster, t!("Raster")).tip(&Tip::new(t!("Raster"), t!("Hin und her in Bahnen im Rasterwinkel, danach eine Runde an der Wand entlang.")).icon(Icon::ClearRaster).big());
                                    ui.radio_value(&mut clearing, Clearing::Spiral, t!("Spirale")).tip(&Tip::new(t!("Spirale"), t!("Eine durchgehende Spirale von innen nach außen: kein neuer Ansatz, jede Runde geht stufenlos in die nächste über.")).icon(Icon::ClearSpiral).big());
                                });
                                (*raster, *spiral) = clearing.switches();
                                ui.end_row();
                                if *raster {
                                    ui.label(t!("Rasterwinkel"));
                                    ui.add(egui::DragValue::new(raster_angle).speed(1.0).range(0.0..=180.0).suffix(" °"));
                                    ui.end_row();
                                }
                                ui.label(t!("Fräsrichtung"));
                                ui.horizontal(|ui| {
                                    ui.radio_value(climb, true, t!("Gleichlauf")).tip(&Tip::new(t!("Gleichlauf"), t!("Die Schneide greift dick ein und läuft dünn aus: glattere Kante, weniger Ausfransen.")).icon(Icon::ClimbMilling).big());
                                    ui.radio_value(climb, false, t!("Gegenlauf")).tip(&Tip::new(t!("Gegenlauf"), t!("Die Schneide greift dünn ein und läuft dick aus: ruhiger auf wackligen Maschinen.")).icon(Icon::ConventionalMilling).big());
                                });
                                ui.end_row();
                            }
                            Strategy::Drill => {} // drilling has no strategy choices; the section is not shown
                            Strategy::VCarve { max_depth, mode } => {
                                use crate::toolpath::VCarveMode;
                                let fill_tip = Tip::new(t!("Fläche freiräumen"), t!("Die Fläche ausfräsen: der Fräser folgt der Mittellinie jeder Form und taucht so tief, wie sie breit ist — bei Schrift gibt das einen schönen keilförmigen Effekt. Soll nur eine Fläche eben ausgeräumt werden, ist „Tasche“ meist die bessere Wahl.")).icon(Icon::VCarve).big();
                                let line_tip = Tip::new(t!("Auf der Linie"), t!("Dem Umriss folgen: der Fräser fährt genau auf der Linie in voller Tiefe, die V-Nut mittig auf der Linie — zum Gravieren einer Kontur, z. B. eines Kreises, statt der Fläche.")).icon(Icon::SlotOnLine).big();
                                ui.label(t!("Modus")).tip(&fill_tip);
                                ui.horizontal(|ui| {
                                    ui.radio_value(mode, VCarveMode::Fill, t!("Fläche freiräumen")).tip(&fill_tip);
                                    ui.radio_value(mode, VCarveMode::OnLine, t!("Auf der Linie")).tip(&line_tip);
                                });
                                ui.end_row();
                                ui.label(t!("Tiefenbegrenzung"));
                                ui.add(egui::DragValue::new(max_depth).speed(0.1).range(0.0..=100.0).suffix(" mm")).tip(&Tip::new(t!("Tiefenbegrenzung"), t!("0 = nur durch den Fräserdurchmesser begrenzt")));
                                ui.end_row();
                            }
                            Strategy::Slot { side, climb, caps } => {
                                ui.label(t!("Seite"));
                                ui.horizontal(|ui| {
                                    ui.radio_value(side, Side::On, t!("Auf der Linie")).tip(&Tip::new(t!("Auf der Linie"), t!("Der Fräser folgt genau dem Vektor: die Mitte der Nut liegt auf der Linie.")).icon(Icon::SlotOnLine).big());
                                    ui.radio_value(side, Side::Outside, t!("Links")).tip(&Tip::new(t!("Links"), t!("Der Fräser fährt links neben dem Vektor: die rechte Kante der Nut liegt auf der Linie.")).icon(Icon::SlotLeft).big());
                                    ui.radio_value(side, Side::Inside, t!("Rechts")).tip(&Tip::new(t!("Rechts"), t!("Der Fräser fährt rechts neben dem Vektor: die linke Kante der Nut liegt auf der Linie.")).icon(Icon::SlotRight).big());
                                });
                                ui.end_row();
                                ui.label(t!("Kappe"));
                                ui.horizontal(|ui| {
                                    use crate::toolpath::Cap;
                                    ui.radio_value(caps, Cap::Outer, t!("Außen")).tip(&Tip::new(t!("Außen"), t!("Der Fräser fährt über den Endpunkt hinaus: die Nut wird um den Werkzeugradius länger als der Vektor.")).icon(Icon::SlotCapOuter).big());
                                    ui.radio_value(caps, Cap::Inner, t!("Innen")).tip(&Tip::new(t!("Innen"), t!("Der Fräser stoppt einen halben Durchmesser vor dem Endpunkt: die Nut wird genau so lang wie der Vektor.")).icon(Icon::SlotCapInner).big());
                                });
                                ui.end_row();
                                ui.label(t!("Fräsrichtung"));
                                ui.horizontal(|ui| {
                                    ui.radio_value(climb, true, t!("Gleichlauf")).tip(&Tip::new(t!("Gleichlauf"), t!("Die Schneide greift dick ein und läuft dünn aus: glattere Kante, weniger Ausfransen.")).icon(Icon::ClimbMilling).big());
                                    ui.radio_value(climb, false, t!("Gegenlauf")).tip(&Tip::new(t!("Gegenlauf"), t!("Die Schneide greift dünn ein und läuft dick aus: ruhiger auf wackligen Maschinen.")).icon(Icon::ConventionalMilling).big());
                                });
                                ui.end_row();
                            }
                        }
                        if !matches!(tp.strategy, Strategy::Drill) {
                            let tip = Tip::new(t!("Rampenwinkel"), t!("Beim Eintauchen fährt der Fräser schräg ins Material statt senkrecht: auf Ringen höchstens eine Runde lang, auf Linien im Zickzack hin und zurück. 0° = senkrecht."));
                            ui.label(t!("Rampenwinkel")).tip(&tip);
                            ui.add(egui::DragValue::new(&mut tp.ramp_angle).speed(0.5).range(0.0..=45.0).max_decimals(1).suffix(" °")).tip(&tip);
                            ui.end_row();
                        }
                    });
                    }
                    // Eilgang: the heights the cutter travels at between cuts (the job's, for all toolpaths)
                    group(ui, &t!("Eilgang"), "tp_travel", |ui| {
                        ui.label(t!("Sicher Z"));
                        ui.add(egui::DragValue::new(&mut safe_z).speed(0.1).range(0.5..=100.0).suffix(" mm")).tip(&Tip::new(t!("Sicher Z"), t!("Höhe über dem Material für die Fahrten zwischen den Schnitten; gilt für alle Werkzeugwege")));
                        ui.end_row();
                        ui.label(t!("Start Z"));
                        ui.add(egui::DragValue::new(&mut home_z).speed(0.1).range(safe_z..=200.0).suffix(" mm")).tip(&Tip::new(t!("Start Z"), t!("Höhe am Anfang und Ende des Jobs; gilt für alle Werkzeugwege")));
                        ui.end_row();
                    });
                });
                let bottom = right.response.rect.bottom();
                if right_bottom.is_none_or(|b| (b - bottom).abs() > 0.5) {
                    ui.ctx().data_mut(|d| d.insert_temp(right_end, bottom));
                    ui.ctx().request_repaint();
                }
            });
            dialog_buttons(ui, |ui| {
                let b = egui::Button::new(egui::RichText::new(t!("Anwenden")).color(INK).strong()).fill(ACCENT).min_size(Vec2::new(110.0, 28.0));
                let resp = ui.add(b);
                apply_rect = Some(resp.rect);
                if resp.clicked() {
                    close = true;
                }
                if ui.add(egui::Button::new(t!("Schließen")).min_size(Vec2::new(90.0, 28.0))).clicked() {
                    ed.index = None;
                    ed.tp.shape_ids.clear();
                    ed.tp.name.clear();
                    ed.kind = "";
                }
            });
        });
        // the fields' live rects (asked from egui, not guessed), for the agent's mouse
        if let Some(rect) = apply_rect {
            self.control_rects.insert("editor.apply", rect);
        }
        if let Some(rect) = cut_depth_rect {
            self.control_rects.insert("editor.cut_depth", rect);
        }
        if let Some(rect) = stepdown_rect {
            self.control_rects.insert("editor.stepdown", rect);
        }
        // the travel heights belong to the job: every toolpath follows them
        if (safe_z - self.doc.job.safe_z).abs() > 1e-9 || (home_z - self.doc.job.home_z).abs() > 1e-9 {
            let before = self.snapshot();
            self.doc.job.safe_z = safe_z;
            self.doc.job.home_z = home_z;
            self.field_changed(ui.ctx(), before);
            self.recompute_all();
        }
        if let Some(ed) = &self.editor {
            if ed.kind.is_empty() {
                self.editor = None;
                return;
            }
        }
        if close {
            let ed = self.editor.take().unwrap();
            self.compute_in_background(ed.tp, ed.index, ui.ctx());
        }
        if open_tool_dlg && self.tool_dialog.is_none() {
            let mat = self.doc.job.material.clone();
            let entries = self.lib.entries.clone();
            let original = entries.clone();
            let first = entries.iter().position(|e| e.material == mat);
            let (tool, idx) = match first {
                Some(i) => (entries[i].tool.clone(), Some(i)),
                None => (ToolLibrary::default_tool(ToolKind::EndMill), None),
            };
            self.tool_dialog = Some(ToolDialog { editing: tool, original, material: mat, index: idx, entries });
        }
    }
}

/// A depth row of the toolpath form: the label, a text field taking a number, a formula or
/// variables (with the suggestions every number field has), the result when it is a formula, and
/// what is wrong with it when it can't be worked out.
#[allow(clippy::too_many_arguments)]
fn depth_row(ui: &mut egui::Ui, label: &str, field: usize, value: &mut f64, expr: &mut Option<String>, max: f64, texts: &mut [String; 2], input: &mut input::ConstraintInput, names: &[String], resolved: &shape_edit::Resolved) -> egui::Rect {
    ui.label(label);
    let mut field_rect = egui::Rect::NOTHING;
    ui.vertical(|ui| {
      let mut error: Option<String> = None;
      ui.horizontal(|ui| {
        let id = egui::Id::new(("depth_field", field));
        let resp = ui.add(egui::TextEdit::singleline(&mut texts[field]).id(id).font(egui::TextStyle::Monospace).desired_width(110.0));
        field_rect = resp.rect;
        let ctx = ui.ctx().clone();
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let tab = ctx.input(|i| i.key_pressed(egui::Key::Tab));
        let focused = ctx.memory(|m| m.has_focus(id));
        let mut keys = input::Keys::read(&ctx, tab && focused);
        let lookup = |n: &str| resolved.value(n).ok();
        let suggested = input.suggest(&ctx, field, id, resp.rect, &mut texts[field], names, &lookup, &mut keys, focused || (resp.lost_focus() && enter), 4.0);
        input.cursor(&ctx, field, id, &texts[field]);
        // a finished formula ("=") shows its result
        let text = texts[field].clone();
        let t = text.trim().trim_end_matches('=').trim().to_string();
        if text.trim_end().ends_with('=') {
            if let Ok(v) = shape_edit::calc::eval(&t, resolved) {
                texts[field] = fields::fmt(v);
            }
        }
        // the text is the source of truth: a plain number is a plain value, anything else a formula
        let _ = suggested;
        let plain = !t.is_empty() && !shape_edit::calc::is_formula(&t) && shape_edit::calc::names_in(&t).is_empty();
        match shape_edit::calc::eval(&t, resolved) {
            Ok(v) => {
                *value = v.clamp(0.0, max);
                *expr = if plain { None } else { Some(t.clone()) };
                if expr.is_some() {
                    ui.label(egui::RichText::new(format!("= {} mm", fields::fmt(*value))).monospace().color(muted()));
                } else {
                    ui.label(egui::RichText::new(t!("mm")).color(muted()));
                }
            }
            Err(e) => error = Some(crate::lang::calc_message(&e)),
        }
      });
      // what is wrong, under the field (a long text would run out of the panel beside it)
      if let Some(e) = error {
          ui.label(egui::RichText::new(e).small().color(input::error_color()));
      }
    });
    ui.end_row();
    field_rect
}

/// The sketch of both depths beside their fields, as tall as the two rows.
fn depth_sketch(ui: &mut egui::Ui, height: f32, wrong: bool) {
    let height = height.max(40.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(crate::app::icons::depths_width(height), height), egui::Sense::hover());
    crate::app::icons::paint_depths(ui.painter(), rect, wrong);
    resp.tip(&Tip::new(
        t!("Start- und Zieltiefe"),
        t!("Beide Tiefen zählen von der Materialoberfläche nach unten. Grau: die Starttiefe, ab hier wird gefräst. Blau: die Zieltiefe, bis hier wird gefräst. Gefräst wird nur dazwischen, darum muss die Starttiefe über der Zieltiefe liegen."),
    ));
}

/// A value beyond what the job's material takes: a warning under its field, wrapped to the field
/// column.
fn limit_note(ui: &mut egui::Ui, text: String) {
    ui.set_max_width(230.0);
    ui.add(egui::Label::new(egui::RichText::new(format!("⚠ {text}")).small().color(crate::theme::warning())).wrap());
}
