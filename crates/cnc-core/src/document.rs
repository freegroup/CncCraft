//! The document: everything that is saved in a project and decides what is milled. It knows no
//! window.

use crate::geom::Item;
use crate::guides::Guide;
use crate::layers::Layers;
use crate::pattern::Pattern;
use crate::toolpath::{Job, Toolpath};
use shape_edit::{ConstraintSet, Offset, Resolved, Variables};

mod generated;
mod offsets;
mod patterns;
mod relations;
mod text_fits;
mod variables;
pub use generated::{Plugins, Problems};
pub use relations::Dropped;

/// The largest grid a pattern builds, so a stray formula can't flood the drawing.
pub const MAX_CELLS: usize = 2000;

/// The names of the values formulas may use without defining them: the job's width, height and
/// thickness.
pub const JOB_VARS: [&str; 3] = ["platte_b", "platte_l", "platte_d"];

pub struct Document {
    pub job: Job,
    pub shapes: Vec<Item>,
    /// The id the next new shape or group gets.
    pub next_id: u64,
    pub toolpaths: Vec<Toolpath>,
    /// Named values the shape inputs can use (parametric sizes), and their resolved values.
    pub vars: Variables,
    pub vars_resolved: Resolved,
    /// Every relation held between the shapes (distances, level/upright lines, points on lines,
    /// tangents, poured texts, offsets), as one set the undo, the clipboard and the file carry too.
    pub cons: ConstraintSet,
    /// The layers (shown or hidden) every shape is on.
    pub layers: Layers,
    /// Construction lines and the shapes soft-attached to each (see [`crate::guides`]).
    pub guides: Vec<Guide>,
    pub next_guide_id: u64,
    /// The lock in the rulers' corner: locked guides can't be added, moved, edited or deleted
    /// (they still catch shapes). Open by default; saved with the project.
    pub guides_locked: bool,
    /// The rectangular patterns in the drawing, one per source shape (see [`Pattern`]).
    pub patterns: Vec<Pattern>,
    /// The letters poured so far, kept while their text and outline stay as they are.
    pub text_fit_cache: Vec<text_fits::Fitted>,
    /// The plugins that are there, by their key. Not part of the project.
    pub plugins: Plugins,
    /// What went wrong when a plugin was to draw a shape again, by the shape. Not part of the project.
    pub plugin_problems: Problems,
}

impl Default for Document {
    fn default() -> Document {
        Document {
            job: Job::default(),
            shapes: vec![],
            next_id: 1,
            toolpaths: vec![],
            vars: Variables::default(),
            vars_resolved: Resolved::default(),
            cons: ConstraintSet::default(),
            layers: Layers::default(),
            guides: vec![],
            next_guide_id: 1,
            guides_locked: false,
            patterns: vec![],
            text_fit_cache: vec![],
            plugins: Plugins::default(),
            plugin_problems: Problems::default(),
        }
    }
}

impl Document {
    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Let the shapes that are driven by others follow them: what plugins draw, offset outlines and
    /// pattern copies.
    pub fn follow_shapes(&mut self) {
        self.sync_generated();
        self.sync_offsets();
        self.sync_stale_patterns();
    }

