//! Every relation that is held between the shapes of a document, as one value: the distances
//! (dimensions), level/upright lines, points on lines, tangents, texts poured into an outline and
//! offset ghosts. The document, the undo snapshot, the clipboard and the file all carry this one
//! set, so a new kind of relation is one more field here — not one more parameter in every place
//! that passes the relations around.

use crate::constraints::{self, Align, Axis, Distance, Fix, OnLine, Tangent};
use crate::Guid;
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
    /// Points pinned to their place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixes: Vec<Fix>,
}

impl ConstraintSet {
    /// Move the shapes until every size, distance, level/upright line, point-on-line and tangent
    /// holds (a text fit and an offset are rebuilt from their shapes elsewhere, they don't move
    /// anything). `value` gives a variable's number for a formula. Returns whether any shape changed.
    pub fn solve(&self, items: &mut [Item], value: &dyn Fn(&str) -> Option<f64>) -> bool {
        // a shape with a pinned point is a reference for the others, like the plate
        let pinned = self.mark_pinned(items);
        let mut changed = constraints::solve_all_complete(&self.distances, &self.aligns, &self.on_lines, &self.tangents, items, value);
        for i in pinned {
            items[i].fixed = false;
        }
        changed |= self.hold_fixes(items);
        changed
    }

    /// Mark the shapes with a pinned point as references (`Item::fixed`); returns the ones that
    /// were not marked before, to unmark them again.
    pub fn mark_pinned(&self, items: &mut [Item]) -> Vec<usize> {
        let mut marked = Vec::new();
        for (i, it) in items.iter_mut().enumerate() {
            if !it.fixed && self.fixes.iter().any(|f| f.point.shape() == it.id) {
                it.fixed = true;
                marked.push(i);
            }
        }
        marked
    }

    /// Every pinned point back to its place. Returns whether any shape moved.
    pub fn hold_fixes(&self, items: &mut [Item]) -> bool {
        let mut changed = false;
        for f in &self.fixes {
            changed |= f.hold(items);
        }
        changed
    }

    /// Whether a relation holds the angle of the shapes `ids`, so turning them together would break
    /// it: a level or upright line, a horizontal or vertical distance, or a distance, point on a
    /// line or tangent to something that does not turn with them (another shape, the plate).
    /// Relations wholly inside the turning shapes and measured straight turn along unharmed, and so
    /// does a shape's own width or height (see [`Self::free_sizes_to_turn`]).
    pub fn pins_angle(&self, items: &[Item], ids: &[Guid]) -> bool {
        let inside = |a: Guid| ids.contains(&a);
        let touches = |a: Guid, b: Guid| inside(a) || inside(b);
        self.aligns.iter().any(|c| touches(c.a.shape(), c.b.shape()))
            || self.distances.iter().any(|c| {
                touches(c.from.shape(), c.to.shape())
                    && !own_size(items, ids, c)
                    && (c.axis != Axis::Aligned || !(inside(c.from.shape()) && inside(c.to.shape())))
            })
            || self.on_lines.iter().any(|c| inside(c.point.shape()) != inside(c.line.shape()))
            || self.tangents.iter().any(|c| inside(c.line.shape()) != inside(c.round))
    }

    /// Before the shapes `ids` are turned: a typed width or height of theirs is a horizontal or
    /// vertical distance, which no longer measures the size once the shape is slanted. It becomes
    /// the shape's own size binding instead (as a slanted shape's typed size always is), so the
    /// size stays what was typed and the shape may turn. Returns whether any changed.
    pub fn free_sizes_to_turn(&mut self, items: &mut [Item], ids: &[Guid]) -> bool {
        let mut changed = false;
        self.distances.retain(|c| {
            let Some(item) = items.iter_mut().find(|it| ids.contains(&it.id) && it.id == c.from.shape()) else { return true };
            let Some(dim) = constraints::size_dim(item, c) else { return true };
            item.bound.retain(|(d, _)| *d != dim);
            item.bound.push((dim, c.expr.clone()));
            changed = true;
            false
        });
        changed
    }
}

