//! The scan window: its own OS window (as the script window), so it can be moved beside the
//! drawing and made large; the camera picture grows with it. Where the system has no separate
//! windows, a movable window inside the main one.
//!
//! It goes in three steps ([`Step`]): what it does, getting the sheet and the camera ready, and
//! the scan itself. The camera starts only for the scan (and so the system's question whether the
//! program may use it comes only then).

use super::{illustration, preview};
use super::worker::{Seen, Worker, PER_MM};
use crate::app::tooltip::{Tip, WithTip};
use crate::camera::{CameraFeed, FeedState, Purpose};
use crate::theme::{ink, muted};
use cnc_vision::outline::{self, Outline, Settings};
use cnc_vision::view::Missing;
use cnc_vision::{sheet, Gray, Mm};
use egui::{Color32, Pos2, Rect, Sense, Vec2};
use std::sync::Arc;

/// How many pictures "Erfassen" takes the mean of.
const STILL_OF: usize = 5;
/// The width of the column of settings beside the picture.
const SIDE: f32 = 260.0;

/// What the person asked for in the window this frame.
pub enum Asked {
    Nothing,
    Close,
    /// Write the calibration sheet somewhere.
    SaveSheet,
    /// Put the outline into the drawing.
    Take(Taken),
}

/// The outline to be put into the drawing.
pub struct Taken {
    /// As it is to be in the drawing ([`Outline::for_drawing`]): turned, without the holes taken out.
    pub drawing: Outline,
    /// To be kept as a plugin: its name and key.
    pub plugin: Option<(String, String)>,
}

/// The step the window is at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// What it does, in a few words.
    Intro,
    /// The sheet printed, the camera placed.
    Ready,
    /// The camera's picture, the outline, taking it.
    Scan,
}

/// A picture of the sheet drawn straight, with its number (a new picture, a new number).
#[derive(Clone)]
struct Shot {
    number: u64,
    gray: Arc<Gray>,
}

/// The open scan window.
pub struct ScanWindow {
    step: Step,
    cameras: Vec<String>,
    camera: u32,
    /// The camera, from the scan step on.
    feed: Option<CameraFeed>,
    worker: Worker,
    /// The number of the last camera picture handed to the worker.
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
    /// The outline traced, and what it was traced from (the picture's number and the settings).
    traced: Option<Outline>,
    traced_from: Option<(u64, Settings)>,
    as_plugin: bool,
    name: String,
    texture: Option<(egui::TextureHandle, u64)>,
    camera_texture: Option<(egui::TextureHandle, u64)>,
}

impl ScanWindow {
    /// Open the window, at its first step.
    pub fn new(ctx: &egui::Context) -> ScanWindow {
        ScanWindow {
            step: Step::Intro,
            cameras: Vec::new(),
            camera: 0,
            feed: None,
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

    /// The window, for one frame. `can_save_plugins` says whether there is a plugin folder,
    /// `has_plugin` whether a plugin of a key is in it.
    pub fn show(&mut self, ctx: &egui::Context, can_save_plugins: bool, has_plugin: &dyn Fn(&str) -> bool) -> Asked {
        self.pump();
        let title = t!("Kontur scannen");
        let builder = egui::ViewportBuilder::default().with_title(&title).with_inner_size([800.0, 660.0]).with_min_inner_size([620.0, 480.0]);
        let mut asked = Asked::Nothing;
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("scan_window"), builder, |ctx, class| {
            let frame = egui::Frame::central_panel(&ctx.style()).fill(crate::theme::panel());
            if class == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new(&title).id(egui::Id::new("scan_window_embedded")).open(&mut open).resizable(true).default_size([780.0, 620.0]).frame(frame).show(ctx, |ui| asked = self.body(ui, can_save_plugins, has_plugin));
                if !open {
                    asked = Asked::Close;
                }
            } else {
                egui::CentralPanel::default().frame(frame).show(ctx, |ui| asked = self.body(ui, can_save_plugins, has_plugin));
                if ctx.input(|i| i.viewport().close_requested()) {
                    asked = Asked::Close;
                }
            }
        });
        asked
    }

