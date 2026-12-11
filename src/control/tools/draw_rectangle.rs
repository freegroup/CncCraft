//! `draw_rectangle`: add a rectangle by centre and size. Returns the new shape id so a later call
//! can act on it.

use crate::app::App;
use crate::control::tool::{num, spec, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct DrawRectangle;

impl Tool for DrawRectangle {
    fn name(&self) -> &'static str {
        "draw_rectangle"
    }
    fn returns(&self) -> &'static str {
        "JSON {\"id\": N} — the new rectangle's shape id."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Add a rectangle by its centre (cx, cy) and width/height (in the document's unit); optional corner_radius (in the document's unit). Returns {\"id\": ...}.",
            json!({
                "cx": num("Centre x in the document's unit (from the left edge of the material)."),
                "cy": num("Centre y in the document's unit (from the bottom edge of the material)."),
                "width": num("Width in the document's unit."),
                "height": num("Height in the document's unit."),
                "corner_radius": num("Rounded corners: their radius in the document's unit (default 0, sharp)."),
            }),
            &["cx", "cy", "width", "height"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        match (a.len("cx"), a.len("cy"), a.len("width"), a.len("height")) {
            (Some(cx), Some(cy), Some(w), Some(h)) => {
                let id = app.agent_rectangle(cx, cy, w, h, a.len("corner_radius"));
                ToolResult::ok(json!({"id": id}).to_string())
            }
            _ => ToolResult::err("need cx, cy, width, height"),
        }
    }
}
