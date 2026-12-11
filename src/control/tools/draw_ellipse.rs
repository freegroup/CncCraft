//! `draw_ellipse`: add an ellipse by centre and full width/height. Returns the new shape id.

use crate::app::App;
use crate::control::tool::{num, spec, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct DrawEllipse;

impl Tool for DrawEllipse {
    fn name(&self) -> &'static str {
        "draw_ellipse"
    }
    fn returns(&self) -> &'static str {
        "JSON {\"id\": N} — the new ellipse's shape id."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Add an ellipse by centre (cx, cy) and full width/height (in the document's unit). Returns {\"id\": ...}.",
            json!({
                "cx": num("Centre x in the document's unit (from the left edge of the material)."),
                "cy": num("Centre y in the document's unit (from the bottom edge of the material)."),
                "width": num("Full width in the document's unit."),
                "height": num("Full height in the document's unit."),
            }),
            &["cx", "cy", "width", "height"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        match (a.len("cx"), a.len("cy"), a.len("width"), a.len("height")) {
            (Some(cx), Some(cy), Some(w), Some(h)) => ToolResult::ok(json!({"id": app.agent_ellipse(cx, cy, w, h)}).to_string()),
            _ => ToolResult::err("need cx, cy, width, height"),
        }
    }
}
