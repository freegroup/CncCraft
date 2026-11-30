//! The main window: design tools on the left, the 2D/3D view in the middle and the
//! toolpath tools on the right, like the original.

mod agent;
mod agent_script;
mod array;
mod cursor;
mod demo;
mod update;
// The geometric constraints each live in their own file under `constraints/`, but stay direct
// children of `app` (via `#[path]`) so their `super::` still reaches the main window's state.
#[path = "app/constraints/distance.rs"]
mod distance;
#[path = "app/constraints/align.rs"]
mod align;
#[path = "app/constraints/on_line.rs"]
mod on_line;
#[path = "app/constraints/tangent.rs"]
mod tangent;
#[path = "app/constraints/text_fit.rs"]
mod text_fit;
#[path = "app/constraints/offset.rs"]
mod offset;
#[path = "dialogs/mod.rs"]
mod dialogs;
use dialogs::{dialog_buttons, dialog_group};
mod fields;
mod gcode_highlight;
mod gcode_overlay;
mod image_tools;
mod input;
mod grouping;
pub(crate) mod icons;
mod importing;
mod layers_ui;
mod layout;
mod menus;
mod menu_drive;
mod script;
mod script_ui;
mod presenter;
mod text_overlay;
pub(crate) mod toolbar_switch;
pub(crate) use text_overlay::Slot as OverlaySlot;
mod selftest;
mod selftest_vector_ops;
mod shortcuts;
mod spline_deco;
mod polyline_selection;
pub(crate) mod tooltip;
mod variables;
mod vector_ops;
mod clipboard;
mod preview;
mod project_io;
mod start_page;
mod guides;

use icons::{icon_button, icon_button_tip};
use tooltip::{Tip, WithTip};
use layout::ToolForm;

use shortcuts::Action;

use crate::mcp;

