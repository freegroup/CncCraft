//! The scan window ([`crate::scan`]) in the app: it is opened from the tool column, and what the
//! person asks for in it is done here — the calibration sheet shown, the outline put into the
//! drawing (kept as a plugin, when so asked).

use super::*;
use crate::scan::{Asked, ScanWindow};
use cnc_vision::{sheet, Mm};

impl App {
    /// Open the scan window (the camera starts).
    pub(super) fn open_scan(&mut self, ctx: &egui::Context) {
        if self.scan.is_none() {
            self.scan = Some(ScanWindow::new(ctx, self.camera_choices.clone()));
        }
    }

    /// The scan window, while it is open.
    pub(super) fn scan_window_ui(&mut self, ctx: &egui::Context) {
        let Some(scan) = &mut self.scan else { return };
        if scan.camera_choices() != &self.camera_choices {
            self.camera_choices = scan.camera_choices().clone();
        }
        let window = &self.plugin_window;
        match scan.show(ctx, window.can_save(), &|key| window.has(key)) {
            Asked::Nothing => {}
            Asked::Close => self.scan = None,
            Asked::ShowSheet => self.show_calibration_sheet(),
            Asked::Take(taken) => {
                if self.take_scan(taken) {
                    self.scan = None;
                }
            }
        }
    }

    /// Show the calibration sheet: written as a PDF into the temporary folder and opened in the
    /// system's program for PDFs, to be printed (or kept) from there.
    fn show_calibration_sheet(&mut self) {
        let words = sheet::Words { title: t!("CncCraft – Kalibrierblatt"), print: t!("In Originalgröße (100 %) drucken, nicht „An Seite anpassen“"), bar: t!("100 mm – nachmessen"), middle: t!("Gegenstand mittig hinlegen") };
        let path = std::env::temp_dir().join(format!("{}.pdf", t!("Kalibrierblatt")));
        self.status = match crate::safefile::write(&path, &sheet::pdf(&words)).and_then(|()| crate::desktop::open(&path)) {
            Ok(()) => t!("Kalibrierblatt geöffnet – in Originalgröße (100 %) drucken"),
            Err(e) => t!("Kalibrierblatt nicht geöffnet: %{e}", e = e),
        };
    }

    /// Put the scanned outline into the middle of the drawing (as a plugin shape, when it is kept
    /// as a plugin), selected, as one undo step. Returns whether it was put in.
    fn take_scan(&mut self, taken: crate::scan::Taken) -> bool {
        let drawing = taken.drawing;
        let view = self.in_view().unwrap_or(([0.0, 0.0], [self.doc.job.width, self.doc.job.height]));
        let at = [(view.0[0] + view.1[0]) / 2.0, (view.0[1] + view.1[1]) / 2.0];
        let before = self.snapshot();
        let id = if let Some((name, key)) = &taken.plugin {
            let [w, h] = drawing.size();
            let help = t!("Gescannte Kontur, %{w} × %{h} mm", w = format!("{w:.1}"), h = format!("{h:.1}"));
            if let Err(e) = self.plugin_window.put(key, &cnc_vision::plugin::source(name, &help, &drawing)) {
                self.status = t!("Plugin nicht gespeichert: %{e}", e = e);
                return false;
            }
            self.plugins_changed(std::slice::from_ref(key));
            match self.doc.add_generated(key, cnc_plugins::Values::new(), at) {
                Ok(id) => id,
                Err(problem) => {
                    self.status = problem.message;
                    return false;
                }
            }
        } else {
            let ring = |r: &[Mm]| shape_edit::Path::new(r.iter().map(|p| [p[0] + at[0], p[1] + at[1]]).collect(), true);
            let shape = if drawing.holes.is_empty() { Shape::Path(ring(&drawing.outer)) } else { Shape::Compound(shape_edit::Compound::new(std::iter::once(&drawing.outer).chain(&drawing.holes).map(|r| ring(r)).collect())) };
            self.add_shape(shape)
        };
        // WHY: the active layer may be an image layer; an outline belongs on a vector layer
        if let Some(item) = self.doc.shapes.iter_mut().find(|s| s.id == id) {
            item.layer = self.doc.layers.vector_layer_for(item.layer);
            self.doc.layers.set_visible(item.layer, true);
        }
        self.push_undo_from(before);
        self.start_page = false;
        self.mode = ViewMode::TwoD;
        self.edit.selection = vec![id];
        self.status = match &taken.plugin {
            Some((name, _)) => t!("Kontur „%{name}“ gescannt und als Plugin gespeichert", name = name),
            None => t!("Kontur gescannt"),
        };
        self.recompute_all();
        true
    }
}
