//! The computer's camera as a live picture for the presenter's avatar: a round, mirrored picture of
//! the presenter that is drawn into the main window — and so into the recording.
//!
//! [`CameraFeed::start`] opens a camera (the first is 0) on a thread of its own: it asks for permission
//! where the system wants that (macOS), opens the camera, and turns every frame straight into the
//! finished avatar picture ([`avatar_picture`]: the middle square, mirrored like a mirror, scaled
//! down, outside the circle transparent). The window only ever takes the latest picture; the camera
//! never holds up the drawing. Dropping the feed tells the thread to stop: it lets go of the camera
//! after the frame it is waiting for, without the window waiting on it.
//!
//! This module knows nothing about the app; the presenter places and draws the picture.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How large (pixels) the avatar picture is made: sharp on a Retina screen at the size it is shown.
pub const PICTURE_SIZE: usize = 360;
/// How long the feed waits for the person to answer the system's camera permission question.
const PERMISSION_PATIENCE: Duration = Duration::from_secs(120);

/// What the camera is doing.
#[derive(Clone)]
pub enum FeedState {
    /// Asking for permission, or opening the camera.
    Starting,
    /// Running: the latest avatar picture, and a number that goes up with every new one.
    Live { picture: Arc<egui::ColorImage>, number: u64 },
    /// It could not be opened (no permission, in use, not there …).
    Failed(Trouble),
}

/// Why the camera can't be used: in a word or two (for the circle in the recording) and in full,
/// with what to do about it (for the presenter, in the teleprompter).
#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub short: String,
    pub why: String,
}

impl Trouble {
    fn new(short: String, why: String) -> Trouble {
        Trouble { short, why }
    }
}

/// A running camera (see the module documentation).
pub struct CameraFeed {
    state: Arc<Mutex<FeedState>>,
    stop: Arc<AtomicBool>,
}

impl CameraFeed {
    /// Open camera number `index` (0 is the first, the built-in one on a laptop) on its own thread;
    /// `ctx` is woken for every new picture.
    pub fn start(ctx: egui::Context, index: u32) -> CameraFeed {
        let state = Arc::new(Mutex::new(FeedState::Starting));
        let stop = Arc::new(AtomicBool::new(false));
        let (state_t, stop_t) = (state.clone(), stop.clone());
        let _ = std::thread::Builder::new()
            .name("camera".into())
            .spawn(move || {
                if let Err(trouble) = run(&state_t, &stop_t, &ctx, index) {
                    if let Ok(mut s) = state_t.lock() {
                        *s = FeedState::Failed(trouble);
                    }
                    ctx.request_repaint();
                }
            });
        CameraFeed { state, stop }
    }

    /// What the camera is doing now.
    pub fn state(&self) -> FeedState {
        self.state.lock().map(|s| s.clone()).unwrap_or_else(|_| FeedState::Failed(Trouble::new(t!("Fehler"), t!("Der Zustand der Kamera ging verloren"))))
    }
}

