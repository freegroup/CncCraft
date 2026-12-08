//! The computer's camera as a live picture, for one of two [`Purpose`]s: the presenter's avatar —
//! a round, mirrored picture of the presenter drawn into the main window, and so into the
//! recording — or scanning a tool on the calibration sheet, which wants the whole picture as sharp
//! as the camera gives it.
//!
//! [`CameraFeed::start`] opens a camera (the first is 0) on a thread of its own: it asks for permission
//! where the system wants that (macOS), opens the camera in the format that suits the purpose, and
//! turns every frame straight into the picture the purpose needs (for the avatar
//! [`avatar_picture`]: the middle square, mirrored like a mirror, scaled down, outside the circle
//! transparent; for a scan the frame as it is). The window only ever takes the latest picture; the
//! camera never holds up the drawing. Dropping the feed tells the thread to stop: it lets go of the camera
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
/// How long an opened camera may take for its first picture before it is reported as giving none
/// (a camera wakes up in a second or two; one that sends nothing would otherwise show "starting"
/// for ever).
const FIRST_PICTURE_PATIENCE: Duration = Duration::from_secs(8);

/// The picture formats a camera's frames can reach the avatar in, on this system. On macOS only
/// YUYV: the camera binding hands AVFoundation the format as the output's pixel type, and macOS
/// converts any camera's own format (`2vuy`, `420v` …) into YUYV — but it has no pixel type for
/// MJPEG, so a camera opened in MJPEG (the full-HD mode of many USB webcams, e.g. a Logitech C920)
/// would never send a single frame. Elsewhere every format the RGB decoder reads.
#[cfg(target_os = "macos")]
const USABLE_FORMATS: &[nokhwa::utils::FrameFormat] = &[nokhwa::utils::FrameFormat::YUYV];
#[cfg(not(target_os = "macos"))]
const USABLE_FORMATS: &[nokhwa::utils::FrameFormat] = <nokhwa::pixel_format::RgbFormat as nokhwa::FormatDecoder>::FORMATS;

/// What the pictures are for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Purpose {
    /// The presenter's avatar: small, smooth, mirrored and round.
    Avatar,
    /// A tool on the calibration sheet: the whole frame, as sharp as the camera gives it at a
    /// frame rate still fine to aim by.
    Scan,
}

/// What the camera is doing.
#[derive(Clone)]
pub enum FeedState {
    /// Asking for permission, or opening the camera.
    Starting,
    /// Running: the latest picture (as the [`Purpose`] wants it), and a number that goes up with every new one.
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
    /// Since when the camera has been streaming, and in which format (for the message when no
    /// picture comes).
    streaming: Arc<Mutex<Option<(Instant, String)>>>,
    index: u32,
}

impl CameraFeed {
    /// Open camera number `index` (0 is the first, the built-in one on a laptop) on its own thread,
    /// for `purpose`; `ctx` is woken for every new picture.
    pub fn start(ctx: egui::Context, index: u32, purpose: Purpose) -> CameraFeed {
        let state = Arc::new(Mutex::new(FeedState::Starting));
        let stop = Arc::new(AtomicBool::new(false));
        let streaming = Arc::new(Mutex::new(None));
        let (state_t, stop_t, streaming_t) = (state.clone(), stop.clone(), streaming.clone());
        let _ = std::thread::Builder::new()
            .name("camera".into())
            .spawn(move || {
                if let Err(trouble) = run(&state_t, &stop_t, &streaming_t, &ctx, index, purpose) {
                    if let Ok(mut s) = state_t.lock() {
                        *s = FeedState::Failed(trouble);
                    }
                    ctx.request_repaint();
                }
            });
        CameraFeed { state, stop, streaming, index }
    }

