use super::*;
use super::file_ask::Ask;

impl App {
    /// Save the project, asking where when `ask` or when it has no file yet; `then` follows once it
    /// is saved (not when the save window is cancelled or the writing fails).
    pub(super) fn save_project(&mut self, ask: bool, then: impl FnOnce(&mut App) + 'static) {
        if self.selftest.is_some() {
            return;
        }
        match self.path.clone().filter(|_| !ask) {
            Some(path) => self.save_to(path, then),
            None => {
                let dialog = rfd::FileDialog::new().add_filter(t!("CncCraft-Projekt"), &["cnccraft"]).set_file_name("projekt.cnccraft");
                self.ask_file(dialog, Ask::Save, move |app, path| app.save_to(path, then));
            }
        }
    }

    fn save_to(&mut self, path: PathBuf, then: impl FnOnce(&mut App)) {
        match self.write_project(&path) {
            Ok(()) => {
                self.add_recent(&path);
                self.path = Some(path);
                self.thumb_pending = 1;
                self.mark_clean();
                then(self);
            }
            Err(e) => {
                self.status = t!("Speichern fehlgeschlagen: %{e}", e = e);
                // WHY: the status line is not shown (#10); a refused save must not pass unnoticed
                self.open_failed = Some(OpenFailure { path, missing: false, saving: true, reason: e });
            }
        }
    }

    /// Write the project to `path` as JSON (pattern children are left out, as references). Shared by
    /// saving and the round-trip self-test.
    pub(super) fn write_project(&self, path: &std::path::Path) -> Result<(), String> {
        let text = self.doc.to_file()?;
        crate::safefile::write(path, text.as_bytes()).map_err(|e| e.to_string())
    }

    pub(super) fn open_project(&mut self) {
        if self.selftest.is_some() {
            return;
        }
        let dialog = rfd::FileDialog::new().add_filter(t!("CncCraft-Projekt"), &["cnccraft", "funke"]);
        self.ask_file(dialog, Ask::One, |app, path| app.open_path(path));
    }

