//! "Werkzeug scannen": a tool's outline from the camera, for shadow boards. The tool lies on the
//! printed calibration sheet ([`cnc_vision::sheet`]) under a camera looking down on it. Live, the
//! dialog shows the sheet seen straight from above with the outline found on it, its width and
//! height, and the sliders take effect at once; "Erfassen" holds a still picture (the mean of a few,
//! against the camera's noise), on which holes are taken out (or back) with a click. "Übernehmen"
//! puts the outline into the drawing, in its true size: an ordinary closed outline, or — kept as a
//! plugin — a plugin shape that can be put into any drawing again and is never scaled.
//!
//! Finding the sheet and drawing it straight takes a while for every picture, so it is done on a
//! thread of its own ([`Worker`]); the window only ever takes the latest result. Tracing the
//! outline on it is quick, and done here whenever the picture or a slider changes.

use super::*;
use crate::app::tooltip::{Tip, WithTip};
use crate::camera::{CameraFeed, FeedState, Purpose};
use crate::theme::{ink, muted};
use cnc_vision::outline::{self, Outline, Settings};
use cnc_vision::view::{Finder, Missing};
use cnc_vision::{sheet, Gray, Mm};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// Pixels to a millimetre the sheet is drawn straight at: a quarter of a millimetre, finer than
/// any webcam sees the sheet from half a metre, so nothing of the picture is lost.
const PER_MM: f64 = 4.0;
/// How many pictures "Erfassen" takes the mean of.
const STILL_OF: usize = 5;
/// The size of the picture in the dialog (points).
const PREVIEW: Vec2 = Vec2::new(440.0, 560.0);
/// The width of the column of settings beside it.
const SIDE: f32 = 260.0;

/// What the worker made of one camera picture.
enum Seen {
    /// The sheet, drawn straight: the free area inside its frame of tags ([`sheet::inner`]).
    Sheet { flat: Arc<Gray>, tags: usize, mm_per_pixel: f64 },
    /// No sheet, and why; the camera's picture as it is.
    NoSheet(Missing),
}

/// The thread that finds the sheet in the camera's pictures and draws it straight.
struct Worker {
    pictures: Sender<Arc<egui::ColorImage>>,
    seen: Receiver<Seen>,
    /// A picture was sent and its result has not come yet.
    busy: bool,
}

