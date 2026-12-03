//! Recording the main window as a video: every frame the app draws — the drawing, the virtual
//! mouse, its status panel and the captions — becomes a frame of an H.264 video in an MP4 file, the
//! format TikTok and every player take. Nothing outside the program is called: the frames come from
//! egui's own screenshot of the window, are encoded with the OpenH264 encoder built into the app and
//! written by a pure-Rust MP4 writer.
//!
//! The video has a fixed frame rate. The app draws at its own pace, so each captured picture stands
//! for as many video frames as passed since the last one: a picture drawn late is repeated, extra
//! pictures are skipped — the video plays in real time. Encoding runs on a thread of its own so the
//! app never stutters while recording; [`Recorder::stop`] waits for it to finish the file.
//!
//! This module knows nothing about the app: the host asks [`Recorder::wants_frame`] whether to take a
//! screenshot, hands each picture to [`Recorder::frame`], and stops it.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

mod audio;
mod encode;
mod format;
pub mod screen;

pub use audio::{MicShared, Microphone};
pub use format::{VideoFormat, FORMATS};

/// What a recording captures: only CncCraft's own window, or the whole screen (so other windows, a
/// dialog or a web browser are in it too).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RecordingArea {
    #[default]
    Window,
    Screen,
}

impl RecordingArea {
    /// The names a script uses (`recording_start area=…`).
    pub const NAMES: [&'static str; 2] = ["window", "screen"];

    pub fn parse(name: &str) -> Option<RecordingArea> {
        match name.trim().to_ascii_lowercase().as_str() {
            "window" => Some(RecordingArea::Window),
            "screen" => Some(RecordingArea::Screen),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            RecordingArea::Window => "window",
            RecordingArea::Screen => "screen",
        }
    }
}

/// The audio track's bit rate (bits per second): plenty for spoken commentary.
const AUDIO_BITRATE: u32 = 128_000;

/// The default frame rate (frames per second).
pub const DEFAULT_FPS: u32 = 30;
/// The default largest side of the video in pixels. A Retina window (two pixels per point, e.g.
/// 2800 × 1720) is kept at its full pixel size, so text and thin lines stay sharp — halving it was
/// what made recordings look washed out. Bigger windows are shrunk just enough to fit 4K
/// (3840 × 2160, the most the encoder takes — and YouTube's top standard size).
pub const DEFAULT_MAX_SIDE: u32 = 3840;

/// What a finished recording holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub path: PathBuf,
    pub frames: u64,
    /// How many distinct pictures went in. Fewer than `frames` means some were held for several
    /// frames because the encoder fell behind — the video stutters there.
    pub pictures: u64,
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
    /// Whether the microphone was recorded into the file's audio track; when sound was asked for but
    /// could not be captured, the reason.
    pub sound: SoundResult,
}

/// How the sound came out.
#[derive(Clone, Debug, PartialEq)]
pub enum SoundResult {
    /// Sound was not asked for.
    Off,
    /// The microphone was recorded into the file.
    Recorded,
    /// Sound was asked for but could not be captured (no microphone, no permission, …): the reason.
    Failed(String),
}

/// One picture for the encoder and how many video frames it stands for.
struct Frame {
    image: Arc<egui::ColorImage>,
    repeat: u32,
}

/// A recording in progress.
pub struct Recorder {
    path: PathBuf,
    fps: u32,
    tx: Option<SyncSender<Frame>>,
    worker: Option<JoinHandle<Result<Summary, String>>>,
    /// When the first picture was taken (egui time, seconds); the clock of the video.
    started: Option<f64>,
    /// The next video frame still to be filled.
    next_frame: u64,
    /// Shared with the encoder thread: where in the microphone's timeline the video begins (the mic's
    /// elapsed seconds at the first picture), so the sound lines up with the picture (lip sync).
    /// `None` until the first picture, or when there is no avatar/mic.
    start_cell: Arc<Mutex<Option<f64>>>,
    /// The avatar's captured sound, kept to read its clock at the first picture (the sound itself is
    /// read by the encoder thread at the end).
    mic: Option<Arc<audio::MicShared>>,
}