    pub(super) fn open_path(&mut self, path: PathBuf) {
        let res = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| Document::from_file(&s).map_err(|e| e.to_string()));
        match res {
            Ok(loaded) => {
                self.new_job(loaded.job.clone());
                self.doc.restore(loaded);
                // WHY: a file passed on may use plugins that are not installed here: their shapes
                // stay as they were last drawn, and a notice asks, plugin by plugin, what to do
                let missing = self.doc.missing_plugins();
                self.plugins_missing = (!missing.is_empty()).then(|| crate::app::dialogs::PluginsMissing::new(missing, self.egui_ctx.clone()));
                self.guide_selected = None;
                self.guide_drag = None;
                // pattern children are not saved (they are references to the source): rebuild them
                // from each source and its pattern record now. Resolve the variables first so
                // formula-based counts/distances build right away.
                self.doc.derived.vars_resolved = self.doc.vars.resolve(&self.doc.job_vars());
                let groups: Vec<Guid> = self.doc.patterns.iter().map(|p| p.group).collect();
                for g in groups {
                    self.regenerate_pattern(g);
                }
                self.image_textures.clear();
                self.calibrate_mode = None;
                self.vars_committed.clear();
                self.var_events.clear();
                self.vars_dirty = true;
                self.add_recent(&path);
                self.path = Some(path);
                self.mark_clean();
            }
            Err(e) => {
                let failure = OpenFailure::of(&path, e);
                // WHY: only a file that is gone leaves the recent list; one that could not be read
                // (newer version, damaged, drive not mounted yet) stays, the reason is shown
                if failure.missing {
                    self.recent_files.retain(|p| *p != path);
                }
                self.status = format!("Öffnen fehlgeschlagen: {}", failure.reason);
                self.open_failed = Some(failure);
            }
        }
    }

    pub(super) fn export_choice(&self, indices: &[usize]) -> bool {
        self.tool_groups(indices).len() > 1
    }

    pub(super) fn export_gcode(&mut self) {
        // never write stale paths: if a change is still on its way to the toolpaths, say so and stop
        // (the export dialog's button is already disabled then; this guards the other ways in too)
        self.settle_document();
        if self.recompute_pending() {
            self.status = t!("Werkzeugwege werden noch berechnet …");
            return;
        }
        let indices = self.output_indices();
        if indices.is_empty() {
            self.status = match self.output_scope {
                OutputScope::All => "Keine Werkzeugwege vorhanden".into(),
                _ => "Keine sichtbaren Werkzeugwege zum Speichern".into(),
            };
            return;
        }
        // an impossible number is found before the file dialog, not after a name was given
        if let Err(e) = self.export_check(&indices) {
            if let Some(ctx) = &self.egui_ctx {
                crate::widgets::toast::post(ctx, e.clone());
            }
            self.status = e;
            return;
        }
        let per_tool = self.export_choice(&indices) && (self.export_per_tool || !self.pp().tool_change);
        self.write_export(&indices, per_tool);
    }

    /// What to know before the chosen toolpaths are milled: the ones left out because they cut
    /// nothing, and every toolpath's own warning.
    pub(super) fn export_warnings(&self) -> Vec<String> {
        let all = matches!(self.output_scope, OutputScope::All);
        let mut out = vec![];
        for tp in self.doc.toolpaths.iter().filter(|tp| all || tp.visible) {
            if !tp.moves.iter().any(|m| !m.rapid) {
                out.push(t!("%{name}: wird nicht exportiert (kein Schnitt)", name = tp.name));
            }
            for w in &tp.problems {
                out.push(format!("{}: {w}", tp.name));
            }
        }
        out
    }

    pub(super) fn tool_groups(&self, indices: &[usize]) -> Vec<Vec<usize>> {
        let tools: Vec<&Tool> = indices.iter().map(|&i| &self.doc.toolpaths[i].tool).collect();
        crate::toolgroups::groups(&tools)
    }

    pub(super) fn pp(&self) -> &gcode::PostProcessor {
        &self.postprocs[self.post_idx.min(self.postprocs.len().saturating_sub(1))]
    }

    pub(super) fn add_recent(&mut self, path: &std::path::Path) {
        self.recent_files.retain(|p| p != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(10);
    }

    pub(super) fn export_stem(&self) -> String {
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let part = crate::toolgroups::file_part(&stem);
        if part.is_empty() { "werkzeugwege".into() } else { part }
    }

    /// What every exported file's header says besides the job: which toolpaths and the material.
    fn export_meta(&self, count: usize) -> crate::transform::to_gcode::ExportMeta {
        crate::transform::to_gcode::ExportMeta { scope: Some(self.export_scope_text(count)), material: self.materials.get(&self.doc.job.material).cloned(), ..Default::default() }
    }

    /// Write the visible toolpaths to `path` for a script (no file dialog). When the chosen
    /// post-processor can't tell the machine to change tools (e.g. GRBL) and the toolpaths use more
    /// than one tool, one file would run the later paths with the wrong cutter — so each tool is
    /// written to its own file inside a ZIP next to `path` (`name.zip`), as the Save dialog does.
    /// Returns a short message naming what was written.
    pub(super) fn export_gcode_to(&self, path: &std::path::Path) -> Result<String, String> {
        let indices = self.output_indices();
        if indices.is_empty() {
            return Err("no toolpaths to export".into());
        }
        // several tools and no tool change in the post-processor: split per tool into a ZIP
        if self.export_choice(&indices) && !self.pp().tool_change {
            let zip = path.with_extension("zip");
            crate::safefile::write(&zip, &self.export_bytes(&indices, true, &zip)?).map_err(|e| e.to_string())?;
            return Ok(format!("wrote {} files (one per tool) to {}", self.tool_groups(&indices).len(), zip.display()));
        }
        crate::safefile::write(path, &self.export_bytes(&indices, false, path)?).map_err(|e| e.to_string())?;
        Ok(format!("wrote {} toolpath(s) to {}", indices.len(), path.display()))
    }

    /// Whether the toolpaths `indices` can be written: real numbers only (#34, #16), and no
    /// placeholder the post-processor leaves unfilled among the commands (#36).
    fn export_check(&self, indices: &[usize]) -> Result<(), String> {
        use crate::transform::to_gcode;
        let paths: Vec<&Toolpath> = indices.iter().map(|&i| &self.doc.toolpaths[i]).collect();
        to_gcode::check(&self.doc.job, &paths)?;
        match to_gcode::brace_in_code(&to_gcode::write_with_meta(&self.doc.job, &paths, self.pp(), &to_gcode::ExportMeta::default())) {
            Some(line) => Err(t!("Der Postprozessor „%{pp}“ lässt einen Platzhalter offen: „%{line}“ – nichts exportiert", pp = self.pp().name, line = line)),
            None => Ok(()),
        }
    }

    /// What goes into the file at `path`: the G-code of all the toolpaths, or a ZIP with one G-code
    /// file per tool, named after it.
    fn export_bytes(&self, indices: &[usize], per_tool: bool, path: &std::path::Path) -> Result<Vec<u8>, String> {
        self.export_check(indices)?;
        let paths: Vec<&Toolpath> = indices.iter().map(|&i| &self.doc.toolpaths[i]).collect();
        let meta = self.export_meta(indices.len());
        if !per_tool {
            return Ok(crate::transform::to_gcode::write_with_meta(&self.doc.job, &paths, self.pp(), &meta).into_bytes());
        }
        let stem = path.file_stem().map(|s| crate::toolgroups::file_part(&s.to_string_lossy())).filter(|s| !s.is_empty()).unwrap_or_else(|| "werkzeugwege".into());
        let files: Vec<(String, Vec<u8>)> = crate::toolgroups::files(&self.doc.job, &paths, self.pp(), &stem, &meta).into_iter().map(|(n, t)| (n, t.into_bytes())).collect();
        let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Ok(crate::zipfile::stored(&files, seconds))
    }

    fn write_export(&mut self, indices: &[usize], per_tool: bool) {
        if self.selftest.is_some() {
            return;
        }
        let (label, ext) = if per_tool { (t!("ZIP-Archiv"), "zip".to_string()) } else { (self.pp().label(), self.pp().ext.clone()) };
        let dialog = rfd::FileDialog::new().add_filter(label, &[&ext]).set_file_name(format!("{}.{ext}", self.export_stem()));
        let indices = indices.to_vec();
        self.ask_file(dialog, Ask::Save, move |app, file| {
            // the window blocks the user, but a script may still have changed the toolpaths
            // meanwhile: never write stale paths or reach for one that is gone
            app.settle_document();
            if app.recompute_pending() || app.output_indices() != indices {
                app.status = t!("Werkzeugwege haben sich geändert – bitte erneut exportieren");
                return;
            }
            let written = app.export_bytes(&indices, per_tool, &file).and_then(|bytes| crate::safefile::write(&file, &bytes).map_err(|e| e.to_string()));
            if let Err(e) = written {
                if let Some(ctx) = &app.egui_ctx {
                    crate::widgets::toast::post(ctx, e.clone());
                }
                app.status = t!("Fehler: %{e}", e = e);
            }
        });
    }
}


