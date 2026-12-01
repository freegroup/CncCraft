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
        let proj = Project { job: self.doc.job.clone(), shapes: self.shapes_without_pattern_children(), toolpaths: self.doc.toolpaths.clone(), vars: self.doc.vars.clone(), constraints: self.doc.cons.clone(), layers: self.doc.layers.clone(), hooks: gcode::OldPostHooks::default(), postprocs: self.postprocs.clone(), guides: self.doc.guides.clone(), guides_locked: self.doc.guides_locked, patterns: self.doc.patterns.clone() };
        serde_json::to_string_pretty(&proj).map_err(|e| e.to_string()).and_then(|s| crate::safefile::write(path, s.as_bytes()).map_err(|e| e.to_string()))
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
                // the next id must clear every id already in use, not only the stored shapes:
                // offset ghosts and pattern children are rebuilt (not saved) but their ids live on
                // in the relations and patterns, so a fresh shape could otherwise reuse one and tangle
                // geometry with its links
                let ghost_ids = p.constraints.offsets.iter().map(|o| o.ghost);
                let group_ids = p.patterns.iter().map(|pat| pat.group);
                self.doc.next_id = p.shapes.iter().map(|s| s.id).chain(ghost_ids).chain(group_ids).max().unwrap_or(0) + 1;
                self.doc.shapes = p.shapes;
                self.doc.toolpaths = p.toolpaths;
                self.doc.vars = p.vars;
                self.doc.cons = p.constraints;
                self.text_fit_cache.clear();
                self.doc.guides = p.guides;
                self.doc.guides_locked = p.guides_locked;
                self.doc.patterns = p.patterns;
                self.doc.next_guide_id = self.doc.guides.iter().map(|g| g.id).max().unwrap_or(0) + 1;
                self.guide_selected = None;
                self.guide_drag = None;
                self.doc.layers = p.layers.repaired();
                self.doc.layers.sync(&mut self.doc.shapes);
                // pattern children are not saved (they are references to the source): rebuild them
                // from each source and its pattern record now. Resolve the variables first so
                // formula-based counts/distances build right away.
                let job = [self.doc.job.width, self.doc.job.height, self.doc.job.thickness];
                self.doc.vars_resolved = self.doc.vars.resolve(&[(super::variables::FROM_JOB[0].0, job[0]), (super::variables::FROM_JOB[1].0, job[1]), (super::variables::FROM_JOB[2].0, job[2])]);
                let groups: Vec<u64> = self.doc.patterns.iter().map(|p| p.group).collect();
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
            if let Some(w) = &tp.warning {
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

    /// Write the visible toolpaths to `path` for the MCP server (no file dialog). When the chosen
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
            crate::safefile::write(&zip, &self.export_bytes(&indices, true, &zip)).map_err(|e| e.to_string())?;
            return Ok(format!("wrote {} files (one per tool) to {}", self.tool_groups(&indices).len(), zip.display()));
        }
        crate::safefile::write(path, &self.export_bytes(&indices, false, path)).map_err(|e| e.to_string())?;
        Ok(format!("wrote {} toolpath(s) to {}", indices.len(), path.display()))
    }

    /// What goes into the file at `path`: the G-code of all the toolpaths, or a ZIP with one G-code
    /// file per tool, named after it.
    fn export_bytes(&self, indices: &[usize], per_tool: bool, path: &std::path::Path) -> Vec<u8> {
        let paths: Vec<&Toolpath> = indices.iter().map(|&i| &self.doc.toolpaths[i]).collect();
        let meta = self.export_meta(indices.len());
        if !per_tool {
            return crate::transform::to_gcode::write_with_meta(&self.doc.job, &paths, self.pp(), &meta).into_bytes();
        }
        let stem = path.file_stem().map(|s| crate::toolgroups::file_part(&s.to_string_lossy())).filter(|s| !s.is_empty()).unwrap_or_else(|| "werkzeugwege".into());
        let files: Vec<(String, Vec<u8>)> = crate::toolgroups::files(&self.doc.job, &paths, self.pp(), &stem, &meta).into_iter().map(|(n, t)| (n, t.into_bytes())).collect();
        let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        crate::zipfile::stored(&files, seconds)
    }

    fn write_export(&mut self, indices: &[usize], per_tool: bool) {
        if self.selftest.is_some() {
            return;
        }
        let (label, ext) = if per_tool { (t!("ZIP-Archiv"), "zip".to_string()) } else { (self.pp().label(), self.pp().ext.clone()) };
        let Some(file) = rfd::FileDialog::new().add_filter(label, &[&ext]).set_file_name(format!("{}.{ext}", self.export_stem())).save_file() else {
            return;
        };
        if let Err(e) = crate::safefile::write(&file, &self.export_bytes(indices, per_tool, &file)) {
            self.status = format!("Fehler: {e}");
        }
    }
}
