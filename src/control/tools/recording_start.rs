//! `recording_start`: begin recording an MP4 video (H.264), encoded in-app. `area=window` (default)
//! records CncCraft's own window; `area=screen` records the whole screen (macOS). Pair with
//! `recording_stop`. For `area=window` set a steady window size with `window` first.

use crate::app::App;
use crate::control::tool::{num, one_of, spec, string, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct RecordingStart;

impl Tool for RecordingStart {
    fn name(&self) -> &'static str {
        "recording_start"
    }
    fn returns(&self) -> &'static str {
        "JSON {\"recording\": path, \"fps\": N, \"sound\": bool, \"area\": \"window\"|\"screen\"}."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Start recording to an .mp4 video (H.264, encoded inside the app). area=window (the default) records only CncCraft's own window — a dialog in its own window (the plugins window) or a web browser over it are not in it. area=screen records the whole screen's visible area (without the menu bar and the Dock), so other windows, the plugins dialog and a browser are captured too; on screen the avatar is laid over everything so it is never hidden, and the desktop icons are hidden for the recording and put back (where they were) when it stops. area=screen is macOS only and needs the system's Screen Recording permission (System Settings › Privacy & Security › Screen Recording). The sound comes from the avatar: if the avatar is shown (avatar show=…) its microphone is recorded, lip-synced; with no avatar the video is silent. Stop it with recording_stop. For area=window set the window size with window first, since the video keeps the size it starts with.",
            json!({
                "file": string("Absolute path of the .mp4 file to write."),
                "area": one_of(&crate::recording::RecordingArea::NAMES, "What to capture: window (CncCraft's window, the default) or screen (the whole screen, macOS only)."),
                "fps": num("Frames per second (default 30, 1 to 60)."),
                "max_side": num("Largest side of the video in pixels (default 3840, so a Retina window keeps its full sharpness). A bigger picture is shrunk just enough, keeping its proportions; the video never exceeds 4K (3840 × 2160, or 2160 × 3840 upright), the most the encoder takes."),
            }),
            &["file"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        match a.str("file") {
            Some(file) => ToolResult::from(app.agent_recording_start(file, a.num("fps"), a.num("max_side"), a.str("area"))),
            None => ToolResult::err("need file (an absolute .mp4 path)"),
        }
    }
}
