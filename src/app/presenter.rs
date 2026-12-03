//! The presenter's aids for recording a script with a spoken commentary.
//!
//! While a script plays, the script window turns into a **teleprompter**: it shows, large and easy
//! to read, the text the presenter is to speak (`teleprompt text="…"`), and whether the script is
//! running or waits for them. The script window is an OS window of its own, so none of this is in the
//! recording — only the main window is recorded.
//!
//! `wait key=…` holds the script until the presenter presses Enter or Space, clicks the left or right
//! mouse button, or clicks the "Weiter" button the teleprompter shows (`key=button`); they can go on
//! speaking meanwhile. A key or mouse click counts in the teleprompter and in the main window, and is
//! swallowed there: it releases the script and does nothing else (a click does not reach the
//! drawing). The teleprompter's "Skript abbrechen" ends the script at any time, a wait included.
//!
//! When a script starts, the main window and the teleprompter are put side by side on the screen.
//!
//! `avatar show=<corner> [camera=<n>]` puts the presenter's camera picture, round, into a corner of
//! the main window — so it is in the recording, and they see themself the whole time. Calling it again
//! moves it (the camera keeps running; only another `camera` opens that one instead). `avatar hide`
//! takes it away; the recording goes on. When a script that showed it ends, it goes too (the camera
//! is not left running).

use super::App;
use crate::camera::{CameraFeed, FeedState};
use crate::theme::{ACCENT, INK};
use crate::app::tooltip::{Tip, WithTip};

/// The corner of the main window the avatar sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    BottomRight,
    BottomLeft,
    TopLeft,
    TopRight,
}

impl Corner {
    /// The names a script uses (`avatar show=…`).
    pub const NAMES: [&'static str; 4] = ["bottom_right", "bottom_left", "top_left", "top_right"];

    pub fn parse(name: &str) -> Option<Corner> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "bottom_right" => Corner::BottomRight,
            "bottom_left" => Corner::BottomLeft,
            "top_left" => Corner::TopLeft,
            "top_right" => Corner::TopRight,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Corner::BottomRight => "bottom_right",
            Corner::BottomLeft => "bottom_left",
            Corner::TopLeft => "top_left",
            Corner::TopRight => "top_right",
        }
    }

    /// Where a circle `size` across sits in this corner of `screen`, `margin` in from its edges.
    pub fn place(self, screen: egui::Rect, size: f32, margin: f32) -> egui::Rect {
        let x = match self {
            Corner::BottomLeft | Corner::TopLeft => screen.left() + margin,
            Corner::BottomRight | Corner::TopRight => screen.right() - margin - size,
        };
        let y = match self {
            Corner::TopLeft | Corner::TopRight => screen.top() + margin,
            Corner::BottomLeft | Corner::BottomRight => screen.bottom() - margin - size,
        };
        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(size, size))
    }
}

/// How wide the avatar is drawn, in points: the set `diameter` if there is one, else the share of the
/// window height kept between the two sizes. Shared by the window overlay and the screen recording so
/// both put the avatar at the same size.
pub(super) fn avatar_size(diameter: Option<f32>, height: f32) -> f32 {
    diameter.map(|d| d.max(1.0)).unwrap_or_else(|| (height * AVATAR_SHARE).clamp(AVATAR_MIN, AVATAR_MAX))
}

/// Where the avatar circle sits inside `within` (points): its size from [`avatar_size`], in the
/// corner, the usual margin in from the edges. `within` is the window's content for the overlay, or
/// the window's on-screen rectangle for the screen recording.
pub(super) fn avatar_place(corner: Corner, within: egui::Rect, diameter: Option<f32>) -> egui::Rect {
    corner.place(within, avatar_size(diameter, within.height()), AVATAR_MARGIN)
}

/// The presenter's camera picture in a corner of the main window. Showing the avatar always also
/// opens the microphone: the voice belongs with the face, and a recording made while the avatar is up
/// carries that sound, lip-synced to the picture.
pub(super) struct Avatar {
    pub corner: Corner,
    /// Which camera (0 is the first).
    pub camera: u32,
    /// How wide the picture is drawn, in points; `None` for the size worked out from the window.
    pub diameter: Option<f32>,
    feed: CameraFeed,
    /// The microphone, running alongside the camera (its captured sound is shared with a recording,
    /// which writes it). `None` only when the microphone could not be opened — the avatar still
    /// shows, the note says so.
    mic: Option<crate::recording::Microphone>,
    /// The picture on the graphics card, and the number of the camera picture it holds.
    texture: Option<(egui::TextureHandle, u64)>,
}

