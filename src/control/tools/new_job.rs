//! `new_job`: start a new job with a size, thickness and material.

use crate::app::App;
use crate::control::tool::{one_of, num, spec, string, Args, Tool, ToolResult};
use serde_json::{json, Value};

pub struct NewJob;

impl Tool for NewJob {
    fn name(&self) -> &'static str {
        "new_job"
    }
    fn returns(&self) -> &'static str {
        "Text \"new job\"."
    }
    fn spec(&self) -> Value {
        spec(
            self.name(),
            "Start a new job with a size, thickness and material key (e.g. Softwood, Hardwood, Plywood, MDF, Acrylic, Aluminium), in mm or, with unit=in, in inches; the unit stays fixed for the document.",
            json!({
                "width": num("Width of the material (x), in the job's unit (default 300 mm)."),
                "height": num("Height of the material (y), in the job's unit (default 200 mm)."),
                "thickness": num("Material thickness, in the job's unit (default 18 mm)."),
                "unit": one_of(&["mm", "in"], "The unit of the document: every length is written in it (default mm)."),
                "material": string("Material key from list_materials, e.g. Plywood or MDF."),
            }),
            &["width", "height"],
        )
    }
    fn call(&self, app: &mut App, _ctx: &egui::Context, args: &Value) -> ToolResult {
        let a = Args(args);
        let unit = shape_edit::units::Unit::of(a.str("unit") == Some("in"));
        let len = |key: &str, default_mm: f64| a.num(key).map_or(default_mm, |v| unit.stored(v));
        ToolResult::from(app.agent_new_job(len("width", 300.0), len("height", 200.0), len("thickness", 18.0), unit, a.str("material")))
    }
}