use crate::gcode;
use crate::geom::{dist, Item, Pt};
use crate::sheet;
use crate::sim::{self, Camera, HeightMap};
use crate::materials::{Material, MaterialLibrary};
use crate::tools::{Tool, ToolKind, ToolLibrary};
use crate::toolpath::{default_toolpath, Clearing, Datum, Job, Move, Side, Strategy, Toolpath, ZZero};
use crate::theme::{ink, muted, canvas, separator, ACCENT, ACCENT_DEEP, CONSTRAINT, INK, MUTED, PRIMARY, SELECT};
use egui::{Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Vec2};
use shape_edit::{
    handle_point, ops, selection_bounds, Circle, Draw, Editable, Editor as ShapeEditor, Ellipse, Flip, Gesture, Handle, Outcome, Path, Polygon,
    Rect as RectShape, Shape, SnapKind, Snapping, Text, Tool as EditTool, View,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A toolpath computation running in the background: either one new/edited toolpath or all of them
/// recomputed after a shape, layer or parameter change.
enum BgResult {
    One { tp: Toolpath, index: Option<usize> },
    All { tps: Vec<Toolpath>, gen: u64 },
}

struct BgCompute {
    rx: mpsc::Receiver<BgResult>,
    /// Which toolpath indices are being computed: `None` means all of them.
    computing: Option<usize>,
    /// Set to `true` to tell the background thread to stop early.
    cancel: Arc<AtomicBool>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DrawTool {
    Select,
    NodeEdit,
    Polyline,
    Spline,
    /// A slot: drawn like a polyline (its centre-line), milled as the swept capsule.
    Slot,
    Rect,
    Circle,
    Arc,
    Ellipse,
    Polygon,
    Text,
    /// Vector operations (their own group in the tool column, see `vector_ops`).
    Trim,
    Erase,
    Connect,
    FilletOuter,
    FilletInner,
}

impl DrawTool {
    /// One of the vector operations (they work on vectors by clicking, see `vector_ops`).
    fn is_vector_op(self) -> bool {
        matches!(self, DrawTool::Trim | DrawTool::Erase | DrawTool::Connect | DrawTool::FilletOuter | DrawTool::FilletInner)
    }

    fn tip(&self) -> String {
        match self {
            DrawTool::Select => t!("Auswählen und verschieben"),
            DrawTool::NodeEdit => t!("Knoten bearbeiten (Punkte ziehen, Doppelklick fügt ein, Entf löscht)"),
            DrawTool::Polyline => t!("Linie / Polylinie zeichnen (Doppelklick oder Enter beendet)"),
            DrawTool::Spline => t!("Spline zeichnen (Doppelklick oder Enter beendet, Klick auf Anfang schließt)"),
            DrawTool::Slot => t!("Langloch zeichnen: Mittellinie wie eine Linie (Doppelklick oder Enter beendet); Radius unter „Eigenschaften“"),
            DrawTool::Rect => t!("Rechteck zeichnen"),
            DrawTool::Circle => t!("Kreis zeichnen"),
            DrawTool::Arc => t!("Kreissegment zeichnen"),
            DrawTool::Ellipse => t!("Ellipse zeichnen"),
            DrawTool::Polygon => t!("Polygon zeichnen"),
            DrawTool::Text => t!("Text einfügen"),
            DrawTool::Trim => t!("Trennen: einen Vektor anklicken, er wird an jeder Kreuzung mit anderen Vektoren geteilt"),
            DrawTool::Erase => t!("Löschen: einen Vektor anklicken, er wird gelöscht"),
            DrawTool::Connect => t!("Verbinden: zwei Punkte nacheinander anklicken, sie werden mit einer Linie verbunden"),
            DrawTool::FilletOuter => t!("Ohr: eine Ecke anklicken, sie bekommt einen Kreis um den Eckpunkt (Radius links, jederzeit änderbar)"),
            DrawTool::FilletInner => t!("Abrunden: eine Ecke anklicken, sie wird abgerundet (Radius links, jederzeit änderbar)"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    TwoD,
    ThreeD,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Icon {
    Draw(DrawTool),
    Job,
    MirrorH,
    MirrorV,
    Center,
    Offset,
    Curves,
    /// The pattern tool: turn a shape into a rectangular grid of linked copies.
    Array,
    Union,
    Subtract,
    Intersect,
    /// Weld the loose ends of several selected vectors into one shape (distance-based, not a drawn
    /// line like Connect). Only usable with two or more shapes selected.
    Join,
    Profile,
    Pocket,
    Drill,
    VCarve,
    Cutout,
    Transform,
    Grid,
    Snap,
    /// Snap to the centre of another shape/group (two thin rings with a dot).
    SnapCenter,
    /// Snap to an equal gap/spacing (two little boxes with a measured gap between).
    SnapGap,
    ZoomFit,
    ZoomSelection,
    /// Opens the variables dialog (an f(x) button next to Job setup).
    Variables,
    /// Brings in a drawing from a file (a page marked DXF); next to the shape tools.
    ImportDxf,
    /// Make the selection one group, and take the outermost group apart (under the boolean operations).
    Group,
    Ungroup,
    /// Shows or hides the dimension lines (a switch beside grid and magnet).
    Dimensions,
    /// The dimension mode: constrain the distance between two points or a point and a line.
    Distance,
    /// Keep a line level or upright.
    Align,
    /// Keep a point on a line (Coincident).
    OnLine,
    /// Keep a line tangent to a circle/arc.
    Tangent,
    /// Show or hide the origin: the axis cross of the sheet and the zero cross of the 3D view.
    Origin,
    /// Show or hide the rulers (and, with them, the construction lines).
    Ruler,
    /// Insert a reference image on the active image layer.
    InsertImage,
    /// Calibrate the reference image (click two points, enter distance).
    Calibrate,
    /// Slot / trace milling strategy.
    Slot,
    /// Slot side: cutter on the line.
    SlotOnLine,
    /// Slot side: cutter left of the line.
    SlotLeft,
    /// Slot side: cutter right of the line.
    SlotRight,
    /// Slot cap: outer (cutter reaches endpoint).
    SlotCapOuter,
    /// Slot cap: inner (cutter stops before endpoint).
    SlotCapInner,
    /// Climb milling direction.
    ClimbMilling,
    /// Conventional milling direction.
    ConventionalMilling,
    /// Pocket clearing: offset rings from inside out.
    ClearOffset,
    /// Pocket clearing: raster lines back and forth.
    ClearRaster,
    /// Pocket clearing: continuous spiral from inside out.
    ClearSpiral,
}

/// What the right-click menu of the canvas works on: the shape under the pointer when it opened.
#[derive(Clone)]
struct ShapeMenu {
    id: u64,
    /// The file the shape was imported from, if it was.
    source: Option<shape_edit::Source>,
    grouped: bool,
}

/// What a copy carries: the shapes with their own sizes and level/upright constraints (never a
/// constraint that ties a shape to another shape or to the plate), and the toolpaths that cut
/// them.
#[derive(Clone, Default)]
struct Clip {
    items: Vec<Item>,
    distances: Vec<shape_edit::Distance>,
    aligns: Vec<shape_edit::Align>,
    on_lines: Vec<shape_edit::OnLine>,
    tangents: Vec<shape_edit::Tangent>,
    text_fits: Vec<shape_edit::vector::envelope::TextFit>,
    offsets: Vec<shape_edit::Offset>,
    toolpaths: Vec<Toolpath>,
}

impl Clip {
    fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// What the preview simulates, as the original's "Preview Type" (0x1000fa28c): all toolpaths,
/// the selected one, or the visible ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PreviewScope {
    All,
    Visible,
}

/// What the export writes, as the original's save form (0x100110f38): the selected toolpath or
/// the visible ones. When the visible ones need more than one tool, the export asks whether
/// everything goes into one file or each tool gets its own (see `toolgroups`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OutputScope {
    All,
    Visible,
}

/// What waits for the answer to "save the changes first?": closing the program, or something
/// that replaces the document.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Pending {
    Close,
    NewJob,
    Open,
    /// Open a recently used project by its path.
    OpenRecent(PathBuf),
    Example,
}

#[derive(Serialize, Deserialize)]
struct Project {
    job: Job,
    shapes: Vec<Item>,
    toolpaths: Vec<Toolpath>,
    /// Named values the sizes can use. Old project files have none.
    #[serde(default)]
    vars: shape_edit::Variables,
    /// Distances that must hold between points and lines. Old project files have none.
    #[serde(default)]
    constraints: Vec<shape_edit::Distance>,
    /// Lines kept level or upright. Old project files have none.
    #[serde(default)]
    aligns: Vec<shape_edit::Align>,
    /// Point-on-line (Coincident) constraints. Old project files have none.
    #[serde(default)]
    on_lines: Vec<shape_edit::OnLine>,
    /// Tangent constraints (a line touching a circle/arc). Old project files have none.
    #[serde(default)]
    tangents: Vec<shape_edit::Tangent>,
    /// Texts poured into a closed outline ("Envelope"). Old project files have none.
    #[serde(default)]
    text_fits: Vec<shape_edit::vector::envelope::TextFit>,
    /// Offset relations: a ghost outline bound to a source at a fixed distance. Old files have none.
    #[serde(default)]
    offsets: Vec<shape_edit::Offset>,
    /// The layers and which one is active. Old project files have one layer with everything on it.
    #[serde(default)]
    layers: crate::layers::Layers,
    #[serde(default)]
    hooks: gcode::OldPostHooks,
    #[serde(default)]
    postprocs: Vec<gcode::PostProcessor>,
    /// Construction lines. Old project files have none.
    #[serde(default)]
    guides: Vec<crate::guides::Guide>,
    /// Whether the construction lines are locked. Old project files: open.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    guides_locked: bool,
    /// Rectangular patterns (source shape + grid). Old project files have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    patterns: Vec<Pattern>,
}

struct PpDialog {
    editing: gcode::PostProcessor,
    index: Option<usize>,
    hook_tab: usize,
}

/// The material manager: a working copy of the whole list, applied when it is saved.
struct MaterialDialog {
    list: Vec<Material>,
    /// The material shown in the editor.
    index: usize,
    /// Materials added here, each with the material whose tools it starts from.
    added: Vec<(String, String)>,
    /// Materials deleted here (their tools go with them).
    removed: Vec<String>,
}

struct ToolDialog {
    editing: Tool,
    /// The tool values when the dialog opened, for change-highlight in the list.
    original: Vec<crate::tools::ToolEntry>,
    material: String,
    /// Index into `entries`; `None` = creating a new tool.
    index: Option<usize>,
    /// Working copy of the library; propagated to lib only on save.
    entries: Vec<crate::tools::ToolEntry>,
}

/// A new shape being drawn by dragging. Selecting, moving, resizing and node editing are
/// gestures of the shape editor (`shape_edit::Editor`).
struct Drawing {
    start: Pt,
    end: Pt,
}

/// Arrow keys move the selection (or the picked node) by this much; with Shift by the larger step.
const NUDGE_STEP: f64 = 1.0; // estimated
const NUDGE_STEP_BIG: f64 = 10.0; // estimated
/// Snap radius in screen pixels; the original also keeps it in whole pixels (0x100785420).
const SNAP_RADIUS_PX: f64 = 10.0; // estimated
/// The snap-radius slider's limits; the original clamps the radius to its slider (0x10054e190).
const SNAP_RADIUS_MIN_PX: f64 = 2.0; // estimated
const SNAP_RADIUS_MAX_PX: f64 = 30.0; // estimated
/// Grid spacing for grid snapping, in mm.
/// The grid spacing the original stores in its settings (vcSnapGridSpacingMM, with grid
/// snapping off and the grid hidden: vcSnapGridDoSnap 0, vcSnapGridVisible 0).
const GRID_SPACING: f64 = 5.0;
/// Angle step for turning the selection with Shift held; the original accepts 0°..90° (Spark
/// sub_100785420, which caps the step at 90.0 = 0x4056800000000000).
const ANGLE_STEP: f64 = 15.0;
/// Angle step for drawing a line/polyline with Shift held: 45° (0/45/90/…), the common pattern in
/// PowerPoint, Keynote, Sketch, Affinity and Figma, where Shift constrains a drawn line to 45°
/// increments. Still within the original's 0°..90° rule.
const LINE_ANGLE_STEP: f64 = 45.0;

/// The width (screen px) of a selected shape's solid outline (rings and open vectors). A picked or
/// hovered part of it is drawn at this same width, in another colour — it never gets thicker.
const SELECTED_OUTLINE_WIDTH: f32 = 2.0;

struct Editor {
    tp: Toolpath,
    index: Option<usize>,
    kind: &'static str,
    /// What is typed in the start and cut depth fields (a number, a formula or variables), and the
    /// behaviour they share with every number field (suggestions, cursor).
    depth_text: [String; 2],
    depth_input: input::ConstraintInput,
}

impl Editor {
    fn new(tp: Toolpath, index: Option<usize>, kind: &'static str) -> Self {
        let show = |expr: &Option<String>, value: f64| expr.clone().unwrap_or_else(|| fields::fmt(value));
        let depth_text = [show(&tp.start_expr, tp.start_depth), show(&tp.cut_expr, tp.cut_depth)];
        Editor { tp, index, kind, depth_text, depth_input: input::ConstraintInput::default() }
    }
}

/// The slowest and the fastest the simulation runs, as a multiple of real time (the slider's
/// middle is exactly real time).
pub(crate) const SIM_RATE_MIN: f64 = 1.0 / 60.0;
pub(crate) const SIM_RATE_MAX: f64 = 60.0;

struct Sim {
    hm: HeightMap,
    /// (toolpath index, moves done) while the animation runs
    anim: Option<(usize, usize)>,
    /// Machine time (seconds) that has come due but was not yet spent on moves.
    budget: f64,
    /// How far into the move being cut the cutter is (0 to 1), and where it is.
    frac: f64,
    pos: Option<[f64; 3]>,
}

impl Sim {
    fn new(hm: HeightMap, anim: Option<(usize, usize)>) -> Sim {
        Sim { hm, anim, budget: 0.0, frac: 0.0, pos: None }
    }
}

/// A rectangular pattern: a parametric grid of copies ("children") of one source shape. The
/// source and all its children share the group id `group`, so picking, moving and scaling treat
/// them as one (a "PatternShape"). The counts and the centre-to-centre distances are held as
/// text, so each takes a number, a variable or a formula like every other value field; the
/// children are rebuilt from them whenever the source moves or changes, or the variables do.
/// Children never carry their own toolpaths: a toolpath on the source is applied to every child
/// when toolpaths are worked out.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Pattern {
    /// The shape the grid is built from. Cell (0, 0) is the source itself.
    pub source: u64,
    /// The group the source and its children all belong to.
    pub group: u64,
    pub cols: String,
    pub rows: String,
    /// Centre-to-centre distance between neighbouring columns (X) and rows (Y), in millimetres.
    pub dist_x: String,
    pub dist_y: String,
}

impl Pattern {
    /// Columns and rows as whole numbers (at least 1) and the centre distances as millimetres,
    /// worked out from the texts with the given variables; `None` if any text can't be evaluated.
    pub fn resolved(&self, vars: &dyn shape_edit::calc::Lookup) -> Option<(usize, usize, f64, f64)> {
        let num = |t: &str| shape_edit::calc::eval(t.trim().trim_end_matches('=').trim(), vars).ok();
        let count = |t: &str| num(t).map(|v| v.round().max(1.0) as usize);
        Some((count(&self.cols)?, count(&self.rows)?, num(&self.dist_x)?, num(&self.dist_y)?))
    }
}

/// The open pattern dialog: the settings being edited and which source they belong to. `group` is
/// `Some` when an existing pattern is being changed (double-click on its marker), `None` for a new
/// one being created from the current selection.
pub(super) struct PatternDialog {
    pub source: u64,
    pub group: Option<u64>,
    pub cols: String,
    pub rows: String,
    pub dist_x: String,
    pub dist_y: String,
    pub error: Option<String>,
}

/// Inline editing of a fillet radius in the drawing.
pub(super) struct CornerEdit {
    pub id: u64,
    pub path: usize,
    pub node: usize,
    pub text: String,
    pub rect: Rect,
    /// The fixed screen anchor the field opened at (the corner's label centre). Used as a stable
    /// fallback so the field never creeps when the live label can't be found for a frame.
    pub at: egui::Pos2,
    pub error: Option<String>,
    /// Suggestions and cursor of the shared number field.
    pub(in crate::app) input: input::ConstraintInput,
}

pub struct App {
    job: Job,
    shapes: Vec<Item>,
    next_id: u64,
    toolpaths: Vec<Toolpath>,
    editor: Option<Editor>,
    /// A toolpath being computed in a background thread.
    bg_compute: Option<BgCompute>,
    /// Incremented whenever toolpaths are added, removed or reordered; stale batches are dropped.
    tp_gen: u64,
    lib: ToolLibrary,
    materials: MaterialLibrary,
    tool: DrawTool,
    drawing: Option<Drawing>,
    /// Selection plus move / resize / node gestures.
    edit: ShapeEditor<Item>,
    /// Whether the gesture in progress saved an undo step (dropped again if nothing changed).
    gesture_undo: bool,
    poly: Vec<Pt>,
    zoom: f32,
    origin: Pos2,
    fitted: bool,
    mode: ViewMode,
    cam: Camera,
    sim: Option<Sim>,
    /// How fast the simulation runs: 1 is real time (the machine's own pace), the slider's
    /// middle; from a sixtieth of it to sixty times.
    sim_rate: f64,
    /// Simulation quality in grid points per mm (the original's toolpath.simulation_quality).
    sim_quality: f64,
    start_page: bool,
    /// Which page of the start-page carousel is showing (0 = welcome, 1 = PatternMaster, 2 = HoruCNC).
    start_page_idx: usize,
    job_dialog: Option<(Job, bool)>,
    /// The job the person set up last (size, units, zero point, material): a new job starts from
    /// it. Remembered between runs.
    last_job: Option<Job>,
    postprocs: Vec<gcode::PostProcessor>,
    post_idx: usize,
    pp_dialog: Option<PpDialog>,
    tool_dialog: Option<ToolDialog>,
    material_dialog: Option<MaterialDialog>,
    undo: crate::commandstack::CommandStack,
    path: Option<PathBuf>,
    recent_files: Vec<PathBuf>,
    thumb_pending: u8,
    /// When the thumbnail was started (seconds), so a screenshot that never comes does not hold the program.
    thumb_started: f64,
    /// What the save-changes question had chosen (closing, a new job, ...): it waits until the
    /// thumbnail of the saved file is taken, since the window or the document would be gone by then.
    after_thumb: Option<Pending>,
    thumb_restore_mode: Option<ViewMode>,
    /// The moves of the G-code shown over the 3D view (see `gcode_overlay`).
    gcode_overlay: Option<gcode_overlay::GcodeOverlay>,
    /// The selection the toolpath list last scrolled for (it scrolls to the toolpaths of a new selection).
    tp_scrolled_for: Vec<u64>,
    /// The file of an import that could not be found when it was to be read again (shows a notice).
    import_missing: Option<String>,
    /// The shape the canvas' right-click menu was opened on (only shapes with something to offer).
    shape_menu: Option<ShapeMenu>,
    status: String,
    mouse_mm: Option<Pt>,
    /// How close two loose ends must be (mm) for the Join operation to weld them to one point.
    join_dist: f64,
    /// The rectangular patterns in the drawing, one per source shape (see [`Pattern`]).
    patterns: Vec<Pattern>,
    /// The open pattern dialog (create or edit), if any.
    pattern_dialog: Option<PatternDialog>,
    /// The virtual cursor and action queue for screen demos (see `demo`).
    demo: demo::Demo,
    /// The in-process MCP server (localhost), present only when started with `--mcp`.
    mcp: Option<mcp::Mcp>,
    /// Checks GitHub for a newer release (shown in the About window).
    update: update::Update,
    /// A pending screenshot: (path, frame counter, close the window afterwards). The command-line
    /// `--screenshot` mode closes when done; an MCP screenshot of a running app must not.
    shot: Option<(PathBuf, u32, bool)>,
    /// A video recording of the window in progress (the `recording_start` command).
    recorder: Option<crate::recording::Recorder>,
    /// The platform format the window was last set to (`window format=…`); a recording started
    /// afterwards comes out at that format's size. A plain width/height clears it.
    video_format: Option<&'static crate::recording::VideoFormat>,
    /// Why the running recording broke off, kept for the `recording_stop` that ends it.
    recording_failed: Option<String>,
    about: bool,
    /// The "Check for updates" status dialog (GridCraft-style): shown while and after a check.
    update_dialog: bool,
    /// The document as last saved, opened or created (as project text): what the changes are measured against.
    saved_text: String,
    /// "Don't save" was chosen: closing may go on.
    discard: bool,
    /// Changes would be lost by this: the question is open.
    unsaved: Option<Pending>,
    /// Whether there are unsaved changes, looked at a few times a second for the title bar.
    dirty_shown: bool,
    dirty_checked: f64,
    /// Take the saved text again after the next frame: the first frame may settle values (variables, constraints).
    rebase: bool,
    /// The export is asking how to save toolpaths that need more than one tool: their positions.
    /// With several tools: one file per tool (a ZIP) instead of everything in one file.
    export_per_tool: bool,
    /// The window for exporting the toolpaths (which ones, which post-processor) is open.
    export_dialog: bool,
    /// The window for exporting the drawing to another program's file is open, with the chosen
    /// format, its settings and which shapes.
    export_file: bool,
    export_format: usize,
    export_settings: crate::export::Settings,
    export_scope: dialogs::ExportScope,
    tools_open: bool,
    /// Snapping switches and what a drawing tool's pointer snapped to. The three move-snap policies
    /// are switched on their own or together: geometry (bounding box), centre, gap (equal spacing).
    snap_to_geometry: bool,
    snap_to_center: bool,
    snap_to_gap: bool,
    snap_grid: bool,
    grid_spacing: f64,
    snap_mark: Option<(Pt, SnapKind)>,
    /// Snap radius in whole pixels, kept between the slider's limits.
    snap_radius_px: f64,
    /// Dimension fields of a freshly drawn shape, and the text of the angle field.
    dims: Option<fields::DimEdit>,
    angle_text: String,
    /// Set by `--selftest`: synthetic mouse gestures and checks.
    selftest: Option<selftest::SelfTest>,
    /// The rectangle the self-test's variable stages work on.
    selftest_pair: Option<(u64, u64)>,
    selftest_offset_source: Option<u64>,
    selftest_rect: Option<u64>,
    /// GPU renderer for the 3D preview.
    gl3d: crate::view3d::Renderer,
    /// Draw the toolpath lines over the 3D preview.
    paths_in_3d: bool,
    /// The toolpath clicked in the list (what "selected" means for preview and export).
    tp_selected: Option<usize>,
    preview_scope: PreviewScope,
    output_scope: OutputScope,
    /// What was copied with ⌘C: shapes, their own constraints and the toolpaths that cut them.
    clipboard: Clip,
    /// The form of the tool chosen in the tool column, beside it.
    tool_form: Option<ToolForm>,
    /// What the vector operations remember between clicks (see `vector_ops`).
    vops: vector_ops::VectorOps,
    /// Folded tool column: the tool last picked in each group, and the group whose tools are
    /// open beside it (with where).
    tool_choice: [usize; layout::GROUP_COUNT],
    /// The toolpath being dragged to a new place in the list (its index), and where each row's grip
    /// was drawn last frame (for the self-test).
    tp_drag: Option<usize>,
    tp_grips: Vec<Rect>,
    /// The layer being dragged to a new position in the layer list (its index).
    layer_drag: Option<usize>,
    opacity_before_drag: Option<f32>,
    flyout: Option<(usize, Pos2)>,
    /// Named values the shape inputs can use (parametric sizes), their resolved values, and
    /// whether the variables dialog is open. `vars_dirty` triggers a re-resolve.
    vars: shape_edit::Variables,
    vars_resolved: shape_edit::Resolved,
    vars_open: bool,
    vars_dirty: bool,
    /// What happened to variables since the last frame (added, deleted, renamed), waiting for
    /// everything that depends on them to react; and what the last frame's reaction handled.
    var_events: Vec<shape_edit::VarEvent>,
    var_log: Vec<shape_edit::VarEvent>,
    /// The names the rest of the document uses for each variable (same order as `vars`): a
    /// name typed in the dialog only counts once it is valid, then users are renamed.
    vars_committed: Vec<String>,
    /// A variable just added: its name field takes the cursor (with the name selected).
    new_var: Option<variables::NewVariable>,
    /// The decorations of the 3D view (the view cube).
    view_decos: crate::viewdeco::ViewDecorations,
    /// Show the dimension lines of the selection and of constrained shapes ("Maße anzeigen").
    show_dims: bool,
    /// The dimension mode (D), the distance constraints of the document, the value being typed,
    /// where their values were drawn last frame, and whether toolpaths wait for a drag to end.
    dim_mode: Option<distance::DimMode>,
    distances: Vec<shape_edit::Distance>,
    /// The level/upright constraints, the mode that makes them (H) and where their symbols were
    /// drawn last frame.
    aligns: Vec<shape_edit::Align>,
    align_mode: Option<align::AlignMode>,
    align_labels: Vec<(usize, Rect)>,
    /// The point-on-line (Coincident) constraints, the mode that makes them, and where their
    /// symbols were drawn last frame (for choosing and deleting them).
    on_lines: Vec<shape_edit::OnLine>,
    on_line_mode: Option<on_line::OnLineMode>,
    on_line_labels: Vec<(usize, Rect)>,
    /// The tangent constraints (a line touching a circle/arc), the mode that makes them, and where
    /// their symbols were drawn last frame.
    tangents: Vec<shape_edit::Tangent>,
    tangent_mode: Option<tangent::TangentMode>,
    tangent_labels: Vec<(usize, Rect)>,
    /// Texts poured into a closed outline ("Envelope", see `constraints/text_fit.rs`), the text
    /// whose outline is being picked right now, and the last poured letters per relation (so a fit
    /// is only worked out again when the text or its outline changed).
    text_fits: Vec<shape_edit::vector::envelope::TextFit>,
    text_fit_pick: Option<u64>,
    text_fit_cache: Vec<text_fit::Fitted>,
    /// Offset relations (see `constraints/offset.rs`): each a ghost outline bound to a source at a
    /// fixed distance. The ghost is a frozen shape rebuilt from the source every frame.
    offsets: Vec<shape_edit::Offset>,
    /// While the O tool is placing an offset: the source picked, and the value being typed (+/−
    /// millimetres, like a dimension). No property panel — just this field.
    offset_edit: Option<offset::OffsetEdit>,
    /// Where each offset's value label was drawn last frame (index into `offsets`, its rect).
    offset_labels: Vec<(usize, Rect)>,
    /// The font field of a text's properties: its search words and the font previews drawn so far.
    font_picker: crate::widgets::FontPicker,
    /// Where each Envelope symbol was drawn last frame (index into `text_fits`, its rect).
    text_fit_labels: Vec<(usize, Rect)>,
    /// Construction lines and the shapes soft-attached to each (see `guides`). The guide a shape
    /// is being dragged along, while a ruler drag lasts.
    guides: Vec<crate::guides::Guide>,
    next_guide_id: u64,
    /// The guide grabbed on the ruler right now (its id), and the offset where the drag began.
    guide_drag: Option<(u64, f64)>,
    /// The guide selected on the ruler (deletable with Delete), if any.
    guide_selected: Option<u64>,
    /// The lock in the rulers' corner: locked guides can't be added, moved, edited or deleted
    /// (they still catch shapes). Open by default; saved with the project.
    guides_locked: bool,
    /// Editing a guide's distance (its id, the text, the label rect). Opened by a long press on
    /// the number, like the distance constraints.
    guide_edit: Option<guides::GuideEdit>,
    /// Tab was pressed while the guide's number field was open (taken out of the input, it takes
    /// a suggestion there, as in the distance field).
    guide_tab: bool,
    /// A Tab press taken for the open fillet-radius field.
    corner_tab: bool,
    /// A long press on a guide number in progress: the guide id and when it began.
    guide_press: Option<(u64, f64)>,
    /// Where each guide's number label was drawn last frame (for the long press).
    guide_labels: Vec<(u64, Rect)>,
    /// The visible-menu driver for MCP menu commands: the screen rect of each top-level menu button
    /// (by menu name) and each menu item (by command id), recorded while they are drawn, plus the
    /// command being driven through the menu right now. Lets an MCP menu command open the real
    /// menu with the cursor and click the item, so a recording shows what a person would do.
    menu_button_rects: std::collections::HashMap<String, Rect>,
    menu_item_rects: std::collections::HashMap<&'static str, Rect>,
    /// Where the controls the agent commands click were drawn last frame, by name: the panels' fold
    /// buttons ("panel.tools", "panel.milling") and the 2D/3D toggle ("view.toggle"). The commands
    /// move the visible mouse there and really click, like a person.
    control_rects: std::collections::HashMap<&'static str, Rect>,
    menu_drive: Option<menu_drive::MenuDrive>,
    /// Interleaves visible-cursor gestures with the changes they stand for, so an agent command only
    /// happens once the mouse has arrived (see `agent_script.rs`).
    agent_script: agent_script::AgentScript,
    /// Frames the virtual cursor has been idle (nothing playing): it hides itself after a short rest.
    cursor_idle: u32,
    /// The changing subtitle caption (the `text_subtitle` command), if one is showing.
    text_overlay: Option<text_overlay::TextOverlay>,
    /// The standing title caption (the `title_overlay` command), if one is showing.
    title_overlay: Option<text_overlay::TextOverlay>,
    distance_edit: Option<distance::DistanceEdit>,
    distance_labels: Vec<(usize, Rect)>,
    /// The dimension lines of the distances shown without their value (the faint view): they can
    /// be grabbed on the line itself.
    distance_lines: Vec<(usize, [Pos2; 2])>,
    distances_pending: bool,
    /// Which tool cursor is drawn over the drawing this frame (for the self-test).
    custom_cursor_badge: Option<cursor::Badge>,
    distance_conflicts: usize,
    /// Tab was pressed while a distance value field was open (it suggests, it doesn't type).
    distance_tab: bool,
    /// The constraint chosen by a click on its value (Entf deletes it).
    selected_constraint: Option<distance::LabelTarget>,
    label_press: Option<distance::LabelPress>,
    /// Where the shown dimension values were drawn last frame (shape, which size, place): a
    /// click on one opens it for editing.
    dim_labels: Vec<(u64, shape_edit::Dim, Rect)>,
    /// The dimension lines of sizes shown without their value (the faint view), to grab them.
    dim_lines: Vec<(u64, shape_edit::Dim, [Pos2; 2])>,
    /// Fillet radius labels drawn in the canvas: (shape_id, path_index, node_index, screen rect).
    corner_labels: Vec<(u64, usize, usize, Rect)>,
    /// Pattern source markers drawn in the canvas: (source_id, screen rect) for hover and double-click.
    pattern_markers: Vec<(u64, Rect)>,
    /// The fillet radius being edited inline: (shape_id, path_index, node_index, text, rect, error).
    corner_edit: Option<CornerEdit>,
    /// The job's size (X, Y, Z) the variables were last worked out for.
    vars_job: [f64; 3],
    /// The layer the toolpath editor window was drawn on last frame (for the self-test).
    editor_layer: Option<egui::LayerId>,
    /// Stored at the start of every frame so background work can wake the UI.
    egui_ctx: Option<egui::Context>,
    /// The open tab under the toolpath list, and whether that panel is unfolded.
    paths_open: bool,
    /// Where the drawing (or the 3D view) was laid out last frame.
    canvas_rect: Rect,
    /// A press that confirmed typed sizes is ignored by the drawing until it is let go.
    swallow_press: bool,
    /// What is drawn around and under the design (board, grid, rulers, axis cross…).
    sheet: sheet::Decorations,
    /// The "Tastenkürzel" window.
    shortcuts_open: bool,
    /// Whether the Demo window (MCP address + built-in demos) is open.
    demo_open: bool,
    /// The script window (a second window): its open flag, the script text, and the player.
    script_open: bool,
    /// Whether the script window was open last frame, so the sample is offered only on a fresh open.
    script_was_open: bool,
    script_text: String,
    script: script::Script,
    /// The presenter's aids while a script plays: the teleprompter text and a wait for their input.
    presenter: presenter::Presenter,
    /// The script editor's autocomplete state.
    script_editor: crate::scripting::editor::EditorState,
    /// The command help window (every command, its parameters and what they mean) and its search.
    command_help_open: bool,
    command_help_filter: String,
    /// When the agent guide was last copied (egui time), for the short "copied" note on its button.
    agent_md_copied: Option<f64>,
    /// The layers (shown or hidden) every shape is on.
    layers: crate::layers::Layers,
    /// The small window for a new layer, a new name or a layer being deleted.
    layer_dialog: Option<layers_ui::LayerDialog>,
    /// Review only: keep the layer list open.
    layer_open: bool,
    /// The last chosen layer type in the "new layer" dialog (persisted across restarts).
    last_layer_image: bool,
    /// Decoded image textures keyed by layer id; rebuilt when the image bytes change.
    image_textures: HashMap<u32, (egui::TextureHandle, [u32; 2])>,
    /// The calibrate-image mode: pick two points, enter distance.
    calibrate_mode: Option<image_tools::CalibrateMode>,
    /// The dark colours are in use right now.
    dark: bool,
    /// What the person chose: follow the system, light or dark (as in the original).
    theme_choice: crate::theme::Choice,
    lang: crate::lang::Lang,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shot: Option<PathBuf>, selftest: bool) -> Self {
        // the theme is remembered between runs; the review runs (screenshot, self-test) use CNCCRAFT_DARK
        let theme_choice = if shot.is_some() || selftest {
            if std::env::var("CNCCRAFT_DARK").is_ok() { crate::theme::Choice::Dark } else { crate::theme::Choice::Light }
        } else {
            cc.storage.and_then(|s| s.get_string("cnccraft_theme").or_else(|| s.get_string("funke_theme"))).map_or(crate::theme::Choice::System, |v| crate::theme::Choice::from_key(&v))
        };
        // the review runs read German unless CNCCRAFT_LANG says otherwise; else the remembered
        // language, else the system's
        let lang = if shot.is_some() || selftest {
            std::env::var("CNCCRAFT_LANG").ok().and_then(|c| crate::lang::Lang::from_code(&c)).unwrap_or(crate::lang::Lang::De)
        } else {
            cc.storage.and_then(|s| s.get_string("cnccraft_lang")).and_then(|c| crate::lang::Lang::from_code(&c)).unwrap_or_else(crate::lang::Lang::system)
        };
        lang.apply();
        if shot.is_none() && !selftest {
            crate::quit::install(&cc.egui_ctx);
        }
        let dark = theme_choice.dark(cc.egui_ctx.system_theme());
        crate::theme::apply(&cc.egui_ctx, dark);
        // a desktop CNC program has no "press and hold for a context menu": on a touchscreen egui
        // treats a held press as a long-touch and paints a filling progress bar on the field under
        // the finger (and keeps repainting for it). Turn that off so the number fields just edit.
        cc.egui_ctx.options_mut(|o| o.input_options.max_click_duration = f64::INFINITY);
        let mut app = App {
            job: Job::default(),
            shapes: vec![],
            next_id: 1,
            toolpaths: vec![],
            editor: None,
            bg_compute: None,
            tp_gen: 0,
            lib: cc.storage.and_then(|s| s.get_string("cnccraft_tools")).map_or_else(ToolLibrary::load, |json| ToolLibrary::load_from(&json)),
            materials: cc.storage.and_then(|s| s.get_string("cnccraft_materials")).map_or_else(MaterialLibrary::load, |json| MaterialLibrary::load_from(&json)),
            tool: DrawTool::Select,
            drawing: None,
            edit: ShapeEditor::default(),
            gesture_undo: false,
            poly: vec![],
            zoom: 2.0,
            origin: Pos2::ZERO,
            fitted: false,
            mode: ViewMode::TwoD,
            cam: Camera::default(),
            sim: None,
            sim_rate: cc.storage.and_then(|s| s.get_string("cnccraft_sim_rate")).and_then(|v| v.parse::<f64>().ok()).map_or(1.0, |v| v.clamp(SIM_RATE_MIN, SIM_RATE_MAX)),
            sim_quality: cc.storage.and_then(|s| s.get_string("cnccraft_sim_quality")).and_then(|v| v.parse().ok()).unwrap_or(sim::SIMULATION_QUALITY),
            start_page: true,
            start_page_idx: 0,
            job_dialog: None,
            last_job: cc.storage.and_then(|s| s.get_string("cnccraft_last_job")).and_then(|json| serde_json::from_str(&json).ok()),
            postprocs: gcode::builtins(),
            post_idx: cc.storage.and_then(|s| s.get_string("cnccraft_post_idx")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0),
            pp_dialog: None,
            tool_dialog: None,
            material_dialog: None,
            undo: crate::commandstack::CommandStack::new(100),
            path: None,
            recent_files: cc.storage
                .and_then(|s| s.get_string("cnccraft_recent"))
                .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
                .map(|v| v.into_iter().map(PathBuf::from).collect())
                .unwrap_or_default(),
            thumb_pending: 0,
            thumb_started: 0.0,
            after_thumb: None,
            thumb_restore_mode: None,
            gcode_overlay: None,
            tp_scrolled_for: Vec::new(),
            import_missing: None,
            shape_menu: None,
            status: "Bereit".into(),
            mouse_mm: None,
            join_dist: 0.5,
            patterns: Vec::new(),
            pattern_dialog: None,
            demo: demo::Demo::default(),
            mcp: mcp::start(),
            update: update::Update::default(),
            shot: shot.map(|p| (p, 0, true)),
            recorder: None,
            video_format: None,
            recording_failed: None,
            about: false,
            update_dialog: false,
            saved_text: String::new(),
            discard: false,
            unsaved: None,
            dirty_shown: false,
            dirty_checked: 0.0,
            rebase: false,
            export_per_tool: cc.storage.and_then(|s| s.get_string("cnccraft_export_per_tool")).is_some_and(|v| v == "true"),
            export_dialog: false,
            export_file: false,
            export_format: 0,
            export_settings: crate::export::Settings::default(),
            export_scope: dialogs::ExportScope::All,
            tools_open: cc.storage.and_then(|s| s.get_string("cnccraft_tools_open")).map_or(true, |v| v != "false"),
            snap_to_geometry: cc.storage.and_then(|s| s.get_string("cnccraft_snap_to_geometry")).map_or(true, |v| v != "false"),
            snap_to_center: cc.storage.and_then(|s| s.get_string("cnccraft_snap_to_center")).map_or(true, |v| v != "false"),
            snap_to_gap: cc.storage.and_then(|s| s.get_string("cnccraft_snap_to_gap")).map_or(true, |v| v != "false"),
            snap_grid: cc.storage.and_then(|s| s.get_string("cnccraft_snap_grid")).is_some_and(|v| v == "true"),
            grid_spacing: cc.storage.and_then(|s| s.get_string("cnccraft_grid_spacing")).and_then(|v| v.parse().ok()).unwrap_or(GRID_SPACING),
            snap_mark: None,
            snap_radius_px: cc.storage.and_then(|s| s.get_string("cnccraft_snap_radius")).and_then(|v| v.parse().ok()).unwrap_or(SNAP_RADIUS_PX),
            dims: None,
            angle_text: "0".into(),
            selftest: selftest.then(selftest::SelfTest::new),
            selftest_pair: None,
            selftest_offset_source: None,
            selftest_rect: None,
            gl3d: Default::default(),
            paths_in_3d: cc.storage.and_then(|s| s.get_string("cnccraft_gcode_in_3d")).is_some_and(|v| v == "true"),
            clipboard: Clip::default(),
            tool_form: None,
            vops: vector_ops::VectorOps::new(),
            tool_choice: [0; layout::GROUP_COUNT],
            tp_drag: None,
            layer_drag: None,
            opacity_before_drag: None,
            tp_selected: None,
            preview_scope: cc.storage.and_then(|s| s.get_string("cnccraft_preview_scope")).map_or(PreviewScope::Visible, |v| match v.as_str() {
                "All" => PreviewScope::All,
                _ => PreviewScope::Visible,
            }),
            output_scope: cc.storage.and_then(|s| s.get_string("cnccraft_output_scope")).map_or(OutputScope::Visible, |v| match v.as_str() {
                "All" => OutputScope::All,
                _ => OutputScope::Visible,
            }),
            tp_grips: Vec::new(),
            flyout: None,
            vars: shape_edit::Variables::default(),
            vars_resolved: shape_edit::Resolved::default(),
            vars_open: false,
            vars_dirty: true,
            var_events: Vec::new(),
            var_log: Vec::new(),
            vars_committed: Vec::new(),
            new_var: None,
            view_decos: crate::viewdeco::ViewDecorations::default(),
            show_dims: cc.storage.and_then(|s| s.get_string("cnccraft_show_dims")).is_some_and(|v| v == "true"),
            dim_mode: None,
            distances: Vec::new(),
            aligns: Vec::new(),
            align_mode: None,
            align_labels: Vec::new(),
            on_lines: Vec::new(),
            on_line_mode: None,
            on_line_labels: Vec::new(),
            tangents: Vec::new(),
            text_fits: Vec::new(),
            text_fit_pick: None,
            text_fit_cache: Vec::new(),
            offsets: Vec::new(),
            offset_edit: None,
            offset_labels: Vec::new(),
            font_picker: Default::default(),
            text_fit_labels: Vec::new(),
            tangent_mode: None,
            tangent_labels: Vec::new(),
            guides: Vec::new(),
            next_guide_id: 1,
            guide_drag: None,
            guide_selected: None,
            guides_locked: false,
            guide_edit: None,
            guide_tab: false,
            corner_tab: false,
            guide_press: None,
            guide_labels: Vec::new(),
            menu_button_rects: std::collections::HashMap::new(),
            menu_item_rects: std::collections::HashMap::new(),
            control_rects: std::collections::HashMap::new(),
            menu_drive: None,
            agent_script: agent_script::AgentScript::default(),
            cursor_idle: 0,
            text_overlay: None,
            title_overlay: None,
            distance_edit: None,
            distance_labels: Vec::new(),
            distance_lines: Vec::new(),
            distances_pending: false,
            custom_cursor_badge: None,
            distance_conflicts: 0,
            distance_tab: false,
            selected_constraint: None,
            label_press: None,
            dim_labels: Vec::new(),
            dim_lines: Vec::new(),
            corner_labels: Vec::new(),
            pattern_markers: Vec::new(),
            corner_edit: None,
            vars_job: [0.0; 3],
            editor_layer: None,
            egui_ctx: None,
            paths_open: cc.storage.and_then(|s| s.get_string("cnccraft_paths_open")).map_or(true, |v| v != "false"),
            canvas_rect: Rect::NOTHING,
            swallow_press: false,
            sheet: sheet::Decorations::default(),
            shortcuts_open: false,
            demo_open: false,
            script_open: false,
            script_was_open: false,
            // the saved script survives a restart; empty when there is none yet (the sample is
            // offered when the window first opens)
            script_text: cc.storage.and_then(|s| s.get_string("cnccraft_script")).unwrap_or_default(),
            script: script::Script::default(),
            presenter: Default::default(),
            script_editor: crate::scripting::editor::EditorState::default(),
            command_help_open: false,
            command_help_filter: String::new(),
            agent_md_copied: None,
            dark,
            theme_choice,
            lang,
            layers: crate::layers::Layers::default(),
            layer_dialog: None,
            layer_open: false,
            last_layer_image: cc.storage.and_then(|s| s.get_string("cnccraft_layer_type")).is_some_and(|v| v == "image"),
            image_textures: HashMap::new(),
            calibrate_mode: None,
        };
        // shipped materials the tool library has no tools for start from the hardwood tools, held
        // within their own limits
        for m in app.materials.list.iter().filter(|m| m.builtin) {
            app.lib.add_material("Hardwood", m);
        }
        app.post_idx = app.post_idx.min(app.postprocs.len().saturating_sub(1));
        if cc.storage.and_then(|s| s.get_string("cnccraft_cam_perspective")).is_some_and(|v| v == "true") {
            app.cam.perspective = true;
        }
        if app.shot.is_some() || app.selftest.is_some() {
            app.load_example();
            // the cutter-path overlay starts off for screenshots, so only the shot that asks for it
            // (CNCCRAFT_SHOW_GCODE, applied below) shows the bands and the others stay uncluttered
            app.paths_in_3d = false;
            // for the review screenshot: show the start page (with the sister-app cards) if asked
            if std::env::var("CNCCRAFT_SHOW_START").is_ok() {
                app.start_page = true;
            }
            // for the review screenshot: show the job dialog if asked, so its look is visible
            // the example cut from another material (its key), to review its look
            if let Ok(key) = std::env::var("CNCCRAFT_MATERIAL") {
                app.job.material = key;
            }
            if std::env::var("CNCCRAFT_SHOW_DIALOG").is_ok() {
                app.job_dialog = Some((app.job.clone(), true));
            }
            // the material manager on the job's material
            if std::env::var("CNCCRAFT_SHOW_MATERIALS").is_ok() {
                let key = app.job.material.clone();
                app.open_material_dialog(&key);
            }
            // the variables dialog with a few variables (one broken), to review it
            if std::env::var("CNCCRAFT_SHOW_VARS").is_ok() {
                app.vars.set("hoehe", "40");
                app.vars.set("rand", "hoehe/4");
                app.vars.set("breite", "platte_b - 2*rand");
                app.vars.set("kaputt", "gibtsnicht + 1");
                app.vars_open = true;
            }
            // three layers, the text's switched off, the list open, to review it
            if std::env::var("CNCCRAFT_SHOW_LAYERS").is_ok() {
                let text = app.shapes.iter().find(|s| matches!(s.shape, Shape::Text(_))).map(|s| s.id);
                let l2 = app.layers.add("Beschriftung");
                let l3 = app.layers.add("Bohrungen");
                app.layers.set_locked(l3, true);
                app.shapes.iter_mut().filter(|s| matches!(s.shape, Shape::Circle(_))).for_each(|s| s.layer = l3);
                app.layers.activate(1);
                if let Some(t) = text {
                    app.shapes.iter_mut().filter(|s| s.id == t).for_each(|s| s.layer = l2);
                }
                app.layers.set_visible(l2, false);
                app.layer_open = true;
            }
            // a rectangle whose width is tied to a variable, with the dimensions switched on
            if std::env::var("CNCCRAFT_SHOW_CONSTRAINT").is_ok() {
                app.vars.set("breite", "90");
                let id = app.add_shape(RectShape::new([100.0, 160.0], 10.0, 20.0));
                if let Some(it) = app.shapes.iter_mut().find(|s| s.id == id) {
                    it.bound = vec![(shape_edit::Dim::Width, "breite".into())];
                }
                app.vars_dirty = true;
                app.edit.selection = vec![id];
                app.show_dims = true;
            }
            // the toolpath form with a depth formula, to review it
            if std::env::var("CNCCRAFT_SHOW_DEPTH").is_ok() {
                let mut tp = default_toolpath("cutout", &app.lib, &app.job, vec![]);
                tp.cut_expr = Some("platte_d/2".into());
                tp.start_expr = Some("plat".into());
                app.editor = Some(Editor::new(tp, None, "cutout"));
                app.vars_dirty = true;
            }
            // the toolpath editor of a pocket, to review its operation icon in the header
            // the editor of one kind of toolpath (CNCCRAFT_SHOW_EDITOR=pocket, slot, profile …),
            // to review its form and its operation icon
            if let Ok(kind) = std::env::var("CNCCRAFT_SHOW_EDITOR") {
                let kind = ["profile", "cutout", "pocket", "slot", "drill", "vcarve"].into_iter().find(|k| *k == kind).unwrap_or("pocket");
                let tp = default_toolpath(kind, &app.lib, &app.job, vec![]);
                app.editor = Some(Editor::new(tp, Some(0), kind));
                app.vars_dirty = true;
            }
            // the pattern dialog, opened on the example hexagon, to review it
            if std::env::var("CNCCRAFT_SHOW_ARRAY").is_ok() {
                if let Some(hex) = app.shapes.iter().find(|s| matches!(s.shape, shape_edit::Shape::Polygon(_))).map(|s| s.id) {
                    app.edit.selection = vec![hex];
                    app.open_pattern_dialog(hex);
                }
            }
            // an applied pattern, to review the ghost children and the source marker
            if std::env::var("CNCCRAFT_SHOW_PATTERN").is_ok() {
                if let Some(hex) = app.shapes.iter().find(|s| matches!(s.shape, shape_edit::Shape::Polygon(_))).map(|s| s.id) {
                    app.edit.selection = vec![hex];
                    let d = PatternDialog { source: hex, group: None, cols: "3".into(), rows: "2".into(), dist_x: "40".into(), dist_y: "40".into(), error: None };
                    app.apply_pattern_dialog(&d);
                }
            }
            // a line or a circle selected, to review their selection feedback
            if let Ok(what) = std::env::var("CNCCRAFT_SHOW_STYLE") {
                let id = if what == "circle" { app.add_shape(Circle::new([200.0, 150.0], 20.0)) } else { app.add_shape(shape_edit::Path::new(vec![[170.0, 140.0], [260.0, 165.0]], false)) };
                app.edit.selection = vec![id];
            }
            // a vector kept level, and a rectangle's side, to review the symbols
            if std::env::var("CNCCRAFT_SHOW_ALIGN").is_ok() {
                let id = app.add_shape(shape_edit::Path::new(vec![[200.0, 150.0], [270.0, 158.0], [270.0, 178.0]], false));
                app.aligns.push(shape_edit::Align { a: shape_edit::Anchor::Point(id, 5), b: shape_edit::Anchor::Point(id, 6), orient: shape_edit::Orient::Horizontal });
                app.aligns.push(shape_edit::Align { a: shape_edit::Anchor::Point(id, 6), b: shape_edit::Anchor::Point(id, 7), orient: shape_edit::Orient::Vertical });
                app.show_dims = true;
            }
            // the "Neue Variable" dialog, to review it
            if std::env::var("CNCCRAFT_SHOW_NEWVAR").is_ok() {
                app.vars.set("breite", "300");
                app.open_new_variable();
                if let Some(nv) = &mut app.new_var {
                    nv.name = "hoehe".into();
                    nv.expr = "breite/6".into();
                    nv.input.select = None;
                }
            }
            // two rectangles with a horizontal distance and one from the plate's left edge
            if std::env::var("CNCCRAFT_SHOW_DISTANCE").is_ok() {
                // a rectangle with a set width: its top and bottom side show black
                let f = app.add_shape(RectShape::new([220.0, 150.0], 50.0, 30.0));
                app.distances.push(shape_edit::Distance { from: shape_edit::Anchor::Point(f, 0), to: shape_edit::Anchor::Point(f, 1), axis: shape_edit::Axis::Horizontal, expr: "50".into(), place: [220.0, 130.0], offset: None });
                let a = app.add_shape(RectShape::new([60.0, 70.0], 40.0, 30.0));
                let b = app.add_shape(RectShape::new([150.0, 90.0], 30.0, 30.0));
                app.distances.push(shape_edit::Distance { from: shape_edit::Anchor::Point(a, 1), to: shape_edit::Anchor::Point(b, 0), axis: shape_edit::Axis::Horizontal, expr: "breite/2".into(), place: [110.0, 140.0], offset: None });
                app.distances.push(shape_edit::Distance { from: shape_edit::Anchor::Edge(shape_edit::constraints::PLATE, 3), to: shape_edit::Anchor::Point(a, 0), axis: shape_edit::Axis::Aligned, expr: "25".into(), place: [20.0, 40.0], offset: None });
                app.vars.set("breite", "30");
                app.vars_dirty = true;
                app.show_dims = true;
                app.dim_mode = Some(distance::DimMode::new(app.tool));
            }
            // the folded tool column with the shapes group open, to review it
            if std::env::var("CNCCRAFT_FOLD_TOOLS").is_ok() {
                app.tools_open = false;
                app.flyout = Some((2, Pos2::ZERO));
            }
            // the export window (with the choice of files when the toolpaths need more than one tool)
            if std::env::var("CNCCRAFT_SHOW_EXPORT").is_ok() {
                app.export_dialog = true;
            }
            // the window exporting the drawing, with the given format ("dxf" or "svg")
            if let Ok(format) = std::env::var("CNCCRAFT_SHOW_EXPORT_FILE") {
                app.export_format = crate::export::FORMATS.iter().position(|f| f.extension == format).unwrap_or(0);
                app.open_export_file();
            }
            // and the finished carving in 3D, to review the preview
            if std::env::var("CNCCRAFT_SHOW_3D").is_ok() {
                app.start_preview(false);
            }
            // with the G-code overlay: the machine's moves as the post-processor writes them
            if std::env::var("CNCCRAFT_SHOW_GCODE").is_ok() {
                app.paths_in_3d = true;
            }
            // a short caption over the window for the help screenshots (set through the same overlay
            // the script engine uses), so a picture says what it shows
            if let Ok(caption) = std::env::var("CNCCRAFT_CAPTION") {
                if !caption.is_empty() {
                    let _ = app.agent_set_overlay(&cc.egui_ctx, OverlaySlot::Title, &caption, Some(0.0), None, None, Some("#1f2937d0"), Some(34.0), None, None);
                }
            }
            // a couple of construction lines, to review them on the ruler
            if std::env::var("CNCCRAFT_SHOW_GUIDES").is_ok() {
                app.guides.push(crate::guides::Guide::new(1, crate::guides::GuideAxis::Vertical, 120.0));
                // the horizontal one follows a formula: it must end up at half the board's length
                let mut by_formula = crate::guides::Guide::new(2, crate::guides::GuideAxis::Horizontal, 80.0);
                by_formula.expr = Some("platte_l/2".into());
                app.guides.push(by_formula);
                app.vars_dirty = true;
                app.next_guide_id = 3;
                // and locked, to review how locked lines step back
                if std::env::var("CNCCRAFT_GUIDES_LOCKED").is_ok() {
                    app.guides_locked = true;
                    app.guide_selected = None;
                }
                app.guide_selected = Some(1);
            }
        }
        app.mark_clean();
        // look for a newer release in the background (not in the screenshot or self-test runs)
        if app.shot.is_none() && app.selftest.is_none() {
            app.update.check();
        }
        // find the installed fonts in the background, so the font list opens at once and a project's
        // texts in an installed font are not held up by the search
        std::thread::Builder::new()
            .name("font list".into())
            .spawn(|| {
                shape_edit::fonts::installed();
                shape_edit::fonts::families();
            })
            .ok();
        // a change that is not saved and the question about it, to review them
        if app.shot.is_some() && std::env::var("CNCCRAFT_SHOW_UNSAVED").is_ok() {
            app.add_shape(RectShape::new([60.0, 150.0], 30.0, 20.0));
            app.unsaved = Some(Pending::Close);
        }
        app
    }

    // ---------------- document ----------------

    fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// A snapshot of everything the undo system restores: the shapes, the layers and the patterns.
    fn snapshot(&self) -> crate::commandstack::Snapshot {
        (self.shapes.clone(), self.layers.clone(), self.patterns.clone())
    }

    /// The four constraint lists as one bundle, for the undo snapshot.
    fn constraints_bundle(&self) -> crate::commandstack::Constraints {
        crate::commandstack::Constraints {
            distances: self.distances.clone(),
            aligns: self.aligns.clone(),
            on_lines: self.on_lines.clone(),
            tangents: self.tangents.clone(),
            text_fits: self.text_fits.clone(),
            offsets: self.offsets.clone(),
        }
    }

    /// Put a constraint bundle back (after an undo/redo restores it).
    fn set_constraints(&mut self, c: crate::commandstack::Constraints) {
        self.distances = c.distances;
        self.aligns = c.aligns;
        self.on_lines = c.on_lines;
        self.tangents = c.tangents;
        self.text_fits = c.text_fits;
        self.offsets = c.offsets;
    }

    fn push_undo(&mut self) {
        let s = self.snapshot();
        let cmd = crate::commandstack::SnapshotCommand::new("edit", s.0, s.1, s.2, self.constraints_bundle());
        self.undo.push_executed(Box::new(cmd));
    }

    fn push_undo_from(&mut self, before: crate::commandstack::Snapshot) {
        let mut cmd = crate::commandstack::SnapshotCommand::new("edit", before.0, before.1, before.2, self.constraints_bundle());
        cmd.capture_after(&self.shapes, &self.layers, &self.patterns, &self.constraints_bundle());
        self.undo.push_executed(Box::new(cmd));
    }

    fn execute_command(&mut self, cmd: Box<dyn crate::commandstack::Command>) {
        let mut cons = self.constraints_bundle();
        self.undo.execute(cmd, &mut self.shapes, &mut self.layers, &mut self.toolpaths, &mut self.guides, &mut self.patterns, &mut cons);
        self.set_constraints(cons);
    }

    fn add_shape(&mut self, shape: impl Into<Shape>) -> u64 {
        let id = self.new_id();
        let mut item = Item::new(id, shape);
        item.layer = self.layers.active;
        // drawing on a switched-off layer switches it on, so the new shape does not vanish
        self.layers.set_visible(self.layers.active, true);
        self.shapes.push(item);
        id
    }

    fn load_example(&mut self) {
        self.job = Job { width: 300.0, height: 200.0, thickness: 18.0, ..Job::default() };
        self.shapes.clear();
        self.toolpaths.clear();
        self.tp_gen += 1;
        self.layers = crate::layers::Layers::default();
        // the example's layer is marker-yellow, so the "Show G-code motion" bands read nicely
        if let Some(l) = self.layers.list.first_mut() {
            l.colour = crate::layers::PALETTE.len() - 1; // the yellow at the end of the palette
        }
        let frame = self.add_shape(RectShape { corner_radius: 12.0, ..RectShape::new([150.0, 100.0], 270.0, 170.0) });
        let text = self.add_shape(Text::new([150.0, 118.0], "CncCraft", 42.0));
        let hexagon = self.add_shape(Polygon::new([62.0, 52.0], 22.0, 6));
        let pocket = self.add_shape(Ellipse::new([160.0, 52.0], 55.0, 20.0));
        let h1 = self.add_shape(Circle::new([255.0, 160.0], 3.0));
        let h2 = self.add_shape(Circle::new([255.0, 40.0], 3.0));
        let h3 = self.add_shape(Circle::new([245.0, 100.0], 3.0));
        let job = self.job.clone();
        let mut v = default_toolpath("vcarve", &self.lib, &job, vec![text, hexagon]);
        v.name = t!("V-Carving Schrift").into();
        let mut p = default_toolpath("pocket", &self.lib, &job, vec![pocket]);
        p.name = t!("Tasche Ellipse").into();
        let mut d = default_toolpath("drill", &self.lib, &job, vec![h1, h2, h3]);
        d.tool = self.lib.pick(&job.material, ToolKind::Drill, 3.0, None);
        d.cut_depth = 8.0;
        let c = default_toolpath("cutout", &self.lib, &job, vec![frame]);
        for tp in [v, p, d, c] {
            self.toolpaths.push(tp);
        }
        self.recompute_all();
        self.edit = ShapeEditor::default();
        self.edit.selection = vec![hexagon];
        self.start_page = false;
        self.fitted = false;
        self.sim = None;
        self.mark_clean();
    }

    fn new_job(&mut self, job: Job) {
        self.job = job;
        self.shapes.clear();
        self.toolpaths.clear();
        self.tp_gen += 1;
        self.layers = crate::layers::Layers::default();
        self.layer_dialog = None;
        self.vars = shape_edit::Variables::default();
        self.vars_committed.clear();
        self.var_events.clear();
        self.vars_dirty = true;
        self.distances.clear();
        self.aligns.clear();
        self.on_lines.clear();
        self.tangents.clear();
        self.patterns.clear();
        self.pattern_dialog = None;
        // the construction lines on the rulers belong to the old job: a new job starts without any
        self.guides.clear();
        self.next_guide_id = 1;
        self.guide_drag = None;
        self.guide_selected = None;
        self.guides_locked = false;
        self.guide_edit = None;
        self.guide_press = None;
        self.guide_labels.clear();
        self.align_mode = None;
        self.on_line_mode = None;
        self.tangent_mode = None;
        self.text_fit_pick = None;
        self.text_fits.clear();
        self.offsets.clear();
        self.text_fit_cache.clear();
        self.dim_mode = None;
        self.distance_edit = None;
        self.calibrate_mode = None;
        self.edit = ShapeEditor::default();
        self.undo.clear();
        self.editor = None;
        self.sim = None;
        self.path = None;
        self.fitted = false;
        self.start_page = false;
        self.mode = ViewMode::TwoD;
        self.mark_clean();
    }

    /// The document as project text, to tell whether it changed since it was last saved.
    fn project_text(&self) -> String {
        let proj = Project { job: self.job.clone(), shapes: self.shapes_without_pattern_children(), toolpaths: self.toolpaths.clone(), vars: self.vars.clone(), constraints: self.distances.clone(), aligns: self.aligns.clone(), on_lines: self.on_lines.clone(), tangents: self.tangents.clone(), text_fits: self.text_fits.clone(), offsets: self.offsets.clone(), layers: self.layers.clone(), hooks: gcode::OldPostHooks::default(), postprocs: self.postprocs.clone(), guides: self.guides.clone(), guides_locked: self.guides_locked, patterns: self.patterns.clone() };
        serde_json::to_string(&proj).unwrap_or_default()
    }

    /// The document as it is now counts as saved.
    pub(super) fn mark_clean(&mut self) {
        self.saved_text = self.project_text();
        self.discard = false;
        self.dirty_shown = false;
        self.rebase = true;
    }

    /// Whether the document changed since it was last saved, opened or created.
    pub(super) fn is_dirty(&self) -> bool {
        !self.discard && self.project_text() != self.saved_text
    }

    /// Do `what` now, or first ask whether to save, if that would lose changes.
    pub(super) fn guarded(&mut self, ctx: Option<&egui::Context>, what: Pending) {
        if self.is_dirty() {
            self.unsaved = Some(what);
        } else {
            self.run_pending(ctx, what);
        }
    }

    fn run_pending(&mut self, ctx: Option<&egui::Context>, what: Pending) {
        let was_close = what == Pending::Close;
        match what {
            Pending::Close => {
                self.discard = true;
                if let Some(ctx) = ctx {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            // a new job starts without a material: the person has to choose one
            // a new job starts from the last one set up (its material only while it still exists);
            // the very first one starts without a material: the person has to choose one
            Pending::NewJob => {
                let mut job = self.last_job.clone().unwrap_or_else(|| Job { material: String::new(), ..Job::default() });
                if self.materials.get(&job.material).is_none() {
                    job.material = String::new();
                }
                self.job_dialog = Some((job, true));
            }
            Pending::Open => self.open_project(),
            Pending::OpenRecent(path) => self.open_path(path),
            Pending::Example => self.load_example(),
        }
        if !was_close {
            // leaving things as they are (a cancelled window) keeps the warning for later
            self.discard = false;
        }
    }

    /// A window that asks something and must be answered first is open.
    pub(super) fn modal_open(&self) -> bool {
        self.unsaved.is_some() || self.after_thumb.is_some() || self.export_dialog || self.export_file || self.job_dialog.is_some() || self.about || self.calibrate_mode.as_ref().is_some_and(|m| m.second.is_some())
    }

    /// Drop everything that is being typed or drawn, and the pop-ups: the floating value fields and
    /// the lists sit above windows, so they would cover the question. What was typed but not yet
    /// taken over is dropped, as with Esc.
    pub(super) fn abort_inputs(&mut self) {
        let active = self.dims.is_some() || self.distance_edit.is_some() || self.drawing.is_some() || !self.poly.is_empty() || self.edit.is_busy() || self.layer_open || self.flyout.is_some();
        if !active {
            return;
        }
        self.dims = None;
        self.distance_edit = None;
        self.drawing = None;
        self.poly.clear();
        if self.edit.is_busy() {
            self.edit.cancel(&mut self.shapes);
            if self.gesture_undo {
                self.undo.pop_last();
                self.gesture_undo = false;
            }
        }
        self.layer_open = false;
        self.flyout = None;
        self.status = "Eingabe abgebrochen".into();
    }

    /// The question about more than one tool: everything in one file, or one file for each tool.
    fn delete_selection(&mut self) {
        // a selected construction line (picked on the ruler) is deleted first; its shapes stay
        if self.delete_selected_guide() {
            return;
        }
        if self.edit.selection.is_empty() {
            return;
        }
        self.push_undo();
        let sel = std::mem::take(&mut self.edit.selection);
        self.shapes.retain(|s| !sel.contains(&s.id));
        // deleting an offset ghost (or its source) drops the whole relation, so the ghost does not
        // come back on the next sync; a deleted source would orphan it anyway
        self.offsets.retain(|o| !sel.contains(&o.ghost) && !sel.contains(&o.source));
        self.sync_offsets();
        // a deleted pattern source takes its children (and the pattern record) with it
        self.sync_patterns();
        self.edit.retain_existing(&self.shapes);
        self.prune_guide_attachments();
        self.recompute_all();
    }

    /// The selected shapes, in the order they were selected.
    fn selected_shapes(&self) -> Vec<Shape> {
        self.edit.selection.iter().filter_map(|id| self.shapes.iter().find(|s| s.id == *id)).map(|s| s.shape.clone()).collect()
    }

    /// Where the selection's centre mark (the move handle) sits, in world coordinates. The editor
    /// decides: normally the middle of the bounding box, but a single arc puts it on the circle's
    /// centre, which can lie outside the box. `lo`/`hi` are the selection bounds already to hand.
    fn selection_centre(&self, lo: Pt, hi: Pt) -> Pt {
        self.edit.centre_mark(&self.shapes).unwrap_or([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0])
    }

    /// Replace every selected shape by `f(shape)`, keeping its id, as one undo step.
    fn map_selected(&mut self, f: impl Fn(&Shape) -> Shape) {
        if self.edit.selection.is_empty() {
            return;
        }
        self.push_undo();
        for it in self.shapes.iter_mut().filter(|s| self.edit.selection.contains(&s.id)) {
            it.shape = f(&it.shape);
        }
        // a transformed pattern source rebuilds its children to match
        self.sync_patterns();
        self.edit.retain_existing(&self.shapes);
    }

    fn mirror(&mut self, flip: Flip) {
        let Some(axis) = ops::group_center(&self.selected_shapes()) else { return };
        self.map_selected(|s| s.mirrored(axis, flip));
    }

    fn center_on_job(&mut self) {
        let Some(c) = ops::group_center(&self.selected_shapes()) else { return };
        let (dx, dy) = (self.job.width / 2.0 - c[0], self.job.height / 2.0 - c[1]);
        self.map_selected(|s| s.translated(dx, dy));
    }

    fn to_curves(&mut self) {
        self.map_selected(Shape::to_curves);
        self.drop_bindings_of_selection();
    }

    fn duplicate(&mut self) {
        let clip = self.make_clip(&self.edit.selection.clone());
        self.paste_clip(&clip);
    }

    fn recompute_all(&mut self) {
        self.toolpaths.retain(|tp| {
            tp.shape_ids.iter().any(|sid| self.shapes.iter().any(|s| s.id == *sid))
        });
        self.image_textures.retain(|&lid, _| {
            self.shapes.iter().any(|s| matches!(&s.shape, shape_edit::Shape::RefImage(r) if r.layer_id == lid))
        });
        if self.toolpaths.is_empty() {
            return;
        }
        if let Some(bg) = &self.bg_compute {
            bg.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(ctx) = &self.egui_ctx {
            let job = self.job.clone();
            let shapes: Vec<Item> = self.shapes.clone();
            // compute copies cut the source and all its pattern children; the originals (source id
            // only) are kept, so the stored list and selection stay unchanged
            let originals: Vec<Vec<u64>> = self.toolpaths.iter().map(|tp| tp.shape_ids.clone()).collect();
            let mut tps: Vec<Toolpath> = self.toolpaths.iter().map(|tp| self.with_pattern_children(tp.without_moves())).collect();
            let gen = self.tp_gen;
            let cancel = Arc::new(AtomicBool::new(false));
            let cancel2 = cancel.clone();
            let (tx, rx) = mpsc::channel();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                for (tp, orig) in tps.iter_mut().zip(originals.into_iter()) {
                    if cancel2.load(Ordering::Relaxed) { return; }
                    tp.compute(&job, &shapes);
                    tp.shape_ids = orig; // keep the stored toolpath on the source only
                }
                let _ = tx.send(BgResult::All { tps, gen });
                ctx2.request_repaint();
            });
            self.bg_compute = Some(BgCompute { rx, computing: None, cancel });
            self.sim = None;
        } else {
            let job = self.job.clone();
            let shapes = self.shapes.clone();
            for tp in &mut self.toolpaths {
                let orig = tp.shape_ids.clone();
                tp.shape_ids = Self::toolpath_ids_with_children(&orig, &self.patterns, &shapes);
                tp.compute(&job, &shapes);
                tp.shape_ids = orig;
            }
            self.sim = None;
        }
    }

    fn compute_in_background(&mut self, mut tp: Toolpath, index: Option<usize>, ctx: &egui::Context) {
        self.tp_gen += 1;
        if let Some(bg) = &self.bg_compute {
            bg.cancel.store(true, Ordering::Relaxed);
        }
        tp.moves.clear();
        let job = self.job.clone();
        let shapes: Vec<Item> = self.shapes.clone();
        // cut the source and its pattern children, but keep the stored toolpath on the source only
        let orig_ids = tp.shape_ids.clone();
        let compute_ids = Self::toolpath_ids_with_children(&orig_ids, &self.patterns, &shapes);
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            tp.shape_ids = compute_ids;
            tp.compute(&job, &shapes);
            tp.shape_ids = orig_ids;
            let _ = tx.send(BgResult::One { tp, index });
            ctx2.request_repaint();
        });
        self.bg_compute = Some(BgCompute { rx, computing: index, cancel });
        self.status = t!("Berechne Werkzeugweg…").into();
    }

    fn poll_bg_compute(&mut self) {
        let Some(bg) = &self.bg_compute else { return };
        match bg.rx.try_recv() {
            Ok(BgResult::One { tp, index }) => {
                let st = tp.stats();
                self.status = format!("{} berechnet: {} Bewegungen, ca. {}", tp.name, tp.moves.len(), fmt_time(st.minutes));
                self.bg_compute = None;
                self.tp_gen += 1;
                match index {
                    Some(i) if i < self.toolpaths.len() => self.toolpaths[i] = tp,
                    _ => self.toolpaths.push(tp),
                }
                self.sim = None;
            }
            Ok(BgResult::All { tps, gen }) => {
                self.bg_compute = None;
                if gen == self.tp_gen {
                    self.toolpaths = tps;
                    self.sim = None;
                } else {
                    self.recompute_all();
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.status = t!("Berechnung fehlgeschlagen").into();
                self.bg_compute = None;
            }
        }
    }

    // ---------------- coordinates ----------------

    fn to_screen(&self, p: Pt) -> Pos2 {
        Pos2::new(self.origin.x + p[0] as f32 * self.zoom, self.origin.y - p[1] as f32 * self.zoom)
    }

    fn to_mm(&self, p: Pos2) -> Pt {
        [((p.x - self.origin.x) / self.zoom) as f64, ((self.origin.y - p.y) / self.zoom) as f64]
    }

    fn fit(&mut self, rect: Rect) {
        let m = 50.0;
        self.zoom = ((rect.width() - 2.0 * m) / self.job.width as f32).min((rect.height() - 2.0 * m) / self.job.height as f32).max(0.05);
        let c = rect.center();
        self.origin = Pos2::new(c.x - self.job.width as f32 * self.zoom / 2.0, c.y + self.job.height as f32 * self.zoom / 2.0);
        self.fitted = true;
    }

    /// Pick distances in millimetres for the current zoom: 8 px to grab, handles 4 px outside.
    /// Snapping for this frame: the pixel radius in mm at the current zoom. Snap targets are the
    /// elements' and groups' own geometry only (the workpiece itself is not a snap anchor).
    /// Whether a mode that picks points and lines is on — the dimension (D), level/upright (H),
    /// point-on-line (K) or tangent (G) mode. Its clicks pick; nothing can be moved or resized.
    fn picking_mode(&self) -> bool {
        self.dim_mode.is_some() || self.align_mode.is_some() || self.on_line_mode.is_some() || self.tangent_mode.is_some() || self.text_fit_pick.is_some() || self.offset_mode()
    }

    fn update_snapping(&mut self) {
        // whole pixels between the slider's limits, as the original keeps it (0x10054e190)
        self.snap_radius_px = self.snap_radius_px.round().clamp(SNAP_RADIUS_MIN_PX, SNAP_RADIUS_MAX_PX);
        let policies = shape_edit::SnapPolicies { geometry: self.snap_to_geometry, center: self.snap_to_center, gap: self.snap_to_gap };
        self.edit.snapping = Snapping { policies, grid: self.snap_grid.then_some(self.grid_spacing), radius: self.snap_radius_px / self.zoom as f64 };
        self.edit.angle_step = ANGLE_STEP;
    }

    /// Snap a drawing tool's point and remember what it caught, for the marker.
    fn snap(&mut self, p: Pt) -> Pt {
        let (q, kind) = self.edit.snap_free(&self.shapes, p);
        self.snap_mark = kind.map(|k| (q, k));
        q
    }

    fn view(&self) -> View {
        View { tolerance: 8.0 / self.zoom as f64, handle_pad: 4.0 / self.zoom as f64 }
    }

    fn edit_tool(&self) -> EditTool {
        if self.tool == DrawTool::NodeEdit {
            EditTool::Nodes
        } else {
            EditTool::Select
        }
    }

    // ---------------- UI ----------------

    fn do_undo(&mut self) {
        let mut cons = self.constraints_bundle();
        let change = self.undo.undo(&mut self.shapes, &mut self.layers, &mut self.toolpaths, &mut self.guides, &mut self.patterns, &mut cons);
        self.set_constraints(cons);
        self.after_history_change(change);
    }

    fn do_redo(&mut self) {
        let mut cons = self.constraints_bundle();
        let change = self.undo.redo(&mut self.shapes, &mut self.layers, &mut self.toolpaths, &mut self.guides, &mut self.patterns, &mut cons);
        self.set_constraints(cons);
        self.after_history_change(change);
    }

    /// React to an undo/redo the CommandStack just applied: reconcile only the caches the app owns
    /// (the selection, the derived variables, the toolpath simulation). The stack itself has
    /// already restored the document and rolled back any toolpaths an undone paste had grown.
    fn after_history_change(&mut self, change: crate::commandstack::HistoryChange) {
        if !change.changed {
            return;
        }
        self.edit.retain_existing(&self.shapes);
        if change.toolpaths_truncated {
            self.tp_gen += 1;
            self.tp_selected = None;
            self.sim = None;
        }
        self.vars_dirty = true;
        self.recompute_all();
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        match self.edit.selection.len() {
            0 => {
                ui.label(egui::RichText::new(t!("Nichts ausgewählt. Klicke eine Form an oder ziehe einen Rahmen.")).color(muted()));
                return;
            }
            1 => {}
            n => {
                ui.label(t!("%{n} Formen ausgewählt", n = n));
                return;
            }
        }
        let id = self.edit.selection[0];
        let Some(idx) = self.shapes.iter().position(|s| s.id == id) else { return };
        let before = self.snapshot();
        if crate::props::edit(ui, &mut self.shapes[idx].shape, &mut self.font_picker) {
            // typed in the panel: a plain number now, a formula would only undo it
            self.shapes[idx].bound.clear();
            if !ui.ctx().input(|i| i.pointer.any_down()) {
                self.push_undo_from(before);
            }
        }
        // a text can be poured into a closed outline ("Envelope")
        if matches!(self.shapes[idx].shape, shape_edit::Shape::Text(_)) {
            self.text_fit_section(ui, id);
        }
    }

    fn open_editor(&mut self, kind: &'static str) {
        // a toolpath binds to pattern sources, never to children: a child in the selection is
        // replaced by its source, and duplicates are dropped, so one toolpath covers the grid
        let mut ids: Vec<u64> = Vec::new();
        for id in self.edit.selection.clone() {
            let bind = self.pattern_source_of(id).unwrap_or(id);
            if !ids.contains(&bind) {
                ids.push(bind);
            }
        }
        let tp = default_toolpath(kind, &self.lib, &self.job, ids);
        self.editor = Some(Editor::new(tp, None, kind));
        if self.edit.selection.is_empty() {
            self.status = "Tipp: zuerst Vektoren auswählen, dann den Werkzeugweg berechnen".into();
        }
    }

    /// Draw one equal-spacing guide from the gap policy: a double-headed arrow across the gap with
    /// the distance in millimetres on a small chip at its middle (like the green gap arrows in a
    /// layout tool).
    fn draw_gap_guide(&self, painter: &egui::Painter, gap: &shape_edit::GapGuide) {
        let col = crate::theme::snap_guide();
        let (a, b) = (self.to_screen(gap.from), self.to_screen(gap.to));
        let stroke = Stroke::new(1.3_f32, col);
        painter.line_segment([a, b], stroke);
        // little arrow heads pointing outward at each end
        let dir = (b - a).normalized();
        for (tip, d) in [(a, -dir), (b, dir)] {
            let n = Vec2::new(-d.y, d.x);
            painter.line_segment([tip, tip - d * 5.0 + n * 3.0], stroke);
            painter.line_segment([tip, tip - d * 5.0 - n * 3.0], stroke);
        }
        // the measured distance, on a chip so it stays readable over the drawing
        let mid = a + (b - a) * 0.5;
        let text = format!("{:.2}", gap.len);
        let galley = painter.layout_no_wrap(text, FontId::proportional(11.0), col);
        let pad = Vec2::new(4.0, 1.5);
        let rect = Rect::from_center_size(mid, galley.size() + pad * 2.0);
        painter.rect(rect, 3.0, crate::theme::SHEET_LABEL, Stroke::new(1.0_f32, col));
        painter.galley(rect.min + pad, galley, col);
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        let old = self.canvas_rect;
        if self.fitted && old.width() > 0.0 && old.height() > 0.0 && (old.width() != rect.width() || old.height() != rect.height()) {
            let half_w = self.job.width as f32 * self.zoom / 2.0;
            let half_h = self.job.height as f32 * self.zoom / 2.0;
            let cx = self.origin.x + half_w;
            let cy = self.origin.y - half_h;
            let rel_x = (cx - old.left()) / old.width();
            let rel_y = (cy - old.top()) / old.height();
            let new_cx = rect.left() + rel_x * rect.width();
            let new_cy = rect.top() + rel_y * rect.height();
            self.origin = Pos2::new(new_cx - half_w, new_cy + half_h);
        }
        self.canvas_rect = rect;
        if !self.fitted {
            self.fit(rect);
        }
        // zoom and pan
        if resp.hovered() {
            let (scroll, zoom_delta, pos) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
            let mut factor = zoom_delta;
            if scroll.y != 0.0 && !ui.input(|i| i.modifiers.shift) {
                factor *= (scroll.y * 0.003).exp();
            }
            if factor != 1.0 {
                if let Some(p) = pos {
                    let before = self.to_mm(p);
                    self.zoom = (self.zoom * factor).clamp(0.05, 200.0);
                    let after = self.to_screen(before);
                    self.origin += p - after;
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
            self.origin += resp.drag_delta();
        }
        let mouse = resp.hover_pos().map(|p| self.to_mm(p));
        self.mouse_mm = mouse;

        // the worksheet under the design (board, grid…), each a decoration of its own
        self.sheet.paint(sheet::Layer::Under, &self.sheet_view(rect), &painter);

        // reference images on visible image layers
        for layer in &self.layers.list {
            if !layer.visible { continue; }
            let Some(ib) = layer.as_image() else { continue; };
            if ib.image.bytes.is_empty() { continue; }
            let lid = layer.id;
            let needs_texture = !self.image_textures.contains_key(&lid);
            if needs_texture {
                if let Ok(decoded) = image::load_from_memory(&ib.image.bytes) {
                    let rgba = decoded.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let tex = ui.ctx().load_texture(
                        format!("layer_img_{lid}"),
                        egui::ColorImage::from_rgba_unmultiplied(size, &rgba),
                        egui::TextureOptions::LINEAR,
                    );
                    self.image_textures.insert(lid, (tex, [rgba.width(), rgba.height()]));
                }
            }
            if let Some((tex, _)) = self.image_textures.get(&lid) {
                let ref_shape = self.shapes.iter().find(|s| matches!(&s.shape, Shape::RefImage(r) if r.layer_id == lid));
                let (lo, hi) = if let Some(s) = ref_shape {
                    if let Some(b) = s.shape.bounds() { b } else { continue; }
                } else {
                    continue;
                };
                let alpha = (layer.opacity * 255.0) as u8;
                let tint = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
                let tl = self.to_screen([lo[0], hi[1]]);
                let br = self.to_screen([hi[0], lo[1]]);
                let img_rect = Rect::from_two_pos(tl, br);
                painter.image(tex.id(), img_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
            }
        }

        // the cutter paths as coloured bands, under the shapes, when "Show G-code motion" is on
        // (the 2D counterpart of the 3D G-code overlay)
        if self.paths_in_3d {
            self.draw_toolpath_bands(&painter);
        }

        // shapes
        let view = self.view();
        let hover_id = if self.tool == DrawTool::Select && !self.edit.is_busy() { mouse.and_then(|m| self.edit.shape_under(&self.shapes, m, view)) } else { None };
        // a shape that came from a file offers, on a right click, to be read from disk again, and one
        // in a group to be ungrouped; the shape under the pointer is looked at once, when the menu opens
        if resp.secondary_clicked() {
            self.shape_menu = mouse
                .and_then(|m| self.edit.shape_under(&self.shapes, m, view))
                .and_then(|id| self.shapes.iter().find(|s| s.id == id))
                .map(|s| ShapeMenu { id: s.id, source: s.source.clone(), grouped: !s.groups.is_empty() })
                .filter(|m| m.source.is_some() || m.grouped);
        }
        if let Some(menu) = self.shape_menu.clone() {
            let (mut reload, mut ungroup) = (false, false);
            resp.context_menu(|ui| {
                if let Some(source) = &menu.source {
                    let name = std::path::Path::new(&source.file).file_name().map_or_else(|| source.file.clone(), |n| n.to_string_lossy().into_owned());
                    ui.label(egui::RichText::new(t!("%{format}-Import: %{name}", format = source.format, name = name)).small().color(muted()));
                    if ui.button(t!("Neu von Platte laden")).on_hover_text(t!("Liest die Datei noch einmal ein und ersetzt die importierten Formen")).clicked() {
                        reload = true;
                        ui.close_menu();
                    }
                }
                if menu.source.is_some() && menu.grouped {
                    ui.separator();
                }
                if menu.grouped && ui.button(t!("Gruppe auflösen")).on_hover_text(t!("Löst die äußerste Gruppe auf; eine Gruppe darin bleibt")).clicked() {
                    ungroup = true;
                    ui.close_menu();
                }
            });
            if reload || ungroup {
                self.shape_menu = None;
            }
            if let Some(source) = menu.source.as_ref().filter(|_| reload) {
                self.reload_import(&source.file, None);
            }
            if ungroup {
                self.ungroup(&[menu.id]);
            }
        }
        // always, as in Fusion 360: edges that are still free are blue, edges whose length was set
        // (a size typed in or from a variable, a distance on the shape) black
        let mark_free = true;
        let free_edge = Color32::from_rgb(0x4f, 0x86, 0xd6);
        // a ring or a line shows its selection as a solid line, not in marching dashes
        let solid_selection = self.edit.style(&self.shapes) != shape_edit::SelectionStyle::Box;
        // dragged shapes that would snap onto a construction line if released now show it: they
        // turn the guides' red (and the guide they'd hang on is drawn thicker)
        let snaps = !self.guide_snap_preview().is_empty();
        for s in self.shapes.iter().filter(|s| !s.hidden) {
            // pattern children are drawn as ghosts (60 %) of their source, so the live source stands out
            let child_alpha = if self.pattern_of_child(s.id).is_some() || self.is_offset_ghost(s.id) { 0.6 } else { 1.0 };
            let layer_alpha = self.layers.opacity(s.layer) * child_alpha;
            // RefImage shapes are rendered as textures above; only draw their selection outline
            if matches!(&s.shape, Shape::RefImage(_)) {
                if self.edit.selection.contains(&s.id) || Some(s.id) == hover_id {
                    let sel = self.edit.selection.contains(&s.id);
                    let col = if sel { SELECT } else { Color32::from_rgb(0xd0, 0x40, 0x40) };
                    for c in s.shape.contours() {
                        let mut pts: Vec<Pos2> = c.pts.iter().map(|p| self.to_screen(*p)).collect();
                        if c.closed && !pts.is_empty() { pts.push(pts[0]); }
                        painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5_f32, col), 6.0, 4.0));
                    }
                }
                continue;
            }
            let sel = self.edit.selection.contains(&s.id);
            let base = if mark_free { free_edge } else { Color32::BLACK };
            let col = if sel { SELECT } else if Some(s.id) == hover_id { Color32::from_rgb(0xd0, 0x40, 0x40) } else { base };
            let col = col.gamma_multiply(layer_alpha);
            for c in s.outlines() {
                let mut pts: Vec<Pos2> = c.pts.iter().map(|p| self.to_screen(*p)).collect();
                if c.closed && !pts.is_empty() {
                    pts.push(pts[0]);
                }
                if sel && snaps {
                    painter.add(egui::Shape::line(pts, Stroke::new(2.5_f32, guides::guide_colour())));
                } else if sel && solid_selection {
                    painter.add(egui::Shape::line(pts, Stroke::new(SELECTED_OUTLINE_WIDTH, col)));
                } else if sel {
                    painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5_f32, col), 6.0, 4.0));
                } else {
                    painter.add(egui::Shape::line(pts, Stroke::new(1.3_f32, col)));
                }
            }
            if mark_free {
                for (p, q) in shape_edit::constraints::fixed_edges(s, &self.distances) {
                    painter.line_segment([self.to_screen(p), self.to_screen(q)], Stroke::new(2.0_f32, Color32::BLACK));
                }
            }
        }

        // the selection, as the selected shape's class shows it: a box with eight handles, a ring
        // with four, or an open vector's own nodes and segments
        let style = self.edit.style(&self.shapes);
        let visible_handles = self.edit.visible_handles(&self.shapes);
        if let Some((lo, hi)) = selection_bounds(&self.shapes, &self.edit.selection) {
            let pad = view.handle_pad;
            let r = Rect::from_two_pos(self.to_screen([lo[0] - pad, lo[1] - pad]), self.to_screen([hi[0] + pad, hi[1] + pad]));
            if style == shape_edit::SelectionStyle::Box {
                painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xe0, 0x20, 0xa0, 120)));
            } else if style == shape_edit::SelectionStyle::Driven {
                // a driven shape (resizable=false: a poured text, an offset ghost): a dashed ant-line
                // box with no resize handles — it may be moved, not resized
                let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                painter.extend(egui::Shape::dashed_line(&corners, Stroke::new(1.0_f32, CONSTRAINT.gamma_multiply(0.6)), 6.0, 4.0));
            }
            // sides whose size is tied to a variable are constraints: solid blue, no handle works there
            let (lock_x, lock_y) = self.edit.locked_axes(&self.shapes);
            let constraint = Stroke::new(2.0_f32, CONSTRAINT);
            let box_style = style == shape_edit::SelectionStyle::Box;
            if lock_x && box_style {
                painter.line_segment([r.left_top(), r.left_bottom()], constraint);
                painter.line_segment([r.right_top(), r.right_bottom()], constraint);
            }
            if lock_y && box_style {
                painter.line_segment([r.left_top(), r.right_top()], constraint);
                painter.line_segment([r.left_bottom(), r.right_bottom()], constraint);
            }
            if self.tool == DrawTool::Select {
                let active = match self.edit.gesture() {
                    Some(Gesture::Resize { handle, .. }) => Some(*handle),
                    _ => None,
                };
                let hover = active.or_else(|| mouse.and_then(|m| self.edit.handle_under(&self.shapes, m, view)));
                let rotating = self.edit.rotate_mode;
                for h in visible_handles.iter().copied() {
                    let p = self.to_screen(handle_point(lo, hi, pad, h));
                    let on = hover == Some(h);
                    let corner = h.axes() == (true, true);
                    if rotating && corner {
                        // rotate mode: open squares on the corners turn the selection
                        painter.rect(Rect::from_center_size(p, Vec2::splat(if on { 13.0 } else { 11.0 })), 0.0, if on { ACCENT } else { Color32::WHITE }, Stroke::new(2.5_f32, INK));
                    } else if !rotating {
                        let (ax, ay) = h.axes();
                        if (!ax || lock_x) && (!ay || lock_y) {
                            // nothing to drag here: a blue diamond instead of a square handle
                            let d = 5.5;
                            painter.add(egui::Shape::convex_polygon(vec![p + Vec2::new(0.0, -d), p + Vec2::new(d, 0.0), p + Vec2::new(0.0, d), p + Vec2::new(-d, 0.0)], CONSTRAINT, Stroke::new(1.0_f32, Color32::WHITE)));
                        } else {
                            painter.rect(Rect::from_center_size(p, Vec2::splat(if on { 9.0 } else { 7.0 })), 0.0, if on { ACCENT } else { Color32::WHITE }, Stroke::new(1.0_f32, SELECT));
                        }
                    }
                }
                if rotating {
                    painter.rect_filled(Rect::from_center_size(r.center(), Vec2::splat(7.0)), 0.0, INK);
                    if hover.is_some_and(|h| h.axes() == (true, true)) || self.edit.rotation_angle().is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                } else if let Some(h) = hover.filter(|h| {
                    let (ax, ay) = h.axes();
                    (!ax || lock_x) && (!ay || lock_y)
                }) {
                    // a locked side: say so instead of offering a resize
                    let _ = h;
                    ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
                } else if let Some(h) = hover {
                    ui.ctx().set_cursor_icon(match h {
                        Handle::TopLeft | Handle::BottomRight => egui::CursorIcon::ResizeNwSe,
                        Handle::TopRight | Handle::BottomLeft => egui::CursorIcon::ResizeNeSw,
                        Handle::Left | Handle::Right => egui::CursorIcon::ResizeHorizontal,
                        Handle::Top | Handle::Bottom => egui::CursorIcon::ResizeVertical,
                    });
                } else if hover_id.is_some() || matches!(self.edit.gesture(), Some(Gesture::Move { .. })) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                }
                // the shape's own grips (its "selected decoration"): small round handles
                let grip_hover = mouse.and_then(|m| self.edit.grip_under(&self.shapes, m, view));
                let dragging = matches!(self.edit.gesture(), Some(Gesture::Grip { .. }));
                for g in self.edit.grips(&self.shapes) {
                    let on = dragging || grip_hover == Some(g);
                    painter.circle(self.to_screen(g.at), if on { 5.5 } else { 4.5 }, if on { ACCENT } else { Color32::WHITE }, Stroke::new(1.2_f32, SELECT));
                }
                if grip_hover.is_some() || dragging {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
            // the centre mark: a handle that moves the selection (the original's centre image is
            // the rotation centre, `Handles/handle_rotation_centre.png`; moving by it is ours).
            // A single arc is special: its centre is the circle's centre, which can sit outside the
            // bounding box, not the box's middle.
            let centre = self.selection_centre(lo, hi);
            let centre_screen = self.to_screen(centre);
            let on_centre = self.tool == DrawTool::Select && !self.edit.rotate_mode && mouse.is_some_and(|m| (m[0] - centre[0]).hypot(m[1] - centre[1]) <= view.tolerance);
            if on_centre {
                painter.circle(centre_screen, 5.0, ACCENT, Stroke::new(1.2_f32, SELECT));
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
            } else {
                painter.circle_stroke(centre_screen, 4.0, Stroke::new(1.0_f32, SELECT));
            }
        }
        // an open vector's own selection decoration: its nodes and segments, picked one by one
        // (drawn last, so its handles and cursor win over the shape's move cursor)
        if style == shape_edit::SelectionStyle::Polyline && self.tool == DrawTool::Select && !self.picking_mode() {
            self.draw_polyline_selection(&painter, ui.ctx(), mouse, view);
        }

        // node handles on the selected curves (spline handles, path squares)
        self.draw_node_handles(&painter, mouse, view);
        self.draw_vector_ops(&painter, mouse);

        // a click in the drawing while sizes are being typed takes them, like Enter; that press
        // does nothing else until the button is let go
        if self.label_press_step(ui.ctx()) || self.accept_distance_on_press(ui.ctx(), rect) || self.accept_offset_on_press(ui.ctx(), rect) || self.accept_dims_on_press(ui.ctx(), rect) {
            self.swallow_press = true;
        }
        if self.swallow_press {
            if ui.input(|i| !i.pointer.any_down()) {
                self.swallow_press = false;
            }
        } else {
            self.canvas_input(&resp, mouse);
        }

        // a shape dragged just now stands where the pointer put it, not where its constraints want it:
        // hold them again before the dimensions are drawn (else they show the dragged state in red)
        self.apply_constraints();
        // offset ghosts follow their source: rebuild them after the constraints have settled
        self.sync_offsets();

        // what the pointer snapped to
        if let Some((q, kind)) = self.edit.last_snap.or(self.snap_mark) {
            let c = self.to_screen(q);
            let col = crate::theme::snap_guide();
            let line = Stroke::new(1.5_f32, col);
            // alignment guides, as in the draw2d SnapToGeometry/SnapToCenter policies: a dashed line
            // runs the whole width and height through the caught column/row, so it is obvious the
            // shape lined up on existing geometry. While MOVING, x and y snap independently, so each
            // guide is shown on its own (a shape far to the side still lines up on the same height).
            // Grid has its own cross marker, so guides there would only be noise.
            let guide = Stroke::new(1.0_f32, col.gamma_multiply(0.6));
            let r = self.canvas_rect;
            let vline = |x: f32| egui::Shape::dashed_line(&[Pos2::new(x.round() + 0.5, r.top()), Pos2::new(x.round() + 0.5, r.bottom())], guide, 6.0, 4.0);
            let hline = |y: f32| egui::Shape::dashed_line(&[Pos2::new(r.left(), y.round() + 0.5), Pos2::new(r.right(), y.round() + 0.5)], guide, 6.0, 4.0);
            if let Some(snap) = self.edit.move_snap.clone() {
                // a Move drag: show the full-length alignment line only for edge/centre alignment.
                // A gap pull (marked MidPoint) is shown by its own gap arrows instead — painting a
                // line through the box edge there would be misleading, since nothing lines up on it.
                if let Some((x, k)) = snap.x_guide {
                    if k != SnapKind::MidPoint {
                        painter.add(vline(self.to_screen([x, 0.0]).x));
                    }
                }
                if let Some((y, k)) = snap.y_guide {
                    if k != SnapKind::MidPoint {
                        painter.add(hline(self.to_screen([0.0, y]).y));
                    }
                }
                // the gaps we snapped to, painted as labelled double arrows (the chosen gap, and the
                // reference gap it matched)
                for gap in &snap.gaps {
                    self.draw_gap_guide(&painter, gap);
                }
            } else if kind != SnapKind::Grid {
                // a drawing-tool hover: a point caught on both axes
                painter.add(vline(c.x));
                painter.add(hline(c.y));
            }
            match kind {
                SnapKind::Centre => {
                    painter.circle_stroke(c, 5.0, line);
                }
                // a gap pull is marked MidPoint; its feedback is the gap arrows, so draw no point
                // marker or label here (segment midpoints no longer snap, so MidPoint only means gap)
                SnapKind::MidPoint => {}
                SnapKind::Grid => {
                    painter.line_segment([c + Vec2::new(-6.0, 0.0), c + Vec2::new(6.0, 0.0)], line);
                    painter.line_segment([c + Vec2::new(0.0, -6.0), c + Vec2::new(0.0, 6.0)], line);
                }
                SnapKind::Node => {
                    painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 0.0, line);
                }
            }
            if kind != SnapKind::MidPoint {
                let label = match kind {
                    SnapKind::Node => t!("Knoten"),
                    SnapKind::Centre => t!("Mitte"),
                    SnapKind::MidPoint => unreachable!(),
                    SnapKind::Grid => t!("Raster"),
                };
                painter.text(c + Vec2::new(9.0, -9.0), Align2::LEFT_BOTTOM, label, FontId::proportional(11.0), col);
            }
        }

        // rubber band and the shape being drawn
        if let Some((a, b)) = self.edit.band() {
            let r = Rect::from_two_pos(self.to_screen(a), self.to_screen(b));
            painter.rect(r, 0.0, Color32::from_rgba_unmultiplied(0xff, 0xc0, 0x00, 30), Stroke::new(1.0_f32, ACCENT_DEEP));
        }
        if let Some(d) = &self.drawing {
            if let Some(shape) = self.drawn_shape(d.start, d.end) {
                for c in shape.contours() {
                    let mut pts: Vec<Pos2> = c.pts.iter().map(|p| self.to_screen(*p)).collect();
                    if c.closed && !pts.is_empty() {
                        pts.push(pts[0]);
                    }
                    painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.2_f32, Color32::from_rgb(0x20, 0x60, 0xd0)), 5.0, 3.0));
                }
                // the shape's own dimension lines, with the sizes so far
                self.decoration_preview(&painter, &shape);
            }
        }
        if !self.poly.is_empty() {
            let draw_col = Color32::from_rgb(0x20, 0x60, 0xd0);
            if self.tool == DrawTool::Spline && self.poly.len() >= 2 {
                let mut all_pts = self.poly.clone();
                if let Some(m) = resp.hover_pos() {
                    all_pts.push(self.to_mm(m));
                }
                let preview_spline = shape_edit::Spline::from_points(&all_pts, false);
                let eval = preview_spline.evaluate();
                let screen: Vec<Pos2> = eval.iter().map(|p| self.to_screen(*p)).collect();
                painter.add(egui::Shape::line(screen, Stroke::new(1.3_f32, draw_col)));
            } else {
                let mut pts: Vec<Pos2> = self.poly.iter().map(|p| self.to_screen(*p)).collect();
                if let Some(m) = resp.hover_pos() {
                    // show the live segment on its 45° step while Shift is held, matching the point
                    // the next click will place
                    let shift = ui.input(|i| i.modifiers.shift);
                    let end = match self.poly.last() {
                        Some(&last) if shift => self.to_screen(shape_edit::snap_angle(last, self.to_mm(m), LINE_ANGLE_STEP)),
                        _ => m,
                    };
                    pts.push(end);
                }
                painter.add(egui::Shape::line(pts, Stroke::new(1.3_f32, draw_col)));
            }
            for p in &self.poly {
                painter.circle_filled(self.to_screen(*p), 3.0, draw_col);
            }
        }
        // dimension lines, when switched on; then the typed values on the canvas: sizes of a new
        // shape, angle in rotate mode
        self.draw_dimensions(&painter);
        self.draw_distances(&painter, resp.hover_pos());
        self.draw_aligns(&painter);
        self.draw_on_lines(&painter);
        self.draw_tangents(&painter);
        self.draw_text_fits(&painter);
        self.draw_offsets(&painter);
        self.draw_corners(&painter);
        self.draw_pattern_markers(&painter, resp.hover_pos());
        self.distance_edit_ui(ui.ctx(), &painter);
        self.offset_edit_ui(ui.ctx(), &painter);
        self.dims_ui(ui.ctx(), &painter);
        self.corner_edit_ui(ui.ctx(), &painter);
        self.angle_ui(ui.ctx(), &painter);
        // a tool cursor of our own over the drawing (hiding the system pointer)
        self.custom_cursor(ui.ctx(), &painter, rect, resp.hovered());
        // calibrate mode: crosshairs and measurement line
        self.calibrate_paint(&painter);
        // construction lines across the workpiece, below the rulers (only with the rulers shown)
        if self.sheet.is_shown("Lineale") {
            self.paint_guides(&painter);
        }
        // the worksheet over the design (rulers, axis cross…), with the pointer as it is now
        self.sheet.paint(sheet::Layer::Over, &self.sheet_view(rect), &painter);
        // construction-line numbers over the rulers; hover cursor on a handle, long press on the
        // number to edit it
        if self.sheet.is_shown("Lineale") {
            self.paint_guide_labels(&painter);
            self.guides_overlay(ui);
        }
    }

    /// The worksheet as its decorations see it.
    fn sheet_view(&self, canvas: Rect) -> sheet::SheetView {
        let datum = match self.job.datum {
            Datum::LowerLeft => [0.0, 0.0],
            Datum::Center => [self.job.width / 2.0, self.job.height / 2.0],
        };
        sheet::SheetView { canvas, zoom: self.zoom, origin: self.origin, width: self.job.width, height: self.job.height, datum, pointer: self.mouse_mm, snap_grid: self.snap_grid }
    }

    /// The shape a drawing tool makes from a drag between `a` and `b`.
    fn drawn_shape(&self, a: Pt, b: Pt) -> Option<Shape> {
        if (b[0] - a[0]).abs().max((b[1] - a[1]).abs()) < 0.5 {
            return None;
        }
        // each shape class decides how a drag makes it
        Some(match self.tool {
            DrawTool::Rect => RectShape::from_drag(a, b).into(),
            DrawTool::Ellipse => Ellipse::from_drag(a, b).into(),
            DrawTool::Circle => Circle::from_drag(a, b).into(),
            DrawTool::Arc => shape_edit::Arc::from_drag(a, b).into(),
            DrawTool::Polygon => Polygon::from_drag(a, b).into(),
            _ => return None,
        })
    }

    fn canvas_input(&mut self, resp: &Response, mouse: Option<Pt>) {
        // construction lines: grabbed and moved only on the ruler, never in the drawing. A ruler
        // interaction takes precedence over everything else.
        if self.guide_ruler_interact(resp) {
            return;
        }
        // a pattern marker takes its clicks (double-click opens the dialog), before selection
        if self.pattern_marker_interact(resp) {
            return;
        }
        // the picking modes — dimension (D), level/upright (H), point on line (K) — take the clicks:
        // they pick points and lines, nothing is selected. Nothing moves while one is on either:
        // moving and resizing belong to the select tool (S), so a drag here does nothing at all
        if self.picking_mode() {
            if self.edit.is_busy() {
                // a gesture begun before the mode came on is taken back, not finished in it
                self.edit.cancel(&mut self.shapes);
                if self.gesture_undo {
                    self.undo.pop_last();
                    self.gesture_undo = false;
                }
            }
            let dragging = resp.drag_started_by(egui::PointerButton::Primary) || resp.dragged_by(egui::PointerButton::Primary) || resp.drag_stopped();
            if dragging {
                return;
            }
            if self.align_mode.is_some() {
                self.align_input(resp, mouse);
            } else if self.on_line_mode.is_some() {
                self.on_line_input(resp, mouse);
            } else if self.tangent_mode.is_some() {
                self.tangent_input(resp, mouse);
            } else if self.text_fit_pick.is_some() {
                self.text_fit_input(resp, mouse);
            } else if self.offset_mode() {
                self.offset_input(resp, mouse);
            } else {
                self.dimension_input(resp, mouse);
            }
            // a click that ended the mode (another tool chosen) goes on to that tool below
            if self.picking_mode() {
                return;
            }
        }
        // the calibrate-image mode takes clicks to pick two points
        if self.calibrate_mode.is_some() {
            self.calibrate_input(resp, mouse);
            if self.calibrate_mode.is_some() {
                return;
            }
        }
        let (additive, uniform, press_origin) = resp.ctx.input(|i| (i.modifiers.shift || i.modifiers.command, i.modifiers.shift, i.pointer.press_origin()));
        // where the button went down: egui only reports a drag once the pointer has moved a few
        // pixels, and by then it may already be off the handle
        let press = press_origin.map(|p| self.to_mm(p));
        let pointer = resp.interact_pointer_pos().or(resp.hover_pos()).map(|p| self.to_mm(p));
        let started = resp.drag_started_by(egui::PointerButton::Primary);
        let dragging = resp.dragged_by(egui::PointerButton::Primary);
        let view = self.view();
        let copy = resp.ctx.input(|i| i.modifiers.ctrl || i.modifiers.alt);
        self.update_snapping();
        // "Press SHIFT to disable snapping" while moving and drawing, as in the original
        let shapes_tool = !matches!(self.tool, DrawTool::Select | DrawTool::NodeEdit | DrawTool::Polyline | DrawTool::Spline | DrawTool::Slot);
        if uniform && (shapes_tool || matches!(self.edit.gesture(), Some(Gesture::Move { .. }))) {
            self.edit.snapping.radius = 0.0;
        }
        self.snap_mark = None;
        match self.tool {
            DrawTool::Select | DrawTool::NodeEdit => {
                let tool = self.edit_tool();
                if self.tool == DrawTool::NodeEdit && resp.double_clicked() {
                    if let Some(m) = mouse {
                        self.node_double_click(m, view);
                    }
                } else if started {
                    if let Some(p) = press.or(pointer) {
                        self.gesture_undo = self.edit.press(&self.shapes, p, view, tool, additive).edits();
                        if self.gesture_undo {
                            self.push_undo();
                        }
                    }
                } else if resp.clicked() || resp.double_clicked() {
                    if let Some(p) = mouse {
                        self.edit.press(&self.shapes, p, view, tool, additive);
                        self.edit.release(&self.shapes);
                        // a click on a ghost child (frozen, so the editor ignored it) selects the
                        // pattern through its source
                        if self.edit.selection.is_empty() {
                            if let Some(src) = self.pattern_child_source_at(p, view) {
                                self.edit.selection = vec![src];
                            }
                        }
                        // a double-click on a shape opens its "Eigenschaften" panel (the same
                        // fields as the Transform tool); no conflict in Select mode, where a
                        // double-click otherwise only selects like a single click
                        if resp.double_clicked() && self.tool == DrawTool::Select && !self.edit.selection.is_empty() {
                            self.tool_form = Some(ToolForm::Transform);
                        }
                        self.polyline_status();
                    }
                }
                if dragging && self.edit.is_busy() {
                    if let Some(m) = pointer {
                        self.edit.drag(&mut self.shapes, m, uniform);
                        // keep the ghost children following the source live, not only on drop
                        self.sync_patterns();
                    }
                }
                if resp.drag_stopped() && self.edit.is_busy() {
                    // "Hold CTRL to create copy": the originals stay, the moved shapes are new
                    let originals = match self.edit.gesture() {
                        Some(Gesture::Move { orig, .. }) if copy => Some(orig.clone()),
                        _ => None,
                    };
                    let segment = matches!(self.edit.gesture(), Some(Gesture::Segment { .. }));
                    let outcome = self.edit.release(&self.shapes);
                    if let (Outcome::Moved, Some(orig)) = (outcome, originals) {
                        self.keep_originals(orig);
                        self.status = "Kopie erstellt".into();
                        self.gesture_undo = false;
                        return;
                    }
                    if self.gesture_undo && !outcome.changed_shapes() {
                        self.undo.pop_last();
                    }
                    self.gesture_undo = false;
                    match outcome {
                        Outcome::Moved => self.status = "Verschoben".into(),
                        // a size tied to a variable can't be dragged (the editor leaves it alone),
                        // so a resize or grip drag never touches a binding
                        Outcome::Resized => self.status = "Größe geändert (Umschalt: Seitenverhältnis halten)".into(),
                        Outcome::NodeMoved => {
                            self.drop_bindings_of_selection();
                            self.status = if segment { "Linie parallel verschoben".into() } else { "Knoten verschoben".into() };
                        }
                        Outcome::Rotated => self.status = "Gedreht (Umschalt: in Winkelschritten)".into(),
                        Outcome::Reshaped => self.status = "Form angepasst".into(),
                        Outcome::Selected if self.edit.rotate_mode => self.status = "Drehen: an einer Ecke ziehen oder Winkel eingeben · erneut klicken zum Skalieren".into(),
                        // a selection box round an open vector: say how its parts are edited now
                        Outcome::Selected => self.polyline_status(),
                        _ => {}
                    }
                    // a move that lands near a construction line snaps the selection onto it and
                    // attaches it (soft constraint). Only on an actual user move, not a copy.
                    if outcome == Outcome::Moved {
                        let sel = self.edit.selection.clone();
                        let off = self.guide_snap_offset(&sel);
                        if off != [0.0, 0.0] {
                            for id in &sel {
                                if let Some(item) = self.shapes.iter_mut().find(|s| s.id == *id) {
                                    *item = item.translated(off[0], off[1]);
                                }
                            }
                        }
                    }
                    if outcome.changed_shapes() {
                        self.sync_patterns();
                        self.sync_image_from_shape();
                        self.recompute_all();
                    }
                }
            }
            DrawTool::Polyline | DrawTool::Spline | DrawTool::Slot => {
                // Shift keeps the new segment on 45° steps (0/45/90/…), as in PowerPoint, Keynote,
                // Sketch and Affinity; otherwise the point snaps to geometry/grid
                let mouse = mouse.map(|m| match self.poly.last() {
                    Some(&last) if uniform => shape_edit::snap_angle(last, m, LINE_ANGLE_STEP),
                    _ => self.snap(m),
                });
                if resp.double_clicked() {
                    self.finish_poly(false);
                } else if resp.clicked() {
                    if let Some(m) = mouse {
                        // a slot is an open centre-line: it never closes on its start, unlike a polyline
                        if self.tool != DrawTool::Slot && self.poly.len() >= 3 && dist(m, self.poly[0]) * self.zoom as f64 <= 8.0 {
                            self.finish_poly(true);
                        } else {
                            self.poly.push(m);
                        }
                    }
                }
            }
            t if t.is_vector_op() => self.vector_op_input(resp, mouse),
            DrawTool::Text => {
                let mouse = mouse.map(|m| self.snap(m));
                if resp.clicked() {
                    if let Some(m) = mouse {
                        self.push_undo();
                        let id = self.add_shape(Text::new(m, t!("Text"), 20.0));
                        self.edit.selection = vec![id];
                        self.tool = DrawTool::Select;
                        self.status = "Text eingefügt – Inhalt unter „Eigenschaften“ ändern".into();
                    }
                }
            }
            _ => {
                if started {
                    if let Some(p) = press.or(pointer) {
                        let p = self.snap(p);
                        self.drawing = Some(Drawing { start: p, end: p });
                    }
                } else if !dragging {
                    // show what the next press would snap to
                    if let Some(m) = mouse {
                        self.snap(m);
                    }
                }
                if dragging {
                    if let Some(m) = pointer {
                        let m = self.snap(m);
                        if let Some(d) = &mut self.drawing {
                            d.end = m;
                        }
                    }
                }
                if resp.drag_stopped() {
                    if let Some(d) = self.drawing.take() {
                        if let Some(shape) = self.drawn_shape(d.start, d.end) {
                            self.push_undo();
                            let id = self.add_shape(shape);
                            self.edit.selection = vec![id];
                            // type the exact size straight away, as in the original
                            self.open_dims(id);
                        }
                    }
                }
            }
        }
    }

    fn finish_poly(&mut self, closed: bool) {
        let mut pts = std::mem::take(&mut self.poly);
        pts.dedup_by(|a, b| dist(*a, *b) < 1e-6);
        if pts.len() < 2 {
            return;
        }
        self.push_undo();
        let slot = self.tool == DrawTool::Slot;
        let id = if self.tool == DrawTool::Spline {
            self.add_shape(shape_edit::Spline::from_points(&pts, closed))
        } else if slot {
            self.add_shape(shape_edit::Slot::new(pts, shape_edit::SLOT_DEFAULT_RADIUS))
        } else {
            self.add_shape(Path::new(pts, closed))
        };
        self.edit.selection = vec![id];
        // a finished slot asks for its radius straight away, exactly like a circle after drawing
        if slot {
            self.open_dims(id);
        }
    }

    fn view3d(&mut self, ui: &mut egui::Ui) {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        self.canvas_rect = rect;
        // backdrop like the original's preview: soft vertical gradient
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(rect.left_top(), Color32::from_rgb(0xf7, 0xf8, 0xfa));
        mesh.colored_vertex(rect.right_top(), Color32::from_rgb(0xf7, 0xf8, 0xfa));
        mesh.colored_vertex(rect.right_bottom(), Color32::from_rgb(0xc9, 0xce, 0xd6));
        mesh.colored_vertex(rect.left_bottom(), Color32::from_rgb(0xc9, 0xce, 0xd6));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(mesh);
        if resp.dragged_by(egui::PointerButton::Primary) {
            let d = resp.drag_delta();
            // like Fusion 360: the part follows the mouse (drag right turns the front to the right,
            // drag down tips the top towards the viewer)
            self.cam.yaw += d.x * 0.008;
            self.cam.pitch = (self.cam.pitch - d.y * 0.006).clamp(0.0, std::f32::consts::PI);
        }
        if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
            self.cam.pan += resp.drag_delta();
        }
        if resp.hovered() {
            let s = ui.input(|i| i.smooth_scroll_delta.y);
            self.cam.zoom = (self.cam.zoom * (s * 0.003).exp() * ui.input(|i| i.zoom_delta())).clamp(0.2, 20.0);
        }
        if self.sim.is_none() {
            self.sim = Some(Sim::new(HeightMap::for_preview(&self.job, self.sim_quality), None));
        }
        if self.sim.as_ref().is_some_and(|s| s.anim.is_some()) {
            let dt = ui.input(|i| i.unstable_dt) as f64;
            self.step_animation(dt);
            ui.ctx().request_repaint();
        }
        // the G-code overlay: the machine's moves as the post-processor writes them (not while the
        // cutter is animated, which shows the cutting itself)
        let overlay = self.paths_in_3d && !self.sim.as_ref().is_some_and(|s| s.anim.is_some());
        if overlay {
            self.refresh_gcode_overlay();
        }
        if let Some(sim) = &self.sim {
            let proj = sim::Projection::new(rect, &self.job, &self.cam);
            let layout = self.job.width.to_bits() ^ self.job.height.to_bits().rotate_left(21) ^ self.job.thickness.to_bits().rotate_left(42);
            // a material no one knows (a project from another computer) shows as softwood
            let look_key = self.materials.get(&self.job.material).map_or("", |m| m.look.as_str());
            self.gl3d.set_look(look_key, || crate::materials::look(look_key));
            self.gl3d.update(&sim.hm, &proj, layout);
            painter.add(self.gl3d.callback(rect, &proj));
            if overlay {
                self.paint_gcode_overlay(&painter, &proj);
            }
        }
        painter.text(rect.left_bottom() + Vec2::new(12.0, -12.0), Align2::LEFT_BOTTOM, t!("Ziehen: drehen · Rechtsklick ziehen: verschieben · Scrollen: zoomen · Würfel: Ansicht wählen"), FontId::proportional(12.0), MUTED);
        // the decorations of the 3D view (the view cube: turn the view, pick a side, home, perspective)
        let proj = sim::Projection::new(rect, &self.job, &self.cam);
        let visible = self.preview_indices();
        let cutter: Option<([f64; 3], &crate::tools::Tool)> = self.sim.as_ref().and_then(|s| {
            let pos = s.pos?;
            let (k, _) = s.anim?;
            let ti = *visible.get(k)?;
            Some((pos, &self.toolpaths[ti].tool))
        });
        let mut view = crate::viewdeco::View3dContext { area: rect, cam: &mut self.cam, proj: &proj, zero: crate::viewdeco::zero_point(&self.job), arrow_length: crate::viewdeco::arrow_length(&self.job), cutter, thickness: self.job.thickness as f32, renderer: &self.gl3d };
        if let Some(message) = self.view_decos.show(ui, &mut view).pop() {
            self.status = message;
        }
        if let Some((k, _)) = self.sim.as_ref().and_then(|s| s.anim) {
            painter.text(rect.left_top() + Vec2::new(12.0, 12.0), Align2::LEFT_TOP, t!("Fräse Werkzeugweg %{n} …", n = k + 1), FontId::proportional(14.0), INK);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let nudge = ctx.input(|i| {
            // ⌘⇧ + arrows: the fixed nudge distance, as the original's tip says; ⇧ alone: ten times
            let step = if i.modifiers.shift && !i.modifiers.command { NUDGE_STEP_BIG } else { NUDGE_STEP };
            let mut d = [0.0, 0.0];
            for (key, dx, dy) in [(egui::Key::ArrowLeft, -1.0, 0.0), (egui::Key::ArrowRight, 1.0, 0.0), (egui::Key::ArrowUp, 0.0, 1.0), (egui::Key::ArrowDown, 0.0, -1.0)] {
                if i.key_pressed(key) {
                    d = [d[0] + dx * step, d[1] + dy * step];
                }
            }
            d
        });
        // the arrow keys move things only outside the picking modes (D, H, K): there nothing moves
        if nudge != [0.0, 0.0] && !self.picking_mode() {
            let before = self.snapshot();
            let tool = self.edit_tool();
            if self.edit.nudge(&mut self.shapes, tool, nudge[0], nudge[1]) {
                // nudging a pattern source (or a node of it) carries the children along
                if self.sync_patterns() {
                    self.recompute_all();
                }
                self.push_undo_from(before);
            }
        }
        for action in ctx.input(shortcuts::pressed) {
            self.run(action);
        }
    }

    /// Do what a shortcut (or its menu entry) stands for.
    fn run(&mut self, action: Action) {
        match action {
            Action::NodeEdit => self.toggle_node_edit(),
            Action::Cancel => self.cancel(),
            Action::Apply if !self.poly.is_empty() => self.finish_poly(false),
            Action::ClosePolyline if self.poly.len() >= 3 => self.finish_poly(true),
            Action::NextLine if !self.poly.is_empty() => {
                // the tool stays on, so the next click starts a new line
                self.finish_poly(false);
                self.status = "Linie beendet – nächster Klick beginnt eine neue".into();
            }
            // Enter with one shape chosen: its sizes can be typed (with variables)
            Action::Apply if self.dims.is_none() && self.edit.selection.len() == 1 && self.tool == DrawTool::Select => self.open_selected_dims(),
            Action::Apply | Action::ClosePolyline | Action::NextLine => {}
            Action::Delete if self.delete_selected_constraint() => {}
            Action::Delete => {
                let before = self.snapshot();
                // a node picked in node mode, or on a selected open vector (as in Fusion 360: the
                // picked point goes, not the whole line)
                let polyline = self.tool == DrawTool::Select && self.edit.style(&self.shapes) == shape_edit::SelectionStyle::Polyline;
                if (self.tool == DrawTool::NodeEdit || polyline) && self.edit.active_node.is_some() {
                    if self.edit.delete_active_node(&mut self.shapes) {
                        // a deleted node on a pattern source must reach the children too
                        self.sync_patterns();
                        self.push_undo_from(before);
                        self.status = "Knoten gelöscht".into();
                        self.recompute_all();
                    } else if polyline {
                        // a line can't lose one of its two ends: the whole line goes
                        self.delete_selection();
                    }
                } else {
                    self.delete_selection();
                }
            }
            Action::Undo => self.do_undo(),
            Action::Redo => self.do_redo(),
            Action::SelectAll => self.edit.selection = self.shapes.iter().filter(|s| !s.hidden && !s.frozen).map(|s| s.id).collect(),
            Action::Group => self.group_selection(),
            Action::Ungroup => self.ungroup_selection(),
            Action::Duplicate => self.duplicate(),
            Action::Copy => self.copy_selection(),
            Action::Cut => {
                self.copy_selection();
                self.delete_selection();
            }
            Action::Paste => self.paste(),
            Action::New => self.guarded(None, Pending::NewJob),
            Action::Open => self.guarded(None, Pending::Open),
            Action::Save => self.save_project(false),
            Action::SaveAs => self.save_project(true),
            Action::View2D => self.mode = ViewMode::TwoD,
            Action::View3D => self.mode = ViewMode::ThreeD,
            Action::FitView => {
                self.fitted = false;
                self.cam = Camera { perspective: self.cam.perspective, ..Camera::default() };
            }
            Action::Dimension => self.toggle_dim_mode(),
            Action::Align => self.toggle_align_mode(),
            Action::OnLine => self.toggle_on_line_mode(),
            Action::Tangent => self.toggle_tangent_mode(),
            Action::Select => self.pick_tool(DrawTool::Select),
            Action::Line => self.pick_tool(DrawTool::Polyline),
            Action::SplineTool => self.pick_tool(DrawTool::Spline),
            Action::Rectangle => self.pick_tool(DrawTool::Rect),
            Action::Circle => self.pick_tool(DrawTool::Circle),
            Action::Offset => self.column_click(Icon::Offset),
            Action::Shortcuts => self.shortcuts_open = !self.shortcuts_open,
        }
    }

    /// A tool chosen by its key: the same as clicking it in the tool column.
    fn pick_tool(&mut self, tool: DrawTool) {
        // a draw/select tool and a constraint mode are mutually exclusive (XOR): choosing a tool
        // leaves every picking mode and drops any chosen-constraint decoration
        self.dim_mode = None;
        self.align_mode = None;
        self.on_line_mode = None;
        self.tangent_mode = None;
        self.text_fit_pick = None;
        self.distance_edit = None;
        self.selected_constraint = None;
        self.column_click(Icon::Draw(tool));
        self.status = tool.tip().into();
    }

    /// N: the selected vector into node editing (a drawn shape becomes a plain vector, as in
    /// the original), and back to selecting.
    fn toggle_node_edit(&mut self) {
        if self.tool == DrawTool::NodeEdit {
            self.tool = DrawTool::Select;
            self.status = DrawTool::Select.tip().into();
            return;
        }
        if self.edit.selection.is_empty() {
            self.status = "Erst einen Vektor auswählen, dann „N“ drücken".into();
            return;
        }
        let shapes_only = self.shapes.iter().any(|s| self.edit.selection.contains(&s.id) && s.nodes().is_none());
        if shapes_only {
            self.to_curves();
        }
        self.dims = None;
        self.edit.rotate_mode = false;
        self.tool = DrawTool::NodeEdit;
        self.status = DrawTool::NodeEdit.tip().into();
    }

    /// Esc: stop a drag (putting the shapes back), else leave the rotate mode, else drop a line
    /// being drawn, else go back to selecting, else clear the selection.
    fn cancel(&mut self) {
        if self.selected_constraint.take().is_some() {
            return;
        }
        if self.cancel_align_mode() {
            return;
        }
        if self.cancel_on_line_mode() {
            return;
        }
        if self.cancel_tangent_mode() {
            return;
        }
        if self.cancel_text_fit_pick() {
            return;
        }
        if self.cancel_offset_mode() {
            return;
        }
        if self.cancel_dim_mode() {
            return;
        }
        if self.cancel_calibrate() {
            return;
        }
        if self.edit.is_busy() {
            self.edit.cancel(&mut self.shapes);
            if self.gesture_undo {
                self.undo.pop_last();
                self.gesture_undo = false;
            }
        } else if self.edit.rotate_mode {
            self.edit.rotate_mode = false;
        } else if !self.poly.is_empty() || self.drawing.is_some() {
            self.poly.clear();
            self.drawing = None;
        } else if self.tool != DrawTool::Select {
            self.tool = DrawTool::Select;
        } else {
            self.edit.selection.clear();
        }
    }

    fn save_thumbnail(&mut self, ctx: &egui::Context) {
        if self.thumb_pending == 0 || self.shot.is_some() {
            return;
        }
        let now = ctx.input(|i| i.time);
        if self.thumb_pending != 1 && now - self.thumb_started > 3.0 {
            // no picture came: give up, and let whatever waited for it go on
            self.thumb_pending = 0;
            if let Some(mode) = self.thumb_restore_mode.take() {
                self.mode = mode;
            }
            return;
        }
        if self.thumb_pending == 1 {
            self.thumb_started = now;
            // Switch to 3D and ensure a simulation exists
            self.thumb_restore_mode = Some(self.mode);
            self.mode = ViewMode::ThreeD;
            if self.sim.is_none() {
                self.start_preview(false);
            }
            self.thumb_pending = 2;
            ctx.request_repaint();
            return;
        }
        if self.thumb_pending == 2 {
            // Wait one frame for the 3D view to render
            self.thumb_pending = 3;
            ctx.request_repaint();
            return;
        }
        if self.thumb_pending == 3 {
            self.thumb_pending = 4;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            ctx.request_repaint();
            return;
        }
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = image {
            self.thumb_pending = 0;
            // Restore the original view mode
            if let Some(mode) = self.thumb_restore_mode.take() {
                self.mode = mode;
            }
            let Some(path) = &self.path else { return };
            let thumb = thumb_path(path);
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(full) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                let ppp = ctx.pixels_per_point();
                let r = self.canvas_rect;
                let x = (r.left() * ppp).round() as u32;
                let y = (r.top() * ppp).round() as u32;
                let cw = ((r.width() * ppp).round() as u32).min(w as u32 - x);
                let ch = ((r.height() * ppp).round() as u32).min(h as u32 - y);
                let cropped = image::imageops::crop_imm(&full, x, y, cw, ch).to_image();
                let tw = 320u32;
                let th = (tw as f32 * ch as f32 / cw as f32).round().max(1.0) as u32;
                let small = image::imageops::resize(&cropped, tw, th, image::imageops::FilterType::Triangle);
                let _ = small.save(&thumb);
            }
        }
    }

    /// Capture the window into the video recording, if one is running: request a screenshot when a
    /// video frame is due and feed the arriving picture to the recorder. Runs every frame, after the
    /// window is drawn, so the picture holds the virtual cursor, its status panel and any caption.
    /// Skipped while a PNG screenshot is pending, so the two never fight over the screenshot event.
    fn pump_recording(&mut self, ctx: &egui::Context) {
        if self.recorder.is_none() || self.shot.is_some() {
            return;
        }
        let now = ctx.input(|i| i.time);
        // pick up a picture asked for on an earlier frame
        let image = ctx.input(|i| i.raw.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        }));
        if let (Some(img), Some(rec)) = (image, self.recorder.as_mut()) {
            rec.frame(img, now);
        }
        // the encoder gave up: stop at once and say why, instead of recording into nothing until
        // the script's recording_stop (which then reports this reason)
        if self.recorder.as_ref().is_some_and(|r| r.failed()) {
            let why = self.recorder.take().map_or_else(|| "the recording stopped".to_string(), |r| r.stop().err().unwrap_or_else(|| "the recording stopped".into()));
            self.status = format!("Aufnahme abgebrochen: {why}");
            self.recording_failed = Some(why);
            return;
        }
        // ask for the next one when it is due, and keep the frames coming so the video is steady
        if self.recorder.as_ref().is_some_and(|r| r.wants_frame(now)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        ctx.request_repaint();
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some((_, frames, _)) = &mut self.shot else { return };
        *frames += 1;
        let frame = *frames;
        ctx.request_repaint();
        // a toast just before the picture, to review its look
        if frame == 100 && std::env::var("CNCCRAFT_SHOW_TOAST").is_ok() {
            crate::widgets::toast::post(ctx, t!("Hilfslinien gesperrt: Sie können nicht mehr verschoben, bearbeitet oder gelöscht werden. Formen rasten weiter an ihnen ein."));
        }
        // the value field of a construction line open, as after a long press on its number
        if frame == 90 {
            if let Some(id) = std::env::var("CNCCRAFT_GUIDE_EDIT").ok().and_then(|v| v.parse::<u64>().ok()) {
                self.open_guide_edit(id);
            }
        }
        let Some((path, _, close_after)) = &self.shot else { return };
        let close_after = *close_after;
        if frame == 110 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = image {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match image::save_buffer(&*path, &bytes, w as u32, h as u32, image::ExtendedColorType::Rgba8) {
                Ok(()) => eprintln!("Bild gespeichert: {}", path.display()),
                Err(e) => eprintln!("Bild konnte nicht gespeichert werden: {e}"),
            }
            self.shot = None;
            // the command-line screenshot mode quits when done; an MCP screenshot leaves the app open
            if close_after {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if frame > 400 {
            eprintln!("Kein Bild erhalten");
            self.shot = None;
            if close_after {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("cnccraft_theme", self.theme_choice.key().to_string());
        storage.set_string("cnccraft_lang", self.lang.code().to_string());
        storage.set_string("cnccraft_post_idx", self.post_idx.to_string());
        storage.set_string("cnccraft_gcode_in_3d", self.paths_in_3d.to_string());
        // the script survives a restart, so a demo being written is not lost
        storage.set_string("cnccraft_script", self.script_text.clone());
        let paths: Vec<String> = self.recent_files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        if let Ok(json) = serde_json::to_string(&paths) {
            storage.set_string("cnccraft_recent", json);
        }
        storage.set_string("cnccraft_tools_open", self.tools_open.to_string());
        storage.set_string("cnccraft_snap_to_geometry", self.snap_to_geometry.to_string());
        storage.set_string("cnccraft_snap_to_center", self.snap_to_center.to_string());
        storage.set_string("cnccraft_snap_to_gap", self.snap_to_gap.to_string());
        storage.set_string("cnccraft_snap_grid", self.snap_grid.to_string());
        storage.set_string("cnccraft_grid_spacing", self.grid_spacing.to_string());
        storage.set_string("cnccraft_snap_radius", self.snap_radius_px.to_string());
        storage.set_string("cnccraft_show_dims", self.show_dims.to_string());
        storage.set_string("cnccraft_paths_open", self.paths_open.to_string());
        storage.set_string("cnccraft_sim_rate", self.sim_rate.to_string());
        storage.set_string("cnccraft_sim_quality", self.sim_quality.to_string());
        storage.set_string("cnccraft_preview_scope", format!("{:?}", self.preview_scope));
        storage.set_string("cnccraft_output_scope", format!("{:?}", self.output_scope));
        storage.set_string("cnccraft_export_per_tool", self.export_per_tool.to_string());
        storage.set_string("cnccraft_cam_perspective", self.cam.perspective.to_string());
        storage.set_string("cnccraft_layer_type", (if self.last_layer_image { "image" } else { "vector" }).into());
        storage.set_string("cnccraft_tools", self.lib.to_json());
        storage.set_string("cnccraft_materials", self.materials.to_json());
        if let Some(json) = self.last_job.as_ref().and_then(|j| serde_json::to_string(j).ok()) {
            storage.set_string("cnccraft_last_job", json);
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.selftest_input(raw_input);
        let mut hand = false;
        if raw_input.viewport_id == egui::ViewportId::ROOT {
            // the presenter's awaited key or click releases the script and goes no further
            if self.presenter.filter_input(raw_input) {
                ctx.request_repaint();
            }
            // while the script waits, the presenter's hand drives and the cursor follows it;
            // otherwise a playing script has the window to itself
            hand = self.route_input(ctx, raw_input);
        }
        if !hand {
            self.demo.feed(raw_input);
        }
        self.take_tabs(raw_input);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.egui_ctx = Some(ctx.clone());
        self.sync_theme(ctx);
        // carry out any MCP tool calls that arrived since the last frame, and keep the frames
        // coming while the virtual cursor is still playing a demo
        self.pump_mcp(ctx);
        self.drive_menu(ctx);
        self.drive_agent_script(ctx);
        self.drive_script(ctx);
        self.drive_presenter();
        if self.demo.busy() || self.demo.animating() {
            ctx.request_repaint();
        }
        // after a short rest with nothing playing, the virtual cursor hides itself (about 1.5 s at
        // 60 fps); any new MCP command or script step turns it back on
        if self.demo.on {
            let active = self.demo.busy() || self.menu_drive_busy() || self.script_busy() || self.script_playing() || self.presenter.hand;
            if active {
                self.cursor_idle = 0;
            } else {
                self.cursor_idle += 1;
                if self.cursor_idle >= 90 {
                    self.demo.on = false;
                    self.cursor_idle = 0;
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                }
            }
        }
        // pick up a finished update check and repaint the window showing it, if one is open
        if self.update.poll() && (self.about || self.update_dialog) {
            ctx.request_repaint();
        }
        // a layer was switched on or off: what is on it joins or leaves the picking and the cutting.
        // Pattern children are frozen too (passive ghosts of their source), in the same pass so the
        // flag stays stable frame to frame and does not trigger an endless recompute.
        let children = self.pattern_child_ids();
        if self.layers.sync_with(&mut self.shapes, |id| children.contains(&id)) {
            self.edit.retain_existing(&self.shapes);
            self.recompute_all();
        }
        self.edit.priority_layer = self.layers.active;
        if self.selftest.is_some() {
            // the synthetic events come one per frame, so keep the frames coming
            ctx.request_repaint();
        }
        // closing the window (or quitting) with unsaved changes asks first
        if ctx.input(|i| i.viewport().close_requested()) && self.shot.is_none() && self.selftest.is_none() && self.is_dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.unsaved = Some(Pending::Close);
        }
        // the title bar shows whether there are unsaved changes (looked at twice a second)
        let now = ctx.input(|i| i.time);
        if now - self.dirty_checked > 0.5 {
            self.dirty_checked = now;
            self.dirty_shown = self.is_dirty();
        }
        crate::quit::set_dirty(self.dirty_shown);
        // "Quit" from the Dock (or ⌘Q) was held back by the system because of unsaved changes
        if crate::quit::take_request() && self.shot.is_none() && self.selftest.is_none() {
            if self.is_dirty() {
                self.unsaved = Some(Pending::Close);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        self.keys(ctx);
        // a window that wants an answer first: nothing is left half typed above it
        if self.modal_open() {
            self.abort_inputs();
        }
        self.refresh_vars();
        self.apply_constraints();
        self.poll_bg_compute();
        if self.bg_compute.is_some() {
            ctx.request_repaint();
        }
        if self.rebase {
            self.rebase = false;
            self.saved_text = self.project_text();
        }
        // rotating shapes is not possible for now: it comes back later as an angle constraint
        self.edit.rotate_mode = false;
        // the arrangement of the original: see the layout module
        self.title_bar(ctx);
        self.layer_window(ctx);
        if !self.start_page {
            self.status_bar(ctx);
            self.tool_column(ctx);
            self.tool_form_panel(ctx);
            self.toolpath_panel(ctx);
        }
        // a tooltip with an icon and one without, held on screen to review their look
        if self.shot.is_some() && std::env::var("CNCCRAFT_SHOW_TIP").is_ok() {
            let tips = [
                (Pos2::new(320.0, 110.0), Tip::new(t!("Tasche"), t!("Räumt die Fläche innerhalb geschlossener Vektoren bis zur Zieltiefe aus: als Ringe von innen nach außen, hin und her im Raster oder als eine durchgehende Spirale. Flächen innerhalb der Tasche bleiben als Inseln stehen.")).icon(Icon::Pocket).big(), false),
                (Pos2::new(320.0, 260.0), layout::tool_tip(Icon::Union), true),
                (Pos2::new(320.0, 380.0), Tip::new(t!("Zustellung"), t!("So tief schneidet der Fräser je Durchgang. Die Zieltiefe wird in gleich große Durchgänge geteilt.")), false),
            ];
            for (i, (at, tip, disabled)) in tips.iter().enumerate() {
                egui::Area::new(egui::Id::new(("review_tip", i))).order(egui::Order::Tooltip).fixed_pos(*at).show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| if *disabled { tip.show_disabled(ui) } else { tip.show(ui) });
                });
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            if self.start_page {
                self.start_page_ui(ui);
                return;
            }
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.canvas_toolbar(ui);
            if self.mode == ViewMode::TwoD {
                self.canvas(ui);
            } else {
                self.view3d(ui);
            }
        });
        if !self.start_page {
            self.sheet_interact(ctx);
        }
        self.job_dialog_ui(ctx);
        self.pattern_dialog_ui(ctx);
        self.variables_dialog(ctx);
        self.new_variable_dialog(ctx);
        self.export_dialog_ui(ctx);
        self.export_file_ui(ctx);
        self.unsaved_ui(ctx);
        self.about_ui(ctx);
        self.update_ui(ctx);
        self.demo_ui(ctx);
        self.script_ui(ctx);
        self.command_help_ui(ctx);
        if self.shortcuts_open {
            dialogs::shortcuts::window(ctx, &mut self.shortcuts_open);
        }
        self.import_missing_ui(ctx);
        self.pp_dialog_ui(ctx);
        self.tool_dialog_ui(ctx);
        self.material_dialog_ui(ctx);
        self.calibrate_dialog(ctx);
        self.save_thumbnail(ctx);
        if self.thumb_pending == 0 {
            if let Some(what) = self.after_thumb.take() {
                self.run_pending(Some(ctx), what);
            }
        }
        crate::widgets::toast::show(ctx);
        // the caption first, then the virtual cursor, then the presenter's avatar over everything —
        // the cursor included (the cursor and the avatar share the top layer, painted in this order)
        self.draw_text_overlay(ctx);
        self.demo.draw(ctx, self.canvas_rect);
        self.hand_pointer(ctx);
        self.draw_avatar(ctx);
        self.pump_recording(ctx);
        self.screenshot(ctx);
    }
}

// ---------------- helpers ----------------

/// The one layer on top of everything in the main window, shared by what must lie over all else in a
/// recording: the virtual cursor, then the presenter's avatar over it. One layer, because egui paints
/// separate layers of the same order in no fixed order — these two would swap places from frame to
/// frame. Within the layer, what is painted later lies on top.
pub(crate) fn top_overlay_layer() -> egui::LayerId {
    egui::LayerId::new(egui::Order::Debug, egui::Id::new("cnccraft_top_overlay"))
}

/// Map an MCP key name to an `egui::Key` (named keys, or a single letter/digit).
pub(crate) fn parse_key(name: &str) -> Option<egui::Key> {
    use egui::Key;
    Some(match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => Key::Enter,
        "escape" | "esc" => Key::Escape,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "delete" | "del" => Key::Delete,
        "backspace" => Key::Backspace,
        "up" => Key::ArrowUp,
        "down" => Key::ArrowDown,
        "left" => Key::ArrowLeft,
        "right" => Key::ArrowRight,
        s if s.len() == 1 => egui::Key::from_name(&s.to_ascii_uppercase())?,
        _ => return None,
    })
}

fn thumb_path(project: &std::path::Path) -> PathBuf {
    let mut p = project.as_os_str().to_owned();
    p.push(".thumb.png");
    PathBuf::from(p)
}

/// One labelled dimension text field (value shown in the dialog's units).
fn dim_row(ui: &mut egui::Ui, label: &str, v: &mut f64, f: f64, unit: &str, max: f64) {
    ui.horizontal(|ui| {
        ui.add_sized(Vec2::new(78.0, 20.0), egui::Label::new(egui::RichText::new(label).color(ink())));
        let mut text = format!("{:.3}", *v * f);
        // trim trailing zeros for a tidy field
        while text.contains('.') && (text.ends_with('0') || text.ends_with('.')) {
            text.pop();
        }
        let resp = ui.add_sized(Vec2::new(96.0, 22.0), egui::TextEdit::singleline(&mut text).horizontal_align(egui::Align::Min));
        if resp.changed() {
            if let Ok(parsed) = text.trim().replace(',', ".").parse::<f64>() {
                *v = (parsed / f).clamp(0.05, max);
            }
        }
        ui.label(egui::RichText::new(unit).color(muted()));
    });
}

/// A two-option segmented toggle (like the in/mm switch), primary side filled.
fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: [(T, String); 2]) -> bool {
    let mut changed = false;
    egui::Frame::none().fill(separator()).rounding(4.0).inner_margin(2.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (opt, label) in options {
                let on = *value == opt;
                let b = egui::Button::new(egui::RichText::new(label).color(if on { Color32::WHITE } else { ink() }))
                    .fill(if on { PRIMARY } else { Color32::TRANSPARENT })
                    .rounding(4.0)
                    .min_size(Vec2::new(58.0, 22.0));
                if ui.add(b).clicked() && !on {
                    *value = opt;
                    changed = true;
                }
            }
        });
    });
    changed
}

