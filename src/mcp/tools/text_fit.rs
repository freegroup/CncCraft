//! `text_fit`: pour a text into a closed outline ("Envelope"), or take it out again. The text then
//! fills the outline and follows every change of it, until released.

use crate::app::App;
use crate::mcp::tool::{num, spec, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct TextFit;

impl Tool for TextFit {
    fn name(&self) -> &'static str {
        "text_fit"
    }
    fn returns(&self) -> &'static str {
        "JSON {\"text\": id, \"outline\": id or null}."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Pour a text into a closed outline so it fills it (\"Envelope\"): the text bends and stretches to the shape and follows every change of it. Give the text's id and the outline's id (a closed polyline, spline, circle, ellipse, rectangle or polygon). Leave outline out to take the text back out again.",
            json!({
                "text": num("The id of the text shape."),
                "outline": num("The id of the closed shape to pour it into; leave out to release the text."),
            }),
            &["text"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        let Some(text) = a.num("text").map(|n| n as u64) else { return ToolResult::err("need text (a text shape id)") };
        ToolResult::from(app.agent_text_fit(text, a.num("outline").map(|n| n as u64)))
    }
}
