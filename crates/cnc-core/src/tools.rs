//! Tool library: metric cutters with their cutting data, see MECHANICS.md. Every tool is editable.

use crate::materials::Material;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ToolKind {
    BallNose,
    EndMill,
    VBit,
    Drill,
}

impl Tool {
    /// This tool turned into a cutter of `kind`: the values that belong to the kind (tip angle,
    /// pass depth, stepover) become its defaults for the current diameter, what the user entered
    /// that fits every kind (diameter, speeds, feeds) stays. A name still made from the old kind
    /// follows the new one.
    pub fn with_kind(&self, kind: ToolKind) -> Tool {
        if kind == self.kind {
            return self.clone();
        }
        let d = self.diameter;
        let mut t = self.clone();
        t.kind = kind;
        t.angle = match kind {
            ToolKind::VBit => 90.0,
            ToolKind::Drill => 118.0,
            _ => 0.0,
        };
        // WHY: a drill pecks about its own diameter deep before it clears the chips; a cutter
        // takes a third of its diameter per pass
        t.stepdown = if kind == ToolKind::Drill { d } else { d / 3.0 };
        t.stepover = d * 0.4;
        if self.name.starts_with(self.kind.german_group()) || self.name.starts_with(&self.kind.group()) {
            t.name = format!("{} ({d} mm)", kind.german_group());
        }
        t
    }
}

impl ToolKind {
    fn from_db(k: u32) -> Option<Self> {
        match k {
            0 => Some(ToolKind::BallNose),
            1 => Some(ToolKind::EndMill),
            3 => Some(ToolKind::VBit),
            6 => Some(ToolKind::Drill),
            _ => None,
        }
    }
    /// The group's name as the source writes it (German): the key of its translations.
    pub fn german_group(&self) -> &'static str {
        match self {
            ToolKind::EndMill => "Schaftfräser",
            ToolKind::BallNose => "Kugelfräser",
            ToolKind::VBit => "V-Fräser",
            ToolKind::Drill => "Bohrer",
        }
    }
    pub fn group(&self) -> String {
        match self {
            ToolKind::EndMill => t!("Schaftfräser"),
            ToolKind::BallNose => t!("Kugelfräser"),
            ToolKind::VBit => t!("V-Fräser"),
            ToolKind::Drill => t!("Bohrer"),
        }
    }
    pub fn all() -> &'static [ToolKind] {
        &[ToolKind::EndMill, ToolKind::BallNose, ToolKind::VBit, ToolKind::Drill]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tool {
    pub name: String,
    pub kind: ToolKind,
    /// mm
    pub diameter: f64,
    /// included angle in degrees (V-bits, drills)
    pub angle: f64,
    /// mm/min
    pub feed: f64,
    pub plunge: f64,
    pub rpm: u32,
    /// pass depth, mm
    pub stepdown: f64,
    /// mm
    pub stepover: f64,
}

#[derive(Deserialize)]
struct Row {
    name: String,
    kind: u32,
    diameter: f64,
    angle: f64,
    material: String,
    feed: f64,
    plunge: f64,
    rpm: u32,
    stepdown: f64,
    stepover: f64,
}

/// One entry in the tool library: the tool and the material it is for.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolEntry {
    pub material: String,
    pub tool: Tool,
}

/// A tool's name as shown: the standard names start with the cutter's kind ("Schaftfräser (6 mm)"),
/// and that kind is translated; a name the person typed stays as it is.
pub fn shown_name(name: &str) -> String {
    shown_name_in(name, &rust_i18n::locale())
}

/// [`shown_name`] in the language `locale`.
pub fn shown_name_in(name: &str, locale: &str) -> String {
    for kind in ToolKind::all() {
        let german = kind.german_group();
        if let Some(rest) = name.strip_prefix(german) {
            if rest.is_empty() || rest.starts_with(' ') {
                return format!("{}{rest}", t!(german, locale = locale));
            }
        }
    }
    name.to_string()
}

pub struct ToolLibrary {
    pub entries: Vec<ToolEntry>,
}

impl ToolLibrary {
    fn builtins() -> Vec<ToolEntry> {
        let rows: Vec<Row> = serde_json::from_str(include_str!("../../../data/tools.json")).unwrap_or_default();
        rows.into_iter()
            .filter_map(|r| {
                let kind = ToolKind::from_db(r.kind)?;
                let feed = if r.feed > 0.0 { r.feed } else { r.plunge };
                Some(ToolEntry {
                    material: r.material,
                    tool: Tool {
                        name: r.name,
                        kind,
                        diameter: r.diameter,
                        angle: r.angle,
                        feed,
                        plunge: r.plunge,
                        rpm: r.rpm,
                        stepdown: r.stepdown,
                        stepover: r.stepover,
                    },
                })
            })
            .collect()
    }

    pub fn load() -> Self {
        ToolLibrary { entries: Self::builtins() }
    }

    /// Replace the tool list with a persisted version; falls back to builtins if the JSON is bad.
    pub fn load_from(json: &str) -> Self {
        match serde_json::from_str::<Vec<ToolEntry>>(json) {
            Ok(entries) if !entries.is_empty() => ToolLibrary { entries },
            _ => Self::load(),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.entries).unwrap_or_default()
    }

    /// Give `material` the tools of the material `from`, held within its limits (pass depth, feed,
    /// spindle speed); a material that has tools already keeps them.
    pub fn add_material(&mut self, from: &str, material: &Material) {
        if self.entries.iter().any(|e| e.material == material.key) {
            return;
        }
        let copies: Vec<ToolEntry> = self
            .entries
            .iter()
            .filter(|e| e.material == from)
            .map(|e| ToolEntry { material: material.key.clone(), tool: within_limits(&e.tool, material) })
            .collect();
        self.entries.extend(copies);
    }