/// A small 3D block sketch with X/Y/Z marks, like the job illustration.
fn block_sketch(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(72.0, 60.0), Sense::hover());
    let p = ui.painter();
    let o = rect.left_top() + Vec2::new(8.0, 20.0);
    let w = 38.0;
    let h = 24.0;
    let d = Vec2::new(16.0, -11.0); // depth offset
    let fl = [o, o + Vec2::new(w, 0.0), o + Vec2::new(w, h), o + Vec2::new(0.0, h)];
    let top = [fl[0] + d, fl[1] + d, o + Vec2::new(w, 0.0), o];
    let wood = Color32::from_rgb(0xd8, 0xb8, 0x88);
    let line = Stroke::new(1.3_f32, Color32::from_gray(90));
    // top face
    p.add(egui::Shape::convex_polygon(vec![o, o + Vec2::new(w, 0.0), o + Vec2::new(w, 0.0) + d, o + d], wood.gamma_multiply(1.1), line));
    // right face
    p.add(egui::Shape::convex_polygon(vec![o + Vec2::new(w, 0.0), o + Vec2::new(w, h), o + Vec2::new(w, h) + d, o + Vec2::new(w, 0.0) + d], wood.gamma_multiply(0.82), line));
    // front face
    p.add(egui::Shape::convex_polygon(fl.to_vec(), wood, line));
    let _ = top;
    // axis hints
    p.text(o + Vec2::new(w / 2.0, h + 7.0), Align2::CENTER_CENTER, "X", FontId::proportional(9.0), muted());
    p.text(o + Vec2::new(w + d.x / 2.0 + 6.0, h / 2.0 + d.y / 2.0), Align2::CENTER_CENTER, "Y", FontId::proportional(9.0), muted());
    p.text(o + Vec2::new(-5.0, h / 2.0), Align2::CENTER_CENTER, "Z", FontId::proportional(9.0), muted());
}