impl Worker {
    fn start(ctx: egui::Context) -> Worker {
        let (pictures, inbox) = channel::<Arc<egui::ColorImage>>();
        let (outbox, seen) = channel();
        let _ = std::thread::Builder::new().name("scan".into()).spawn(move || {
            let mut finder: Option<Finder> = None;
            // ends when the dialog (the sender) is gone
            while let Ok(mut picture) = inbox.recv() {
                // only the latest counts
                while let Ok(newer) = inbox.try_recv() {
                    picture = newer;
                }
                let grey = gray_of(&picture);
                if finder.as_ref().is_none_or(|f| f.size() != (grey.width, grey.height)) {
                    finder = Some(Finder::new(grey.width, grey.height));
                }
                let Some(finder) = finder.as_mut() else { continue };
                let seen = match finder.find(&grey) {
                    Ok(view) => Seen::Sheet { flat: Arc::new(cnc_vision::view::rectify(&grey, &view, sheet::inner(), PER_MM)), tags: view.tags, mm_per_pixel: view.mm_per_pixel() },
                    Err(why) => Seen::NoSheet(why),
                };
                if outbox.send(seen).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Worker { pictures, seen, busy: false }
    }
}

/// A camera picture in grey (as the eye weighs the colours).
fn gray_of(picture: &egui::ColorImage) -> Gray {
    let pixels = picture.pixels.iter().map(|c| ((c.r() as u32 * 299 + c.g() as u32 * 587 + c.b() as u32 * 114) / 1000) as u8).collect();
    Gray { width: picture.size[0], height: picture.size[1], pixels }
}

/// A picture of the sheet drawn straight, with its number (a new picture, a new number).
#[derive(Clone)]
struct Shot {
    number: u64,
    gray: Arc<Gray>,
}

/// The open scan dialog.
pub(super) struct ScanDialog {
    cameras: Vec<String>,
    camera: u32,
    feed: CameraFeed,
    worker: Worker,
    /// The number of the last camera picture sent to the worker.
    sent: u64,
    /// The latest result: the sheet drawn straight, how many tags were seen, mm per camera pixel.
    flat: Option<(Shot, usize, f64)>,
    missing: Option<Missing>,
    /// "Erfassen": the pictures gathered so far, then the still (their mean).
    gathering: Option<Vec<Arc<Gray>>>,
    still: Option<Shot>,
    /// How many pictures of the sheet came so far: each gets the next number.
    shots: u64,
    settings: Settings,
    /// How far the outline is turned (degrees, clockwise as the sheet is seen).
    turn: f64,
    /// Points (sheet mm, the outline unturned) of the holes taken out: a hole with one of them
    /// in it is left out. Points, not hole numbers: a slider moved finds the holes anew.
    removed: Vec<Mm>,
    /// The outline traced, and what it was traced from (the picture and the settings).
    traced: Option<Outline>,
    traced_from: Option<(u64, Settings)>,
    as_plugin: bool,
    name: String,
    texture: Option<(egui::TextureHandle, u64)>,
    camera_texture: Option<(egui::TextureHandle, u64)>,
}

impl ScanDialog {
    fn new(ctx: &egui::Context) -> ScanDialog {
        ScanDialog {
            cameras: crate::camera::camera_names(),
            camera: 0,
            feed: CameraFeed::start(ctx.clone(), 0, Purpose::Scan),
            worker: Worker::start(ctx.clone()),
            sent: 0,
            flat: None,
            missing: None,
            gathering: None,
            still: None,
            shots: 0,
            settings: Settings::default(),
            turn: 0.0,
            removed: Vec::new(),
            traced: None,
            traced_from: None,
            as_plugin: false,
            name: String::new(),
            texture: None,
            camera_texture: None,
        }
    }

    /// The picture the outline is traced on: the still once taken, else the latest.
    fn picture(&self) -> Option<&Shot> {
        self.still.as_ref().or(self.flat.as_ref().map(|f| &f.0))
    }

    /// `gray` as the next picture.
    fn shot(&mut self, gray: Arc<Gray>) -> Shot {
        self.shots += 1;
        Shot { number: self.shots, gray }
    }

    /// Send the camera's newest picture to the worker, and take what it found.
    fn pump(&mut self) {
        while let Ok(seen) = self.worker.seen.try_recv() {
            self.worker.busy = false;
            match seen {
                Seen::Sheet { flat, tags, mm_per_pixel } => {
                    if let Some(g) = &mut self.gathering {
                        g.push(flat.clone());
                        if g.len() >= STILL_OF {
                            let still = Arc::new(mean(g));
                            self.gathering = None;
                            self.still = Some(self.shot(still));
                        }
                    }
                    let shot = self.shot(flat);
                    (self.flat, self.missing) = (Some((shot, tags, mm_per_pixel)), None);
                }
                Seen::NoSheet(why) => (self.flat, self.missing) = (None, Some(why)),
            }
        }
        if let FeedState::Live { picture, number } = self.feed.state() {
            if number != self.sent && !self.worker.busy && self.still.is_none() {
                self.sent = number;
                self.worker.busy = self.worker.pictures.send(picture).is_ok();
            }
        }
    }

    /// The outline as it is taken: traced anew when its picture or a slider changed, without the
    /// holes taken out.
    fn outline(&mut self) -> Option<Outline> {
        let picture = self.picture()?.clone();
        let from = (picture.number, self.settings);
        if self.traced_from != Some(from) {
            self.traced = outline::trace(&picture.gray, sheet::inner().0, PER_MM, &self.settings);
            self.traced_from = Some(from);
        }
        let mut o = self.traced.clone()?;
        o.holes.retain(|h| !self.removed.iter().any(|p| outline::contains(h, *p)));
        Some(o)
    }

    /// A click at `p` (sheet mm, the outline as shown, turned) on hole of the outline: out, or back
    /// in when it was out.
    fn click_hole(&mut self, p: Mm) {
        let Some(all) = self.traced.clone() else { return };
        let p = outline::turn(p, all.middle(), -self.turn);
        let Some(hole) = all.holes.iter().find(|h| outline::contains(h, p)) else { return };
        let before = self.removed.len();
        self.removed.retain(|r| !outline::contains(hole, *r));
        if self.removed.len() == before {
            self.removed.push(p);
        }
    }
}

/// The pixel-by-pixel mean of pictures of one size.
fn mean(pictures: &[Arc<Gray>]) -> Gray {
    let first = &pictures[0];
    let pixels = (0..first.pixels.len()).map(|i| (pictures.iter().map(|g| g.pixels.get(i).copied().unwrap_or(255) as u32).sum::<u32>() / pictures.len() as u32) as u8).collect();
    Gray { width: first.width, height: first.height, pixels }
}

/// The status line under the picture: the sheet found or what is missing.
fn status(scan: &ScanDialog, state: &FeedState) -> (String, bool) {
    match state {
        FeedState::Starting => (t!("Kamera startet …"), false),
        FeedState::Failed(trouble) => (trouble.why.clone(), false),
        FeedState::Live { .. } => match (&scan.flat, scan.missing) {
            (Some((_, tags, mm)), _) => (t!("Blatt erkannt: %{n} von %{all} Markern, ≈ %{mm} mm pro Pixel", n = tags, all = sheet::tags().len(), mm = format!("{mm:.2}")), true),
            (None, Some(Missing::OneSide)) => (t!("Das Blatt ist nur an einer Seite zu sehen – das ganze Blatt ins Bild bringen"), false),
            (None, Some(Missing::TooFewTags(_))) | (None, None) => (t!("Kein Kalibrierblatt im Bild – das ganze Blatt von oben ins Bild bringen"), false),
        },
    }
}

impl App {
    /// Open the scan dialog (the camera starts).
    pub(super) fn open_scan(&mut self, ctx: &egui::Context) {
        if self.scan.is_none() {
            self.scan = Some(ScanDialog::new(ctx));
        }
    }

    /// The scan dialog, while it is open.
    pub(super) fn scan_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(scan) = &mut self.scan else { return };
        scan.pump();
        let state = scan.feed.state();
        let (mut close, mut take, mut save_sheet) = (false, false, false);
        let can_save_plugins = self.plugin_window.can_save();
        let key = cnc_plugins::library::key_for(scan.name.trim(), &|_| false);
        let replaces = scan.as_plugin && !scan.name.trim().is_empty() && self.plugin_window.has(&key);
        dialogs::window("scan_dialog", ctx).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            if dialogs::header(ui, &t!("Werkzeug scannen")) {
                close = true;
            }
            ui.horizontal_top(|ui| {
                // the picture: the sheet drawn straight with the outline, or the camera's own
                let (rect, resp) = ui.allocate_exact_size(PREVIEW, Sense::click());
                ui.painter().rect_filled(rect, 4.0, crate::theme::field_bg());
                let outline = scan.outline().map(|o| o.turned(scan.turn));
                if let Some(picture) = scan.picture().cloned() {
                    // a new picture only: made into a texture once
                    let image = || egui::ColorImage::from_gray([picture.gray.width, picture.gray.height], &picture.gray.pixels);
                    match &mut scan.texture {
                        Some((tex, shown)) if *shown != picture.number => (tex.set(image(), egui::TextureOptions::LINEAR), *shown = picture.number).1,
                        Some(_) => {}
                        None => scan.texture = Some((ctx.load_texture("scan_sheet", image(), egui::TextureOptions::LINEAR), picture.number)),
                    }
                    let (lo, hi) = sheet::inner();
                    let k = (rect.width() / (hi[0] - lo[0]) as f32).min(rect.height() / (hi[1] - lo[1]) as f32);
                    let shown = Rect::from_center_size(rect.center(), Vec2::new((hi[0] - lo[0]) as f32 * k, (hi[1] - lo[1]) as f32 * k));
                    let to_screen = |p: Mm| Pos2::new(shown.left() + (p[0] - lo[0]) as f32 * k, shown.top() + (p[1] - lo[1]) as f32 * k);
                    if let Some((tex, _)) = &scan.texture {
                        ui.painter().image(tex.id(), shown, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    }
                    if let Some(o) = &outline {
                        paint_outline(ui.painter(), o, &to_screen, scan.traced.as_ref().map(|t| (t, scan.turn, &scan.removed)));
                    }
                    if resp.clicked() && scan.still.is_some() {
                        if let Some(at) = resp.interact_pointer_pos() {
                            scan.click_hole([lo[0] + ((at.x - shown.left()) / k) as f64, lo[1] + ((at.y - shown.top()) / k) as f64]);
                        }
                    }
                } else if let FeedState::Live { picture, number } = &state {
                    // no sheet yet: the camera's picture, so the person sees what it sees
                    match &mut scan.camera_texture {
                        Some((tex, shown)) if shown != number => (tex.set(picture.as_ref().clone(), egui::TextureOptions::LINEAR), *shown = *number).1,
                        Some(_) => {}
                        None => scan.camera_texture = Some((ctx.load_texture("scan_camera", picture.as_ref().clone(), egui::TextureOptions::LINEAR), *number)),
                    }
                    if let Some((tex, _)) = &scan.camera_texture {
                        let [w, h] = picture.size;
                        let k = (rect.width() / w as f32).min(rect.height() / h as f32);
                        let shown = Rect::from_center_size(rect.center(), Vec2::new(w as f32 * k, h as f32 * k));
                        ui.painter().image(tex.id(), shown, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    }
                }
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.set_width(SIDE);
                    let (text, ok) = status(scan, &state);
                    ui.label(egui::RichText::new(text).color(if ok { ink() } else { crate::theme::error() }));
                    if scan.cameras.len() > 1 {
                        crate::props::label(ui, &t!("Kamera"));
                        let mut chosen = scan.camera;
                        egui::ComboBox::from_id_salt("scan_camera").width(ui.available_width()).selected_text(scan.cameras.get(chosen as usize).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                            for (i, name) in scan.cameras.iter().enumerate() {
                                ui.selectable_value(&mut chosen, i as u32, name);
                            }
                        });
                        if chosen != scan.camera {
                            scan.camera = chosen;
                            scan.feed = CameraFeed::start(ctx.clone(), chosen, Purpose::Scan);
                            (scan.flat, scan.still, scan.gathering, scan.sent) = (None, None, None, 0);
                        }
                    }
                    let full = ui.available_width();
                    let slider = |ui: &mut egui::Ui, label: String, help: String, add: egui::Slider| {
                        crate::props::label(ui, &label).tip(&Tip::new(label.clone(), help.clone()));
                        ui.spacing_mut().slider_width = full - 70.0;
                        ui.add(add).tip(&Tip::new(label, help));
                    };
                    slider(ui, t!("Schwelle"), t!("Dunkler als dieser Wert ist Werkzeug, heller ist Papier. Höher nehmen, wenn helle Stellen des Werkzeugs fehlen; niedriger, wenn Schatten mitgenommen werden."), egui::Slider::new(&mut scan.settings.threshold, 0..=255));
                    slider(ui, t!("Minimale Fläche"), t!("Flächen und Löcher, die kleiner sind, werden übergangen: Krümel, Staub, Reste eines Schattens."), egui::Slider::new(&mut scan.settings.min_area, 0.0..=500.0).logarithmic(true).suffix(" mm²").max_decimals(0));
                    slider(ui, t!("Glättung"), t!("Wie stark der Rand geglättet wird: Zacken, die kürzer sind, verschwinden. Mehr Glättung, weniger Knoten."), egui::Slider::new(&mut scan.settings.smoothing, 0.0..=5.0).suffix(" mm").max_decimals(1));
                    slider(ui, t!("Drehung"), t!("Dreht den Umriss, falls das Werkzeug nicht ganz gerade lag."), egui::Slider::new(&mut scan.turn, -180.0..=180.0).suffix(" °").max_decimals(1));
                    ui.add_space(6.0);
                    match &outline {
                        Some(o) => {
                            let [w, h] = o.size();
                            ui.label(egui::RichText::new(t!("%{w} × %{h} mm, %{n} Knoten", w = format!("{w:.1}"), h = format!("{h:.1}"), n = o.points())).color(muted()));
                        }
                        None if scan.picture().is_some() => drop(ui.label(egui::RichText::new(t!("Kein Werkzeug erkannt")).color(muted()))),
                        None => {}
                    }
                    ui.add_space(8.0);
                    if scan.still.is_some() {
                        if ui.add_sized([full, 26.0], egui::Button::new(t!("Neu erfassen"))).tip(&Tip::new(t!("Neu erfassen"), t!("Zurück zum Live-Bild"))).clicked() {
                            (scan.still, scan.removed) = (None, Vec::new());
                        }
                        ui.label(egui::RichText::new(t!("Ein Klick auf ein Loch nimmt es heraus, ein zweiter holt es zurück.")).small().color(muted()));
                    } else {
                        let ready = scan.flat.is_some() && scan.gathering.is_none();
                        let text = if scan.gathering.is_some() { t!("Erfasse …") } else { t!("Erfassen") };
                        if ui.add_enabled(ready, egui::Button::new(text).min_size(Vec2::new(full, 26.0))).tip(&Tip::new(t!("Erfassen"), t!("Hält ein Standbild fest (das Mittel aus einigen Bildern, gegen das Rauschen der Kamera). Darauf lassen sich Löcher herausnehmen.")).when_disabled(t!("Erst das Kalibrierblatt ins Bild bringen"))).clicked() {
                            scan.gathering = Some(Vec::new());
                        }
                    }
                    ui.add_space(8.0);
                    let tip = Tip::new(t!("Als Plugin speichern"), t!("Der Umriss wird ein Plugin: Es steht danach in der Plugin-Liste für jede Zeichnung bereit und hat immer die Größe des Werkzeugs."));
                    let tip = if can_save_plugins { tip } else { tip.when_disabled(t!("Kein Plugin-Ordner")) };
                    ui.add_enabled(can_save_plugins, egui::Checkbox::new(&mut scan.as_plugin, t!("Als Plugin speichern"))).tip(&tip);
                    if scan.as_plugin {
                        crate::props::label(ui, &t!("Name"));
                        ui.add(egui::TextEdit::singleline(&mut scan.name).desired_width(f32::INFINITY).hint_text(t!("z. B. Maulschlüssel 13")));
                        if replaces {
                            ui.label(egui::RichText::new(t!("Ein Plugin dieses Namens gibt es schon – es wird ersetzt.")).small().color(crate::theme::error()));
                        }
                    }
                    ui.add_space(10.0);
                    let named = !scan.as_plugin || !scan.name.trim().is_empty();
                    let ready = scan.still.is_some() && outline.is_some() && named;
                    let why = if scan.still.is_none() { t!("Erst erfassen") } else if outline.is_none() { t!("Kein Werkzeug erkannt") } else { t!("Erst einen Namen für das Plugin eingeben") };
                    let label = if replaces { t!("Ersetzen und übernehmen") } else { t!("Übernehmen") };
                    if ui.add_enabled(ready, egui::Button::new(egui::RichText::new(label).strong()).min_size(Vec2::new(full, 28.0))).tip(&Tip::new(t!("Übernehmen"), t!("Legt den Umriss in Originalgröße in die Mitte der Zeichnung.")).when_disabled(why)).clicked() {
                        take = true;
                    }
                    ui.add_space(16.0);
                    ui.separator();
                    if ui.add_sized([full, 24.0], egui::Button::new(t!("Kalibrierblatt (A4) speichern …"))).tip(&Tip::new(t!("Kalibrierblatt"), t!("Das Blatt, auf das das Werkzeug gelegt wird. In Originalgröße (100 %) drucken und den 100-mm-Strich nachmessen. Die Kamera schaut aus 40–60 cm senkrecht von oben darauf."))).clicked() {
                        save_sheet = true;
                    }
                });
            });
        });
        if save_sheet {
            self.save_calibration_sheet();
        }
        if take {
            self.take_scan();
        } else if close {
            self.scan = None;
        }
    }

    /// Ask where, and write the calibration sheet there as a PDF.
    fn save_calibration_sheet(&mut self) {
        let dialog = rfd::FileDialog::new().set_file_name(format!("{}.pdf", t!("Kalibrierblatt"))).add_filter("PDF", &["pdf"]);
        self.ask_file(dialog, super::file_ask::Ask::Save, |app, path| {
            let words = sheet::Words { title: t!("CncCraft – Kalibrierblatt"), print: t!("In Originalgröße (100 %) drucken, nicht „An Seite anpassen“"), bar: t!("100 mm – nachmessen"), middle: t!("Werkzeug mittig hinlegen") };
            app.status = match crate::safefile::write(&path, &sheet::pdf(&words)) {
                Ok(()) => t!("Kalibrierblatt gespeichert: %{file}", file = path.display()),
                Err(e) => t!("Kalibrierblatt nicht gespeichert: %{e}", e = e),
            };
        });
    }

    /// Put the scanned outline into the middle of the drawing (as a plugin shape, when it is kept
    /// as a plugin), selected, as one undo step; the dialog closes.
    fn take_scan(&mut self) {
        let Some(scan) = &mut self.scan else { return };
        let Some(drawing) = scan.outline().map(|o| o.turned(scan.turn).for_drawing()) else { return };
        let (as_plugin, name) = (scan.as_plugin, scan.name.trim().to_string());
        let view = self.in_view().unwrap_or(([0.0, 0.0], [self.doc.job.width, self.doc.job.height]));
        let at = [(view.0[0] + view.1[0]) / 2.0, (view.0[1] + view.1[1]) / 2.0];
        let before = self.snapshot();
        let id = if as_plugin {
            let key = cnc_plugins::library::key_for(&name, &|_| false);
            let [w, h] = drawing.size();
            let help = t!("Gescanntes Werkzeug, %{w} × %{h} mm", w = format!("{w:.1}"), h = format!("{h:.1}"));
            if let Err(e) = self.plugin_window.put(&key, &cnc_vision::plugin::source(&name, &help, &drawing)) {
                self.status = t!("Plugin nicht gespeichert: %{e}", e = e);
                return;
            }
            self.plugins_changed(std::slice::from_ref(&key));
            match self.doc.add_generated(&key, cnc_plugins::Values::new(), at) {
                Ok(id) => id,
                Err(problem) => {
                    self.status = problem.message;
                    return;
                }
            }
        } else {
            let ring = |r: &[Mm]| shape_edit::Path::new(r.iter().map(|p| [p[0] + at[0], p[1] + at[1]]).collect(), true);
            let shape = if drawing.holes.is_empty() {
                Shape::Path(ring(&drawing.outer))
            } else {
                Shape::Compound(shape_edit::Compound::new(std::iter::once(&drawing.outer).chain(&drawing.holes).map(|r| ring(r)).collect()))
            };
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
        self.status = if as_plugin { t!("Werkzeug „%{name}“ gescannt und als Plugin gespeichert", name = name) } else { t!("Werkzeug gescannt") };
        self.scan = None;
        self.recompute_all();
    }
}

