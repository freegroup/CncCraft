//! `window`: report the window (size, panels, view, speed, recording) and, when width/height or a
//! platform `format` are given, resize it — a steady size for recording.

use crate::app::App;
use crate::mcp::tool::{num, one_of, spec, Args, Tool, ToolResult};
use crate::recording::VideoFormat;
use serde_json::{json, Value};

pub struct Window;

impl Tool for Window {
    fn name(&self) -> &'static str {
        "window"
    }
    fn returns(&self) -> &'static str {
        "JSON {\"width\", \"height\" (the size asked for, in points), \"video\": {\"format\", \"width\", \"height\"} or null (the size a recording will have), \"busy\", \"port\", \"panels\": {\"tools\", \"milling\"}, \"view\", \"replay_speed\", \"recording\": path or null}."
    }
    fn spec(&self) -> Value {
        let formats: Vec<String> = crate::recording::FORMATS.iter().map(|f| format!("{} = {}", f.name, f.label)).collect();
        spec(
            self.name(),
            "Report the window size, whether the cursor is still playing (busy), the MCP port, which side panels are open, the view (2d or 3d), the replay speed and the recording. With width and/or height (logical points), it resizes the window first — set a steady size before recording_start. With format it sets the window to the shape a platform prefers and a following recording_start records at that platform's size (a screen too small for it gives a smaller video of the same shape).",
            json!({
                "width": num("New window width in points (optional; keeps the current width if left out)."),
                "height": num("New window height in points (optional; keeps the current height if left out)."),
                "format": one_of(&VideoFormat::names(), &format!("Set the window to a platform's video format (instead of width/height): {}.", formats.join("; "))),
            }),
            &[],
        )
    }
    fn call(&self, app: &mut App, ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        ToolResult::from(app.agent_window(ctx, a.num("width"), a.num("height"), a.str("format")))
    }
}