impl Recorder {
    /// Start recording into `path` (an `.mp4` file; its folder is created if needed) at `fps` frames
    /// per second, the video's longest side at most `max_side` pixels. `mic` is the avatar's running
    /// microphone, if the avatar is shown: its sound is written as the audio track, lip-synced to the
    /// video (the avatar's picture and voice come from one source, so they stay in step). Without an
    /// avatar there is no sound — the avatar is what carries it.
    pub fn start(path: &Path, fps: u32, max_side: u32, mic: Option<Arc<audio::MicShared>>) -> Result<Recorder, String> {
        if path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() != Some("mp4") {
            return Err(format!("the file must end in .mp4: {}", path.display()));
        }
        if !(1..=60).contains(&fps) {
            return Err(format!("fps must be between 1 and 60, not {fps}"));
        }
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        // open the file now, so a bad path is reported at the start, not at the end
        let file = std::fs::File::create(path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        // a few pictures may wait for the encoder; if it falls further behind, pictures are skipped
        // (the next one stands for the skipped frames) rather than piling up in memory
        let (tx, rx) = std::sync::mpsc::sync_channel::<Frame>(6);
        let (owned, max_side) = (path.to_path_buf(), max_side.max(64));
        // where in the microphone's own timeline the video begins: the mic's elapsed seconds at the
        // first picture (set in `frame`). `None` until then, or when there is no avatar/mic.
        let start_cell: Arc<Mutex<Option<f64>>> = Arc::new(Mutex::new(None));
        let worker_cell = start_cell.clone();
        let worker_mic = mic.clone();
        let worker = std::thread::Builder::new()
            .name("cnccraft-recorder".into())
            .spawn(move || encode_all(rx, file, owned, fps, max_side, worker_mic, worker_cell))
            .map_err(|e| format!("cannot start the encoder: {e}"))?;
        Ok(Recorder { path: path.to_path_buf(), fps, tx: Some(tx), worker: Some(worker), started: None, next_frame: 0, start_cell, mic })
    }

    /// The file being written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether a picture taken at `time` (egui time, seconds) is due: a video frame has come round
    /// since the last one. Taking a screenshot only then keeps the work to the frame rate.
    pub fn wants_frame(&self, time: f64) -> bool {
        match self.started {
            None => true,
            Some(start) => self.frame_at(start, time) >= self.next_frame,
        }
    }

    /// The video frame a picture at `time` falls in.
    fn frame_at(&self, start: f64, time: f64) -> u64 {
        ((time - start).max(0.0) * self.fps as f64).floor() as u64
    }

    /// Hand over a picture of the window taken at `time`. It fills every video frame from the next
    /// one up to `time`; a picture that comes before the next frame is due is not needed.
    pub fn frame(&mut self, image: Arc<egui::ColorImage>, time: f64) {
        let first = self.started.is_none();
        let start = *self.started.get_or_insert(time);
        if first {
            // mark where in the microphone's timeline the video begins, so the sound lines up with
            // the picture (the mic runs with the avatar; this is its elapsed time at the first frame)
            if let Some(mic) = &self.mic {
                *self.start_cell.lock().unwrap() = Some(mic.elapsed());
            }
        }
        let due = self.frame_at(start, time) + 1; // frames 0..=frame_at are covered after this one
        if due <= self.next_frame {
            return;
        }
        let repeat = (due - self.next_frame) as u32;
        let Some(tx) = &self.tx else { return };
        match tx.try_send(Frame { image, repeat }) {
            Ok(()) => self.next_frame = due,
            // the encoder is busy: leave the frames open, the next picture fills them
            Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => self.tx = None,
        }
    }

    /// Whether the encoder has given up while pictures are still coming (it only ends early on an
    /// error). The host checks this every frame and calls [`Recorder::stop`] at once to learn why,
    /// so a failed recording is reported when it fails — not minutes later at the stop.
    pub fn failed(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.is_finished())
    }

    /// Stop: let the encoder finish what it has, close the file and say what it holds.
    pub fn stop(mut self) -> Result<Summary, String> {
        self.tx = None; // the encoder sees the end of the pictures
        match self.worker.take() {
            Some(worker) => worker.join().map_err(|_| "the encoder stopped unexpectedly".to_string())?,
            None => Err("the recording was not running".into()),
        }
    }
}

