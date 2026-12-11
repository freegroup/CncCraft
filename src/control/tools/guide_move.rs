//! `guide_move`: move a construction line to a new distance. The visible mouse plays the drag on
//! the ruler. Returns the guide id.

use crate::app::App;
use crate::control::tool::{num, spec, string, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct GuideMove;

impl Tool for GuideMove {
    fn name(&self) -> &'static str {
        "guide_move"
    }
    fn returns(&self) -> &'static str {
        "JSON {\"id\": GUID}."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Move a construction line (from guides_list) to a new distance (in the document's unit). The visible mouse drags it on the ruler; any attached shapes follow. Returns {\"id\": ...}.",
            json!({
                "id": string("The construction line's id (from guide_add or guides_list): a GUID."),
                "offset": num("The new distance in the document's unit from the left edge (vertical) or the bottom edge (horizontal)."),
            }),
            &["id", "offset"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        match (a.id("id"), a.len("offset")) {
            (Some(id), Some(offset)) => ToolResult::from(app.agent_guide_move(id, offset)),
            _ => ToolResult::err("need id and offset"),
        }
    }
}