    /// What the camera is doing now. A camera that streams but has sent no picture for
    /// [`FIRST_PICTURE_PATIENCE`] is reported as giving none (the thread may still be waiting on
    /// it: a picture that comes after all shows then).
    pub fn state(&self) -> FeedState {
        let state = self.state.lock().map(|s| s.clone()).unwrap_or_else(|_| FeedState::Failed(Trouble::new(t!("Fehler"), t!("Der Zustand der Kamera ging verloren"))));
        if matches!(state, FeedState::Starting) {
            if let Some((since, format)) = self.streaming.lock().ok().and_then(|s| s.clone()) {
                if since.elapsed() > FIRST_PICTURE_PATIENCE {
                    return FeedState::Failed(no_picture(self.index, &format));
                }
            }
        }
        state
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
fn run(state: &Mutex<FeedState>, stop: &AtomicBool, streaming: &Mutex<Option<(Instant, String)>>, ctx: &egui::Context, index: u32, purpose: Purpose) -> Result<(), Trouble> {
    use nokhwa::pixel_format::RgbFormat;
    use nokhwa::utils::{RequestedFormat, RequestedFormatType};

    ask_permission(stop)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    // the camera number is a position into the cameras sorted by name (then backend index), so the
    // same number always means the same camera however the system happens to enumerate them this
    // run; from that stable position comes the device's real index to open. A number that isn't
    // there is said plainly, with the ones that are.
    let cameras = sorted_cameras();
    let Some(info) = cameras.get(index as usize) else {
        let names: Vec<String> = cameras.iter().enumerate().map(|(i, c)| format!("{i} = {}", c.human_name())).collect();
        return Err(Trouble::new(t!("nicht gefunden"), t!("Kamera %{index} gibt es nicht. Vorhanden: %{list}", index = index, list = if names.is_empty() { t!("keine") } else { names.join(", ") })));
    };
    let dev = info.index().clone();
    // the format is chosen first, from what the camera can really be set to, and the camera opened
    // in exactly that one (nokhwa's own choices ignore which formats can arrive — on a Mac it picked
    // MJPEG — or pick a frame rate the camera can't be set to)
    let offered = offered_formats(&dev)?;
    let chosen = match purpose {
        Purpose::Avatar => choose_format(&offered, USABLE_FORMATS),
        Purpose::Scan => choose_scan_format(&offered, USABLE_FORMATS),
    };
    let chosen = chosen.ok_or_else(|| {
        let list: Vec<String> = offered.iter().map(|f| f.to_string()).collect();
        Trouble::new(t!("nicht geöffnet"), t!("Kamera %{index} bietet kein Bildformat an, das sich hier lesen lässt (%{list})", index = index, list = list.join(", ")))
    })?;
    let mut camera = nokhwa::Camera::new(dev.clone(), RequestedFormat::with_formats(RequestedFormatType::Exact(chosen), USABLE_FORMATS)).map_err(|e| open_trouble(index, &format!("{chosen}: {e}")))?;
    camera.open_stream().map_err(|e| open_trouble(index, &e.to_string()))?;
    if let Ok(mut s) = streaming.lock() {
        *s = Some((Instant::now(), camera.camera_format().to_string()));
    }
    // the window looks again once the patience is up, to say so if no picture came
    ctx.request_repaint_after(FIRST_PICTURE_PATIENCE + Duration::from_millis(200));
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
        let picture = Arc::new(match purpose {
            Purpose::Avatar => avatar_picture(&rgb, w, h, PICTURE_SIZE),
            Purpose::Scan => egui::ColorImage::from_rgb([w, h], &rgb),
        });
        if let Ok(mut s) = state.lock() {
            *s = FeedState::Live { picture, number };
        }
        ctx.request_repaint();
    }
    let _ = camera.stop_stream();
    Ok(())
}

/// The names of the cameras there are, at the places their numbers count from (see [`sorted_cameras`]).
pub fn camera_names() -> Vec<String> {
    sorted_cameras().iter().map(|c| c.human_name()).collect()
}

/// Every camera the system reports, in a stable order: by human name, then by the backend index
/// string, so a camera always sits at the same position whatever order the OS enumerates them in.
/// The avatar's `camera=<n>` is a position into this list, so the same number means the same camera
/// across runs. Works on every platform. Empty when the query fails.
fn sorted_cameras() -> Vec<nokhwa::utils::CameraInfo> {
    let mut cameras = nokhwa::query(nokhwa::utils::ApiBackend::Auto).unwrap_or_default();
    cameras.sort_by(camera_order);
    cameras
}

/// The stable order of two cameras: by human name, then by the backend index string. A free
/// comparator so the order can be tested without a camera.
fn camera_order(a: &nokhwa::utils::CameraInfo, b: &nokhwa::utils::CameraInfo) -> std::cmp::Ordering {
    a.human_name().cmp(&b.human_name()).then_with(|| a.index().to_string().cmp(&b.index().to_string()))
}

/// The formats camera `dev` offers, as the macOS binding lists them (without switching the camera
/// on — only its format list is read) and passed through [`settable_formats`].
#[cfg(target_os = "macos")]
fn offered_formats(dev: &nokhwa::utils::CameraIndex) -> Result<Vec<nokhwa::utils::CameraFormat>, Trouble> {
    let device = nokhwa_bindings_macos::AVCaptureDevice::new(dev).map_err(|e| open_trouble_dev(dev, &e.to_string()))?;
    let formats = device.supported_formats_raw().map_err(|e| open_trouble_dev(dev, &e.to_string()))?;
    let listed: Vec<ListedFormat> = formats.iter().map(|f| ListedFormat { width: f.resolution.width as u32, height: f.resolution.height as u32, fourcc: f.fourcc, rates: f.fps_list.clone() }).collect();
    Ok(settable_formats(&listed))
}

/// The formats camera `dev` offers, as its backend lists them (opened for the question only, in
/// any readable format, and let go again).
#[cfg(not(target_os = "macos"))]
fn offered_formats(dev: &nokhwa::utils::CameraIndex) -> Result<Vec<nokhwa::utils::CameraFormat>, Trouble> {
    use nokhwa::utils::{RequestedFormat, RequestedFormatType};
    let mut probe = nokhwa::Camera::new(dev.clone(), RequestedFormat::with_formats(RequestedFormatType::None, USABLE_FORMATS)).map_err(|e| open_trouble_dev(dev, &e.to_string()))?;
    probe.compatible_camera_formats().map_err(|e| open_trouble_dev(dev, &e.to_string()))
}

/// One entry of a Mac camera's format list: its size, pixel format and the frame rates its ranges
/// list.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct ListedFormat {
    width: u32,
    height: u32,
    fourcc: nokhwa::utils::FrameFormat,
    rates: Vec<f64>,
}