impl App {
    /// Draw, in the 2D view, the cutter's path of every visible toolpath as a band in the tool's
    /// colour at 20 % opacity and the width of the cutter — like Estlcam's yellow marker. The width
    /// is the cutter diameter; for a V-bit it is the engraved width at that depth
    /// (2·depth·tan(angle/2), capped at the diameter), so a deeper V-cut draws a wider band. Rapid
    /// moves (the cutter lifted) are not drawn. This shows where the cutter really travels, so an
    /// overlap with another contour is easy to see.
    /// Draw, in the 2D view, the area every visible toolpath's cutter sweeps — like Estlcam's
    /// yellow marker. The real swept area is computed once as a polygon union (so five overlapping
    /// passes do not stack into dark marker-over-marker artefacts) and filled in the tool's colour
    /// at 20 %. The band is the cutter's width; for a V-bit it is the engraved width at that depth
    /// (2·depth·tan(angle/2), capped at the diameter), so a deeper V-cut is wider. Rapid moves
    /// (cutter lifted) are left out. This shows exactly where the cutter travels and which contours
    /// it would touch.
    fn draw_toolpath_bands(&self, painter: &egui::Painter) {
        for &i in &self.preview_indices() {
            let tp = &self.toolpaths[i];
            let half_angle = (tp.tool.angle / 2.0).to_radians();
            let is_v = tp.tool.kind == crate::tools::ToolKind::VBit && half_angle > 0.0;
            // the cutter radius at depth `d` below the surface, in mm
            let radius_at = |d: f64| -> f64 {
                if is_v {
                    (d.max(0.0) * half_angle.tan()).min(tp.tool.diameter / 2.0).max(0.1)
                } else {
                    tp.tool.diameter / 2.0
                }
            };
            // group the cutting moves into polylines, bucketed by cutter radius (a V-bit's radius
            // grows with depth; a flat cutter has one bucket). Each bucket's polylines are swept
            // and the buckets are unioned into one area.
            let mut buckets: std::collections::BTreeMap<i64, Vec<Vec<shape_edit::Pt>>> = std::collections::BTreeMap::new();
            let mut run: Vec<shape_edit::Pt> = Vec::new();
            let mut run_key: Option<i64> = None;
            let flush = |run: &mut Vec<shape_edit::Pt>, run_key: &mut Option<i64>, buckets: &mut std::collections::BTreeMap<i64, Vec<Vec<shape_edit::Pt>>>| {
                if run.len() >= 2 {
                    if let Some(k) = *run_key {
                        buckets.entry(k).or_default().push(std::mem::take(run));
                    }
                }
                run.clear();
                *run_key = None;
            };
            for pair in tp.moves.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if b.rapid {
                    flush(&mut run, &mut run_key, &mut buckets);
                    continue;
                }
                let depth = ((-a.to[2]).max(0.0) + (-b.to[2]).max(0.0)) / 2.0;
                let key = (radius_at(depth) * 50.0).round() as i64; // bucket radii to 0.02 mm
                if run_key.is_some() && run_key != Some(key) {
                    // width changed (a V-bit going deeper): close this run, start one at the join
                    let last = [a.to[0], a.to[1]];
                    flush(&mut run, &mut run_key, &mut buckets);
                    run.push(last);
                }
                if run.is_empty() {
                    run.push([a.to[0], a.to[1]]);
                }
                run.push([b.to[0], b.to[1]]);
                run_key = Some(key);
            }
            flush(&mut run, &mut run_key, &mut buckets);

            let mut region = shape_edit::Region::empty();
            for (k, polylines) in &buckets {
                let r = *k as f64 / 50.0;
                region = region.union(&shape_edit::Region::swept(polylines, r));
            }
            if region.is_empty() {
                continue;
            }
            let col = self.tp_layer_color(tp).gamma_multiply(0.2);
            let mut mesh = egui::epaint::Mesh::default();
            for tri in region.triangles() {
                let base = mesh.vertices.len() as u32;
                for p in tri {
                    mesh.colored_vertex(self.to_screen(p), col);
                }
                mesh.add_triangle(base, base + 1, base + 2);
            }
            painter.add(egui::epaint::Shape::mesh(mesh));
        }
    }

    fn tp_layer_color(&self, tp: &crate::toolpath::Toolpath) -> Color32 {
        let layer_id = tp.shape_ids.iter()
            .find_map(|&sid| self.shapes.iter().find(|s| s.id == sid))
            .map(|item| item.layer)
            .unwrap_or(self.layers.active);
        let colour_idx = self.layers.get(layer_id).map_or(0, |l| l.colour);
        let c = crate::layers::PALETTE[colour_idx % crate::layers::PALETTE.len()];
        Color32::from_rgb(c[0], c[1], c[2])
    }
}