/// Why a project could not be opened, for the window that says so.
#[derive(Clone, Debug)]
pub(super) struct OpenFailure {
    pub path: PathBuf,
    /// The file is not there any more (it leaves the recent list).
    pub missing: bool,
    /// It was saving that failed, not opening; the file on disk is as it was.
    pub saving: bool,
    pub reason: String,
}

impl OpenFailure {
    pub(super) fn of(path: &std::path::Path, reason: String) -> Self {
        OpenFailure { path: path.to_path_buf(), missing: !path.exists(), saving: false, reason }
    }
}

#[cfg(test)]
mod open_failure_tests {
    use super::*;

    #[test]
    fn a_missing_file_is_told_apart_from_one_that_cannot_be_read() {
        let gone = std::env::temp_dir().join("cnccraft-surely-not-there.cnccraft");
        assert!(OpenFailure::of(&gone, "no such file".into()).missing);
        let there = std::env::temp_dir().join(format!("cnccraft-broken-{}.cnccraft", std::process::id()));
        std::fs::write(&there, "not json").unwrap();
        let f = OpenFailure::of(&there, "parse error".into());
        assert!(!f.missing, "a damaged file stays in the recent list");
        assert_eq!(f.reason, "parse error");
        let _ = std::fs::remove_file(&there);
    }
}