/// What a Mac camera can really be set to, from its format list. The macOS binding sets a camera by
/// size and frame rate alone: it takes the **last** entry of that size, and only a rate that is the
/// **top** of one of its ranges (the list also carries each range's bottom). A webcam like the C920
/// lists every size twice — once up to 30 frames a second, then again slower (1280 × 720 only up to
/// 10) — and asking for 30 there switched it to the slow entry with the fast entry's rate, after which
/// it sent nothing. So each size is offered once, at the top rate of its last entry.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn settable_formats(listed: &[ListedFormat]) -> Vec<nokhwa::utils::CameraFormat> {
    use nokhwa::utils::{CameraFormat, Resolution};
    let mut out: Vec<CameraFormat> = Vec::new();
    for (i, f) in listed.iter().enumerate() {
        let last_of_its_size = !listed[i + 1..].iter().any(|g| (g.width, g.height) == (f.width, f.height));
        let top = f.rates.iter().copied().filter(|r| r.is_finite()).fold(0.0_f64, f64::max) as u32;
        if last_of_its_size && top > 0 {
            out.push(CameraFormat::new(Resolution::new(f.width, f.height), f.fourcc, top));
        }
    }
    out
}

/// The format a tool is scanned in, from those the camera `offered`: one whose frames can arrive
/// (`usable`), at a smooth frame rate (24 to 60 a second) as the avatar's, but the sharpest of
/// those, however large; failing a smooth one, the fastest.
// WHY smooth first: a C920 on a Mac opened in its slow sharp modes (1280 × 720 at 10 a second)
// streams but sends not one picture; the smooth ones are those that are known to come
fn choose_scan_format(offered: &[nokhwa::utils::CameraFormat], usable: &[nokhwa::utils::FrameFormat]) -> Option<nokhwa::utils::CameraFormat> {
    let area = |f: &nokhwa::utils::CameraFormat| f.width() as u64 * f.height() as u64;
    let smooth = |f: &nokhwa::utils::CameraFormat| (24..=60).contains(&f.frame_rate());
    offered.iter().filter(|f| usable.contains(&f.format())).max_by_key(|f| (smooth(f), if smooth(f) { area(f) } else { 0 }, f.frame_rate(), area(f))).copied()
}