    pub fn remove_material(&mut self, key: &str) {
        self.entries.retain(|e| e.material != key);
    }

    pub fn tools_for(&self, material: &str) -> Vec<&Tool> {
        self.entries.iter().filter(|e| e.material == material).map(|e| &e.tool).collect()
    }

    /// The first tool of a kind for a material whose diameter is closest to `dia`.
    pub fn pick(&self, material: &str, kind: ToolKind, dia: f64, angle: Option<f64>) -> Tool {
        let mut best: Option<&Tool> = None;
        for t in self.tools_for(material) {
            if t.kind != kind {
                continue;
            }
            if let Some(a) = angle {
                if (t.angle - a).abs() > 0.5 {
                    continue;
                }
            }
            if best.is_none_or(|b| (t.diameter - dia).abs() < (b.diameter - dia).abs()) {
                best = Some(t);
            }
        }
        best.cloned().unwrap_or(Tool {
            name: format!("{} ({dia} mm)", kind.german_group()),
            kind,
            diameter: dia,
            angle: angle.unwrap_or(90.0),
            feed: 1000.0,
            plunge: 300.0,
            rpm: 16000,
            stepdown: dia / 3.0,
            stepover: dia * 0.4,
        })
    }

    pub fn default_tool(kind: ToolKind) -> Tool {
        let dia = match kind {
            ToolKind::EndMill => 3.0,
            ToolKind::BallNose => 3.0,
            ToolKind::VBit => 6.0,
            ToolKind::Drill => 3.0,
        };
        Tool {
            name: format!("{} ({dia} mm)", kind.german_group()),
            kind,
            diameter: dia,
            angle: if kind == ToolKind::VBit { 90.0 } else if kind == ToolKind::Drill { 118.0 } else { 0.0 },
            feed: 1000.0,
            plunge: 300.0,
            rpm: 16000,
            stepdown: dia / 3.0,
            stepover: dia * 0.4,
        }
    }
}

/// `tool` with its cutting values brought within what `material` allows.
fn within_limits(tool: &Tool, material: &Material) -> Tool {
    let mut t = tool.clone();
    if t.kind != ToolKind::Drill {
        t.stepdown = t.stepdown.min(material.max_depth(t.diameter));
    }
    if material.max_feed > 0.0 {
        t.feed = t.feed.min(material.max_feed);
        t.plunge = t.plunge.min(t.feed);
    }
    t.rpm = t.rpm.clamp(material.rpm_min, material.rpm_max.max(material.rpm_min));
    t
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tool_turned_into_a_drill_gets_a_drill_tip_and_pecks() {
        let mill = ToolLibrary::default_tool(ToolKind::EndMill);
        let mut entered = mill.clone();
        entered.diameter = 8.0;
        entered.rpm = 12000;
        let drill = entered.with_kind(ToolKind::Drill);
        assert_eq!(drill.angle, 118.0);
        assert_eq!(drill.stepdown, 8.0);
        assert_eq!(drill.rpm, 12000, "what fits every kind stays");
        assert!(drill.name.starts_with("Bohrer"), "{}", drill.name);
        let mut named = entered.clone();
        named.name = "Mein Fräser".into();
        assert_eq!(named.with_kind(ToolKind::VBit).name, "Mein Fräser", "a name of its own stays");
        assert_eq!(named.with_kind(ToolKind::VBit).angle, 90.0);
    }

    use super::*;
    use crate::materials::MaterialLibrary;

    #[test]
    fn a_made_up_tool_has_the_same_name_in_every_language() {
        // the name tells tools apart, so it is stored in German and translated when shown
        let lib = ToolLibrary { entries: vec![] };
        assert_eq!(lib.pick("Softwood", ToolKind::EndMill, 3.0, None).name, "Schaftfräser (3 mm)");
        assert_eq!(ToolLibrary::default_tool(ToolKind::VBit).name, "V-Fräser (6 mm)");
    }

    #[test]
    fn the_originals_own_tools_never_trip_their_materials_warnings() {
        let materials = MaterialLibrary::load();
        let lib = ToolLibrary::load();
        for key in ["Softwood", "Hardwood", "MDF", "Acrylic"] {
            let m = materials.get(key).unwrap();
            let tools = lib.tools_for(key);
            assert!(!tools.is_empty(), "{key} has tools");
            for t in tools {
                assert!(m.feed_exceeded(t.feed).is_none() && m.feed_exceeded(t.plunge).is_none(), "{key}: {} too fast", t.name);
                assert!(m.rpm_outside(t.rpm).is_none(), "{key}: {} at {} rpm", t.name, t.rpm);
                if t.kind != ToolKind::Drill {
                    assert!(m.depth_exceeded(t.stepdown, t.diameter).is_none(), "{key}: {} too deep", t.name);
                }
            }
        }
    }

    #[test]
    fn a_new_material_gets_tools_within_its_limits() {
        let materials = MaterialLibrary::load();
        let alu = materials.get("Aluminium").unwrap();
        let mut lib = ToolLibrary::load();
        lib.add_material("Hardwood", alu);
        let tools = lib.tools_for("Aluminium");
        assert_eq!(tools.len(), lib.tools_for("Hardwood").len());
        for t in tools {
            assert!(t.feed <= alu.max_feed && t.plunge <= t.feed);
            assert!((alu.rpm_min..=alu.rpm_max).contains(&t.rpm));
            if t.kind != ToolKind::Drill {
                assert!(alu.depth_exceeded(t.stepdown, t.diameter).is_none(), "{} cuts too deep", t.name);
            }
        }
        let before = lib.entries.len();
        lib.add_material("Softwood", alu);
        assert_eq!(lib.entries.len(), before, "a material with tools keeps them");
    }
}