    /// What the camera is doing (starting, while there is none yet).
    fn feed_state(&self) -> FeedState {
        self.feed.as_ref().map_or(FeedState::Starting, CameraFeed::state)
    }

    /// On to the scan: the camera starts.
    fn start_scan(&mut self, ctx: &egui::Context) {
        self.step = Step::Scan;
        if self.feed.is_none() {
            self.cameras = crate::camera::camera_names();
            self.feed = Some(CameraFeed::start(ctx.clone(), self.camera, Purpose::Scan));
        }
    }

    /// The picture of the sheet the outline is traced on: the still once taken, else the latest.
    fn picture(&self) -> Option<&Shot> {
        self.still.as_ref().or(self.flat.as_ref().map(|f| &f.0))
    }

    /// `gray` as the next picture.
    fn shot(&mut self, gray: Arc<Gray>) -> Shot {
        self.shots += 1;
        Shot { number: self.shots, gray }
    }

    /// Hand the camera's newest picture to the worker, and take what it found.
    fn pump(&mut self) {
        for seen in self.worker.results() {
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
        if let FeedState::Live { picture, number } = self.feed_state() {
            if number != self.sent && self.still.is_none() && self.worker.offer(picture) {
                self.sent = number;
            }
        }
    }

    /// The outline as it is taken, unturned: traced anew when its picture or a slider changed,
    /// without the holes taken out.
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

    /// A click at `p` (sheet mm, the outline as shown, turned) on a hole: out, or back in when it was out.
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

    /// The plugin's key for the name typed.
    fn key(&self) -> String {
        cnc_plugins::library::key_for(self.name.trim(), &|_| false)
    }

    /// The window's contents, as its step has it.
    fn body(&mut self, ui: &mut egui::Ui, can_save_plugins: bool, has_plugin: &dyn Fn(&str) -> bool) -> Asked {
        match self.step {
            Step::Intro => {
                self.intro_ui(ui);
                Asked::Nothing
            }
            Step::Ready => self.ready_ui(ui),
            Step::Scan => self.scan_ui(ui, can_save_plugins, has_plugin),
        }
    }

    /// Step 1: what it does, big and short.
    fn intro_ui(&mut self, ui: &mut egui::Ui) {
        page(ui, |ui| {
            ui.label(egui::RichText::new(t!("Vom Gegenstand zur Kontur")).size(28.0).strong().color(ink()));
            ui.add_space(10.0);
            ui.label(egui::RichText::new(t!("Leg einen Gegenstand auf das Blatt, die Kamera erkennt seinen Umriss – in Originalgröße, bereit zum Fräsen.")).size(16.0).color(muted()));
            ui.add_space(24.0);
            for (n, title, text) in [
                (1, t!("Blatt drucken"), t!("Ein A4-Blatt mit Markern, aus dem Programm.")),
                (2, t!("Gegenstand auflegen"), t!("Die Kamera schaut von oben darauf.")),
                (3, t!("Umriss übernehmen"), t!("Ein Klick, und er liegt in der Zeichnung.")),
            ] {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 16.0, crate::theme::ACCENT);
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, n.to_string(), egui::FontId::proportional(17.0), crate::theme::INK);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(title).size(16.0).strong().color(ink()));
                        ui.label(egui::RichText::new(text).color(muted()));
                    });
                });
                ui.add_space(12.0);
            }
            ui.add_space(16.0);
            if ui.add(egui::Button::new(egui::RichText::new(t!("Los geht’s")).size(16.0).strong()).min_size(Vec2::new(200.0, 36.0))).clicked() {
                self.step = Step::Ready;
            }
        });
    }

    /// Step 2: the sheet printed and the camera placed, with a drawing of how.
    fn ready_ui(&mut self, ui: &mut egui::Ui) -> Asked {
        let mut asked = Asked::Nothing;
        ui.horizontal_top(|ui| {
            let room = Vec2::new((ui.available_width() * 0.5).max(260.0), ui.available_height().max(300.0));
            ui.vertical(|ui| {
                ui.set_width(room.x);
                ui.label(egui::RichText::new(t!("Blatt und Kamera bereitlegen")).size(22.0).strong().color(ink()));
                ui.add_space(14.0);
                let point = |ui: &mut egui::Ui, title: String, text: String| {
                    ui.label(egui::RichText::new(title).size(15.0).strong().color(ink()));
                    ui.label(egui::RichText::new(text).color(muted()));
                    ui.add_space(12.0);
                };
                point(ui, t!("Kalibrierblatt drucken"), t!("In Originalgröße (100 %), nicht „An Seite anpassen“. Den 100-mm-Strich nachmessen."));
                if ui.add(egui::Button::new(t!("Kalibrierblatt (A4) speichern …")).min_size(Vec2::new(240.0, 28.0))).tip(&Tip::new(t!("Kalibrierblatt"), t!("Das Blatt als PDF speichern, um es zu drucken."))).clicked() {
                    asked = Asked::SaveSheet;
                }
                ui.add_space(16.0);
                point(ui, t!("Kamera von oben"), t!("40–60 cm über dem Tisch, senkrecht nach unten. Das ganze Blatt muss im Bild sein."));
                point(ui, t!("Gegenstand in die Mitte"), t!("Auf das hellgraue Kreuz legen. Die Marker am Rand bleiben frei."));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(t!("Zurück")).min_size(Vec2::new(100.0, 32.0))).clicked() {
                        self.step = Step::Intro;
                    }
                    if ui.add(egui::Button::new(egui::RichText::new(t!("Kamera starten")).strong()).min_size(Vec2::new(160.0, 32.0))).clicked() {
                        self.start_scan(ui.ctx());
                    }
                });
            });
            ui.add_space(16.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), room.y), Sense::hover());
            illustration::paint(ui.painter(), rect);
        });
        asked
    }

    /// Step 3: the picture, and the settings beside it.
    fn scan_ui(&mut self, ui: &mut egui::Ui, can_save_plugins: bool, has_plugin: &dyn Fn(&str) -> bool) -> Asked {
        let mut asked = Asked::Nothing;
        let state = self.feed_state();
        let outline = self.outline().map(|o| o.turned(self.turn));
        ui.horizontal_top(|ui| {
            let room = Vec2::new((ui.available_width() - SIDE - 14.0).max(200.0), ui.available_height().max(200.0));
            let (rect, resp) = ui.allocate_exact_size(room, Sense::click());
            self.picture_ui(ui, rect, &resp, &state, outline.as_ref());
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.set_width(SIDE);
                asked = self.settings_ui(ui, &state, outline.as_ref(), can_save_plugins, has_plugin);
            });
        });
        asked
    }

    /// The picture: the sheet drawn straight with the outline (a click there takes a hole out on
    /// the still), or, without a sheet, the camera's own, so the person sees what it sees.
    fn picture_ui(&mut self, ui: &egui::Ui, rect: Rect, resp: &egui::Response, state: &FeedState, outline: Option<&Outline>) {
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(rect, 4.0, crate::theme::field_bg());
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        if let Some(picture) = self.picture().cloned() {
            let tex = preview::texture(&ctx, &mut self.texture, "scan_sheet", picture.number, || egui::ColorImage::from_gray([picture.gray.width, picture.gray.height], &picture.gray.pixels));
            let (lo, hi) = sheet::inner();
            let (shown, k) = preview::fit(rect, [(hi[0] - lo[0]) as f32, (hi[1] - lo[1]) as f32]);
            ui.painter().image(tex, shown, whole, Color32::WHITE);
            let to_screen = |p: Mm| Pos2::new(shown.left() + (p[0] - lo[0]) as f32 * k, shown.top() + (p[1] - lo[1]) as f32 * k);
            if let Some(o) = outline {
                preview::paint_outline(ui.painter(), o, &to_screen, self.traced.as_ref().map(|t| (t, self.turn, self.removed.as_slice())));
            }
            if resp.clicked() && self.still.is_some() {
                if let Some(at) = resp.interact_pointer_pos() {
                    self.click_hole([lo[0] + ((at.x - shown.left()) / k) as f64, lo[1] + ((at.y - shown.top()) / k) as f64]);
                }
            }
        } else if let FeedState::Live { picture, number } = state {
            let tex = preview::texture(&ctx, &mut self.camera_texture, "scan_camera", *number, || picture.as_ref().clone());
            let (shown, _) = preview::fit(rect, [picture.size[0] as f32, picture.size[1] as f32]);
            ui.painter().image(tex, shown, whole, Color32::WHITE);
        }
    }

    /// The column beside the picture: what the camera sees, the sliders, capturing and taking.
    fn settings_ui(&mut self, ui: &mut egui::Ui, state: &FeedState, outline: Option<&Outline>, can_save_plugins: bool, has_plugin: &dyn Fn(&str) -> bool) -> Asked {
        let mut asked = Asked::Nothing;
        let (text, ok) = status(self, state);
        ui.label(egui::RichText::new(text).color(if ok { ink() } else { crate::theme::error() }));
        if self.cameras.len() > 1 {
            crate::props::label(ui, &t!("Kamera"));
            let mut chosen = self.camera;
            egui::ComboBox::from_id_salt("scan_camera").width(ui.available_width()).selected_text(self.cameras.get(chosen as usize).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                for (i, name) in self.cameras.iter().enumerate() {
                    ui.selectable_value(&mut chosen, i as u32, name);
                }
            });
            if chosen != self.camera {
                self.camera = chosen;
                self.feed = Some(CameraFeed::start(ui.ctx().clone(), chosen, Purpose::Scan));
                (self.flat, self.still, self.gathering, self.sent) = (None, None, None, 0);
            }
        }
        let full = ui.available_width();
        let slider = |ui: &mut egui::Ui, label: String, help: String, add: egui::Slider| {
            crate::props::label(ui, &label).tip(&Tip::new(label.clone(), help.clone()));
            ui.spacing_mut().slider_width = full - 70.0;
            ui.add(add).tip(&Tip::new(label, help));
        };
        slider(ui, t!("Schwelle"), t!("Dunkler als dieser Wert ist Gegenstand, heller ist Papier. Höher nehmen, wenn helle Stellen des Gegenstands fehlen; niedriger, wenn Schatten mitgenommen werden."), egui::Slider::new(&mut self.settings.threshold, 0..=255));
        slider(ui, t!("Minimale Fläche"), t!("Flächen und Löcher, die kleiner sind, werden übergangen: Krümel, Staub, Reste eines Schattens."), egui::Slider::new(&mut self.settings.min_area, 0.0..=500.0).logarithmic(true).suffix(" mm²").max_decimals(0));
        slider(ui, t!("Glättung"), t!("Wie stark der Rand geglättet wird: Zacken, die kürzer sind, verschwinden. Mehr Glättung, weniger Knoten."), egui::Slider::new(&mut self.settings.smoothing, 0.0..=5.0).suffix(" mm").max_decimals(1));
        slider(ui, t!("Drehung"), t!("Dreht den Umriss, falls der Gegenstand nicht ganz gerade lag."), egui::Slider::new(&mut self.turn, -180.0..=180.0).suffix(" °").max_decimals(1));
        ui.add_space(6.0);
        match outline {
            Some(o) => {
                let [w, h] = o.size();
                ui.label(egui::RichText::new(t!("%{w} × %{h} mm, %{n} Knoten", w = format!("{w:.1}"), h = format!("{h:.1}"), n = o.points())).color(muted()));
            }
            None if self.picture().is_some() => drop(ui.label(egui::RichText::new(t!("Kein Gegenstand erkannt")).color(muted()))),
            None => {}
        }
        ui.add_space(8.0);
        if self.still.is_some() {
            if ui.add_sized([full, 26.0], egui::Button::new(t!("Neu erfassen"))).tip(&Tip::new(t!("Neu erfassen"), t!("Zurück zum Live-Bild"))).clicked() {
                (self.still, self.removed) = (None, Vec::new());
            }
            ui.label(egui::RichText::new(t!("Ein Klick auf ein Loch nimmt es heraus, ein zweiter holt es zurück.")).small().color(muted()));
        } else {
            let ready = self.flat.is_some() && self.gathering.is_none();
            let text = if self.gathering.is_some() { t!("Erfasse …") } else { t!("Erfassen") };
            let tip = Tip::new(t!("Erfassen"), t!("Hält ein Standbild fest (das Mittel aus einigen Bildern, gegen das Rauschen der Kamera). Darauf lassen sich Löcher herausnehmen.")).when_disabled(t!("Erst das Kalibrierblatt ins Bild bringen"));
            if ui.add_enabled(ready, egui::Button::new(text).min_size(Vec2::new(full, 26.0))).tip(&tip).clicked() {
                self.gathering = Some(Vec::new());
            }
        }
        ui.add_space(8.0);
        let tip = Tip::new(t!("Als Plugin speichern"), t!("Der Umriss wird ein Plugin: Es steht danach in der Plugin-Liste für jede Zeichnung bereit und hat immer die Größe des Gegenstands."));
        let tip = if can_save_plugins { tip } else { tip.when_disabled(t!("Kein Plugin-Ordner")) };
        ui.add_enabled(can_save_plugins, egui::Checkbox::new(&mut self.as_plugin, t!("Als Plugin speichern"))).tip(&tip);
        let named = !self.name.trim().is_empty();
        let replaces = self.as_plugin && named && has_plugin(&self.key());
        if self.as_plugin {
            crate::props::label(ui, &t!("Name"));
            ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY).hint_text(t!("z. B. Maulschlüssel 13")));
            if replaces {
                ui.label(egui::RichText::new(t!("Ein Plugin dieses Namens gibt es schon – es wird ersetzt.")).small().color(crate::theme::error()));
            }
        }
        ui.add_space(10.0);
        let ready = self.still.is_some() && outline.is_some() && (!self.as_plugin || named);
        let why = if self.still.is_none() { t!("Erst erfassen") } else if outline.is_none() { t!("Kein Gegenstand erkannt") } else { t!("Erst einen Namen für das Plugin eingeben") };
        let label = if replaces { t!("Ersetzen und übernehmen") } else { t!("Übernehmen") };
        let tip = Tip::new(t!("Übernehmen"), t!("Legt den Umriss in Originalgröße in die Mitte der Zeichnung.")).when_disabled(why);
        if ui.add_enabled(ready, egui::Button::new(egui::RichText::new(label).strong()).min_size(Vec2::new(full, 28.0))).tip(&tip).clicked() {
            if let Some(o) = outline {
                let plugin = self.as_plugin.then(|| (self.name.trim().to_string(), self.key()));
                asked = Asked::Take(Taken { drawing: o.for_drawing(), plugin });
            }
        }
        ui.add_space(16.0);
        if ui.add_sized([full, 24.0], egui::Button::new(t!("Zurück zur Vorbereitung"))).clicked() {
            self.step = Step::Ready;
        }
        asked
    }
}