impl Drop for CameraFeed {
    fn drop(&mut self) {
        // the loop looks at the flag once per frame (or per permission check) and closes the camera.
        // Not waited for: a camera that hangs (unplugged mid-frame) must not freeze the window
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The camera thread: permission, open, then picture after picture until told to stop.
fn run(state: &Mutex<FeedState>, stop: &AtomicBool, ctx: &egui::Context, index: u32) -> Result<(), Trouble> {
    use nokhwa::pixel_format::RgbFormat;
    use nokhwa::utils::{ApiBackend, CameraIndex, RequestedFormat, RequestedFormatType};

    ask_permission(stop)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    // a camera number that isn't there is said plainly, with how many there are
    if let Ok(cameras) = nokhwa::query(ApiBackend::Auto) {
        if index as usize >= cameras.len() {
            let names: Vec<String> = cameras.iter().enumerate().map(|(i, c)| format!("{i} = {}", c.human_name())).collect();
            return Err(Trouble::new(t!("nicht gefunden"), t!("Kamera %{index} gibt es nicht. Vorhanden: %{list}", index = index, list = if names.is_empty() { t!("keine") } else { names.join(", ") })));
        }
    }
    // the sharpest picture the camera gives at 30 frames a second; any format it has, failing that
    let open = |kind| nokhwa::Camera::new(CameraIndex::Index(index), RequestedFormat::new::<RgbFormat>(kind));
    let mut camera = open(RequestedFormatType::HighestFrameRate(30)).or_else(|_| open(RequestedFormatType::AbsoluteHighestFrameRate)).map_err(|e| open_trouble(index, &e.to_string()))?;
    camera.open_stream().map_err(|e| open_trouble(index, &e.to_string()))?;
    let mut rgb = Vec::new();
    let mut number = 0u64;
    while !stop.load(Ordering::Relaxed) {
        let frame = match camera.frame() {
            Ok(f) => f,
            Err(e) => return Err(Trouble::new(t!("kein Bild"), t!("Die Kamera liefert kein Bild mehr (%{why})", why = e))),
        };
        let res = frame.resolution();
        let (w, h) = (res.width_x as usize, res.height_y as usize);
        rgb.resize(w * h * 3, 0);
        if frame.decode_image_to_buffer::<RgbFormat>(&mut rgb).is_err() {
            continue; // a frame that doesn't decode is skipped; the next one comes in a moment
        }
        number += 1;
        let picture = Arc::new(avatar_picture(&rgb, w, h, PICTURE_SIZE));
        if let Ok(mut s) = state.lock() {
            *s = FeedState::Live { picture, number };
        }
        ctx.request_repaint();
    }
    let _ = camera.stop_stream();
    Ok(())
}

/// Why a camera that is allowed would not open: in use by another program (macOS refuses the lock on
/// its settings then), or not there / broken.
fn open_trouble(index: u32, error: &str) -> Trouble {
    if error.contains("Lock Rejected") || error.contains("lockForConfiguration") {
        Trouble::new(t!("belegt"), t!("Kamera %{index} ist belegt – ein anderes Programm (z. B. eine Videokonferenz) benutzt sie gerade. Schließe es und zeige den Avatar noch einmal.", index = index))
    } else {
        Trouble::new(t!("nicht geöffnet"), t!("Kamera %{index} lässt sich nicht öffnen (%{why})", index = index, why = error))
    }
}

/// Ask the system for the camera, waiting for the answer — or for [`PERMISSION_PATIENCE`], or until
/// told to stop. On macOS the permission belongs to the program CncCraft was started from (a
/// terminal, an editor, Craft Anything …) unless it runs as its own app: a "no" names that program,
/// so the presenter knows where to allow it.
fn ask_permission(stop: &AtomicBool) -> Result<(), Trouble> {
    #[cfg(target_os = "macos")]
    {
        use nokhwa_bindings_macos::{current_authorization_status, AVAuthorizationStatus};
        match current_authorization_status() {
            AVAuthorizationStatus::Authorized => return Ok(()),
            AVAuthorizationStatus::Denied => return Err(denied()),
            AVAuthorizationStatus::Restricted => return Err(Trouble::new(t!("gesperrt"), t!("Die Kamera ist auf diesem Mac gesperrt (Bildschirmzeit oder Geräteverwaltung)."))),
            AVAuthorizationStatus::NotDetermined => {}
        }
    }
    if nokhwa::nokhwa_check() {
        return Ok(());
    }
    let answer: Arc<Mutex<Option<bool>>> = Arc::new(Mutex::new(None));
    let answer_cb = answer.clone();
    nokhwa::nokhwa_initialize(move |granted| {
        if let Ok(mut a) = answer_cb.lock() {
            *a = Some(granted);
        }
    });
    let asked = Instant::now();
    while asked.elapsed() < PERMISSION_PATIENCE && !stop.load(Ordering::Relaxed) {
        match answer.lock().ok().and_then(|a| *a) {
            Some(true) => return Ok(()),
            Some(false) => return Err(denied()),
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    Err(Trouble::new(t!("keine Antwort"), t!("Die Frage nach der Kamera wurde nicht beantwortet")))
}

/// The camera was refused: what to allow, and where.
fn denied() -> Trouble {
    let why = match permission_holder() {
        Holder::Itself(app) => t!("macOS gibt die Kamera nicht frei: erlaube „%{app}“ die Kamera unter Systemeinstellungen › Datenschutz & Sicherheit › Kamera und starte es neu.", app = app),
        Holder::Starter { app, can_ask: true } => t!("macOS gibt die Kamera nicht frei. Die Erlaubnis gehört zu „%{app}“, aus dem CncCraft gestartet wurde: erlaube „%{app}“ die Kamera unter Systemeinstellungen › Datenschutz & Sicherheit › Kamera und starte es neu – oder starte CncCraft.app direkt.", app = app),
        Holder::Starter { app, can_ask: false } => t!("macOS gibt die Kamera nicht frei. Die Erlaubnis gehört zu „%{app}“, aus dem CncCraft gestartet wurde – und „%{app}“ kann keine Kamera-Erlaubnis bekommen (es fragt nicht danach). Starte CncCraft.app direkt, z. B. aus dem Finder: dann fragt macOS CncCraft selbst.", app = app),
        Holder::Unknown => t!("macOS gibt die Kamera nicht frei. Die Erlaubnis gehört zu dem Programm, aus dem CncCraft gestartet wurde (Terminal, Editor, Craft Anything …): erlaube es unter Systemeinstellungen › Datenschutz & Sicherheit › Kamera und starte es neu – oder starte CncCraft.app direkt."),
    };
    Trouble::new(t!("keine Erlaubnis"), why)
}

/// Whose camera permission macOS goes by.
#[derive(Debug, PartialEq)]
enum Holder {
    /// CncCraft runs as its own app (from its `.app`): its own.
    Itself(String),
    /// The app CncCraft was started from, and whether it can be given the camera at all (an app
    /// without a camera usage text in its Info.plist is never asked, and never allowed).
    Starter { app: String, can_ask: bool },
    /// Not to be found (started from a program that is no app, or CncCraft was handed on to the
    /// system when its starter went).
    Unknown,
}

/// Whose camera permission macOS goes by: CncCraft's own when it runs as an app, else that of the
/// app it was started from — the first program up the chain of parents that lives in an `.app`.
fn permission_holder() -> Holder {
    if let Some(app) = std::env::current_exe().ok().and_then(|me| outermost_app(&me.to_string_lossy())) {
        return Holder::Itself(app);
    }
    starter_app().map_or(Holder::Unknown, |(app, bundle)| Holder::Starter { app, can_ask: asks_for_camera(&bundle) })
}

/// Whether the app at `bundle` may ask for the camera: its Info.plist has the camera usage text (the
/// key's name is plain text in both the XML and the binary form of the file).
fn asks_for_camera(bundle: &str) -> bool {
    std::fs::read(format!("{bundle}/Contents/Info.plist")).is_ok_and(|plist| plist.windows(CAMERA_KEY.len()).any(|w| w == CAMERA_KEY))
}

/// The Info.plist key an app needs to be given the camera.
const CAMERA_KEY: &[u8] = b"NSCameraUsageDescription";

/// The first app up the chain of parent processes: its name and the path of its bundle.
fn starter_app() -> Option<(String, String)> {
    let mut pid = std::process::id();
    for _ in 0..12 {
        let out = std::process::Command::new("ps").args(["-o", "ppid=,comm=", "-p", &pid.to_string()]).output().ok()?;
        let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let (ppid, _) = line.split_once(char::is_whitespace)?;
        pid = ppid.trim().parse().ok()?;
        if pid <= 1 {
            return None;
        }
        let parent = std::process::Command::new("ps").args(["-o", "comm=", "-p", &pid.to_string()]).output().ok()?;
        let path = String::from_utf8_lossy(&parent.stdout).trim().to_string();
        if let (Some(app), Some(end)) = (outermost_app(&path), path.find(".app/")) {
            return Some((app, path[..end + 4].to_string()));
        }
    }
    None
}

/// The name of the outermost app bundle a program path lies in: "Craft Anything" for
/// `/Applications/Craft Anything.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper`.
fn outermost_app(path: &str) -> Option<String> {
    let end = path.find(".app/")?;
    let name = path[..end].rsplit('/').next()?;
    (!name.is_empty()).then(|| name.to_string())
}

/// The avatar picture from one camera frame (`rgb`, `w` × `h`, three bytes a pixel): the middle
/// square of the frame, mirrored left to right (the presenter sees themself as in a mirror), scaled
/// to `size` × `size` by averaging, and round — outside the circle transparent, with a soft edge one
/// pixel wide so the circle is smooth.
pub fn avatar_picture(rgb: &[u8], w: usize, h: usize, size: usize) -> egui::ColorImage {
    let size = size.max(1);
    let side = w.min(h).max(1);
    let (x0, y0) = ((w - side.min(w)) / 2, (h - side.min(h)) / 2);
    let scale = side as f64 / size as f64;
    let r = size as f64 / 2.0;
    let mut pixels = Vec::with_capacity(size * size);
    for py in 0..size {
        for px in 0..size {
            // the circle's coverage of this pixel: 1 inside, 0 outside, a ramp over the last pixel
            let (dx, dy) = (px as f64 + 0.5 - r, py as f64 + 0.5 - r);
            let coverage = (r - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            if coverage <= 0.0 || w == 0 || h == 0 {
                pixels.push(egui::Color32::TRANSPARENT);
                continue;
            }
            // the source block this pixel stands for, mirrored: the picture's left is the frame's right
            let mx = size - 1 - px;
            let (sx0, sy0) = ((mx as f64 * scale) as usize, (py as f64 * scale) as usize);
            let (sx1, sy1) = ((((mx + 1) as f64 * scale) as usize).max(sx0 + 1).min(side), (((py + 1) as f64 * scale) as usize).max(sy0 + 1).min(side));
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            for sy in sy0..sy1 {
                let row = (y0 + sy) * w;
                for sx in sx0..sx1 {
                    let i = (row + x0 + sx) * 3;
                    if let Some(p) = rgb.get(i..i + 3) {
                        sum[0] += p[0] as u32;
                        sum[1] += p[1] as u32;
                        sum[2] += p[2] as u32;
                        n += 1;
                    }
                }
            }
            let n = n.max(1);
            let a = (coverage * 255.0).round() as u8;
            pixels.push(egui::Color32::from_rgba_unmultiplied((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, a));
        }
    }
    egui::ColorImage { size: [size, size], pixels }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `w` × `h` frame, red on the left half and blue on the right half.
    fn halves(w: usize, h: usize) -> Vec<u8> {
        (0..w * h).flat_map(|i| if i % w < w / 2 { [255, 0, 0] } else { [0, 0, 255] }).collect()
    }

    #[test]
    fn the_picture_is_round_the_corners_are_see_through() {
        let pic = avatar_picture(&halves(64, 48), 64, 48, 40);
        assert_eq!(pic.size, [40, 40]);
        let at = |x: usize, y: usize| pic.pixels[y * 40 + x];
        assert_eq!(at(0, 0).a(), 0, "a corner is outside the circle");
        assert_eq!(at(39, 39).a(), 0);
        assert_eq!(at(20, 20).a(), 255, "the middle is solid");
        // the edge is soft: some pixel on the rim is neither fully in nor out
        assert!(pic.pixels.iter().any(|p| p.a() > 0 && p.a() < 255), "a smooth edge");
    }

    #[test]
    fn the_picture_is_mirrored_like_a_mirror() {
        // the frame's left is red: in the mirrored picture red is on the right
        let pic = avatar_picture(&halves(64, 64), 64, 64, 32);
        let left = pic.pixels[16 * 32 + 6];
        let right = pic.pixels[16 * 32 + 25];
        assert!(left.b() > 200 && left.r() < 50, "left shows the frame's right (blue): {left:?}");
        assert!(right.r() > 200 && right.b() < 50, "right shows the frame's left (red): {right:?}");
    }

    #[test]
    fn a_wide_frame_gives_its_middle_square() {
        // 90 wide, 30 high: only the middle 30 columns (red 0..45, blue 45..90 → columns 30..60, half
        // red half blue) make the picture, so both colours show, and nothing of the far left alone
        let pic = avatar_picture(&halves(90, 30), 90, 30, 30);
        let row: Vec<egui::Color32> = (0..30).map(|x| pic.pixels[15 * 30 + x]).collect();
        assert!(row.iter().any(|p| p.a() == 255 && p.r() > 200), "red from the middle-left");
        assert!(row.iter().any(|p| p.a() == 255 && p.b() > 200), "blue from the middle-right");
    }

    #[test]
    fn the_app_holding_the_camera_permission_is_the_outermost_bundle() {
        assert_eq!(outermost_app("/Applications/Craft Anything.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper").as_deref(), Some("Craft Anything"));
        assert_eq!(outermost_app("/Applications/CncCraft.app/Contents/MacOS/cnccraft").as_deref(), Some("CncCraft"));
        assert_eq!(outermost_app("/Users/me/spark/app/target/debug/cnccraft"), None, "a plain program is no app");
        assert_eq!(outermost_app("/bin/zsh"), None);
    }

    #[test]
    fn a_camera_in_use_is_told_apart_from_one_that_is_not_there() {
        // the two cases must give different wording (the exact text is a translation, and the global
        // locale may be switched by another test, so compare the two to each other, not to a string)
        let in_use = open_trouble(0, "Could not set device property lockForConfiguration with value Locked: Lock Rejected");
        let gone = open_trouble(1, "device not found");
        assert_ne!(in_use.short, gone.short);
        assert!(gone.why.contains("device not found"), "the plain case carries the raw reason: {}", gone.why);
    }

    #[test]
    fn an_empty_frame_gives_a_see_through_picture_not_a_crash() {
        let pic = avatar_picture(&[], 0, 0, 8);
        assert!(pic.pixels.iter().all(|p| p.a() == 0));
    }
}
