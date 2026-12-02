//! `wait`: pause the script — for a number of seconds (a beat for the viewer), or until the presenter
//! presses a key, clicks, or clicks "Weiter" in the teleprompter (`key=…`), however long they talk
//! meanwhile.

use crate::app::App;
use crate::control::tool::{num, one_of, spec, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct Wait;

impl Tool for Wait {
    fn name(&self) -> &'static str {
        "wait"
    }
    fn returns(&self) -> &'static str {
        "Text \"waiting\" (for a time) or \"waiting for KEY\"."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Pause the script. time=<seconds>: a beat for the viewer. key=…: until the presenter presses Enter or Space, clicks the left or right mouse button, or clicks the \"Weiter\" button the teleprompter shows (key=button) — the teleprompter shows that the script waits, they can go on speaking; a key or click is taken for this only (it does nothing else in the app). \"Skript abbrechen\" in the teleprompter ends the script at any time. Give either time or key.",
            json!({
                "time": num("How long to pause, in seconds (decimals allowed)."),
                "key": one_of(App::wait_key_names(), "Wait until the presenter gives this input: enter, space, maus_left (left click), maus_right (right click) or button (a \"Weiter\" button in the teleprompter)."),
                "seconds": num("The same as time (the older name)."),
            }),
            &[],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        let time = a.num("time").or(a.num("seconds"));
        ToolResult::from(match (a.str("key"), time) {
            (Some(_), Some(_)) => Err("give either time or key, not both".into()),
            (Some(key), None) => app.agent_wait_for(key),
            (None, Some(seconds)) if seconds >= 0.0 && seconds.is_finite() => app.agent_wait(seconds),
            (None, Some(seconds)) => Err(format!("time must be 0 or more seconds, not {seconds}")),
            (None, None) => Err("give time=<seconds> or key=enter|space|maus_left|maus_right|button".into()),
        })
    }
}
