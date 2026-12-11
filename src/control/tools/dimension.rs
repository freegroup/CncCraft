//! `dimension`: set a distance between two shapes (a "D" dimension) with the visible mouse — D, a
//! click on each end, a click beside them to place it, the value typed into the field, D to leave.
//! Returns the two ends, the axis and the value.

use crate::app::App;
use crate::control::tool::{one_of, spec, string, Args, Tool, ToolResult};
use serde_json::{json, Value};
use shape_edit::constraints::ANCHOR_NAMES;

pub struct Dimension;

/// What a location may be, for the parameter help.
fn location(which: &str) -> Value {
    string(&format!(
        "Where on {which} the dimension hangs: a side (left, right, top, bottom — lines), the center, a corner (bottom_left, bottom_right, top_right, top_left), or on a vector node<N> / segment<N> (counted from 1). The sides and corners are those of the shape's outline box. One of: {}, node<N>, segment<N>.",
        ANCHOR_NAMES.join(", ")
    ))
}

impl Tool for Dimension {
    fn name(&self) -> &'static str {
        "dimension"
    }
    fn returns(&self) -> &'static str {
        "JSON {\"from\": {\"shape\", \"location\"}, \"to\": {\"shape\", \"location\"}, \"axis\", \"value\"} — the reference end, the end whose shape moves, how it is measured and the value set (the current distance when no value was given)."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Set a distance constraint (a \"D\" dimension) between two shapes, the way a person does it, with the visible mouse: press D, click location1 on shape1, click location2 on shape2, click beside them to place the dimension, type the value into the field that opens, Enter, and D to leave the mode. shape1 is the reference; shape2 is the one that moves until the distance holds (and keeps it from then on). A shape is its id, or plate for the material plate — the plate never moves, so it is always the reference. Two lines must be parallel; between a point and a line, or two lines, the distance is measured across the line. Both ends must be visible (else view_fit first). Returns {\"from\", \"to\", \"axis\", \"value\"}.",
            json!({
                "shape1": string("The reference shape: its id (from a drawing tool's result or the state tool), or plate."),
                "location1": location("shape1"),
                "shape2": string("The shape that moves: its id, or plate (then the two ends swap — the plate never moves)."),
                "location2": location("shape2"),
                "value": string("The distance in the document's unit: a number, or a formula or variable (e.g. 20, rand*2). Without it the distance is kept as it is now."),
                "axis": one_of(&["horizontal", "vertical", "aligned"], "Only between two points: measure across (horizontal), up (vertical) or straight (aligned). Default: the way the two points lie farther apart."),
            }),
            &["shape1", "location1", "shape2", "location2"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        let (Some(shape1), Some(shape2)) = (a.value_str("shape1"), a.value_str("shape2")) else {
            return ToolResult::err("need shape1 and shape2 (a shape id or plate)");
        };
        match (a.str("location1"), a.str("location2")) {
            (Some(l1), Some(l2)) => ToolResult::from(app.agent_dimension(&shape1, l1, &shape2, l2, a.value_str("value"), a.str("axis"))),
            _ => ToolResult::err("need location1 and location2 (left, right, top, bottom, center, a corner, node<N> or segment<N>)"),
        }
    }
}