fn fmt_time(min: f64) -> String {
    let s = (min * 60.0).round() as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

impl App {
    /// Carry out the MCP tool calls that arrived since the last frame. Each call is looked up in the
    /// tool registry and run on the app here (the UI thread), so pointer and keyboard tools play
    /// through the visible cursor and act on the real widgets and dialogs — the point of the server
    /// is to drive CncCraft exactly as a person would, for recordings. The client paces itself with
    /// `window`/`wait`.
    fn pump_mcp(&mut self, ctx: &egui::Context) {
        // take the calls out first so we do not borrow self.mcp across the handling
        let calls: Vec<mcp::Call> = match &self.mcp {
            Some(m) => m.rx.try_iter().collect(),
            None => return,
        };
        for call in calls {
            let result = mcp::tools::dispatch(self, ctx, &call.tool, &call.args)
                .unwrap_or_else(|| mcp::ToolResult::err(format!("unknown tool {}", call.tool)));
            let _ = call.reply.send(result);
        }
        if self.mcp.is_some() {
            ctx.request_repaint();
        }
    }

    /// Pick the theme: follow the system, light or dark.
    /// Switch the interface language; it takes effect with the next frame.
    pub(super) fn set_lang(&mut self, ctx: &egui::Context, lang: crate::lang::Lang) {
        self.lang = lang;
        lang.apply();
        ctx.request_repaint();
    }

    pub(super) fn set_theme_choice(&mut self, ctx: &egui::Context, choice: crate::theme::Choice) {
        self.theme_choice = choice;
        self.sync_theme(ctx);
        self.status = match choice {
            crate::theme::Choice::System => t!("Design folgt dem System"),
            crate::theme::Choice::Light => t!("Helles Design"),
            crate::theme::Choice::Dark => t!("Dunkles Design"),
        }
        .into();
    }

    /// Bring the colours in line with the choice (and with the system when it follows it).
    pub(super) fn sync_theme(&mut self, ctx: &egui::Context) {
        let dark = self.theme_choice.dark(ctx.system_theme());
        if dark != self.dark {
            self.dark = dark;
            crate::theme::apply(ctx, dark);
        }
    }
}

