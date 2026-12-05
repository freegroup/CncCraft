//! `decoration` and `snap`: turn a switch of the toolbar over the drawing on or off — the
//! "Dekoration" group (origin, grid, dimensions, rulers) or the "Einrasten" group (geometry,
//! center, gap, grid). The visible mouse clicks the switch's button; nothing is clicked when it already
//! is as asked. Returns the switch, its state and whether it changed.

use crate::app::toolbar_switch::{SwitchGroup, ToolbarSwitch};
use crate::app::App;
use crate::control::tool::{boolean, one_of, spec, Args, Tool, ToolResult};
use serde_json::{json, Value};

/// The command of one toolbar group.
pub struct ToolbarSwitchTool {
    pub group: SwitchGroup,
}

impl Tool for ToolbarSwitchTool {
    fn name(&self) -> &'static str {
        match self.group {
            SwitchGroup::Decoration => "decoration",
            SwitchGroup::Snap => "snap",
        }
    }
    fn returns(&self) -> &'static str {
        "JSON {\"name\", \"on\", \"changed\"} — the switch, how it is now, and whether the mouse had to click it."
    }
    fn spec(&self) -> Value {
        let names = ToolbarSwitch::names(self.group);
        let (description, meaning) = match self.group {
            SwitchGroup::Decoration => (
                "Show or hide a decoration of the drawing with the visible mouse, as the \"Dekoration\" buttons in the toolbar do: origin (the axis cross, in 2D and 3D), grid (shows the grid lines only; snapping to them is `snap name=grid`), dimensions (\"Maße anzeigen\": the sizes and constraint values), rulers (the rulers at the edge, with the construction lines). The mouse clicks the button only when the switch is not already as asked. Returns {\"name\", \"on\", \"changed\"}.",
                "Which decoration: origin, grid, dimensions or rulers.",
            ),
            SwitchGroup::Snap => (
                "Turn a snap of the toolbar's \"Einrasten\" group on or off with the visible mouse: geometry (a shape snaps with its outline box to edges, corners and nodes of others), center (its centre to another's centre), gap (to an equal gap to a neighbour), grid (points to the nearest grid crossing, whether the grid is shown or not). The mouse clicks the button only when the switch is not already as asked. Returns {\"name\", \"on\", \"changed\"}.",
                "Which snap: geometry, center, gap or grid.",
            ),
        };
        spec(
            self.name(),
            description,
            json!({
                "name": one_of(&names, meaning),
                "on": boolean("true (default) turns it on, false turns it off."),
            }),
            &["name"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        let names = ToolbarSwitch::names(self.group).join(", ");
        let Some(name) = a.str("name") else {
            return ToolResult::err(format!("need name ({names})"));
        };
        let Some(switch) = ToolbarSwitch::named(self.group, name) else {
            return ToolResult::err(format!("unknown {} `{name}`: use {names}", self.name()));
        };
        ToolResult::from(app.agent_toolbar_switch(switch, a.bool("on").unwrap_or(true)))
    }
}