/// Whether `c` is the own width or height of one of the shapes `ids`.
fn own_size(items: &[Item], ids: &[Guid], c: &Distance) -> bool {
    items.iter().find(|it| it.id == c.from.shape()).is_some_and(|it| ids.contains(&it.id) && constraints::size_dim(it, c).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_point_stays_and_a_distance_to_its_shape_moves_the_other_one() {
        use crate::constraints::Anchor;
        use crate::{Editable, Rect};
        let (a, b) = (Guid::from(1), Guid::from(2));
        let mut items = vec![Item::new(a, Rect::new([10.0, 10.0], 20.0, 20.0)), Item::new(b, Rect::new([60.0, 10.0], 20.0, 20.0))];
        let mut set = ConstraintSet::default();
        set.fixes.push(Fix::here(&items, Anchor::Point(a, 0)).expect("a corner"));
        // dragged away: it comes back, whole
        items[0] = items[0].translated(5.0, 7.0);
        let value = |e: &str| e.parse().ok();
        assert!(set.solve(&mut items, &value));
        assert_eq!(items[0].bounds(), Some(([0.0, 0.0], [20.0, 20.0])));
        // a's right side 50 from b's left side, b being the one picked second: b moves, a stays
        set.distances.push(Distance { from: Anchor::Edge(a, 1), to: Anchor::Edge(b, 3), axis: Axis::Aligned, expr: "50".into(), place: [0.0, 0.0], offset: None });
        set.solve(&mut items, &value);
        assert_eq!(items[0].bounds(), Some(([0.0, 0.0], [20.0, 20.0])));
        assert!((items[1].bounds().unwrap().0[0] - 70.0).abs() < 1e-6, "{:?}", items[1].bounds());
        assert!(items.iter().all(|it| !it.fixed), "the mark is only for the solve");
    }

    #[test]
    fn a_level_line_or_a_tie_to_something_else_holds_the_angle() {
        use crate::constraints::{Anchor, Orient};
        use crate::{Path, Rect};
        let (a, b) = (Guid::from(1), Guid::from(2));
        // a: a path (it has no width of its own to bind), b: another shape
        let items = vec![
            Item::new(a, Path::new(vec![[0.0, 0.0], [20.0, 0.0], [20.0, 10.0]], false)),
            Item::new(b, Rect::new([50.0, 5.0], 20.0, 10.0)),
        ];
        let distance = |from, to, axis| Distance { from, to, axis, expr: "10".into(), place: [0.0, 0.0], offset: None };
        let mut set = ConstraintSet::default();
        assert!(!set.pins_angle(&items, &[a]), "nothing holds a free shape");
        // a straight distance between two points of the shape itself turns along
        set.distances.push(distance(Anchor::Point(a, 0), Anchor::Point(a, 1), Axis::Aligned));
        assert!(!set.pins_angle(&items, &[a]));
        // measured horizontally it no longer does
        set.distances[0].axis = Axis::Horizontal;
        assert!(set.pins_angle(&items, &[a]));
        // a straight distance to another shape: free only when both turn together
        set.distances[0] = distance(Anchor::Point(a, 0), Anchor::Point(b, 0), Axis::Aligned);
        assert!(set.pins_angle(&items, &[a]));
        assert!(!set.pins_angle(&items, &[a, b]));
        // a level line always holds it, and leaves other shapes alone
        set.distances.clear();
        set.aligns.push(Align { a: Anchor::Point(a, 0), b: Anchor::Point(a, 1), orient: Orient::Horizontal });
        assert!(set.pins_angle(&items, &[a]));
        assert!(!set.pins_angle(&items, &[b]));
    }

    #[test]
    fn a_typed_width_does_not_hold_the_angle_and_becomes_the_shapes_own_binding() {
        use crate::constraints::Anchor;
        use crate::{Dim, Rect};
        let r = Guid::from(1);
        let mut items = vec![Item::new(r, Rect::new([10.0, 5.0], 20.0, 10.0))];
        let mut set = ConstraintSet::default();
        // the width typed in: corners 0 and 1, measured horizontally
        set.distances.push(Distance { from: Anchor::Point(r, 0), to: Anchor::Point(r, 1), axis: Axis::Horizontal, expr: "breite".into(), place: [0.0, 0.0], offset: None });
        assert!(!set.pins_angle(&items, &[r]));
        assert!(set.free_sizes_to_turn(&mut items, &[r]));
        assert!(set.distances.is_empty());
        assert_eq!(items[0].bound, vec![(Dim::Width, "breite".to_string())]);
        assert!(!set.free_sizes_to_turn(&mut items, &[r]), "nothing left to free");
    }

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