impl Drop for Recorder {
    /// A recording dropped without `stop` (the program closes) still finishes its file, so the video
    /// up to then can be played.
    fn drop(&mut self) {
        self.tx = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// The encoder thread: every picture in, the finished file out. When a microphone is given, its
/// sound is laid on the video's timeline (first picture at `start_cell`, the video's length), encoded
/// to AAC and written as the audio track before the file is closed.
fn encode_all(rx: Receiver<Frame>, file: std::fs::File, path: PathBuf, fps: u32, max_side: u32, mic: Option<Arc<audio::MicShared>>, start_cell: Arc<Mutex<Option<f64>>>) -> Result<Summary, String> {
    let mut video: Option<encode::Video> = None;
    let mut writer = Some(std::io::BufWriter::new(file));
    let mut pictures = 0u64;
    for frame in rx {
        pictures += 1;
        if video.is_none() {
            // the size is fixed by the first picture
            let (w, h) = encode::video_size(frame.image.size, max_side);
            video = Some(encode::Video::new(writer.take().expect("the file is handed over once"), w, h, fps)?);
        }
        let v = video.as_mut().expect("set just above");
        let rgba = v.picture(&frame.image);
        for _ in 0..frame.repeat {
            v.push(&rgba)?;
        }
    }
    match video {
        Some(mut v) => {
            let frames = v.frame_count();
            let seconds = frames as f64 / fps as f64;
            // the sound, laid on exactly the video's span so it stays in step with the picture
            let sound = match mic {
                None => SoundResult::Off,
                Some(mic) => {
                    let start = start_cell.lock().unwrap().unwrap_or(0.0);
                    match mic.take_span(start, start + seconds).and_then(|pcm| audio::encode_aac(&pcm, AUDIO_BITRATE)) {
                        Ok(aac) => match v.add_audio(&aac, AUDIO_BITRATE) {
                            Ok(()) => SoundResult::Recorded,
                            Err(e) => SoundResult::Failed(e),
                        },
                        Err(e) => SoundResult::Failed(e),
                    }
                }
            };
            let (frames, width, height) = v.finish()?;
            Ok(Summary { path, frames, pictures, seconds: frames as f64 / fps as f64, width, height, sound })
        }
        None => {
            // nothing was drawn while recording: no video to keep
            drop(writer);
            let _ = std::fs::remove_file(&path);
            Err("no picture was recorded".into())
        }
    }
}

/// Lay the round avatar picture `avatar` onto the frame `frame` so it sits over everything, its
/// top-left at (`x`, `y`) pixels, scaled to `diameter` × `diameter`, with a white ring `ring` pixels
/// wide round its edge (as the window overlay has). `avatar` is the round, soft-edged camera picture:
/// outside its circle it is see-through, so only the circle is laid on. Pixels that fall off `frame`
/// are skipped. Used for `area=screen`, where the avatar is painted into each recorded frame on top
/// of whatever is on screen — so a dialog or browser over the window never hides the presenter.
pub fn overlay_avatar(frame: &mut egui::ColorImage, avatar: &egui::ColorImage, x: i32, y: i32, diameter: u32, ring: f32) {
    let [fw, fh] = frame.size;
    let [aw, ah] = avatar.size;
    let d = diameter.max(1) as i32;
    if aw == 0 || ah == 0 {
        return;
    }
    let (r, half_ring) = (d as f32 / 2.0, ring.max(0.0) / 2.0);
    for ty in 0..d {
        let py = y + ty;
        if py < 0 || py >= fh as i32 {
            continue;
        }
        for tx in 0..d {
            let px = x + tx;
            if px < 0 || px >= fw as i32 {
                continue;
            }
            let out = (py as usize) * fw + px as usize;
            // distance from the circle's centre, to find the white ring on the rim
            let (dx, dy) = (tx as f32 + 0.5 - r, ty as f32 + 0.5 - r);
            let dist = (dx * dx + dy * dy).sqrt();
            if ring > 0.0 && (dist - r).abs() <= half_ring {
                frame.pixels[out] = egui::Color32::WHITE;
                continue;
            }
            // the camera pixel this stands for (nearest), and its coverage (alpha)
            let sx = ((tx as f32 / d as f32) * aw as f32) as usize;
            let sy = ((ty as f32 / d as f32) * ah as f32) as usize;
            let src = avatar.pixels[sy.min(ah - 1) * aw + sx.min(aw - 1)];
            let a = src.a() as u32;
            if a == 0 {
                continue;
            }
            let bg = frame.pixels[out];
            let mix = |s: u8, b: u8| (((s as u32 * a) + (b as u32 * (255 - a))) / 255) as u8;
            frame.pixels[out] = egui::Color32::from_rgb(mix(src.r(), bg.r()), mix(src.g(), bg.g()), mix(src.b(), bg.b()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain picture of the given size and colour.
    fn picture(w: usize, h: usize, shade: u8) -> Arc<egui::ColorImage> {
        Arc::new(egui::ColorImage::new([w, h], egui::Color32::from_rgb(shade, 255 - shade, 128)))
    }

    #[test]
    fn a_recording_makes_a_playable_mp4_of_the_right_length() {
        let path = std::env::temp_dir().join(format!("cnccraft-recording-test-{}.mp4", std::process::id()));
        let mut rec = Recorder::start(&path, 10, 1920, None).unwrap();
        // one second of pictures drawn at about 20 per second: 10 video frames
        for i in 0..21 {
            rec.frame(picture(320, 240, (i * 12) as u8), i as f64 * 0.05);
            // give the encoder time, as the app's frames would
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let summary = rec.stop().unwrap();
        assert_eq!((summary.width, summary.height), (320, 240));
        assert_eq!(summary.frames, 11, "frames 0..=10 of one second at 10 fps");
        assert_eq!(summary.pictures, 11, "a fresh picture for every frame: nothing held, no stutter");
        // the file is an MP4 with one H.264 video track of that many samples
        let bytes = std::fs::read(&path).unwrap();
        let size = bytes.len() as u64;
        let mp4 = mp4::Mp4Reader::read_header(std::io::Cursor::new(bytes), size).unwrap();
        let track = mp4.tracks().values().next().unwrap();
        assert_eq!(track.media_type().unwrap(), mp4::MediaType::H264);
        assert_eq!(track.sample_count(), 11);
        assert_eq!((track.width(), track.height()), (320, 240));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_late_picture_fills_the_frames_it_missed() {
        let path = std::env::temp_dir().join(format!("cnccraft-recording-gap-{}.mp4", std::process::id()));
        let mut rec = Recorder::start(&path, 30, 1920, None).unwrap();
        rec.frame(picture(64, 64, 0), 0.0);
        assert!(!rec.wants_frame(0.01), "the next frame is not due yet");
        assert!(rec.wants_frame(0.04));
        std::thread::sleep(std::time::Duration::from_millis(20));
        rec.frame(picture(64, 64, 100), 0.5); // half a second later: frames 1..=15
        let summary = rec.stop().unwrap();
        assert_eq!(summary.frames, 16);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_failing_encoder_is_noticed_at_once_and_says_why() {
        let path = std::env::temp_dir().join(format!("cnccraft-recording-fail-{}.mp4", std::process::id()));
        let mut rec = Recorder::start(&path, 30, 1920, None).unwrap();
        assert!(!rec.failed(), "a fresh recording runs");
        // a picture far too small for H.264 makes the encoder give up on the first frame
        rec.frame(picture(2, 2, 0), 0.0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !rec.failed() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(rec.failed(), "the failure shows while recording, before any stop");
        let why = rec.stop().unwrap_err();
        assert!(!why.is_empty(), "and the stop says why");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn only_mp4_files_are_written() {
        assert!(Recorder::start(Path::new("/tmp/x.mov"), 30, 1920, None).is_err());
        assert!(Recorder::start(Path::new("/tmp/x.mp4"), 0, 1920, None).is_err());
    }

    #[test]
    fn the_avatar_is_laid_on_the_frame_where_asked() {
        let mut frame = egui::ColorImage::new([8, 8], egui::Color32::BLACK);
        // a 4×4 avatar: solid red, but its top-left pixel see-through
        let mut av = egui::ColorImage::new([4, 4], egui::Color32::from_rgb(255, 0, 0));
        av.pixels[0] = egui::Color32::TRANSPARENT;
        super::overlay_avatar(&mut frame, &av, 2, 2, 4, 0.0);
        // a solid avatar pixel landed and is red
        assert_eq!(frame.pixels[3 * 8 + 3], egui::Color32::from_rgb(255, 0, 0));
        // the see-through corner left the black frame as it was
        assert_eq!(frame.pixels[2 * 8 + 2], egui::Color32::BLACK);
        // outside the placement the frame is untouched
        assert_eq!(frame.pixels[0], egui::Color32::BLACK);
    }

    #[test]
    fn the_avatar_is_clipped_at_the_frame_edge_without_panic() {
        let mut frame = egui::ColorImage::new([4, 4], egui::Color32::BLACK);
        let av = egui::ColorImage::new([4, 4], egui::Color32::WHITE);
        // placed so most of it falls off the top-left; only the bottom-right quarter lands
        super::overlay_avatar(&mut frame, &av, -2, -2, 4, 0.0);
        assert_eq!(frame.pixels[0], egui::Color32::WHITE, "the part that lands is drawn");
        assert_eq!(frame.pixels[3 * 4 + 3], egui::Color32::BLACK, "the rest is untouched");
    }

    #[test]
    fn the_white_ring_is_drawn_on_the_rim() {
        let mut frame = egui::ColorImage::new([10, 10], egui::Color32::BLACK);
        let av = egui::ColorImage::new([10, 10], egui::Color32::from_rgb(0, 0, 255));
        super::overlay_avatar(&mut frame, &av, 0, 0, 10, 2.0);
        // the middle is the blue camera picture, the rim is white
        assert_eq!(frame.pixels[5 * 10 + 5], egui::Color32::from_rgb(0, 0, 255));
        assert!(frame.pixels.iter().any(|p| *p == egui::Color32::WHITE), "a white ring on the rim");
    }
}
