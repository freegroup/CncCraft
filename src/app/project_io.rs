use super::*;

impl App {
    pub(super) fn save_project(&mut self, ask: bool) {
        if self.selftest.is_some() {
            return;
        }
        let path = if ask || self.path.is_none() {
            rfd::FileDialog::new().add_filter(t!("CncCraft-Projekt"), &["cnccraft"]).set_file_name("projekt.cnccraft").save_file()
        } else {
            self.path.clone()
        };
        let Some(path) = path else { return };
        match self.write_project(&path) {
            Ok(()) => {
                self.add_recent(&path);
                self.path = Some(path);
                self.thumb_pending = 1;
                self.mark_clean();
            }
            Err(e) => self.status = format!("Speichern fehlgeschlagen: {e}"),
        }
    }

    /// Write the project to `path` as JSON (pattern children are left out, as references). Shared by
    /// saving and the round-trip self-test.
    pub(super) fn write_project(&self, path: &std::path::Path) -> Result<(), String> {
        let proj = Project { job: self.job.clone(), shapes: self.shapes_without_pattern_children(), toolpaths: self.toolpaths.clone(), vars: self.vars.clone(), constraints: self.distances.clone(), aligns: self.aligns.clone(), on_lines: self.on_lines.clone(), tangents: self.tangents.clone(), text_fits: self.text_fits.clone(), offsets: self.offsets.clone(), layers: self.layers.clone(), hooks: gcode::OldPostHooks::default(), postprocs: self.postprocs.clone(), guides: self.guides.clone(), guides_locked: self.guides_locked, patterns: self.patterns.clone() };
        serde_json::to_string_pretty(&proj).map_err(|e| e.to_string()).and_then(|s| std::fs::write(path, s).map_err(|e| e.to_string()))
    }

    pub(super) fn open_project(&mut self) {
        if self.selftest.is_some() {
            return;
        }
        let Some(path) = rfd::FileDialog::new().add_filter(t!("CncCraft-Projekt"), &["cnccraft", "funke"]).pick_file() else { return };
        self.open_path(path);
    }

