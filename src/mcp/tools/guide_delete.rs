//! `guide_delete`: remove a construction line (its shapes stay put). The visible mouse glides to its
//! handle on the ruler first.

use crate::app::App;
use crate::mcp::tool::{spec, string, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct GuideDelete;

impl Tool for GuideDelete {
    fn name(&self) -> &'static str {
        "guide_delete"
    }
    fn returns(&self) -> &'static str {
        "JSON {\"deleted\": id}."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Delete a construction line by its id (from guides_list); its shapes stay put. Returns {\"deleted\": id}.",
            json!({"id": string("The construction line's id (from guide_add or guides_list): a GUID.")}),
            &["id"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        match Args(args).str("id").and_then(|s| s.parse().ok()) {
            Some(id) => ToolResult::from(app.agent_guide_delete(id)),
            None => ToolResult::err("need id"),
        }
    }
}