impl Avatar {
    /// How the camera (and microphone) are doing, in a word for the `window` report: "starting",
    /// "live" or the reason it failed.
    pub fn status(&self) -> String {
        match self.feed.state() {
            FeedState::Starting => "starting".into(),
            FeedState::Live { .. } => "live".into(),
            FeedState::Failed(trouble) => format!("failed: {}", trouble.why),
        }
    }

    /// The captured sound, for a recording to write (lip-synced to this avatar's picture).
    pub fn microphone(&self) -> Option<std::sync::Arc<crate::recording::MicShared>> {
        self.mic.as_ref().map(|m| m.shared())
    }

    /// A microphone problem to show the presenter (its sound won't be in a recording), if any.
    pub fn sound_trouble(&self) -> Option<String> {
        self.mic.as_ref().and_then(|m| m.error())
    }
}

/// The input that lets a waiting script go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Continue {
    Enter,
    Space,
    MouseLeft,
    MouseRight,
    /// The "Weiter" button the teleprompter shows.
    Button,
}

impl Continue {
    /// The names a script uses (`wait key=…`), as documented.
    pub const NAMES: [&'static str; 5] = ["enter", "space", "maus_left", "maus_right", "button"];

    /// The input named `name`: one of [`Self::NAMES`], or `mouse_left` / `mouse_right`.
    pub fn parse(name: &str) -> Option<Continue> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "enter" | "return" => Continue::Enter,
            "space" => Continue::Space,
            "maus_left" | "mouse_left" => Continue::MouseLeft,
            "maus_right" | "mouse_right" => Continue::MouseRight,
            "button" => Continue::Button,
            _ => return None,
        })
    }

    /// The script's name for it.
    pub fn name(self) -> &'static str {
        match self {
            Continue::Enter => "enter",
            Continue::Space => "space",
            Continue::MouseLeft => "maus_left",
            Continue::MouseRight => "maus_right",
            Continue::Button => "button",
        }
    }

    /// How the presenter is told what to press.
    pub fn label(self) -> String {
        match self {
            Continue::Enter => t!("die Eingabetaste"),
            Continue::Space => t!("die Leertaste"),
            Continue::MouseLeft => t!("einen Klick mit der linken Maustaste"),
            Continue::MouseRight => t!("einen Klick mit der rechten Maustaste"),
            Continue::Button => t!("einen Klick auf „Weiter“"),
        }
    }

    /// Whether `event` is this input being given (a key or button going down, nothing held with it).
    fn given_by(self, event: &egui::Event) -> bool {
        match (self, event) {
            (Continue::Enter, egui::Event::Key { key: egui::Key::Enter, pressed: true, repeat: false, modifiers, .. }) => modifiers.is_none(),
            (Continue::Space, egui::Event::Key { key: egui::Key::Space, pressed: true, repeat: false, modifiers, .. }) => modifiers.is_none(),
            (Continue::MouseLeft, egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, .. }) => true,
            (Continue::MouseRight, egui::Event::PointerButton { button: egui::PointerButton::Secondary, pressed: true, .. }) => true,
            _ => false,
        }
    }

    /// Whether `event` belongs to this input and must not reach the app while it is awaited: the
    /// key's press and release (and the text a space types), the button's press and release.
    fn part_of(self, event: &egui::Event) -> bool {
        match (self, event) {
            (Continue::Enter, egui::Event::Key { key: egui::Key::Enter, .. }) => true,
            (Continue::Space, egui::Event::Key { key: egui::Key::Space, .. }) => true,
            (Continue::Space, egui::Event::Text(t)) => t == " ",
            (Continue::MouseLeft, egui::Event::PointerButton { button: egui::PointerButton::Primary, .. }) => true,
            (Continue::MouseRight, egui::Event::PointerButton { button: egui::PointerButton::Secondary, .. }) => true,
            _ => false,
        }
    }
}

/// What the presenter sees and the script waits for.
#[derive(Default)]
pub(super) struct Presenter {
    /// The text to speak now, until the next `teleprompt`.
    pub prompt: Option<String>,
    /// Every `teleprompt` text of the running script, in order: the one shown now and the ones still
    /// to come. The coming ones are shown faint under the current one, so the presenter can prepare
    /// what to say next. Empty for an agent driving the app without a script.
    upcoming: Vec<String>,
    /// How far into `upcoming` the current prompt is: the texts after it are the coming ones.
    at: usize,
    /// The script waits for this input from the presenter.
    pub waiting: Option<Continue>,
    /// A new `teleprompt` text held back until the presenter clicks "Weiter": the one showing now
    /// stays up (so they finish speaking it) while the script waits; then this becomes the text.
    pending: Option<String>,
    /// Put the main window and the teleprompter side by side on the next frame.
    dock: bool,
    /// The size (points) the main window was just asked to take: the windows are lined up once it
    /// has it (or after [`DOCK_PATIENCE`] frames), not with the size it had before.
    dock_size: Option<egui::Vec2>,
    /// Frames left to wait for that size.
    dock_wait: u32,
    /// A button release still to swallow: the press released the script, its release must not
    /// reach the drawing either.
    swallow_release: Option<Continue>,
    /// A script started from the script window is playing: when it ends, its text and wait go.
    in_run: bool,
    /// The presenter's own hand drives the main window (the script waits for them); see
    /// [`App::route_input`].
    pub hand: bool,
    /// The presenter's camera picture, while shown.
    pub avatar: Option<Avatar>,
}