    pub(super) fn open_path(&mut self, path: PathBuf) {
        let res = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Project>(&s).map_err(|e| e.to_string()));
        match res {
            Ok(p) => {
                self.new_job(p.job);
                self.next_id = p.shapes.iter().map(|s| s.id).max().unwrap_or(1) + 1;
                self.shapes = p.shapes;
                self.toolpaths = p.toolpaths;
                self.vars = p.vars;
                self.distances = p.constraints;
                self.aligns = p.aligns;
                self.on_lines = p.on_lines;
                self.tangents = p.tangents;
                self.text_fits = p.text_fits;
                self.offsets = p.offsets;
                self.text_fit_cache.clear();
                self.guides = p.guides;
                self.guides_locked = p.guides_locked;
                self.patterns = p.patterns;
                self.next_guide_id = self.guides.iter().map(|g| g.id).max().unwrap_or(0) + 1;
                self.guide_selected = None;
                self.guide_drag = None;
                self.layers = p.layers.repaired();
                self.layers.sync(&mut self.shapes);
                // pattern children are not saved (they are references to the source): rebuild them
                // from each source and its pattern record now. Resolve the variables first so
                // formula-based counts/distances build right away.
                let job = [self.job.width, self.job.height, self.job.thickness];
                self.vars_resolved = self.vars.resolve(&[(super::variables::FROM_JOB[0].0, job[0]), (super::variables::FROM_JOB[1].0, job[1]), (super::variables::FROM_JOB[2].0, job[2])]);
                let groups: Vec<u64> = self.patterns.iter().map(|p| p.group).collect();
                for g in groups {
                    self.regenerate_pattern(g);
                }
                self.image_textures.clear();
                self.calibrate_mode = None;
                if !p.postprocs.is_empty() {
                    self.postprocs = p.postprocs;
                } else {
                    self.postprocs = gcode::migrate_old_format(&p.hooks);
                }
                self.post_idx = self.post_idx.min(self.postprocs.len().saturating_sub(1));
                self.vars_committed.clear();
                self.var_events.clear();
                self.vars_dirty = true;
                self.add_recent(&path);
                self.path = Some(path);
                self.mark_clean();
            }
            Err(e) => {
                self.recent_files.retain(|p| *p != path);
                self.status = format!("Öffnen fehlgeschlagen: {e}");
            }
        }
    }

    pub(super) fn export_choice(&self, indices: &[usize]) -> bool {
        self.tool_groups(indices).len() > 1
    }

    pub(super) fn export_gcode(&mut self) {
        let indices = self.output_indices();
        if indices.is_empty() {
            self.status = match self.output_scope {
                OutputScope::All => "Keine Werkzeugwege vorhanden".into(),
                _ => "Keine sichtbaren Werkzeugwege zum Speichern".into(),
            };
            return;
        }
        let per_tool = self.export_choice(&indices) && (self.export_per_tool || !self.pp().tool_change);
        self.write_export(&indices, per_tool);
    }

    pub(super) fn tool_groups(&self, indices: &[usize]) -> Vec<Vec<usize>> {
        let tools: Vec<&Tool> = indices.iter().map(|&i| &self.toolpaths[i].tool).collect();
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
        crate::transform::to_gcode::ExportMeta { scope: Some(self.export_scope_text(count)), material: self.materials.get(&self.job.material).cloned(), ..Default::default() }
    }

    /// Write all visible toolpaths as one G-code file to `path` (used by the MCP server, which has
    /// no file dialog). Returns a short message.
    pub(super) fn export_gcode_to(&self, path: &std::path::Path) -> Result<String, String> {
        let indices = self.output_indices();
        if indices.is_empty() {
            return Err("no toolpaths to export".into());
        }
        let paths: Vec<&Toolpath> = indices.iter().map(|&i| &self.toolpaths[i]).collect();
        let pp = self.pp().clone();
        let meta = self.export_meta(indices.len());
        let text = crate::transform::to_gcode::write_with_meta(&self.job, &paths, &pp, &meta);
        std::fs::write(path, text).map_err(|e| e.to_string())?;
        Ok(format!("wrote {} toolpath(s) to {}", indices.len(), path.display()))
    }

    fn write_export(&mut self, indices: &[usize], per_tool: bool) {
        if self.selftest.is_some() {
            return;
        }
        let paths: Vec<&Toolpath> = indices.iter().map(|&i| &self.toolpaths[i]).collect();
        if per_tool {
            let Some(file) = rfd::FileDialog::new()
                .add_filter(t!("ZIP-Archiv"), &["zip"])
                .set_file_name(format!("{}.zip", self.export_stem()))
                .save_file()
            else {
                return;
            };
            let stem = file.file_stem().map(|s| crate::toolgroups::file_part(&s.to_string_lossy())).filter(|s| !s.is_empty()).unwrap_or_else(|| "werkzeugwege".into());
            let base = self.export_meta(indices.len());
            let files: Vec<(String, Vec<u8>)> = crate::toolgroups::files(&self.job, &paths, self.pp(), &stem, &base).into_iter().map(|(n, t)| (n, t.into_bytes())).collect();
            let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            match std::fs::write(&file, crate::zipfile::stored(&files, seconds)) {
                Ok(()) => {}
                Err(e) => self.status = format!("Fehler: {e}"),
            }
            return;
        }
        let pp = self.pp().clone();
        let Some(file) = rfd::FileDialog::new()
            .add_filter(&pp.label(), &[&pp.ext])
            .set_file_name(format!("{}.{}", self.export_stem(), pp.ext))
            .save_file()
        else {
            return;
        };
        let meta = self.export_meta(indices.len());
        let text = crate::transform::to_gcode::write_with_meta(&self.job, &paths, &pp, &meta);
        match std::fs::write(&file, text) {
            Ok(()) => {}
            Err(e) => self.status = format!("Fehler: {e}"),
        }
    }
}
