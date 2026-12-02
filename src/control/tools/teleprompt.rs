//! `teleprompt`: the text the presenter is to speak now, shown large in the teleprompter (the script
//! window while a script plays) until the next one. Not part of the recording.

use crate::app::App;
use crate::control::tool::{spec, string, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct Teleprompt;

impl Tool for Teleprompt {
    fn name(&self) -> &'static str {
        "teleprompt"
    }
    fn returns(&self) -> &'static str {
        "Text \"teleprompter shows the text\", \"teleprompter waits for Weiter, then shows the text\" (a later one), or \"teleprompter cleared\"."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Show the text the presenter is to speak now, large and easy to read, in the teleprompter (while a script plays, the script window turns into it; it is a window of its own, so it is not recorded). It is an implicit wait: the FIRST teleprompt of a run shows at once, but every later one holds the script on the text still showing (the teleprompter shows \"Weiter\") until the presenter clicks it, then shows this text — so they read a line, press Weiter, read the next. The coming texts show faint underneath. An empty text takes it off.",
            json!({
                "text": string("What to speak now."),
            }),
            &["text"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        match Args(args).str("text") {
            Some(text) => ToolResult::from(app.agent_teleprompt(text)),
            None => ToolResult::err("need text"),
        }
    }
}