/// The format the avatar is taken in, from those the camera `offered`: one whose frames can arrive
/// (`usable`), at a smooth frame rate (24 to 60 a second, nearest 30), as sharp as needed but not
/// more — the largest up to 1280 × 720, the avatar is small and every pixel is converted; failing a
/// smooth one, the fastest. `None` when none is usable. A full 25 or more frames a second goes before
/// size.
fn choose_format(offered: &[nokhwa::utils::CameraFormat], usable: &[nokhwa::utils::FrameFormat]) -> Option<nokhwa::utils::CameraFormat> {
    const SHARP_ENOUGH: i64 = 1280 * 720;
    // larger is better up to the cap, smaller is better above it (and any under the cap beats any over)
    let size = |f: &nokhwa::utils::CameraFormat| {
        let area = f.width() as i64 * f.height() as i64;
        if area <= SHARP_ENOUGH { (1, area) } else { (0, -area) }
    };
    let candidates = offered.iter().filter(|f| usable.contains(&f.format()));
    let smooth = |f: &&nokhwa::utils::CameraFormat| (24..=60).contains(&f.frame_rate());
    if candidates.clone().any(|f| smooth(&f)) {
        // a full 25+ frames a second first (24 looks jerky beside the cursor), then the size
        candidates.filter(smooth).max_by_key(|f| (f.frame_rate() >= 25, size(f), -(f.frame_rate() as i64 - 30).abs())).copied()
    } else {
        candidates.max_by_key(|f| (f.frame_rate(), size(f))).copied()
    }
}