impl Presenter {
    /// The script ended (any way): nothing is awaited and no text is shown any more, and the camera
    /// is let go.
    fn end_run(&mut self) {
        self.avatar = None;
        self.prompt = None;
        self.waiting = None;
        self.pending = None;
        self.upcoming.clear();
        self.at = 0;
        self.dock = false;
        self.dock_size = None;
    }

    /// A `teleprompt` line (an empty text takes the teleprompter off). The FIRST text of a run shows
    /// at once; every later one is an **implicit wait**: the text showing now stays up and the
    /// script holds (the teleprompter shows "Weiter") until the presenter clicks it — only then does
    /// this text replace it. So the presenter reads a line, presses "Weiter", reads the next. Returns
    /// whether the script is now held (so the window reports busy until "Weiter").
    pub(super) fn teleprompt(&mut self, text: Option<String>) -> bool {
        // the first prompt of the run (nothing showing and nothing awaited): show it straight away
        if self.prompt.is_none() && self.waiting.is_none() {
            self.show(text);
            return false;
        }
        // a later one: hold on the current text until "Weiter", then show this
        self.pending = Some(text.unwrap_or_default());
        self.waiting = Some(Continue::Button);
        true
    }

    /// The presenter gave the awaited input: stop waiting, and if a `teleprompt` was held back, show
    /// it now (its own trailing empty text clears the teleprompter).
    fn release(&mut self) {
        self.waiting = None;
        if let Some(text) = self.pending.take() {
            self.show((!text.is_empty()).then_some(text));
        }
    }

    /// Show `text` as the text to speak now; an empty text takes it off. The index into `upcoming`
    /// moves forward to this text, so the faint preview shows the ones that come after it (prompts
    /// may repeat, so the search starts at the current spot, not from the top).
    fn show(&mut self, text: Option<String>) {
        if let Some(text) = &text {
            if let Some(next) = (self.at..self.upcoming.len()).find(|&i| &self.upcoming[i] == text) {
                self.at = next;
            }
        }
        self.prompt = text;
    }

    /// The faint preview: the coming `teleprompt` texts, the ones after the current spot.
    fn coming(&self) -> &[String] {
        let from = (self.at + 1).min(self.upcoming.len());
        &self.upcoming[from..]
    }

    /// The teleprompter has something to show: a text to speak, or the script waits.
    fn active(&self) -> bool {
        self.prompt.is_some() || self.waiting.is_some()
    }

    /// Take the awaited input out of the main window's events, before any widget sees them: a
    /// matching press releases the script. Returns whether it did.
    pub fn filter_input(&mut self, raw: &mut egui::RawInput) -> bool {
        let mut released = false;
        if let Some(waiting) = self.waiting {
            if raw.events.iter().any(|e| waiting.given_by(e)) {
                self.release();
                released = true;
                if matches!(waiting, Continue::MouseLeft | Continue::MouseRight) {
                    self.swallow_release = Some(waiting);
                }
            }
            raw.events.retain(|e| !waiting.part_of(e));
        } else if let Some(button) = self.swallow_release {
            let released_now = raw.events.iter().any(|e| matches!(e, egui::Event::PointerButton { pressed: false, .. }) && button.part_of(e));
            raw.events.retain(|e| !button.part_of(e));
            if released_now {
                self.swallow_release = None;
            }
        }
        released
    }
}

