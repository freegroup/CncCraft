//! The document: everything that is saved in a project and decides what is milled. It knows no
//! window.
//!
//! # Rule: a change to the file format raises its version and adds a converter
//!
//! Old project files must always open, and an older app must refuse a newer file instead of
//! misreading it or dropping what it does not know. So whatever an older app would not fully
//! understand raises the file version: a new shape or enum variant, a new field, a field renamed,
//! moved, removed or with a new meaning, units changed … In the same commit:
//!
//! 1. raise [`fileformat::CURRENT`] by one (file versions are single numbers, not the app version);
//! 2. add `fileformat/converter_<old>_to_<new>.rs` and register it in [`fileformat::registry`].
//!    When old files fit the new layout as they are (a new shape, a new field with
//!    `#[serde(default)]`), it only sets the version, like `converter_0_to_1`; when the layout of
//!    what is already there changes, it rewrites the JSON of an old file into the new layout;
//! 3. when it rewrites, add a test that opens a file of the old version and checks it comes out
//!    right.
//!
//! The chain must have no gap: a test checks that every older version has a way up.

use crate::geom::Item;
use crate::guides::Guide;
use crate::layers::Layers;
use crate::pattern::Pattern;
use crate::toolpath::{Job, Toolpath};
use shape_edit::{ConstraintSet, Guid, Offset, Resolved, Variables};

pub mod fileformat;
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

/// The document: what a project file holds and an undo step takes back, no more and no less. What
/// follows from it (worked-out values, caches, the plugins that draw) is in [`Derived`], neither
/// saved nor undone.
#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct Document {
    pub job: Job,
    pub shapes: Vec<Item>,
    pub toolpaths: Vec<Toolpath>,
    /// Named values the shape inputs can use (parametric sizes).
    #[serde(default)]
    pub vars: Variables,
    /// Every relation held between the shapes (distances, level/upright lines, points on lines,
    /// tangents, poured texts, offsets). Their lists sit at the top level of the file.
    #[serde(flatten)]
    pub cons: ConstraintSet,
    /// The layers (shown or hidden) every shape is on.
    #[serde(default)]
    pub layers: Layers,
    /// Construction lines and the shapes soft-attached to each (see [`crate::guides`]).
    #[serde(default)]
    pub guides: Vec<Guide>,
    /// The lock in the rulers' corner: locked guides can't be added, moved, edited or deleted
    /// (they still catch shapes). Open by default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guides_locked: bool,
    /// The rectangular patterns in the drawing, one per source shape (see [`Pattern`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<Pattern>,
    #[serde(skip)]
    pub derived: Derived,
}

/// What follows from the document and is kept beside it: worked out again, never saved or undone.
pub struct Derived {
    /// The variables' values.
    pub vars_resolved: Resolved,
    /// The letters poured so far, kept while their text and outline stay as they are.
    pub text_fit_cache: Vec<text_fits::Fitted>,
    /// The plugins that are there, by their key: the app's, shared with every copy.
    pub plugins: std::sync::Arc<Plugins>,
    /// What went wrong when a plugin was to draw a shape again, by the shape.
    pub plugin_problems: Problems,
}

impl Default for Derived {
    fn default() -> Derived {
        Derived { vars_resolved: Resolved::default(), text_fit_cache: vec![], plugins: Default::default(), plugin_problems: Problems::default() }
    }
}

impl Document {
    /// The document as it is now, for an undo step: without what follows from it, and the
    /// toolpaths without their worked-out moves.
    pub fn state(&self) -> Document {
        Document {
            job: self.job.clone(),
            shapes: self.shapes.clone(),
            toolpaths: self.toolpaths.iter().map(Toolpath::without_moves).collect(),
            vars: self.vars.clone(),
            cons: self.cons.clone(),
            layers: self.layers.clone(),
            guides: self.guides.clone(),
            guides_locked: self.guides_locked,
            patterns: self.patterns.clone(),
            derived: Derived::default(),
        }
    }