/// The outline over the picture, turned as it will be taken; the holes taken out dashed; its box
/// with its width and height.
fn paint_outline(painter: &egui::Painter, o: &Outline, to_screen: &dyn Fn(Mm) -> Pos2, all: Option<(&Outline, f64, &Vec<Mm>)>) {
    let line = Stroke::new(2.0_f32, ACCENT);
    let ring = |r: &[Mm]| r.iter().map(|p| to_screen(*p)).collect::<Vec<_>>();
    painter.add(egui::Shape::closed_line(ring(&o.outer), line));
    for h in &o.holes {
        painter.add(egui::Shape::closed_line(ring(h), line));
    }
    // the holes taken out: dashed, where they would be
    if let Some((all, turn, removed)) = all {
        let c = all.middle();
        for h in all.holes.iter().filter(|h| removed.iter().any(|p| outline::contains(h, *p))) {
            let mut pts: Vec<Pos2> = h.iter().map(|p| to_screen(outline::turn(*p, c, turn))).collect();
            pts.extend(pts.first().copied());
            painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0_f32, crate::theme::muted()), 4.0, 3.0));
        }
    }
    // the box and its sizes
    let (lo, hi) = o.bounds();
    let [w, h] = o.size();
    let (a, b) = (to_screen(lo), to_screen(hi));
    let measure = Stroke::new(1.0_f32, crate::theme::error());
    painter.rect_stroke(Rect::from_two_pos(a, b), 0.0, measure);
    let font = egui::FontId::proportional(13.0);
    let tag = |at: Pos2, align: egui::Align2, text: String| {
        let galley = painter.layout_no_wrap(text, font.clone(), Color32::WHITE);
        let r = align.anchor_size(at, galley.size());
        painter.rect_filled(r.expand(3.0), 3.0, Color32::from_black_alpha(170));
        painter.galley(r.min, galley, Color32::WHITE);
    };
    tag(Pos2::new((a.x + b.x) / 2.0, a.y.min(b.y) - 6.0), egui::Align2::CENTER_BOTTOM, format!("{w:.1} mm"));
    tag(Pos2::new(a.x.max(b.x) + 6.0, (a.y + b.y) / 2.0), egui::Align2::LEFT_CENTER, format!("{h:.1} mm"));
}