/// A page of the window with a few words: in the middle, not wider than reads well.
fn page(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width().min(520.0);
    ui.add_space((ui.available_height() * 0.12).min(60.0));
    ui.horizontal(|ui| {
        ui.add_space((ui.available_width() - width) / 2.0);
        ui.vertical(|ui| {
            ui.set_width(width);
            add(ui);
        });
    });
}

/// The pixel-by-pixel mean of pictures of one size.
fn mean(pictures: &[Arc<Gray>]) -> Gray {
    let first = &pictures[0];
    let pixels = (0..first.pixels.len()).map(|i| (pictures.iter().map(|g| g.pixels.get(i).copied().unwrap_or(255) as u32).sum::<u32>() / pictures.len() as u32) as u8).collect();
    Gray { width: first.width, height: first.height, pixels }
}

/// The status line: the sheet found, or what is missing; and whether all is well.
fn status(scan: &ScanWindow, state: &FeedState) -> (String, bool) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_still_is_the_mean_of_the_pictures_against_the_cameras_noise() {
        let g = |v: u8| Arc::new(Gray { width: 2, height: 1, pixels: vec![v, 255 - v] });
        let m = mean(&[g(10), g(20), g(30)]);
        assert_eq!(m.pixels, vec![20, 235]);
    }
}