    /// Take `state` over (an undo, or a file opened): what follows from the document stays and is
    /// worked out again. A toolpath that is set as before keeps its moves until they are worked out.
    pub fn restore(&mut self, mut state: Document) {
        for (i, tp) in state.toolpaths.iter_mut().enumerate() {
            if let Some(old) = self.toolpaths.get(i).filter(|old| old.settings_key() == tp.settings_key()) {
                (tp.moves, tp.problems) = (old.moves.clone(), old.problems.clone());
            }
        }
        state.derived = std::mem::take(&mut self.derived);
        state.derived.text_fit_cache.clear();
        *self = state;
    }

    /// The document as a project file, or why it can't be one. Pattern copies and offset outlines
    /// are left out: they are built again from their source.
    pub fn to_file(&self) -> Result<String, String> {
        let text = self.file_text().map_err(|e| e.to_string())?;
        // WHY: serde_json writes NaN and infinity as null, which no number reads back: such a file
        // would never open again, so it is not written at all and the old file stays
        Document::from_file(&text).map_err(|e| t!("Die Datei ließe sich nicht wieder öffnen (%{e})", e = e.to_string()))?;
        Ok(text)
    }

    /// The project file's text as it is, unchecked: cheap enough to tell every half second whether
    /// the document changed.
    pub fn file_text(&self) -> Result<String, serde_json::Error> {
        let mut file = self.state();
        file.shapes = self.shapes_without_pattern_children();
        // WHY: the version comes first in the file, so a person (and an older app) sees it at once
        #[derive(serde::Serialize)]
        struct Versioned<'a> {
            format_version: u32,
            #[serde(flatten)]
            doc: &'a Document,
        }
        serde_json::to_string_pretty(&Versioned { format_version: fileformat::CURRENT, doc: &file })
    }

    /// A document from a project file; its layers put right. An older file is brought up to the
    /// current format first, a newer one is refused. Pattern copies and offset outlines come once
    /// it is settled.
    pub fn from_file(text: &str) -> Result<Document, fileformat::FileError> {
        use fileformat::FileError;
        let raw: serde_json::Value = serde_json::from_str(text).map_err(|e| FileError::Broken(e.to_string()))?;
        let current = fileformat::upgrade(raw)?;
        let mut doc: Document = serde_json::from_value(current).map_err(|e| FileError::Broken(e.to_string()))?;
        doc.layers = std::mem::take(&mut doc.layers).repaired();
        doc.layers.sync(&mut doc.shapes);
        Ok(doc)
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

    /// A project file with a bit of everything.
    const FILE: &str = include_str!("../testdata/project.cnccraft");
    /// The same as an older version wrote it, with numbers for ids.
    const NUMBERS: &str = include_str!("../testdata/project-numbers.cnccraft");

    fn json(text: &str) -> serde_json::Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_document_with_an_impossible_number_is_not_turned_into_a_file() {
        let mut doc = Document::from_file(FILE).unwrap();
        doc.job.thickness = f64::NAN;
        assert!(doc.to_file().is_err(), "NaN would be written as null, which does not open again");
        doc.job.thickness = f64::INFINITY;
        assert!(doc.to_file().is_err());
        doc.job.thickness = 18.0;
        assert!(doc.to_file().is_ok());
    }

    #[test]
    fn a_file_says_its_format_version_and_a_newer_one_is_refused() {
        let doc = Document::from_file(FILE).unwrap();
        let saved = json(&doc.to_file().unwrap());
        assert_eq!(saved["format_version"], fileformat::CURRENT);
        assert!(Document::from_file(&doc.to_file().unwrap()).is_ok(), "its own file opens again");
        let mut newer = saved.clone();
        newer["format_version"] = (fileformat::CURRENT + 1).into();
        let Err(err) = Document::from_file(&newer.to_string()) else { panic!("a newer file must be refused") };
        assert_eq!(err, fileformat::FileError::Newer { file: fileformat::CURRENT + 1, supported: fileformat::CURRENT });
    }

    #[test]
    fn a_file_with_numbers_for_ids_opens_with_everything_still_tied_together() {
        // the example file has real ids; an old number n always becomes the id that ends in n
        const REAL_TO_NUMBER: &[(&str, &str)] = &[
            ("b2b29903-55d4-43e3-a481-e8228ca0c916", "00000000-0000-0000-0000-000000000001"),
            ("efacf050-575a-4591-93c5-475d87899ae8", "00000000-0000-0000-0000-000000000002"),
            ("5415087e-7cc9-4c6e-bb15-352c6ae847f6", "00000000-0000-0000-0000-000000000003"),
            ("83917226-051a-42af-b44e-dd9b4c54289f", "00000000-0000-0000-0000-000000000004"),
            ("23bde8c0-13f1-4a2f-942e-e34226322a33", "00000000-0000-0000-0000-000000000005"),
            ("ef2e8f70-a64e-46f6-be1b-79360e6aba29", "00000000-0000-0000-0000-000000000006"),
            ("82b59847-abbc-47ce-bb15-633d10b913a5", "00000000-0000-0000-0000-000000000064"),
            ("f3b562b2-fde6-47c4-8b72-84272755a630", "00000000-0000-0000-0000-000000000001"),
        ];
        let numbered = REAL_TO_NUMBER.iter().fold(FILE.to_string(), |f, (real, number)| f.replace(real, number));
        let doc = Document::from_file(NUMBERS).expect("it opens");
        assert_eq!(json(&doc.to_file().unwrap()), json(&numbered), "each number is always the same id");
        let hole = doc.shapes[1].id;
        assert!(doc.toolpaths[0].shape_ids.contains(&hole) && doc.cons.distances[0].to.shape() == hole);
    }

    #[test]
    fn a_project_file_comes_back_as_it_was() {
        let doc = Document::from_file(FILE).expect("it opens");
        assert_eq!(doc.shapes.len(), 5);
        assert_eq!(json(&doc.to_file().unwrap()), json(FILE));
    }

    #[test]
    fn an_undo_step_takes_the_document_back_and_leaves_what_follows_from_it() {
        let mut doc = Document::from_file(FILE).unwrap();
        doc.derived.vars_resolved = doc.vars.resolve(&doc.job_vars());
        doc.toolpaths[0].moves = vec![crate::toolpath::Move { to: [1.0, 2.0, 3.0], rapid: false }];
        let before = doc.state();
        assert!(before.toolpaths[0].moves.is_empty(), "no moves in an undo step");
        doc.shapes.push(Item::new(Guid::new(), shape_edit::Circle::new([0.0, 0.0], 1.0)));
        doc.guides.clear();
        doc.restore(before);
        assert_eq!(json(&doc.to_file().unwrap()), json(FILE));
        assert_eq!(doc.derived.vars_resolved.value("loch"), Ok(16.0), "what follows from it stays");
        assert_eq!(doc.toolpaths[0].moves.len(), 1, "a toolpath set as before keeps its moves");
    }
    use crate::tools::ToolLibrary;
    use crate::toolpath::default_toolpath;
    use shape_edit::{constraints, Anchor, Axis, Distance, Editable, Rect};

    /// A 300 × 200 job with a 20 × 10 rectangle, its middle at `x`, 100.
    fn doc(x: f64) -> (Document, Guid) {
        let mut doc = Document { job: Job { width: 300.0, height: 200.0, ..Job::default() }, ..Document::default() };
        let id = Guid::new();
        doc.shapes.push(Item::new(id, Rect::new([x, 100.0], 20.0, 10.0)));
        (doc, id)
    }

    fn middle(doc: &Document, id: Guid) -> f64 {
        let (lo, hi) = doc.shapes.iter().find(|s| s.id == id).and_then(|s| s.bounds()).expect("the shape");
        (lo[0] + hi[0]) / 2.0
    }

    #[test]
    fn a_distance_from_a_construction_line_holds_the_shape_and_follows_the_line() {
        use crate::guides::{Guide, GuideAxis};
        let (mut doc, id) = doc(200.0);
        let line = Guid::new();
        doc.guides.push(Guide::new(line, GuideAxis::Vertical, 50.0));
        // the line is the reference, the rectangle's left side 30 mm right of it
        let c = Distance { from: Anchor::Edge(line, 4), to: Anchor::Edge(id, 3), axis: Axis::Aligned, expr: "30".into(), place: [0.0, 0.0], offset: None };
        assert_eq!(c.check(&doc.with_plate()), Ok(()));
        let back = Distance { from: c.to, to: c.from, ..c.clone() };
        assert!(back.check(&doc.with_plate()).is_err(), "the line never gives way");
        doc.cons.distances.push(c);
        doc.apply_constraints();
        assert!((middle(&doc, id) - 90.0).abs() < 1e-6, "{}", middle(&doc, id));
        // the line moves: the shape keeps its distance
        doc.guides[0].offset = 70.0;
        doc.apply_constraints();
        assert!((middle(&doc, id) - 110.0).abs() < 1e-6, "{}", middle(&doc, id));
        // the line goes: so does the distance, the shape stays
        doc.guides.clear();
        doc.apply_constraints();
        assert!(doc.cons.distances.is_empty() && (middle(&doc, id) - 110.0).abs() < 1e-6);
    }

    /// Keep the shape's right edge `expr` away from the plate's.
    fn keep_from_plates_right(doc: &mut Document, id: Guid, expr: &str) {
        let right = |items: &[Item], id: Guid| {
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

    fn pattern(doc: &mut Document, source: Guid) {
        let group = Guid::new();
        doc.shapes.iter_mut().for_each(|s| s.groups.push(group));
        doc.patterns.push(Pattern { source, group, cols: "3".into(), rows: "1".into(), dist_x: "25".into(), dist_y: "0".into(), circular: None });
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

    fn centres(doc: &Document) -> Vec<[f64; 2]> {
        let mut out: Vec<[f64; 2]> = doc.shapes.iter().filter_map(|s| s.bounds()).map(|(lo, hi)| [((lo[0] + hi[0]) / 2.0 * 1e6).round() / 1e6, ((lo[1] + hi[1]) / 2.0 * 1e6).round() / 1e6]).collect();
        out.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        out
    }

    #[test]
    fn a_circular_pattern_turns_copies_round_its_centre_and_follows_source_and_centre() {
        use crate::guides::{Guide, GuideAxis};
        use crate::pattern::{CenterOn, Circular};
        // a 20 × 10 rect at (150, 100), four pieces round (100, 100): radius 50
        let (mut doc, id) = doc(150.0);
        let group = Guid::new();
        doc.shapes[0].groups.push(group);
        let circular = Circular { count: "4".into(), angle: "360".into(), center: [100.0, 100.0], around: None };
        doc.patterns.push(Pattern { source: id, group, cols: "1".into(), rows: "1".into(), dist_x: "0".into(), dist_y: "0".into(), circular: Some(circular) });
        doc.settle();
        assert_eq!(centres(&doc), vec![[50.0, 100.0], [100.0, 50.0], [100.0, 150.0], [150.0, 100.0]]);
        // the copies are turned, not only moved: the one above stands upright
        let up = doc.shapes.iter().find(|s| s.bounds().is_some_and(|(lo, _)| lo[1] > 120.0)).and_then(|s| s.bounds()).unwrap();
        assert!(((up.1[0] - up.0[0]) - 10.0).abs() < 1e-6, "{up:?}");

        // the source moves out: every copy goes out to the new radius
        doc.shapes[0] = doc.shapes[0].translated(20.0, 0.0);
        doc.settle();
        assert_eq!(centres(&doc), vec![[30.0, 100.0], [100.0, 30.0], [100.0, 170.0], [170.0, 100.0]]);

        // the centre sits on two crossing guides: moving one takes the source and so all along
        let (v, h) = (Guid::new(), Guid::new());
        doc.guides.push(Guide::new(v, GuideAxis::Vertical, 100.0));
        doc.guides.push(Guide::new(h, GuideAxis::Horizontal, 100.0));
        doc.patterns[0].circular.as_mut().unwrap().around = Some(CenterOn::Guides(v, h));
        doc.guides[0].offset = 110.0;
        doc.settle();
        assert_eq!(doc.patterns[0].circular.as_ref().unwrap().center, [110.0, 100.0]);
        assert_eq!(centres(&doc), vec![[40.0, 100.0], [110.0, 30.0], [110.0, 170.0], [180.0, 100.0]], "the source went along: round (110, 100), radius still 70");

        // the source also hangs on the horizontal line (snapped to it once): moving that line
        // still moves the pattern once, not the source twice
        doc.guides[1].attach(id, crate::guides::Side::Low);
        doc.apply_guide_move(h, 110.0);
        doc.settle();
        assert_eq!(centres(&doc), vec![[40.0, 110.0], [110.0, 40.0], [110.0, 180.0], [180.0, 110.0]], "the whole pattern 10 up, radius still 70");
    }

    #[test]
    fn a_free_circular_pattern_centre_is_measured_from_and_moves_the_pattern() {
        use crate::pattern::Circular;
        // a 20 × 10 rect at (150, 100), four pieces round a free centre (100, 100): radius 50
        let (mut doc, id) = doc(150.0);
        let group = Guid::new();
        doc.shapes[0].groups.push(group);
        let circular = Circular { count: "4".into(), angle: "360".into(), center: [100.0, 100.0], around: None };
        doc.patterns.push(Pattern { source: id, group, cols: "1".into(), rows: "1".into(), dist_x: "0".into(), dist_y: "0".into(), circular: Some(circular) });
        doc.settle();
        // the centre 80 from the plate's left edge: the centre goes there, the source along
        doc.cons.distances.push(Distance { from: Anchor::Edge(constraints::PLATE, 3), to: Anchor::Point(group, 0), axis: Axis::Aligned, expr: "80".into(), place: [0.0, 0.0], offset: None });
        doc.settle();
        assert_eq!(doc.cons.distances.len(), 1, "the distance holds");
        assert_eq!(doc.patterns[0].circular.as_ref().unwrap().center, [80.0, 100.0]);
        assert_eq!(centres(&doc), vec![[30.0, 100.0], [80.0, 50.0], [80.0, 150.0], [130.0, 100.0]], "the whole pattern 20 to the left");
        // a second one, 70 from the bottom edge: both hold
        doc.cons.distances.push(Distance { from: Anchor::Edge(constraints::PLATE, 0), to: Anchor::Point(group, 0), axis: Axis::Aligned, expr: "70".into(), place: [0.0, 0.0], offset: None });
        doc.settle();
        assert_eq!(doc.cons.distances.len(), 2, "both distances hold");
        assert_eq!(doc.patterns[0].circular.as_ref().unwrap().center, [80.0, 70.0]);
        let items = doc.with_plate();
        let centre = items.iter().find(|it| it.id == group).unwrap();
        assert!((0..6).all(|k| constraints::point_of(centre, k) == Some([80.0, 70.0])), "every point of the centre item is the centre");

        // a centre on two guides can be measured too: the distance frees it and holds it
        let (v, h) = (Guid::new(), Guid::new());
        doc.guides.push(crate::guides::Guide::new(v, crate::guides::GuideAxis::Vertical, 80.0));
        doc.guides.push(crate::guides::Guide::new(h, crate::guides::GuideAxis::Horizontal, 70.0));
        doc.cons.distances.clear();
        doc.patterns[0].circular.as_mut().unwrap().around = Some(crate::pattern::CenterOn::Guides(v, h));
        doc.settle();
        doc.cons.distances.push(Distance { from: Anchor::Edge(constraints::PLATE, 3), to: Anchor::Point(group, 0), axis: Axis::Aligned, expr: "60".into(), place: [0.0, 0.0], offset: None });
        assert!(doc.cons.distances[0].check(&doc.with_plate()).is_ok(), "it can be picked");
        doc.settle();
        let c = doc.patterns[0].circular.as_ref().unwrap();
        assert_eq!((c.center, c.around), ([60.0, 70.0], None));
    }

    #[test]
    fn an_offset_outline_follows_its_source() {
        let (mut doc, id) = doc(40.0);
        let ghost = Guid::new();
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
        let ghost = Guid::new();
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