impl App {
    /// Who drives the main window this frame, decided before any widget sees the input.
    ///
    /// - While a script (or an agent) **waits for the presenter** (`wait key=…`, a held `teleprompt`),
    ///   their hand does: their mouse, clicks and keys reach the app as usual — they can show
    ///   things themselves — and the virtual cursor follows their mouse, so the recording shows it.
    ///   Only the awaited input itself is taken out (by [`Presenter::filter_input`], before this).
    /// - The rest of a playing script's run, **the script does**: the person's own input is held
    ///   back, so their mouse can't pull the pointer away between the cursor's press and release.
    ///   A button they still held when the script took over is let go first.
    ///
    /// Returns whether the hand drives (then the cursor plays no steps this frame).
    pub(super) fn route_input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) -> bool {
        let hand = self.presenter.waiting.is_some() && !self.demo.busy() && !self.script_busy();
        if hand {
            self.presenter.hand = true;
            self.demo.follow(raw, ctx.wants_keyboard_input());
            return true;
        }
        let release = if std::mem::take(&mut self.presenter.hand) { self.demo.take_over() } else { None };
        if self.script_playing() {
            raw.events.retain(|e| !super::demo::is_hand_input(e));
        }
        raw.events.extend(release);
        false
    }

    /// While the presenter's hand drives, the virtual cursor is their pointer: the system's arrow is
    /// hidden over the main window so only one shows (a resize or text pointer the app asked for
    /// stays). Called after the frame's widgets.
    pub(super) fn hand_pointer(&self, ctx: &egui::Context) {
        if self.presenter.hand && ctx.output(|o| o.cursor_icon) == egui::CursorIcon::Default {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
    }

    /// Each frame: when the script that was playing has ended (finished, failed or stopped), take
    /// its teleprompter text and any wait off — nothing is left waiting for a script that is gone.
    pub(super) fn drive_presenter(&mut self) {
        if self.presenter.in_run && !self.script_playing() {
            self.presenter.end_run();
            self.presenter.in_run = false;
        }
    }

    /// A script is starting: a clean teleprompter showing the script's coming `teleprompt` texts
    /// faint, and the main window and it put side by side.
    pub(super) fn presenter_start(&mut self, upcoming: Vec<String>) {
        self.presenter.end_run();
        self.presenter.upcoming = upcoming;
        self.presenter.in_run = true;
        self.presenter.dock = true;
    }

    /// Run a `teleprompt` line: show the text (first of a run) or hold the script on the current text
    /// until "Weiter" (every later one). When it holds, the teleprompter must be on screen so the
    /// "Weiter" button can be clicked.
    pub(super) fn teleprompt(&mut self, text: Option<String>) -> bool {
        let held = self.presenter.teleprompt(text);
        if held {
            self.script_open = true;
        }
        held
    }

    /// The main window was asked to take `size` (points) while a script plays: line the teleprompter
    /// up with it again once it has that size.
    pub(super) fn presenter_redock(&mut self, size: egui::Vec2) {
        if self.script_playing() {
            self.presenter.dock = true;
            self.presenter.dock_size = Some(size);
            self.presenter.dock_wait = DOCK_PATIENCE;
        }
    }

    /// Whether the script window shows the teleprompter instead of the editor: whenever there is a
    /// text to speak or something is awaited, so a "Weiter" it waits for can always be clicked.
    pub(super) fn teleprompter_shown(&self) -> bool {
        self.presenter.active()
    }

    /// "Skript abbrechen": the script stops, and whatever it waited for is no longer awaited.
    pub(super) fn presenter_abort(&mut self) {
        self.script_stop();
        self.presenter.end_run();
    }

    /// `avatar show=<corner> [camera=<n>]`: the camera picture in that corner — shown, or moved there
    /// `avatar show=<corner> [camera=<n>]`: the camera picture in that corner — shown, or moved there
    /// while the camera keeps running. Another `camera` than the one running opens that one instead.
    ///
    /// The camera opens in place — no relaunch, so a running script keeps its document and context.
    /// If macOS refuses because another program is responsible for the permission (CncCraft was
    /// launched as a child, e.g. from Craft Anything), the camera reports that with what to do (allow
    /// that program the camera, or start CncCraft as its own app); see `camera.rs`.
    pub(super) fn avatar_show(&mut self, ctx: &egui::Context, corner: Corner, camera: Option<u32>, diameter: Option<f32>) -> bool {
        if let Some(av) = &mut self.presenter.avatar {
            if camera.is_none_or(|c| c == av.camera) {
                av.corner = corner;
                if diameter.is_some() {
                    av.diameter = diameter;
                }
                return false;
            }
        }
        // let go of a camera (and microphone) that is running before another opens
        self.presenter.avatar = None;
        let camera = camera.unwrap_or(0);
        // the microphone runs with the camera; if it can't open, the avatar still shows (the note
        // reports it), the recording is just silent
        let mic = crate::recording::Microphone::start().ok();
        self.presenter.avatar = Some(Avatar { corner, camera, diameter, feed: CameraFeed::start(ctx.clone(), camera), mic, texture: None });
        true
    }

    /// The live avatar picture to lay into a screen recording, with the corner it sits in and its set
    /// diameter (if any). `None` when there is no avatar or its camera has no picture yet.
    pub(super) fn avatar_shot(&self) -> Option<(std::sync::Arc<egui::ColorImage>, Corner, Option<f32>)> {
        let av = self.presenter.avatar.as_ref()?;
        match av.feed.state() {
            FeedState::Live { picture, .. } => Some((picture, av.corner, av.diameter)),
            _ => None,
        }
    }

    /// `avatar hide`: the camera picture goes and the camera is let go (a recording goes on).
    /// Returns whether one was shown.
    pub(super) fn avatar_hide(&mut self) -> bool {
        self.presenter.avatar.take().is_some()
    }

    /// Draw the avatar, if shown, round in its corner over everything in the main window — panels, 3D
    /// view, dialogs, captions and the virtual cursor too (painted after it on the same top layer) —
    /// so it is in the recording. While the camera starts, or if it can't, a dark circle says so.
    pub(super) fn draw_avatar(&mut self, ctx: &egui::Context) {
        // during a whole-screen recording the avatar is laid into each frame at the screen corner
        // instead; drawing it in the window too would film it a second time in the window corner
        if self.recorder.is_some() && self.recording_area == crate::recording::RecordingArea::Screen {
            return;
        }
        let Some(av) = &mut self.presenter.avatar else { return };
        let screen = ctx.screen_rect();
        let rect = avatar_place(av.corner, screen, av.diameter);
        let size = rect.width();
        let (centre, radius) = (rect.center(), size / 2.0);
        let painter = ctx.layer_painter(super::top_overlay_layer());
        // a soft shadow lifts it off the drawing
        painter.circle_filled(centre + egui::vec2(0.0, 3.0), radius + 3.0, egui::Color32::from_black_alpha(60));
        match av.feed.state() {
            FeedState::Live { picture, number } => {
                match &mut av.texture {
                    Some((tex, shown)) if *shown != number => {
                        tex.set(picture.as_ref().clone(), egui::TextureOptions::LINEAR);
                        *shown = number;
                    }
                    Some(_) => {}
                    None => av.texture = Some((ctx.load_texture("presenter_avatar", picture.as_ref().clone(), egui::TextureOptions::LINEAR), number)),
                }
                if let Some((tex, _)) = &av.texture {
                    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    painter.image(tex.id(), rect, uv, egui::Color32::WHITE);
                }
            }
            state => {
                painter.circle_filled(centre, radius, egui::Color32::from_gray(38));
                let font = egui::FontId::proportional((size / 11.0).max(11.0));
                match state {
                    // what failed in a word under it; the full reason is in the teleprompter
                    FeedState::Failed(trouble) => {
                        let gap = font.size * 0.75;
                        painter.text(centre - egui::vec2(0.0, gap), egui::Align2::CENTER_CENTER, t!("Kamera nicht verfügbar"), font.clone(), egui::Color32::from_gray(220));
                        painter.text(centre + egui::vec2(0.0, gap), egui::Align2::CENTER_CENTER, trouble.short, egui::FontId::proportional(font.size * 0.9), egui::Color32::from_gray(160));
                    }
                    _ => {
                        painter.text(centre, egui::Align2::CENTER_CENTER, t!("Kamera startet …"), font, egui::Color32::from_gray(220));
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        painter.circle_stroke(centre, radius, egui::Stroke::new(AVATAR_RING, egui::Color32::WHITE));
    }

    /// The coming `teleprompt` texts shown faint under the current one (for the self-test).
    pub(super) fn teleprompter_coming(&self) -> &[String] {
        self.presenter.coming()
    }

    /// Give the awaited input as if the presenter had (for the self-test, which can't click the
    /// "Weiter" button's rect): releases a wait and swaps in a held `teleprompt` text.
    pub(super) fn teleprompter_release_for_test(&mut self) {
        self.presenter.release();
    }

    /// Put the main window at the left of its screen and the script window `id` right beside it, as
    /// high as the main window and as wide as the room to the right allows, between
    /// [`TELEPROMPTER_MIN_WIDTH`] and [`TELEPROMPTER_MAX_WIDTH`] (lines longer than that are hard to
    /// read aloud). On a screen too narrow it overlaps the main window's right side rather than leave
    /// the screen. The main window keeps its size: that is the size of the recording.
    pub(super) fn dock_side_by_side(&mut self, ctx: &egui::Context, id: egui::ViewportId) {
        if !self.presenter.dock {
            return;
        }
        let (outer, inner, monitor) = ctx.input_for(egui::ViewportId::ROOT, |i| (i.viewport().outer_rect, i.viewport().inner_rect, i.viewport().monitor_size));
        let (Some(outer), Some(inner), Some(monitor)) = (outer, inner, monitor) else {
            // not known yet: try again next frame
            ctx.request_repaint();
            return;
        };
        // a resize still on its way: wait for it, so the windows line up with the new size
        if let Some(want) = self.presenter.dock_size {
            let arrived = (inner.width() - want.x).abs() < 1.0 && (inner.height() - want.y).abs() < 1.0;
            if !arrived && self.presenter.dock_wait > 0 {
                self.presenter.dock_wait -= 1;
                ctx.request_repaint();
                return;
            }
        }
        self.presenter.dock = false;
        self.presenter.dock_size = None;
        let top = outer.top().max(0.0);
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::OuterPosition(egui::pos2(0.0, top)));
        let room = monitor.x - outer.width();
        let width = room.clamp(TELEPROMPTER_MIN_WIDTH, TELEPROMPTER_MAX_WIDTH);
        let left = if room >= TELEPROMPTER_MIN_WIDTH { outer.width() } else { (monitor.x - width).max(0.0) };
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::OuterPosition(egui::pos2(left, top)));
        // the same inner height: both windows have the same title bar, so they line up top and bottom
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::InnerSize(egui::vec2(width, inner.height())));
    }

    /// The teleprompter: the text to speak, large, and whether the script runs or waits — and the
    /// awaited input taken here too (the key in this window, or a click on the text).
    pub(super) fn teleprompter_ui(&mut self, ui: &mut egui::Ui) {
        let mut abort = false;
        let mut go_on = false;
        // "Skript abbrechen" is always there, at the bottom right
        egui::TopBottomPanel::bottom("teleprompter_buttons").frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(0.0, 6.0))).show_inside(ui, |ui| {
            super::dialogs::dialog_buttons(ui, |ui| {
                if ui.add(egui::Button::new(t!("⏹  Skript abbrechen")).min_size(egui::vec2(150.0, 30.0))).tip(&Tip::new(t!("Skript abbrechen"), t!("Beendet das Skript sofort, auch während es wartet."))).clicked() {
                    abort = true;
                }
            });
        });
        egui::TopBottomPanel::top("teleprompter_status").frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(4.0, 8.0))).show_inside(ui, |ui| match self.presenter.waiting {
            Some(waiting) => {
                egui::Frame::none().fill(ACCENT).rounding(6.0).inner_margin(egui::Margin::symmetric(12.0, 8.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        // the "Weiter" button the script waits for (key=button), big and on the right
                        if waiting == Continue::Button {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let weiter = egui::Button::new(egui::RichText::new(t!("Weiter  ▶")).size(20.0).strong().color(crate::theme::ink())).fill(crate::theme::panel()).min_size(egui::vec2(140.0, 44.0));
                                if ui.add(weiter).clicked() {
                                    go_on = true;
                                }
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.add(egui::Label::new(egui::RichText::new(t!("Das Skript wartet auf %{input}. Sprich ruhig weiter – es geht weiter, sobald du sie gibst.", input = waiting.label())).size(17.0).strong().color(INK)).wrap());
                                });
                            });
                        } else {
                            ui.add(egui::Label::new(egui::RichText::new(t!("Das Skript wartet auf %{input}. Sprich ruhig weiter – es geht weiter, sobald du sie gibst.", input = waiting.label())).size(17.0).strong().color(INK)).wrap());
                        }
                    });
                });
            }
            None => {
                ui.label(egui::RichText::new(t!("● Das Skript läuft")).size(15.0).color(crate::theme::muted()));
            }
        });
        // a camera or microphone that could not be opened: why, here where only the presenter sees it
        // (the circle in the recording just says the camera is not available)
        let avatar_trouble = self.presenter.avatar.as_ref().and_then(|a| match a.feed.state() {
            FeedState::Failed(trouble) => Some(trouble.why),
            _ => a.sound_trouble().map(|why| t!("Kein Ton – %{why}", why = why)),
        });
        if let Some(why) = avatar_trouble {
            egui::TopBottomPanel::top("teleprompter_camera").frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(4.0, 4.0))).show_inside(ui, |ui| {
                ui.label(egui::RichText::new(t!("Avatar: %{why}", why = why)).size(14.0).color(crate::theme::warning()));
            });
        }
        let text = egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(8.0, 12.0))).show_inside(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(false).show(ui, |ui| {
                match &self.presenter.prompt {
                    Some(prompt) => {
                        ui.label(egui::RichText::new(prompt).size(TELEPROMPTER_TEXT).color(crate::theme::ink()));
                    }
                    None => {
                        ui.label(egui::RichText::new(t!("Kein Sprechtext")).size(20.0).color(crate::theme::muted()));
                    }
                }
                // the coming texts, faint, so the presenter can prepare what to say next
                let coming = self.presenter.coming();
                if !coming.is_empty() {
                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(10.0);
                    let faint = crate::theme::ink().gamma_multiply(TELEPROMPTER_PREVIEW_OPACITY);
                    for text in coming {
                        ui.label(egui::RichText::new(text).size(TELEPROMPTER_PREVIEW_TEXT).color(faint));
                        ui.add_space(8.0);
                    }
                }
            });
        });
        // the awaited input, given here: the key while this window has the focus, or a click on the
        // text (the Stopp button is not the text, so it never counts)
        if let Some(waiting) = self.presenter.waiting {
            let area = ui.interact(text.response.rect, ui.id().with("teleprompter_text"), egui::Sense::click());
            let given = match waiting {
                Continue::Enter => ui.input(|i| i.key_pressed(egui::Key::Enter)),
                Continue::Space => ui.input(|i| i.key_pressed(egui::Key::Space)),
                Continue::MouseLeft => area.clicked(),
                Continue::MouseRight => area.secondary_clicked(),
                Continue::Button => go_on,
            };
            if given {
                self.presenter.release();
            }
        }
        if abort {
            self.presenter_abort();
        }
    }
}

