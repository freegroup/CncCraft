//! `draw_circle`: add a circle by centre and radius. Returns the new shape id.

use crate::app::App;
use crate::control::tool::{num, spec, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct DrawCircle;

impl Tool for DrawCircle {
    fn name(&self) -> &'static str {
        "draw_circle"
    }
    fn returns(&self) -> &'static str {
        "JSON {\"id\": N} — the new circle's shape id."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Add a circle by centre (cx, cy) and radius (in the document's unit). Returns {\"id\": ...}.",
            json!({
                "cx": num("Centre x in the document's unit (from the left edge of the material)."),
                "cy": num("Centre y in the document's unit (from the bottom edge of the material)."),
                "radius": num("Radius in the document's unit."),
            }),
            &["cx", "cy", "radius"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        match (a.len("cx"), a.len("cy"), a.len("radius")) {
            (Some(cx), Some(cy), Some(r)) => ToolResult::ok(json!({"id": app.agent_circle(cx, cy, r)}).to_string()),
            _ => ToolResult::err("need cx, cy, radius"),
        }
    }
}
