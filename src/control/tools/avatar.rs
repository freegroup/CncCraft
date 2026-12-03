//! `avatar`: the presenter's camera picture, round, in a corner of the window — over everything, so it
//! is in the recording and they see themself the whole time. `avatar show=<position> [camera=<n>]`
//! shows it or moves it (the camera keeps running), `avatar hide` takes it away (a recording goes on).

use crate::app::App;
use crate::control::tool::{boolean, num, one_of, spec, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct Avatar;

impl Tool for Avatar {
    fn name(&self) -> &'static str {
        "avatar"
    }
    fn returns(&self) -> &'static str {
        "Text \"avatar shows camera N at POSITION\", \"avatar moved to POSITION\", \"avatar hidden\" or \"no avatar was shown\". Whether the camera runs is in the window report (avatar.status: starting, live or failed: why)."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Show the presenter's camera picture, round and mirrored, in a corner of the window, over everything (the virtual mouse included) — so it is in the recording. show=<position> shows it, or moves it there while the camera keeps running; camera=<n> picks the camera (0 the first, default); diameter=<points> sets how wide it is drawn (default: a share of the window height). In a screen recording (recording_start area=screen) the avatar is laid over the whole screen at the same spot, so a dialog or browser can't hide it. hide takes it away; a recording goes on. When a script that showed it ends, it goes too. In a script: `avatar show=bottom_right`, `avatar show=top_left diameter=240`, `avatar hide`.",
            json!({
                "show": one_of(App::avatar_positions(), "Where: bottom_right, bottom_left, top_left or top_right."),
                "camera": num("Which camera: 0 is the first (the built-in one on a laptop), 1 the next …; default 0."),
                "diameter": num("How wide the round picture is drawn, in points; default is a share of the window height. Goes with show."),
                "hide": boolean("Take the avatar away (in a script just: avatar hide)."),
            }),
            &[],
        )
    }
    fn call(&self, app: &mut App, ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        ToolResult::from(app.agent_avatar(ctx, a.str("show"), a.bool("hide").unwrap_or(false), a.num("camera"), a.num("diameter")))
    }
}