/// How big the avatar is: this share of the main window's height, kept between the two sizes
/// below (points), and how far in from the window's edges it sits.
const AVATAR_SHARE: f32 = 0.26;
const AVATAR_MIN: f32 = 110.0;
const AVATAR_MAX: f32 = 320.0;
const AVATAR_MARGIN: f32 = 24.0;
/// The white ring round the avatar (points).
pub(super) const AVATAR_RING: f32 = 3.0;
/// How many frames lining the windows up waits for the main window to take a new size.
const DOCK_PATIENCE: u32 = 60;
/// The narrowest the teleprompter is made when it is put beside the main window (points).
const TELEPROMPTER_MIN_WIDTH: f32 = 380.0;
/// The widest: about 40 characters of the spoken text to a line.
const TELEPROMPTER_MAX_WIDTH: f32 = 820.0;
/// The size of the text to speak (points): readable from a little distance while recording.
const TELEPROMPTER_TEXT: f32 = 34.0;
/// The size of a coming text in the faint preview (points): smaller than the one to speak now.
const TELEPROMPTER_PREVIEW_TEXT: f32 = 24.0;
/// How faint the coming texts are shown (the user asked for 30 %).
const TELEPROMPTER_PREVIEW_OPACITY: f32 = 0.3;

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: egui::Key, pressed: bool) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE }
    }

    fn button(button: egui::PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: egui::pos2(10.0, 10.0), button, pressed, modifiers: egui::Modifiers::NONE }
    }

    #[test]
    fn the_coming_prompts_are_the_ones_after_the_current_text() {
        let mut p = Presenter { upcoming: vec!["one".into(), "two".into(), "three".into()], ..Default::default() };
        // first teleprompt: "one" is spoken now, "two" and "three" come
        assert!(!p.teleprompt(Some("one".into())), "the first shows at once, no wait");
        assert_eq!(p.prompt.as_deref(), Some("one"));
        assert_eq!(p.coming(), ["two".to_string(), "three".to_string()]);
        // second: holds on "one" until Weiter, then shows "two"
        assert!(p.teleprompt(Some("two".into())), "a later one waits");
        assert_eq!(p.prompt.as_deref(), Some("one"), "still the old text while waiting");
        assert_eq!(p.waiting, Some(Continue::Button));
        p.release();
        assert_eq!(p.prompt.as_deref(), Some("two"));
        assert_eq!(p.coming(), ["three".to_string()]);
        // the last one, after its Weiter: nothing more to preview
        p.teleprompt(Some("three".into()));
        p.release();
        assert!(p.coming().is_empty());
    }

    #[test]
    fn a_repeated_prompt_advances_past_the_current_spot_not_back_to_the_first() {
        let mut p = Presenter { upcoming: vec!["hi".into(), "middle".into(), "hi".into(), "end".into()], ..Default::default() };
        p.teleprompt(Some("hi".into())); // the first "hi", shown at once
        assert_eq!(p.coming(), ["middle".to_string(), "hi".to_string(), "end".to_string()]);
        p.teleprompt(Some("middle".into()));
        p.release();
        p.teleprompt(Some("hi".into())); // the second "hi", not back to the first
        p.release();
        assert_eq!(p.coming(), ["end".to_string()]);
    }

    #[test]
    fn the_first_prompt_shows_at_once_but_every_later_one_waits_for_weiter() {
        let mut p = Presenter::default();
        assert!(!p.teleprompt(Some("first".into())));
        assert_eq!((p.prompt.as_deref(), p.waiting), (Some("first"), None));
        // a second teleprompt holds the script and keeps the first text up
        assert!(p.teleprompt(Some("second".into())));
        assert_eq!((p.prompt.as_deref(), p.waiting), (Some("first"), Some(Continue::Button)));
        // Weiter (the button) releases and swaps in the new text
        p.release();
        assert_eq!((p.prompt.as_deref(), p.waiting), (Some("second"), None));
        // a trailing empty teleprompt also waits, then clears
        assert!(p.teleprompt(None));
        p.release();
        assert_eq!(p.prompt, None);
    }

    #[test]
    fn without_a_script_there_is_no_faint_preview() {
        let mut p = Presenter::default();
        p.teleprompt(Some("just this".into()));
        assert_eq!(p.prompt.as_deref(), Some("just this"));
        assert!(p.coming().is_empty(), "an agent's own teleprompt shows only the one text");
    }

    #[test]
    fn the_avatar_corners_are_read_by_name_and_placed_inside_the_window() {
        for name in Corner::NAMES {
            assert_eq!(Corner::parse(name).map(Corner::name), Some(name), "round trip");
        }
        assert_eq!(Corner::parse("middle"), None);
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 600.0));
        let r = Corner::BottomRight.place(screen, 200.0, 24.0);
        assert_eq!((r.right(), r.bottom()), (976.0, 576.0), "24 in from the bottom-right edges");
        let r = Corner::TopLeft.place(screen, 200.0, 24.0);
        assert_eq!((r.left(), r.top()), (24.0, 24.0));
        for c in [Corner::BottomRight, Corner::BottomLeft, Corner::TopLeft, Corner::TopRight] {
            let r = c.place(screen, 200.0, 24.0);
            assert!(screen.contains_rect(r), "{c:?} stays inside the window");
            assert_eq!((r.width(), r.height()), (200.0, 200.0), "a circle's square");
        }
    }

    #[test]
    fn the_input_names_are_read_as_documented_and_in_english() {
        assert_eq!(Continue::parse("space"), Some(Continue::Space));
        assert_eq!(Continue::parse("ENTER"), Some(Continue::Enter));
        assert_eq!(Continue::parse("maus_left"), Some(Continue::MouseLeft));
        assert_eq!(Continue::parse("mouse_right"), Some(Continue::MouseRight));
        assert_eq!(Continue::parse("tab"), None);
        for name in Continue::NAMES {
            assert_eq!(Continue::parse(name).map(Continue::name), Some(name), "round trip");
        }
    }

    #[test]
    fn the_awaited_key_releases_the_script_and_never_reaches_the_app() {
        let mut p = Presenter { waiting: Some(Continue::Space), ..Default::default() };
        // another key goes through, and does not release
        let mut raw = egui::RawInput { events: vec![key(egui::Key::Enter, true)], ..Default::default() };
        assert!(!p.filter_input(&mut raw));
        assert_eq!(raw.events.len(), 1, "Enter is not what is awaited: it stays");
        // the space releases, and its press, release and typed text are all taken out
        let mut raw = egui::RawInput { events: vec![key(egui::Key::Space, true), egui::Event::Text(" ".into()), key(egui::Key::Space, false)], ..Default::default() };
        assert!(p.filter_input(&mut raw));
        assert!(raw.events.is_empty(), "nothing of the space reaches the app: {:?}", raw.events);
        assert_eq!(p.waiting, None);
    }

    #[test]
    fn a_click_that_releases_the_script_does_not_click_the_drawing() {
        let mut p = Presenter { waiting: Some(Continue::MouseLeft), ..Default::default() };
        let mut raw = egui::RawInput { events: vec![button(egui::PointerButton::Primary, true)], ..Default::default() };
        assert!(p.filter_input(&mut raw));
        assert!(raw.events.is_empty(), "the press is swallowed");
        // its release comes in a later frame: swallowed too, then clicks go through again
        let mut raw = egui::RawInput { events: vec![button(egui::PointerButton::Primary, false)], ..Default::default() };
        assert!(!p.filter_input(&mut raw));
        assert!(raw.events.is_empty(), "the release is swallowed");
        let mut raw = egui::RawInput { events: vec![button(egui::PointerButton::Primary, true)], ..Default::default() };
        p.filter_input(&mut raw);
        assert_eq!(raw.events.len(), 1, "a later click is the app's again");
    }

    #[test]
    fn waiting_for_the_button_leaves_every_key_and_click_to_the_app() {
        let mut p = Presenter { waiting: Some(Continue::Button), ..Default::default() };
        let mut raw = egui::RawInput { events: vec![key(egui::Key::Space, true), button(egui::PointerButton::Primary, true), button(egui::PointerButton::Primary, false)], ..Default::default() };
        assert!(!p.filter_input(&mut raw), "only the teleprompter's button releases");
        assert_eq!(raw.events.len(), 3, "nothing is taken from the app");
        assert_eq!(p.waiting, Some(Continue::Button));
    }

    #[test]
    fn a_held_modifier_does_not_count_as_the_key() {
        let mut p = Presenter { waiting: Some(Continue::Enter), ..Default::default() };
        let shifted = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::SHIFT };
        let mut raw = egui::RawInput { events: vec![shifted], ..Default::default() };
        assert!(!p.filter_input(&mut raw), "Shift+Enter is not Enter");
        assert_eq!(p.waiting, Some(Continue::Enter));
    }
}