/// An opened camera that sent no picture.
fn no_picture(index: u32, format: &str) -> Trouble {
    Trouble::new(t!("kein Bild"), t!("Kamera %{index} ist an, liefert aber kein Bild (%{format}). Steck sie ab und wieder an, oder probiere eine andere Kamera-Nummer.", index = index, format = format))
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

/// [`open_trouble`] for a probe that only has the device index (reading a camera's format list).
fn open_trouble_dev(dev: &nokhwa::utils::CameraIndex, error: &str) -> Trouble {
    Trouble::new(t!("nicht geöffnet"), t!("Kamera %{index} lässt sich nicht öffnen (%{why})", index = dev.to_string(), why = error))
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

    #[test]
    fn cameras_are_ordered_stably_by_name_then_index() {
        use nokhwa::utils::{CameraIndex, CameraInfo};
        let info = |name: &str, idx: u32| CameraInfo::new(name, "", "", CameraIndex::Index(idx));
        // whatever order the system reports them in, the sort gives the same order: by name, then index
        let mut a = vec![info("Studio Cam", 2), info("FaceTime HD", 1), info("FaceTime HD", 0)];
        let mut b = vec![info("FaceTime HD", 0), info("Studio Cam", 2), info("FaceTime HD", 1)];
        a.sort_by(camera_order);
        b.sort_by(camera_order);
        let order: Vec<(String, String)> = a.iter().map(|c| (c.human_name(), c.index().to_string())).collect();
        assert_eq!(order, vec![("FaceTime HD".into(), "0".into()), ("FaceTime HD".into(), "1".into()), ("Studio Cam".into(), "2".into())]);
        assert_eq!(a.iter().map(|c| c.human_name()).collect::<Vec<_>>(), b.iter().map(|c| c.human_name()).collect::<Vec<_>>(), "same order from any input order");
    }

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
        assert_eq!(outermost_app("/Users/me/projects/cnccraft/target/debug/cnccraft"), None, "a plain program is no app");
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
    fn the_avatar_takes_a_smooth_readable_format_not_the_largest() {
        use nokhwa::utils::{CameraFormat, FrameFormat::*, Resolution};
        let f = |w, h, format, fps| CameraFormat::new(Resolution::new(w, h), format, fps);
        // a webcam like the C920 on a Mac: full HD at 30 only as MJPEG (which never arrives there),
        // YUYV at 30 only small
        let c920 = [f(1920, 1080, MJPEG, 30), f(1280, 720, MJPEG, 30), f(1920, 1080, YUYV, 5), f(1280, 720, YUYV, 10), f(960, 720, YUYV, 15), f(640, 480, YUYV, 30), f(320, 240, YUYV, 30)];
        assert_eq!(choose_format(&c920, &[YUYV]), Some(f(640, 480, YUYV, 30)), "the readable one at 30, the sharpest of those");
        // where MJPEG can be read, its 720p is sharp enough and smooth; full HD is more than needed
        assert_eq!(choose_format(&c920, &[YUYV, MJPEG]), Some(f(1280, 720, MJPEG, 30)));
        // only slow formats: the fastest
        let slow = [f(1920, 1080, YUYV, 5), f(1280, 720, YUYV, 10)];
        assert_eq!(choose_format(&slow, &[YUYV]), Some(f(1280, 720, YUYV, 10)));
        // only full HD and more: the smallest of those
        let big = [f(3840, 2160, YUYV, 30), f(1920, 1080, YUYV, 30)];
        assert_eq!(choose_format(&big, &[YUYV]), Some(f(1920, 1080, YUYV, 30)));
        assert_eq!(choose_format(&c920, &[GRAY]), None, "nothing readable");
    }

    #[test]
    fn a_scan_takes_the_sharpest_smooth_format() {
        use nokhwa::utils::{CameraFormat, FrameFormat::*, Resolution};
        let f = |w, h, format, fps| CameraFormat::new(Resolution::new(w, h), format, fps);
        let c920 = [f(1920, 1080, MJPEG, 30), f(1280, 720, MJPEG, 30), f(1920, 1080, YUYV, 5), f(1280, 720, YUYV, 10), f(960, 720, YUYV, 15), f(640, 480, YUYV, 30)];
        assert_eq!(choose_scan_format(&c920, &[YUYV]), Some(f(640, 480, YUYV, 30)), "the slow sharp modes send nothing on a Mac");
        assert_eq!(choose_scan_format(&c920, &[YUYV, MJPEG]), Some(f(1920, 1080, MJPEG, 30)), "full HD where it can be read, unlike the avatar");
        let facetime = [f(1920, 1080, YUYV, 30), f(1280, 720, YUYV, 30), f(640, 480, YUYV, 30)];
        assert_eq!(choose_scan_format(&facetime, &[YUYV]), Some(f(1920, 1080, YUYV, 30)));
        assert_eq!(choose_scan_format(&[f(1920, 1080, YUYV, 5), f(1280, 720, YUYV, 10)], &[YUYV]), Some(f(1280, 720, YUYV, 10)), "only slow ones: the fastest");
        assert_eq!(choose_scan_format(&c920, &[GRAY]), None);
    }

    #[test]
    fn a_size_is_offered_once_at_the_top_rate_of_its_last_entry() {
        use nokhwa::utils::{CameraFormat, FrameFormat::YUYV, Resolution};
        let entry = |width, height, rates: &[f64]| ListedFormat { width, height, fourcc: YUYV, rates: rates.to_vec() };
        let fast = [5.0, 7.5, 10.0, 15.0, 20.0, 24.0, 30.000_03];
        // as the C920 lists them: each size twice, the second slower
        let c920 = [entry(640, 480, &fast), entry(640, 480, &fast), entry(800, 600, &fast), entry(800, 600, &[5.0, 7.5, 10.0, 15.0, 20.0, 24.0]), entry(1280, 720, &fast), entry(1280, 720, &[5.0, 7.5, 10.0])];
        let f = |w, h, fps| CameraFormat::new(Resolution::new(w, h), YUYV, fps);
        assert_eq!(settable_formats(&c920), vec![f(640, 480, 30), f(800, 600, 24), f(1280, 720, 10)]);
        // and the avatar takes the one that really runs at 30
        assert_eq!(choose_format(&settable_formats(&c920), &[YUYV]), Some(f(640, 480, 30)));
        // the FaceTime camera: one entry a size, a range 15–30 (only 30 can be set)
        assert_eq!(settable_formats(&[entry(1280, 720, &[15.0, 30.0])]), vec![f(1280, 720, 30)]);
        // 29.97 (older Apple cameras) is set as 29, which the binding accepts (within one)
        assert_eq!(settable_formats(&[entry(640, 480, &[29.970_000_03])]), vec![f(640, 480, 29)]);
        assert!(settable_formats(&[entry(640, 480, &[])]).is_empty());
    }

    /// On this computer, without switching any camera on (only their format lists are read): what
    /// each camera offers and which format the avatar would take. Run by hand:
    /// `cargo test cameras_here -- --ignored --nocapture`.
    #[test]
    #[ignore]
    #[cfg(target_os = "macos")]
    fn cameras_here() {
        let cameras = sorted_cameras();
        for (i, c) in cameras.iter().enumerate() {
            let offered = offered_formats(c.index());
            let chosen = offered.as_ref().ok().and_then(|o| choose_format(o, USABLE_FORMATS));
            println!("{i} {}: {} formats, chosen {chosen:?}", c.human_name(), offered.as_ref().map_or(0, |o| o.len()));
            assert!(chosen.is_some(), "camera {i} has a format for the avatar: {:?}", offered.map(|o| o.iter().map(|f| f.to_string()).collect::<Vec<_>>()));
        }
    }

    #[test]
    fn an_empty_frame_gives_a_see_through_picture_not_a_crash() {
        let pic = avatar_picture(&[], 0, 0, 8);
        assert!(pic.pixels.iter().all(|p| p.a() == 0));
    }
}