    /// Apply everything that follows from the document, so it is complete and can be milled.
    pub fn settle(&mut self) {
        self.resolve_vars(&mut vec![]);
        self.apply_constraints();
        self.follow_shapes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::ToolLibrary;
    use crate::toolpath::default_toolpath;
    use shape_edit::{constraints, Anchor, Axis, Distance, Editable, Rect};

    /// A 300 × 200 job with a 20 × 10 rectangle, its middle at `x`, 100.
    fn doc(x: f64) -> (Document, u64) {
        let mut doc = Document { job: Job { width: 300.0, height: 200.0, ..Job::default() }, ..Document::default() };
        let id = doc.new_id();
        doc.shapes.push(Item::new(id, Rect::new([x, 100.0], 20.0, 10.0)));
        (doc, id)
    }

    fn middle(doc: &Document, id: u64) -> f64 {
        let (lo, hi) = doc.shapes.iter().find(|s| s.id == id).and_then(|s| s.bounds()).expect("the shape");
        (lo[0] + hi[0]) / 2.0
    }

    /// Keep the shape's right edge `expr` away from the plate's.
    fn keep_from_plates_right(doc: &mut Document, id: u64, expr: &str) {
        let right = |items: &[Item], id: u64| {
            let item = items.iter().find(|s| s.id == id).expect("the item");
            let (_, hi) = item.bounds().expect("its bounds");
            (0..4).map(|k| Anchor::Edge(id, k)).find(|&a| {
                constraints::length_of(items, a, hi).is_some_and(|l| l.axis == Axis::Vertical) && edge_x(items, a) > hi[0] - 1e-6
            })
        };
        let items = doc.with_plate();
        let (from, to) = (right(&items, constraints::PLATE).expect("the plate's edge"), right(&items, id).expect("the shape's edge"));
        doc.cons.distances.push(Distance { from, to, axis: Axis::Aligned, expr: expr.into(), place: [0.0, 0.0], offset: None });
    }

    /// Where an upright edge lies.
    fn edge_x(items: &[Item], edge: Anchor) -> f64 {
        let l = constraints::length_of(items, edge, [0.0, 0.0]).expect("an edge");
        l.measure(items).map_or(f64::NAN, |m| m.a[0])
    }

    #[test]
    fn a_variable_used_only_in_a_distance_moves_the_shape() {
        let (mut doc, id) = doc(100.0);
        doc.vars.set("rand", "50");
        doc.settle();
        keep_from_plates_right(&mut doc, id, "rand");
        doc.settle();
        assert!((middle(&doc, id) - 240.0).abs() < 1e-6, "{}", middle(&doc, id));
        doc.vars.set("rand", "80");
        doc.settle();
        assert!((middle(&doc, id) - 210.0).abs() < 1e-6, "{}", middle(&doc, id));
    }

    #[test]
    fn a_shape_held_to_the_plate_follows_its_size() {
        let (mut doc, id) = doc(100.0);
        keep_from_plates_right(&mut doc, id, "50");
        doc.settle();
        doc.job.width = 400.0;
        doc.settle();
        assert!((middle(&doc, id) - 340.0).abs() < 1e-6, "{}", middle(&doc, id));
    }

    fn pattern(doc: &mut Document, source: u64) {
        let group = doc.new_id();
        doc.shapes.iter_mut().for_each(|s| s.groups.push(group));
        doc.patterns.push(Pattern { source, group, cols: "3".into(), rows: "1".into(), dist_x: "25".into(), dist_y: "0".into() });
    }

    #[test]
    fn the_copies_of_a_pattern_follow_a_source_moved_by_a_distance() {
        let (mut doc, id) = doc(40.0);
        pattern(&mut doc, id);
        doc.settle();
        assert_eq!(doc.shapes.len(), 3);
        keep_from_plates_right(&mut doc, id, "200");
        doc.settle();
        let mut at: Vec<f64> = doc.shapes.iter().map(|s| middle(&doc, s.id)).collect();
        at.sort_by(f64::total_cmp);
        assert!(at.iter().zip([90.0, 115.0, 140.0]).all(|(a, b)| (a - b).abs() < 1e-6), "{at:?}");
    }

    #[test]
    fn an_offset_outline_follows_its_source() {
        let (mut doc, id) = doc(40.0);
        let ghost = doc.new_id();
        doc.cons.offsets.push(Offset { source: id, ghost, dist: 5.0, expr: String::new() });
        doc.settle();
        assert!((middle(&doc, ghost) - 40.0).abs() < 1e-6);
        doc.shapes[0] = doc.shapes[0].translated(30.0, 0.0);
        doc.settle();
        assert!((middle(&doc, ghost) - 70.0).abs() < 1e-6);
    }

    #[test]
    fn a_settled_document_stays_as_it_is_and_gives_the_same_moves() {
        let (mut doc, id) = doc(100.0);
        pattern(&mut doc, id);
        keep_from_plates_right(&mut doc, id, "platte_b / 2");
        let ghost = doc.new_id();
        doc.cons.offsets.push(Offset { source: id, ghost, dist: 2.0, expr: String::new() });
        doc.settle();
        let moves = |doc: &Document| {
            let mut tp = doc.with_pattern_children(default_toolpath("pocket", &ToolLibrary::load(), &doc.job, vec![id]));
            tp.compute(&doc.job, &doc.shapes);
            tp.moves
        };
        let (shapes, before) = (doc.shapes.clone(), moves(&doc));
        assert!(!before.is_empty());
        for _ in 0..5 {
            doc.settle();
            assert!(doc.shapes == shapes, "settling again changes nothing");
            assert!(moves(&doc) == before);
        }
    }
}
