//! Every relation that is held between the shapes of a document, as one value: the distances
//! (dimensions), level/upright lines, points on lines, tangents, texts poured into an outline and
//! offset ghosts. The document, the undo snapshot, the clipboard and the file all carry this one
//! set, so a new kind of relation is one more field here — not one more parameter in every place
//! that passes the relations around.

use crate::constraints::{self, Align, Distance, OnLine, Tangent};
use crate::vector::envelope::TextFit;
use crate::{Item, Offset};
use serde::{Deserialize, Serialize};

/// All relations of a document. In a project file the lists sit side by side at the top level
/// (the distances under `constraints`, as before) and every one may be missing in older files.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConstraintSet {
    /// Distances that must hold between points and lines (dimensions, also a shape's own size).
    #[serde(default, rename = "constraints")]
    pub distances: Vec<Distance>,
    /// Lines kept level or upright.
    #[serde(default)]
    pub aligns: Vec<Align>,
    /// Points kept on a line (Coincident).
    #[serde(default)]
    pub on_lines: Vec<OnLine>,
    /// A line touching a circle or an arc.
    #[serde(default)]
    pub tangents: Vec<Tangent>,
    /// Texts poured into a closed outline ("Envelope"): attached like a constraint, so taking one
    /// off is undone like any other.
    #[serde(default)]
    pub text_fits: Vec<TextFit>,
    /// Offset relations: a ghost outline bound to a source at a fixed distance.
    #[serde(default)]
    pub offsets: Vec<Offset>,
}

impl ConstraintSet {
    /// Move the shapes until every size, distance, level/upright line, point-on-line and tangent
    /// holds (a text fit and an offset are rebuilt from their shapes elsewhere, they don't move
    /// anything). `value` gives a variable's number for a formula. Returns whether any shape changed.
    pub fn solve(&self, items: &mut [Item], value: &dyn Fn(&str) -> Option<f64>) -> bool {
        constraints::solve_all_complete(&self.distances, &self.aligns, &self.on_lines, &self.tangents, items, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_project_without_the_newer_lists_still_loads_and_the_names_in_the_file_stay() {
        // a file from before aligns, on_lines, tangents, text_fits and offsets existed
        let old: ConstraintSet = serde_json::from_str(r#"{ "constraints": [] }"#).unwrap();
        assert!(old.distances.is_empty() && old.aligns.is_empty() && old.offsets.is_empty());
        let none: ConstraintSet = serde_json::from_str("{}").unwrap();
        assert!(none.tangents.is_empty());
        // the distances are written under `constraints`, the others under their own names
        let text = serde_json::to_string(&ConstraintSet::default()).unwrap();
        for key in ["constraints", "aligns", "on_lines", "tangents", "text_fits", "offsets"] {
            assert!(text.contains(&format!("\"{key}\"")), "{key} missing in {text}");
        }
    }

    #[test]
    fn flattened_into_a_document_the_lists_sit_at_the_top_level() {
        #[derive(Serialize, Deserialize)]
        struct Doc {
            name: String,
            #[serde(flatten)]
            constraints: ConstraintSet,
        }
        let doc: Doc = serde_json::from_str(r#"{ "name": "x", "aligns": [] }"#).unwrap();
        assert_eq!(doc.name, "x");
        let back = serde_json::to_value(&doc).unwrap();
        assert!(back.get("constraints").is_some() && back.get("name").is_some());
    }
}
