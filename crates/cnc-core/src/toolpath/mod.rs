//! Toolpath tools. Each cutting strategy (profile, pocket, drill, V-carve) lives in its own file
//! under `strategies/` and implements [`ToolpathKind`]; a new one is added by writing one file
//! there and registering it in [`Strategy::kind`].
//!
//! Z is 0 at the material surface and negative into the material. All shared helpers the tools
//! use to emit cutter moves (retract/plunge, ring cutting, tabs, raster fill) live here.

mod strategies;

use shape_edit::Guid;
use crate::geom::{bounds_of, dist, orient, perimeter, Contour, Item, Pt, Ring};
use crate::tools::{Tool, ToolKind, ToolLibrary};
use serde::{Deserialize, Serialize};

pub use strategies::{Cap, Clearing, DrillTool, PocketTool, ProfileTool, SlotTool, VCarveMode, VCarveTool};
pub use strategies::drill::MIN_PECK;

pub const SAFE_Z: f64 = 5.0; // estimated
pub const HOME_Z: f64 = 10.0; // estimated
pub const TAB_LENGTH: f64 = 6.0; // estimated
pub const TAB_THICKNESS: f64 = 3.0; // estimated
pub const RETRACT_GAP: f64 = 1.0; // estimated
pub const RAPID_RATE: f64 = 5000.0; // estimated, mm/min
/// Cut-out pass depth from ToolpathDefaults/CutOutMachine.default: 0.075 in.
pub const CUT_OUT_PASS_DEPTH_IN: f64 = 0.075;
/// How steeply the cutter ramps into the material along its path, in degrees (CncCraft's own
/// default for hobby machines; 0 plunges straight down).
pub const RAMP_ANGLE: f64 = 5.0;
/// Below this contour or line length the cutter plunges straight instead of ramping (1 mm, or
/// its inch equivalent).
pub const RAMP_MIN_LENGTH: f64 = 1.0;
/// Below this depth to go the cutter plunges straight (0.01 × 1 mm).
pub const RAMP_MIN_DEPTH: f64 = 0.01;
/// A zig-zag ramp gets one more cycle when more than this share of a cycle is left.
pub const RAMP_ZIGZAG_REST: f64 = 0.1;
/// How far over the material still standing the cutter comes down before an entry, and hops over
/// ground the pass before cleared (mm).
pub const HOP_CLEARANCE: f64 = 0.5;

/// How a strategy lets the cutter get over to its next cut without going up to safe height.
pub trait Links {
    /// Whether it may stay down at depth and feed straight from `a` to `b` (the neighbouring pass,
    /// through material it has just cleared).
    fn stay_down(&self, a: Pt, b: Pt) -> bool;
    /// Whether it may lift just over the floor the pass before left and hop straight from `a` to
    /// `b`: the whole way must run over ground that pass cleared.
    fn hop(&self, a: Pt, b: Pt) -> bool;
}

fn default_ramp_angle() -> f64 {
    RAMP_ANGLE
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ZZero {
    MaterialSurface,
    MachineBed,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Datum {
    LowerLeft,
    Center,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
    pub z_zero: ZZero,
    pub datum: Datum,
    pub material: String,
    pub safe_z: f64,
    pub home_z: f64,
    /// The document's unit: shown and typed in, fixed when the job is made (#40).
    pub inches: bool,
}

impl Job {
    /// The unit the document is shown and typed in.
    pub fn unit(&self) -> shape_edit::units::Unit {
        shape_edit::units::Unit::of(self.inches)
    }

    /// The height the job starts at: never below the safe height, since the first travel goes from
    /// there (old files may hold a lower one).
    pub fn home_height(&self) -> f64 {
        self.home_z.max(self.safe_z)
    }
}

impl Default for Job {
    fn default() -> Self {
        Job {
            width: 300.0,
            height: 200.0,
            thickness: 18.0,
            z_zero: ZZero::MaterialSurface,
            datum: Datum::LowerLeft,
            material: "Softwood".into(),
            safe_z: SAFE_Z,
            home_z: HOME_Z,
            inches: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Side {
    Outside,
    Inside,
    On,
}

/// The per-tool parameters, stored with the toolpath and shown in the editor. Each variant maps
/// to the tool class of the same name.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Strategy {
    Profile { side: Side, climb: bool, tabs: bool, tab_count: u32 },
    /// `raster` wins over `spiral`; neither is concentric offset rings. Old files have no spiral.
    Pocket { raster: bool, climb: bool, #[serde(default)] raster_angle: f64, #[serde(default)] spiral: bool },
    Drill,
    VCarve { max_depth: f64, #[serde(default)] mode: VCarveMode },
    Slot { side: Side, climb: bool, #[serde(default)] caps: Cap },
}

impl Strategy {
    pub fn label(&self) -> String {
        self.kind().label()
    }

    /// Its name as the source writes it (German): the key of its translations.
    pub fn label_key(&self) -> &'static str {
        match self {
            Strategy::Profile { .. } => "Profil",
            Strategy::Pocket { .. } => "Tasche",
            Strategy::Drill => "Bohren",
            Strategy::VCarve { .. } => "V-Carving",
            Strategy::Slot { .. } => "Nut",
        }
    }

    /// The tool class that computes this strategy.
    pub fn kind(&self) -> Box<dyn ToolpathKind> {
        match *self {
            Strategy::Profile { side, climb, tabs, tab_count } => Box::new(ProfileTool { side, climb, tabs, tab_count }),
            Strategy::Pocket { raster, climb, raster_angle, spiral } => Box::new(PocketTool { clearing: Clearing::of(raster, spiral), climb, raster_angle }),
            Strategy::Drill => Box::new(DrillTool),
            Strategy::VCarve { max_depth, mode } => Box::new(VCarveTool { max_depth, mode }),
            Strategy::Slot { side, climb, caps } => Box::new(SlotTool { side, climb, caps }),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Move {
    pub to: [f64; 3],
    pub rapid: bool,
}

/// What a tool is told when it computes its cutter moves.
pub struct CutContext<'a> {
    pub tool: &'a Tool,
    pub start_depth: f64,
    pub cut_depth: f64,
    /// All contours of the selected shapes.
    pub contours: &'a [Contour],
}

impl CutContext<'_> {
    pub fn radius(&self) -> f64 {
        self.tool.diameter / 2.0
    }
    pub fn closed(&self) -> Vec<Contour> {
        self.contours.iter().filter(|c| c.closed).cloned().collect()
    }
    pub fn depths(&self) -> Vec<f64> {
        pass_depths(self.start_depth, self.cut_depth, self.tool.stepdown)
    }
    /// Where the material still stands above the pass at depth index `i`: the pass before, or
    /// the start depth for the first.
    pub fn top_of(&self, depths: &[f64], i: usize) -> f64 {
        if i == 0 {
            -self.start_depth
        } else {
            depths[i - 1]
        }
    }
}

/// `moves` with no rapid below `safe` (#32): a rapid that goes below it is split where it crosses
/// it, the part above stays a rapid, the part below is fed (straight down at the plunge feed,
/// across at the cutting feed). Only straight up out of a cut stays a rapid: the cutter goes back
/// the way it just came.
// WHY: below the safe height there may be material the program does not know of (warped stock,
// a clamp, a zero a little off); a rapid into it breaks the cutter, a feed only cuts it
/// The ends of the moves that cut: feeds, but not those on the way down only (a feed straight down
/// that another move down follows: through the air to just over the material, before its ramp or
/// plunge). For tests.
#[cfg(test)]
pub fn cutting_points(moves: &[Move]) -> Vec<[f64; 3]> {
    (0..moves.len()).filter(|&i| !moves[i].rapid && !on_the_way_down(moves, i)).map(|i| moves[i].to).collect()
}

/// Move `i` is a feed straight down into the material (below the surface), not only on the way
/// down to a ramp. For tests.
#[cfg(test)]
pub fn plunges(moves: &[Move], i: usize) -> bool {
    let (a, b) = (moves[i - 1].to, moves[i].to);
    !moves[i].rapid && b[2] < a[2] - 1e-6 && b[2] < -1e-6 && (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6 && !on_the_way_down(moves, i)
}

/// Move `i` is a feed straight down that is followed by another move down. For tests.
#[cfg(test)]
pub fn on_the_way_down(moves: &[Move], i: usize) -> bool {
    let (Some(a), Some(b), Some(c)) = (i.checked_sub(1).map(|p| moves[p].to), moves.get(i).map(|m| m.to), moves.get(i + 1).map(|m| m.to)) else { return false };
    let upright = (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6;
    upright && b[2] < a[2] && c[2] < b[2] - 1e-9
}

pub fn slow_below_safe(moves: Vec<Move>, safe: f64) -> Vec<Move> {
    let mut out = Vec::with_capacity(moves.len());
    let mut prev: Option<[f64; 3]> = None;
    for m in moves {
        let below = |z: f64| z < safe - 1e-9;
        let Some(a) = prev.replace(m.to) else {
            out.push(Move { rapid: m.rapid && !below(m.to[2]), ..m });
            continue;
        };
        let b = m.to;
        let upright = (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6;
        if !m.rapid || !(below(a[2]) || below(b[2])) || (upright && b[2] >= a[2]) {
            out.push(m);
            continue;
        }
        // where the move crosses the safe height, if it does
        let crossing = (below(a[2]) != below(b[2])).then(|| {
            let t = (safe - a[2]) / (b[2] - a[2]);
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, safe]
        });
        match crossing {
            // coming down: fast to the safe height, then slowly
            Some(c) if below(b[2]) => {
                // from the safe height itself there is no fast part
                if (a[2] - safe).abs() > 1e-9 {
                    out.push(Move { to: c, rapid: true });
                }
                out.push(Move { to: b, rapid: false });
            }
            // going up and across: slowly up to the safe height, then fast
            Some(c) => {
                out.push(Move { to: c, rapid: false });
                out.push(Move { to: b, rapid: true });
            }
            None => out.push(Move { to: b, rapid: false }),
        }
    }
    out
}

/// One cutting strategy. Each tool class implements this; the big match is gone.
pub trait ToolpathKind {
    /// Short name shown in the UI.
    fn label(&self) -> String;
    /// Emit the cutter moves into `out`. Returns a warning when the result is empty/invalid.
    fn cut(&self, out: &mut Out, cx: &CutContext) -> Option<String>;
}

/// One outline of a shape that has several with names (a plugin's shape).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub shape: Guid,
    pub outline: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Toolpath {
    pub name: String,
    pub strategy: Strategy,
    pub tool: Tool,
    pub start_depth: f64,
    pub cut_depth: f64,
    /// The depths as typed when they are a formula or use variables (`platte_d/2`): the number
    /// above is worked out from it whenever the variables change. Old files have none.
    #[serde(default)]
    pub start_expr: Option<String>,
    #[serde(default)]
    pub cut_expr: Option<String>,
    pub shape_ids: Vec<Guid>,
    /// Of these shapes only the outlines listed are cut; of a shape with none listed, all of them.
    /// Old files have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    pub visible: bool,
    /// How steeply the cutter ramps into the material (degrees, 0 = straight down). Old files get
    /// the default.
    #[serde(default = "default_ramp_angle")]
    pub ramp_angle: f64,
    #[serde(skip)]
    pub moves: Vec<Move>,
    /// What is wrong with it, as worked out: each step of the computation adds what it finds.
    #[serde(skip)]
    pub problems: Vec<String>,
    /// Its shapes with an open outline it can't cut (a pocket or profile needs closed ones), as
    /// worked out: an error of the document, see crate::issues.
    #[serde(skip)]
    pub open_shapes: Vec<Guid>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub cut_len: f64,
    pub rapid_len: f64,
    pub minutes: f64,
}

impl Toolpath {
    /// Work the depths out again from their formulas (a formula that can't be worked out leaves the
    /// number as it was). Returns whether a depth changed.
    pub fn resolve_depths(&mut self, lookup: &dyn shape_edit::calc::Lookup) -> bool {
        let mut changed = false;
        for (expr, value) in [(&self.start_expr, &mut self.start_depth), (&self.cut_expr, &mut self.cut_depth)] {
            if let Some(e) = expr {
                if let Ok(v) = shape_edit::calc::eval_len(e, lookup) {
                    let v = v.max(0.0);
                    if (v - *value).abs() > 1e-9 {
                        *value = v;
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    /// A variable was renamed: the formulas use the new name. Returns whether one changed.
    pub fn rename_variable(&mut self, from: &str, to: &str) -> bool {
        let mut changed = false;
        for expr in [&mut self.start_expr, &mut self.cut_expr].into_iter().flatten() {
            if shape_edit::calc::names_in(expr).iter().any(|n| n == from) {
                *expr = shape_edit::calc::rename_in(expr, from, to);
                changed = true;
            }
        }
        changed
    }

    /// A variable was deleted: depths that used it become plain numbers (they keep their value).
    pub fn release_variable(&mut self, name: &str) {
        for expr in [&mut self.start_expr, &mut self.cut_expr] {
            if expr.as_ref().is_some_and(|e| shape_edit::calc::names_in(e).iter().any(|n| n == name)) {
                *expr = None;
            }
        }
    }

    /// The outlines this toolpath cuts: every outline of its shapes, or just the chosen ones of a
    /// plugin's shape; and the names of chosen outlines the shape no longer has.
    pub fn chosen_outlines(&self, shapes: &[Item]) -> (Vec<Contour>, Vec<&str>) {
        let mut missing: Vec<&str> = vec![];
        let mut contours: Vec<Contour> = vec![];
        for s in shapes.iter().filter(|s| !s.hidden && self.shape_ids.contains(&s.id)) {
            let mut parts = self.parts.iter().filter(|p| p.shape == s.id).peekable();
            if parts.peek().is_none() {
                contours.extend(s.outlines());
                continue;
            }
            // only these, also when they are gone: never the whole shape instead
            for p in parts {
                let found = match &s.shape {
                    shape_edit::Shape::Generated(g) => g.contours_of(&p.outline),
                    _ => vec![],
                };
                if found.is_empty() {
                    missing.push(&p.outline);
                }
                contours.extend(found);
            }
        }
        (contours, missing)
    }

    /// Whether this toolpath can do anything with `item`: drilling only with a circle in it, a
    /// pocket or profile only when all its outlines are closed; every other strategy with any shape.
    pub fn takes(&self, item: &Item) -> bool {
        match self.strategy {
            Strategy::Drill => !strategies::drill::holes_of_shape(item).0.is_empty(),
            _ if self.needs_closed() => {
                let outlines = item.outlines();
                !outlines.is_empty() && outlines.iter().all(|c| c.closed)
            }
            _ => true,
        }
    }

    /// Whether it cuts only closed outlines: a pocket clears an inside, a profile goes round one.
    /// An open line is cut with a slot.
    pub fn needs_closed(&self) -> bool {
        matches!(self.strategy, Strategy::Pocket { .. } | Strategy::Profile { .. })
    }

    /// Where a drilling toolpath drills: one point contour per hole (the circles' centres), and how
    /// many outlines it leaves out because they are no circles.
    pub fn drill_targets(&self, shapes: &[Item]) -> (Vec<Contour>, usize, Vec<&str>) {
        let (mut holes, mut skipped, mut missing) = (vec![], 0, vec![]);
        for s in shapes.iter().filter(|s| !s.hidden && self.shape_ids.contains(&s.id)) {
            let mut parts = self.parts.iter().filter(|p| p.shape == s.id).peekable();
            if parts.peek().is_none() {
                let (h, n) = strategies::drill::holes_of_shape(s);
                holes.extend(h);
                skipped += n;
                continue;
            }
            for p in parts {
                let found = match &s.shape {
                    shape_edit::Shape::Generated(g) => g.contours_of(&p.outline),
                    _ => vec![],
                };
                if found.is_empty() {
                    missing.push(p.outline.as_str());
                }
                let (h, n) = strategies::drill::holes_of_contours(&found);
                holes.extend(h);
                skipped += n;
            }
        }
        (holes.into_iter().map(|p| Contour::open(vec![p])).collect(), skipped, missing)
    }

    pub fn compute(&mut self, job: &Job, shapes: &[Item]) {
        self.problems.clear();
        // WHY: drilling goes by what a shape means, not its traced outline: a circle's centre. The
        // middle of any other area was a guess (a "C" drilled outside itself, a washer twice), so
        // such outlines are left out and named.
        let mut open_shapes = vec![];
        let (contours, skipped, missing) = if matches!(self.strategy, Strategy::Drill) {
            self.drill_targets(shapes)
        } else if self.needs_closed() {
            // WHY shape by shape: a closed outline opened later (a node deleted, a line trimmed)
            // stays in the toolpath; the shape it belongs to is named as an error instead of being
            // cut as something it no longer is
            let (mut all, mut missing) = (vec![], vec![]);
            for s in shapes.iter().filter(|s| self.shape_ids.contains(&s.id)) {
                let (c, m) = self.chosen_outlines(std::slice::from_ref(s));
                if c.iter().any(|c| !c.closed) {
                    open_shapes.push(s.id);
                }
                all.extend(c.into_iter().filter(|c| c.closed));
                missing.extend(m);
            }
            (all, 0, missing)
        } else {
            let (c, m) = self.chosen_outlines(shapes);
            (c, 0, m)
        };
        let not_drilled = (skipped > 0).then(|| t!("%{n} Umriss(e) werden nicht gebohrt: gebohrt werden nur Kreise", n = skipped));
        let missing: Vec<String> = missing.into_iter().map(str::to_string).collect();
        let missing = (!missing.is_empty()).then(|| t!("Diese Umrisse gibt es nicht mehr: %{names}", names = missing.join(", ")));
        // A toolpath starts at its first cut and ends over its last one, lifted to safe_z. It never
        // visits home or 0/0: the way from home to the first toolpath, and from one toolpath to the
        // next, is the first move of the next one, at safe_z (the job's hooks put the machine at home
        // height at the start and at safe_z between toolpaths and tools).
        let mut out = Out { moves: vec![], job, ramp_tan: self.ramp_angle.clamp(0.0, 89.0).to_radians().tan(), top: 0.0, start_top: -self.start_depth, ring_end: None };
        self.problems.extend(missing);
        if contours.is_empty() && skipped > 0 {
            self.problems.push(t!("Bohren braucht Kreise"));
        } else if contours.is_empty() && open_shapes.is_empty() {
            self.problems.push(t!("Keine Vektoren gewählt"));
        } else if contours.is_empty() {
            // only open outlines: the error about them says all there is to say
        } else if self.start_depth >= self.cut_depth - 1e-9 {
            // WHY: nothing lies between start and cut depth (fields swapped, or a formula's variable
            // moved): no cut at all, said instead of a toolpath silently left out of the export (#22)
            let u = job.unit();
            self.problems.push(t!("Starttiefe %{start} liegt nicht über der Zieltiefe %{cut}: nichts zu fräsen", start = u.len(self.start_depth), cut = u.len(self.cut_depth)));
        } else {
            let cx = CutContext { tool: &self.tool, start_depth: self.start_depth, cut_depth: self.cut_depth, contours: &contours };
            self.problems.extend(self.strategy.kind().cut(&mut out, &cx));
        }
        self.problems.extend(not_drilled);
        self.problems.extend(self.too_deep(job));
        self.problems.extend(self.stepover_too_wide(job));
        // a standing spindle (rpm 0) is an error of the document: see crate::issues
        out.retract();
        self.moves = out.moves;
        self.open_shapes = open_shapes;
        self.keep_above_cut_depth();
        self.moves = slow_below_safe(std::mem::take(&mut self.moves), job.safe_z);
    }

    /// What to say when it cuts deeper than the material is thick, more than a through cut needs:
    /// into the spoilboard, or with Z zero on the bed, into the machine's table (#23).
    fn too_deep(&self, job: &Job) -> Option<String> {
        // WHY 0.5 mm: a through cut goes a little below the stock to cut it free for sure
        const THROUGH_CUT: f64 = 0.5;
        (self.cut_depth > job.thickness + THROUGH_CUT + 1e-9).then(|| {
            let (depth, thickness) = (job.unit().len(self.cut_depth), job.unit().len(job.thickness));
            match job.z_zero {
                ZZero::MaterialSurface => t!("Schnitttiefe %{depth} ist tiefer als das Material (%{thickness}): der Fräser schneidet in die Opferplatte", depth = depth, thickness = thickness),
                ZZero::MachineBed => t!("Schnitttiefe %{depth} ist tiefer als das Material (%{thickness}): Z-Null ist der Maschinentisch, der Fräser schneidet in den Tisch", depth = depth, thickness = thickness),
            }
        })
    }

    /// What to say when a pocket's passes lie further apart than the cutter is wide: ridges stay
    /// standing between them (#20). Only said, not changed: the user decides.
    fn stepover_too_wide(&self, job: &Job) -> Option<String> {
        let pocket = matches!(self.strategy, Strategy::Pocket { .. });
        (pocket && self.tool.stepover > self.tool.diameter + 1e-9).then(|| {
            t!("Querzustellung %{stepover} ist größer als der Fräser (%{diameter}): zwischen den Bahnen bleiben Grate stehen", stepover = job.unit().len(self.tool.stepover), diameter = job.unit().len(self.tool.diameter))
        })
    }

    /// The set depth is a hard limit: whatever a strategy works out (a V-bit's depth from the
    /// stroke's width, a ramp, a tab), no move ever goes below it.
    fn keep_above_cut_depth(&mut self) {
        let floor = -self.cut_depth.max(0.0);
        for m in &mut self.moves {
            m.to[2] = m.to[2].max(floor);
        }
    }

    /// The feed of a cutting move. Going down the cutter never sinks faster than the plunge feed,
    /// whatever the angle; every other move is at the cutting feed. Rapids (G0) do not come here.
    pub fn feed_rate(&self, from: [f64; 3], to: [f64; 3]) -> f64 {
        let down = from[2] - to[2];
        // Milling across and moving up (fed below safe Z, #32): nothing is pushed into the
        // material from above, so the full cutting feed.
        if down <= 1e-9 {
            return self.tool.feed;
        }
        let length = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2) + down.powi(2)).sqrt();
        // Ramps and plunges: the speed straight down is feed · sin(angle) and must stay within the
        // plunge feed. Straight down (sin 1) is the plunge feed itself; a flat ramp (sin ~0.05)
        // stays at the full feed; a steep ramp on a small hole (#19) lies in between.
        self.tool.feed.min(self.tool.plunge * length / down)
    }

    /// How long the machine takes for move `i`, in seconds, by the same estimates as `stats`: the
    /// real time of the move at its feed rate (rapid moves at the estimated rapid rate).
    pub fn move_seconds(&self, i: usize) -> f64 {
        let (Some(m), Some(prev)) = (self.moves.get(i), i.checked_sub(1).and_then(|p| self.moves.get(p))) else { return 0.0 };
        let (a, b) = (prev.to, m.to);
        let d = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
        if m.rapid {
            return d / RAPID_RATE * 60.0;
        }
        d / self.feed_rate(a, b).max(1.0) * 60.0
    }

    /// The same toolpath with other moves (for carving a part of it).
    pub fn with_moves(&self, moves: Vec<Move>) -> Toolpath {
        Toolpath { name: self.name.clone(), strategy: self.strategy.clone(), tool: self.tool.clone(), start_depth: self.start_depth, cut_depth: self.cut_depth, start_expr: None, cut_expr: None, shape_ids: vec![], parts: vec![], visible: self.visible, ramp_angle: self.ramp_angle, moves, problems: vec![], open_shapes: vec![] }
    }

    /// A clone without the computed moves (cheap to send to a background thread).
    /// Everything the moves are worked out from, apart from the shapes: two toolpaths with the same
    /// key cut the same shapes the same way.
    pub fn settings_key(&self) -> String {
        serde_json::to_string(&(&self.strategy, &self.tool, self.start_depth, self.cut_depth, &self.shape_ids, &self.parts, self.ramp_angle)).unwrap_or_default()
    }

    pub fn without_moves(&self) -> Toolpath {
        Toolpath { name: self.name.clone(), strategy: self.strategy.clone(), tool: self.tool.clone(), start_depth: self.start_depth, cut_depth: self.cut_depth, start_expr: self.start_expr.clone(), cut_expr: self.cut_expr.clone(), shape_ids: self.shape_ids.clone(), parts: self.parts.clone(), visible: self.visible, ramp_angle: self.ramp_angle, moves: vec![], problems: vec![], open_shapes: vec![] }
    }

    pub fn stats(&self) -> Stats {
        let mut s = Stats::default();
        let mut prev = self.moves.first().map(|m| m.to).unwrap_or([0.0; 3]);
        for m in &self.moves {
            let d = ((m.to[0] - prev[0]).powi(2) + (m.to[1] - prev[1]).powi(2) + (m.to[2] - prev[2]).powi(2)).sqrt();
            if m.rapid {
                s.rapid_len += d;
                s.minutes += d / RAPID_RATE;
            } else {
                s.cut_len += d;
                s.minutes += d / self.feed_rate(prev, m.to).max(1.0);
            }
            prev = m.to;
        }
        s
    }
}

/// Collects the cutter moves a tool emits, and provides the safe retract/plunge/ring helpers
/// every tool shares.
pub struct Out<'a> {
    moves: Vec<Move>,
    job: &'a Job,
    /// Tangent of the ramp angle (0: plunge straight down).
    ramp_tan: f64,
    /// Where the material still stands above the coming cuts (set by the tool for each pass).
    top: f64,
    /// The top of the toolpath's first pass (its start depth). Until a pass below it began, this
    /// toolpath has cleared nothing, so the surface counts as the material's top.
    start_top: f64,
    /// Where the last ring cut ended: its first point, its length, the position along it and
    /// the point there, so the next pass on the same ring ramps on from there.
    ring_end: Option<(Pt, f64, f64, Pt)>,
}

impl Out<'_> {
    pub fn safe_z(&self) -> f64 {
        self.job.safe_z
    }
    pub fn cur(&self) -> [f64; 3] {
        self.moves.last().map(|m| m.to).unwrap_or([0.0, 0.0, self.job.home_height()])
    }
    pub fn rapid(&mut self, p: [f64; 3]) {
        self.moves.push(Move { to: p, rapid: true });
    }
    pub fn feed(&mut self, p: [f64; 3]) {
        self.moves.push(Move { to: p, rapid: false });
    }
    /// Retract to safe_z, travel in XY at safe_z, then come down just over the material and plunge
    /// to the target. The first move of a toolpath comes from wherever the machine is: at home
    /// height at the start of the job, at safe_z after another toolpath, so it only ever runs at
    /// safe_z or above.
    pub fn go_to(&mut self, p: [f64; 3]) {
        let safe = self.job.safe_z;
        let Some(c) = self.moves.last().map(|m| m.to) else {
            self.rapid([p[0], p[1], safe]);
            return self.come_down_and_plunge(p);
        };
        if (c[0] - p[0]).abs() > 1e-6 || (c[1] - p[1]).abs() > 1e-6 {
            if c[2] < safe {
                self.rapid([c[0], c[1], safe]);
            }
            self.rapid([p[0], p[1], c[2].max(safe)]);
        }
        self.come_down_and_plunge(p)
    }

    fn come_down_and_plunge(&mut self, p: [f64; 3]) {
        let over = 0.5_f64.min(self.job.safe_z);
        // only ever rapid down to just over the material, never up: a cutter already down there
        // goes on down from where it is
        if self.cur()[2] > over + 1e-6 {
            self.rapid([p[0], p[1], over]);
        }
        self.feed(p);
    }

    /// Come in to depth `z` at `a` with a zig-zag ramp: one leg
    /// is (depth / 2) / tan(angle) along the line towards `b`, no longer than the line; the cutter
    /// goes out and back, n times, each leg going down the same share, and ends at `a` at depth
    /// (n = depth / (2·tan·leg), one more when over 10 % of a cycle is left). No ramp, straight down,
    /// when the line is shorter than 1 mm or less than 0.01 mm is to go. A cutter already down at
    /// `a` goes on down from there without lifting.
    pub fn enter_along(&mut self, a: Pt, b: Pt, z: f64) {
        let cur = self.cur();
        let here = !self.moves.is_empty() && dist([cur[0], cur[1]], a) < 1e-6 && cur[2] <= self.top + 0.5 + 1e-6;
        let h = if here { cur[2] } else { self.approach(a) };
        let dz = h - z;
        if dz <= 1e-9 {
            return;
        }
        let len = dist(a, b);
        if self.ramp_tan <= 1e-9 || len < RAMP_MIN_LENGTH || dz < RAMP_MIN_DEPTH {
            self.feed([a[0], a[1], z]);
            return;
        }
        let leg = (dz / 2.0 / self.ramp_tan).min(len);
        let cycle = 2.0 * self.ramp_tan * leg;
        let mut n = ((dz / cycle) as usize).max(1);
        if dz - cycle * n as f64 > cycle * RAMP_ZIGZAG_REST {
            n += 1;
        }
        let per_leg = dz / (2 * n) as f64;
        let f = leg / len;
        let far = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
        let mut level = h;
        for _ in 0..n {
            level -= per_leg;
            self.feed([far[0], far[1], level]);
            level -= per_leg;
            self.feed([a[0], a[1], level.max(z)]);
        }
    }
    /// Lift straight up to safe_z where the cutter is (nothing, if it has not moved yet).
    pub fn retract(&mut self) {
        let Some(c) = self.moves.last().map(|m| m.to) else { return };
        if c[2] < self.job.safe_z {
            self.rapid([c[0], c[1], self.job.safe_z]);
        }
    }

    /// The material above the coming cuts is cleared down to `z` (the pass before).
    pub fn set_top(&mut self, z: f64) {
        self.top = z;
    }

    /// Travel at safe height to `p` and come down to just over the material still standing there;
    /// returns the height reached.
    fn approach(&mut self, p: Pt) -> f64 {
        let safe = self.job.safe_z;
        match self.moves.last().map(|m| m.to) {
            None => self.rapid([p[0], p[1], safe]),
            Some(c) if (c[0] - p[0]).abs() > 1e-6 || (c[1] - p[1]).abs() > 1e-6 => {
                if c[2] < safe {
                    self.rapid([c[0], c[1], safe]);
                }
                self.rapid([p[0], p[1], c[2].max(safe)]);
            }
            _ => {}
        }
        let over = self.hop_height();
        if (self.cur()[2] - over).abs() > 1e-6 {
            self.rapid([p[0], p[1], over]);
        }
        over
    }

    /// Cut one closed ring at depth `z`, optionally lifting to `tab_z` over the given spans. With
    /// a ramp angle the cutter goes down along the ring instead of straight, then cuts one whole
    /// round at depth, which also cleans up the ramp.
    pub fn cut_ring(&mut self, pts: &[Pt], z: f64, tab_z: Option<(f64, &[(f64, f64)])>) {
        if pts.len() < 2 {
            return;
        }
        if self.ramp_tan > 1e-9 && perimeter(pts, true) > 1e-6 {
            return self.ramp_ring(pts, z, tab_z);
        }
        let start = pts[0];
        let z_at = |s: f64| -> f64 {
            if let Some((tz, tabs)) = tab_z {
                if tabs.iter().any(|(a, b)| s >= *a && s <= *b) {
                    return z.max(tz);
                }
            }
            z
        };
        self.go_to([start[0], start[1], z_at(0.0)]);
        let mut s = 0.0;
        let n = pts.len();
        for i in 0..n {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            let l = dist(a, b);
            let mut cuts: Vec<f64> = vec![];
            if let Some((_, tabs)) = tab_z {
                for (ta, tb) in tabs {
                    for t in [*ta, *tb] {
                        if t > s && t < s + l {
                            cuts.push(t);
                        }
                    }
                }
            }
            cuts.sort_by(|x, y| x.partial_cmp(y).unwrap());
            for t in cuts {
                let f = (t - s) / l;
                let p = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
                self.feed([p[0], p[1], z_at(t - 1e-6)]);
                self.feed([p[0], p[1], z_at(t + 1e-6)]);
            }
            s += l;
            self.feed([b[0], b[1], z_at(s - 1e-6)]);
        }
    }

    fn ramp_ring(&mut self, pts: &[Pt], z: f64, tab_z: Option<(f64, &[(f64, f64)])>) {
        let n = pts.len();
        let mut cum = vec![0.0; n + 1];
        for i in 0..n {
            cum[i + 1] = cum[i] + dist(pts[i], pts[(i + 1) % n]);
        }
        let per = cum[n];
        let tab_level = |t: f64| -> f64 {
            let t = t.rem_euclid(per);
            match tab_z {
                Some((tz, tabs)) if tabs.iter().any(|(a, b)| t >= *a && t <= *b) => z.max(tz),
                _ => z,
            }
        };
        let breaks: Vec<f64> = tab_z.map(|(_, tabs)| tabs.iter().flat_map(|(a, b)| [a.rem_euclid(per), b.rem_euclid(per)]).collect()).unwrap_or_default();
        // go on from where the same ring's last pass ended, else come down over its first point
        let cur = self.cur();
        let (start, z_from) = match self.ring_end {
            Some((first, len, s, at)) if first == pts[0] && (len - per).abs() < 1e-9 && dist(at, [cur[0], cur[1]]) < 1e-6 && cur[2] > z + 1e-9 => (s, cur[2]),
            _ => (0.0, self.approach(pts[0])),
        };
        let emit = |out: &mut Self, p: Pt, s: f64, level: f64| {
            let (before, after) = (level.max(tab_level(s - 1e-6)), level.max(tab_level(s + 1e-6)));
            out.feed([p[0], p[1], before]);
            if (after - before).abs() > 1e-9 {
                out.feed([p[0], p[1], after]);
            }
        };
        // the ramp is depth / tan(angle) long but never longer than
        // one round; a shorter ring gets a steeper ramp. Too short a ring or too little depth to go:
        // straight down.
        let dz = (z_from - z).max(0.0);
        let mut s = start;
        if per < RAMP_MIN_LENGTH || dz < RAMP_MIN_DEPTH {
            let cur = self.cur();
            self.feed([cur[0], cur[1], z.max(tab_level(s))]);
        } else {
            let ramp_len = (dz / self.ramp_tan).min(per);
            let slope = dz / ramp_len;
            for (p, walked, at) in ring_walk(pts, &cum, s, ramp_len, &breaks) {
                emit(self, p, at, (z_from - walked * slope).max(z));
                s = at;
            }
        }
        let s_end = s.rem_euclid(per);
        for (p, _, at) in ring_walk(pts, &cum, s_end, per, &breaks) {
            emit(self, p, at, z);
        }
        let end = self.cur();
        self.ring_end = Some((pts[0], per, s_end, [end[0], end[1]]));
    }

    /// Whether the cutter is down in the material at depth `z` right now.
    pub fn is_down_at(&self, z: f64) -> bool {
        self.moves.last().is_some_and(|m| !m.rapid && (m.to[2] - z).abs() < 1e-6)
    }

    /// Cut a closed ring at depth `z`, starting at its point nearest the cutter. When the cutter is
    /// already down at `z` and `links` allows the straight way over to the ring (the neighbouring
    /// pass, through cleared material), it feeds across and goes round without lifting. Where it may
    /// only hop (the way runs over the floor the pass before left), it lifts just over that floor,
    /// hops across and comes in again; only a real new entry goes up to safe height.
    pub fn cut_ring_linked(&mut self, pts: &[Pt], z: f64, links: &dyn Links) {
        if pts.len() < 2 {
            return;
        }
        let cur = self.cur();
        let ring = start_nearest(pts, [cur[0], cur[1]]);
        let (from, to) = ([cur[0], cur[1]], ring[0]);
        if self.is_down_at(z) && links.stay_down(from, to) {
            for p in ring.iter().chain(std::iter::once(&ring[0])) {
                self.feed([p[0], p[1], z]);
            }
            self.ring_end = None;
            return;
        }
        if self.is_down() && links.hop(from, to) {
            self.hop_to(to);
        }
        self.cut_ring(&ring, z, None);
    }

    /// Whether the cutter is down in the material (below just over the floor the pass before left).
    fn is_down(&self) -> bool {
        self.moves.last().is_some_and(|m| m.to[2] < self.hop_height() - 1e-9)
    }

    /// How high the cutter hops between cuts over cleared ground: just over the floor the pass
    /// before left, as it comes down before an entry (never above safe height).
    fn hop_height(&self) -> f64 {
        // WHY: a start depth says nothing about what is cleared above it at this spot (an outside
        // profile beside an earlier pocket): on the first pass the cutter rapids only down to just
        // over the surface and feeds the rest, so no G0 goes into material. From the second pass
        // on, this toolpath cleared the ground above itself.
        let top = if self.top >= self.start_top - 1e-9 { self.top.max(0.0) } else { self.top };
        (top + HOP_CLEARANCE).min(self.job.safe_z)
    }

    /// Lift to just over the floor the pass before left, and go straight across to `p` at that
    /// height. Only for a way over ground that pass cleared (see [`Links::hop`]).
    pub fn hop_to(&mut self, p: Pt) {
        let h = self.hop_height();
        let c = self.cur();
        if c[2] < h {
            self.rapid([c[0], c[1], h]);
        }
        self.rapid([p[0], p[1], c[2].max(h)]);
    }

    /// Feed along `pts` at depth `z` (the cutter is already down at the first point).
    pub fn feed_along(&mut self, pts: &[Pt], z: f64) {
        for p in pts {
            self.feed([p[0], p[1], z]);
        }
    }

    /// Cut an open polyline at depth `z`.
    pub fn cut_open(&mut self, pts: &[Pt], z: f64) {
        if pts.is_empty() {
            return;
        }
        match pts.get(1) {
            Some(next) => self.enter_along(pts[0], *next, z),
            None => self.go_to([pts[0][0], pts[0][1], z]),
        }
        for p in &pts[1..] {
            self.feed([p[0], p[1], z]);
        }
    }
}

/// Walk `len` along a closed ring from position `from` (arc length from its first point; `cum`
/// holds the arc length at each point and the total at the end), wrapping round as often as
/// needed. Yields every corner passed, every position in `breaks` and the end: the point, the
/// distance walked so far and the position along the ring.
fn ring_walk(pts: &[Pt], cum: &[f64], from: f64, len: f64, breaks: &[f64]) -> Vec<(Pt, f64, f64)> {
    let n = pts.len();
    let per = cum[n];
    let mut out = vec![];
    let mut s = from.rem_euclid(per);
    let mut i = (0..n).rev().find(|&k| cum[k] <= s).unwrap_or(0);
    let mut walked = 0.0;
    while walked < len - 1e-9 {
        let mut next = cum[i + 1];
        for &b in breaks {
            if b > s + 1e-9 && b < next {
                next = b;
            }
        }
        next = next.min(s + (len - walked));
        walked += next - s;
        s = next;
        let f = (s - cum[i]) / (cum[i + 1] - cum[i]).max(1e-12);
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        out.push(([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], walked, s));
        if s >= cum[i + 1] - 1e-9 {
            i += 1;
            if i == n {
                i = 0;
                s = 0.0;
            }
        }
    }
    out
}

/// The same closed ring, starting at its point nearest `p` (put in on an edge where needed).
pub fn start_nearest(pts: &[Pt], p: Pt) -> Vec<Pt> {
    let n = pts.len();
    let mut best = (f64::MAX, 0, pts[0]);
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 1e-18 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
        let q = [a[0] + dx * t, a[1] + dy * t];
        let d = dist(p, q);
        if d < best.0 {
            best = (d, i, q);
        }
    }
    let (_, i, q) = best;
    let mut out = vec![q];
    for k in 1..=n {
        let v = pts[(i + k) % n];
        if dist(v, q) > 1e-9 && out.last().is_none_or(|l| dist(*l, v) > 1e-9) {
            out.push(v);
        }
    }
    if out.len() > 1 && dist(*out.last().unwrap(), q) < 1e-9 {
        out.pop();
    }
    out
}

/// Whether the straight way from `a` to `b` stays inside `region` (checked along it, ends left out
/// since they lie on ring edges).
pub fn stays_inside(region: &crate::geom::Region, a: Pt, b: Pt) -> bool {
    (1..8).all(|k| {
        let t = k as f64 / 8.0;
        region.contains([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
    })
}

/// The depths of each pass: stepdown increments, last one exactly at `depth`.
/// The least a cutter goes down per pass: fine enough for engraving, and for aluminium, where
/// a 3 mm cutter takes well under 0.5 mm.
pub const MIN_STEPDOWN: f64 = 0.1;

pub fn pass_depths(start: f64, depth: f64, stepdown: f64) -> Vec<f64> {
    let total = (depth - start).max(0.0);
    if total <= 1e-9 {
        return vec![];
    }
    // WHY: a tiny stepdown makes thousands of passes and hangs the app (#5); the dialogs hold it there too
    let n = (total / stepdown.max(MIN_STEPDOWN) - 1e-9).ceil().max(1.0) as usize;
    (1..=n).map(|i| -(start + total * i as f64 / n as f64)).collect()
}

/// Which side of the rings a cut follows keeps its material.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Keep {
    /// The area inside the rings stays: the part of an outside profile or slot.
    Inside,
    /// The area inside the rings is cut away and the material around it stays: a pocket, an
    /// inside profile or slot.
    Around,
}

/// Ring direction for a cut. With a clockwise spindle (M3), climb milling has the wall that stays
/// on the right of the cutter's travel: clockwise round the outer edge of a part that stays,
/// anticlockwise round its holes, and the other way round where the area is cut away.
pub fn ring_dir(r: &Ring, climb: bool, keep: Keep) -> Vec<Pt> {
    // WHY keep: the outer ring of a pocket is its wall, with the material outside it; turning it
    // like a part's edge milled conventional where climb was chosen, and the other way round (#7)
    let ccw = (r.hole == climb) == (keep == Keep::Inside);
    orient(r.pts.clone(), ccw)
}

/// Even spans of `width` along the perimeter where holding tabs keep the part attached.
pub fn tab_spans(pts: &[Pt], count: u32, width: f64) -> Vec<(f64, f64)> {
    let per = perimeter(pts, true);
    if count == 0 || per < width * count as f64 * 3.0 {
        return vec![];
    }
    (0..count)
        .map(|i| {
            let c = per * (i as f64 + 0.5) / count as f64;
            (c - width / 2.0, c + width / 2.0)
        })
        .collect()
}

/// Boustrophedon (back-and-forth) horizontal fill segments clipped to the rings.
pub fn raster_segments(rings: &[Ring], step: f64) -> Vec<(Pt, Pt)> {
    let all: Vec<Contour> = rings.iter().map(|r| Contour { pts: r.pts.clone(), closed: true }).collect();
    let Some((lo, hi)) = bounds_of(&all) else { return vec![] };
    let mut segs = Vec::new();
    let mut y = lo[1] + step * 0.5;
    let mut flip = false;
    while y < hi[1] {
        let mut xs = Vec::new();
        for r in rings {
            let n = r.pts.len();
            for i in 0..n {
                let a = r.pts[i];
                let b = r.pts[(i + 1) % n];
                if (a[1] > y) != (b[1] > y) {
                    xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut row: Vec<(Pt, Pt)> = xs.chunks(2).filter(|c| c.len() == 2).map(|c| ([c[0], y], [c[1], y])).collect();
        if flip {
            row.reverse();
            for s in row.iter_mut() {
                *s = (s.1, s.0);
            }
        }
        segs.extend(row);
        flip = !flip;
        y += step;
    }
    segs
}

/// Build a toolpath with the defaults for the given tool kind.
pub fn default_toolpath(kind: &str, lib: &ToolLibrary, job: &Job, ids: Vec<Guid>) -> Toolpath {
    let (strategy, tool, depth) = match kind {
        "pocket" => (Strategy::Pocket { raster: false, climb: true, raster_angle: 0.0, spiral: false },lib.pick(&job.material, ToolKind::EndMill, 6.0, None), 3.0),
        "drill" => (Strategy::Drill, lib.pick(&job.material, ToolKind::Drill, 6.0, None), 10.0),
        "vcarve" => (Strategy::VCarve { max_depth: 0.0, mode: VCarveMode::default() }, lib.pick(&job.material, ToolKind::VBit, 12.0, Some(90.0)), 6.0),
        "slot" => (Strategy::Slot { side: Side::On, climb: true, caps: Cap::Outer }, lib.pick(&job.material, ToolKind::EndMill, 6.0, None), 3.0),
        "cutout" => {
            let mut t = lib.pick(&job.material, ToolKind::EndMill, 6.0, None);
            // the cut-out default pass depth (0.075 in) as the starting value
            t.stepdown = CUT_OUT_PASS_DEPTH_IN * 25.4;
            (Strategy::Profile { side: Side::Outside, climb: true, tabs: true, tab_count: 4 }, t, job.thickness)
        }
        _ => (Strategy::Profile { side: Side::Outside, climb: true, tabs: false, tab_count: 4 }, lib.pick(&job.material, ToolKind::EndMill, 3.0, None), 3.0),
    };
    let name = match kind {
        "cutout" => t!("Ausschnitt").to_string(),
        _ => strategy.label(),
    };
    Toolpath { name, strategy, tool, start_depth: 0.0, cut_depth: depth, start_expr: None, cut_expr: None, shape_ids: ids, parts: vec![], visible: true, ramp_angle: RAMP_ANGLE, moves: vec![], problems: vec![], open_shapes: vec![] }
}

#[cfg(test)]
mod depth_order_tests {
    use super::*;
    use shape_edit::{Circle, Rect, Shape};

    #[test]
    fn a_start_depth_not_above_the_cut_depth_is_named_and_cuts_nothing() {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let shapes = [Item::new(Guid::from(1), Shape::Rect(Rect::new([50.0, 50.0], 20.0, 20.0))), Item::new(Guid::from(2), Shape::Circle(Circle::new([50.0, 50.0], 3.0)))];
        for kind in ["profile", "pocket", "drill", "vcarve", "slot"] {
            for start in [6.0, 8.0] {
                let mut tp = default_toolpath(kind, &lib, &job, vec![Guid::from(1), Guid::from(2)]);
                tp.cut_depth = 6.0;
                tp.compute(&job, &shapes);
                let fine = tp.problems.len();
                tp.start_depth = start;
                tp.compute(&job, &shapes);
                assert_eq!(tp.problems.len(), fine + 1, "{kind} {start}: {:?}", tp.problems);
                assert!(tp.moves.iter().all(|m| m.rapid), "{kind} {start}: cuts {:?}", tp.moves.iter().find(|m| !m.rapid));
            }
        }
    }
}

#[cfg(test)]
mod step_floor_tests {
    use super::*;
    use crate::toolpath::strategies::peck_depths;

    #[test]
    fn a_zero_peck_or_stepdown_makes_a_bounded_number_of_steps() {
        assert_eq!(peck_depths(0.0, 10.0, 0.0).len(), 20);
        assert_eq!(pass_depths(0.0, 18.0, 0.0).len(), 180);
    }
}

#[cfg(test)]
mod direction_tests {
    use super::*;
    use shape_edit::{Rect, Shape};

    /// How a toolpath turns along the square ring `band` mm from the centre (Chebyshev distance):
    /// above 0 anticlockwise, below 0 clockwise, as seen from above (y up).
    fn turn(tp: &Toolpath, band: f64) -> f64 {
        let on = |p: [f64; 3]| ((p[0] - 50.0).abs().max((p[1] - 50.0).abs()) - band).abs() < 0.05;
        tp.moves
            .windows(2)
            .filter(|w| !w[1].rapid && (w[0].to[2] - w[1].to[2]).abs() < 1e-9)
            .map(|w| (w[0].to, w[1].to))
            .filter(|&(a, b)| on(a) && on(b) && on([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, 0.0]))
            .map(|(a, b)| (a[0] - 50.0) * (b[1] - 50.0) - (a[1] - 50.0) * (b[0] - 50.0))
            .sum()
    }

    #[test]
    fn climb_keeps_the_wall_that_stays_on_the_right_of_the_cutter() {
        // a 40 mm square with a 10 mm hole, a 3 mm cutter: with a clockwise spindle (M3), climb
        // milling has the wall that stays on the right of the travel (#7)
        let lib = ToolLibrary::load();
        let job = Job::default();
        let shapes = [Item::new(Guid::from(1), Shape::Rect(Rect::new([50.0, 50.0], 40.0, 40.0))), Item::new(Guid::from(2), Shape::Rect(Rect::new([50.0, 50.0], 10.0, 10.0)))];
        // (strategy, the outer ring's band, the hole's band, whether the material inside the outer
        // ring stays)
        let cases = |climb: bool| {
            vec![
                (Strategy::Profile { side: Side::Outside, climb, tabs: false, tab_count: 0 }, 21.5, 3.5, true),
                (Strategy::Profile { side: Side::Inside, climb, tabs: false, tab_count: 0 }, 18.5, 6.5, false),
                (Strategy::Slot { side: Side::Outside, climb, caps: Cap::Outer }, 21.5, 3.5, true),
                (Strategy::Slot { side: Side::Inside, climb, caps: Cap::Outer }, 18.5, 6.5, false),
                (Strategy::Pocket { raster: false, climb, raster_angle: 0.0, spiral: false }, 18.5, 6.5, false),
                (Strategy::Pocket { raster: true, climb, raster_angle: 0.0, spiral: false }, 18.5, 6.5, false),
                (Strategy::Pocket { raster: false, climb, raster_angle: 0.0, spiral: true }, 18.5, 6.5, false),
            ]
        };
        let mut wrong = vec![];
        for climb in [true, false] {
            for (strategy, outer, hole, part) in cases(climb) {
                let mut tp = default_toolpath("profile", &lib, &job, vec![Guid::from(1), Guid::from(2)]);
                tp.strategy = strategy.clone();
                tp.tool.diameter = 3.0;
                tp.tool.stepover = 1.2;
                tp.cut_depth = 2.0;
                tp.ramp_angle = 0.0;
                tp.compute(&job, &shapes);
                // the outer ring of a part that stays turns clockwise when climbing, of a wall that
                // stays around a cleared area anticlockwise; the hole's ring the other way round
                let outer_clockwise = climb == part;
                let (o, h) = (turn(&tp, outer), turn(&tp, hole));
                if o == 0.0 || h == 0.0 || (o < 0.0) != outer_clockwise || (h < 0.0) == outer_clockwise {
                    wrong.push(format!("{strategy:?}: outer {o:.0}, hole {h:.0}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}

#[cfg(test)]
mod feed_tests {
    use super::*;

    /// A toolpath fed at 1000 mm/min, plunging at 300 mm/min.
    fn toolpath() -> Toolpath {
        let mut tp = default_toolpath("profile", &ToolLibrary::load(), &Job::default(), vec![]);
        (tp.tool.feed, tp.tool.plunge) = (1000.0, 300.0);
        tp
    }

    /// The speed straight down of a move fed at its feed rate.
    fn down_speed(tp: &Toolpath, from: [f64; 3], to: [f64; 3]) -> f64 {
        let d = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2) + (to[2] - from[2]).powi(2)).sqrt();
        tp.feed_rate(from, to) * (from[2] - to[2]) / d
    }

    #[test]
    fn a_steep_ramp_goes_down_no_faster_than_the_plunge_feed() {
        let tp = toolpath();
        // 3 mm down over 3 mm across: 45°, as on a small hole (#19)
        let (from, to) = ([0.0, 0.0, 0.0], [3.0, 0.0, -3.0]);
        assert!(down_speed(&tp, from, to) <= 300.0 + 1e-6, "{} mm/min down", down_speed(&tp, from, to));
        assert!(tp.feed_rate(from, to) > 300.0, "as fast as that allows, not slower");
    }

    #[test]
    fn a_flat_ramp_keeps_the_full_feed() {
        let tp = toolpath();
        // 3° down
        let to = [10.0, 0.0, -10.0 * 3f64.to_radians().tan()];
        assert_eq!(tp.feed_rate([0.0, 0.0, 0.0], to), 1000.0);
    }

    #[test]
    fn straight_down_is_the_plunge_feed_and_across_or_up_the_full_feed() {
        let tp = toolpath();
        assert_eq!(tp.feed_rate([0.0, 0.0, 0.0], [0.0, 0.0, -2.0]), 300.0);
        assert_eq!(tp.feed_rate([0.0, 0.0, -2.0], [5.0, 0.0, -2.0]), 1000.0);
        assert_eq!(tp.feed_rate([0.0, 0.0, -2.0], [5.0, 0.0, 0.0]), 1000.0);
    }
}

#[cfg(test)]
mod depth_formula_tests {
    use super::*;
    use shape_edit::calc::CalcError;

    fn lookup(n: &str) -> Result<f64, CalcError> {
        match n {
            "platte_d" => Ok(18.0),
            "rand" => Ok(2.0),
            _ => Err(CalcError::Unknown(n.to_string())),
        }
    }

    fn toolpath() -> Toolpath {
        let lib = ToolLibrary::load();
        default_toolpath("profile", &lib, &Job::default(), vec![])
    }

    #[test]
    fn a_depth_formula_follows_the_variables() {
        let mut tp = toolpath();
        tp.cut_expr = Some("platte_d/2".into());
        assert!(tp.resolve_depths(&lookup));
        assert_eq!(tp.cut_depth, 9.0);
        assert!(!tp.resolve_depths(&lookup), "nothing changed the second time");
        // a formula that can't be worked out leaves the number alone
        tp.cut_expr = Some("gibtsnicht".into());
        assert!(!tp.resolve_depths(&lookup));
        assert_eq!(tp.cut_depth, 9.0);
        // both depths
        tp.start_expr = Some("rand".into());
        tp.cut_expr = Some("platte_d - rand".into());
        tp.resolve_depths(&lookup);
        assert_eq!((tp.start_depth, tp.cut_depth), (2.0, 16.0));
    }

    #[test]
    fn renaming_and_deleting_a_variable_reach_the_depths() {
        let mut tp = toolpath();
        tp.cut_expr = Some("platte_d/2".into());
        assert!(tp.rename_variable("platte_d", "dicke"));
        assert_eq!(tp.cut_expr.as_deref(), Some("dicke/2"));
        assert!(!tp.rename_variable("nix", "x"));
        tp.release_variable("dicke");
        assert_eq!(tp.cut_expr, None, "the number stays, the formula goes");
    }

    #[test]
    fn old_files_without_formulas_still_load() {
        let mut v = serde_json::to_value(toolpath()).unwrap();
        v.as_object_mut().unwrap().remove("start_expr");
        v.as_object_mut().unwrap().remove("cut_expr");
        let back: Toolpath = serde_json::from_value(v).unwrap();
        assert!(back.start_expr.is_none() && back.cut_expr.is_none());
    }
}

#[cfg(test)]
mod ramp_tests {
    use super::*;
    use shape_edit::{Rect, Shape};

    fn cut(ramp_angle: f64, tabs: bool) -> (Toolpath, Job) {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let mut tp = default_toolpath("profile", &lib, &job, vec![Guid::from(1)]);
        tp.strategy = Strategy::Profile { side: Side::Outside, climb: true, tabs, tab_count: 2 };
        tp.cut_depth = 6.0;
        tp.tool.stepdown = 2.0;
        tp.ramp_angle = ramp_angle;
        tp.compute(&job, &[Item::new(Guid::from(1), Shape::Rect(Rect::new([100.0, 100.0], 60.0, 40.0)))]);
        (tp, job)
    }

    /// Feed moves that go down without moving sideways.
    fn straight_plunges_into_material(tp: &Toolpath) -> usize {
        (1..tp.moves.len()).filter(|&i| plunges(&tp.moves, i)).count()
    }

    #[test]
    fn with_a_ramp_the_cutter_never_plunges_straight_into_the_material() {
        let (straight, _) = cut(0.0, false);
        assert!(straight_plunges_into_material(&straight) >= 3, "without a ramp every pass plunges");
        let (ramped, _) = cut(5.0, false);
        assert_eq!(straight_plunges_into_material(&ramped), 0);
        // no move goes down more steeply than the ramp angle
        let tan = 5.0_f64.to_radians().tan();
        for (_, w) in ramped.moves.windows(2).enumerate().filter(|(i, w)| !w[1].rapid && w[1].to[2] < w[0].to[2] - 1e-9 && !on_the_way_down(&ramped.moves, i + 1)) {
            let run = dist([w[0].to[0], w[0].to[1]], [w[1].to[0], w[1].to[1]]);
            assert!(w[0].to[2] - w[1].to[2] <= run * tan + 1e-6, "{w:?}");
        }
        // it still reaches the full depth
        let deepest = ramped.moves.iter().map(|m| m.to[2]).fold(0.0, f64::min);
        assert!((deepest + 6.0).abs() < 1e-9);
    }

    #[test]
    fn the_passes_follow_on_without_lifting_and_the_tabs_stay() {
        let (tp, job) = cut(5.0, true);
        // one lift to safe height at the end only: the passes on the same ring follow on
        let lifts = tp.moves.windows(2).filter(|w| w[1].rapid && (w[1].to[2] - job.safe_z).abs() < 1e-9 && w[0].to[2] < w[1].to[2]).count();
        assert!(lifts <= 2, "{lifts} lifts");
        // the tabs keep their height: some moves at the last pass stay at the tab top
        let tab_top = -(6.0 - TAB_THICKNESS);
        assert!(tp.moves.iter().any(|m| (m.to[2] - tab_top).abs() < 1e-9));
    }

    #[test]
    fn old_files_get_the_default_ramp() {
        let (tp, _) = cut(5.0, false);
        let mut v = serde_json::to_value(&tp).unwrap();
        v.as_object_mut().unwrap().remove("ramp_angle");
        let back: Toolpath = serde_json::from_value(v).unwrap();
        assert_eq!(back.ramp_angle, RAMP_ANGLE);
    }
}

#[cfg(test)]
mod linking_tests {
    use super::*;
    use shape_edit::{Rect, Shape};

    fn pocket(clearing: Clearing) -> (Toolpath, Job) {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let mut tp = default_toolpath("pocket", &lib, &job, vec![Guid::from(1)]);
        let (raster, spiral) = clearing.switches();
        tp.strategy = Strategy::Pocket { raster, climb: true, raster_angle: 0.0, spiral };
        tp.tool.diameter = 6.0;
        tp.tool.stepover = 2.4;
        tp.tool.stepdown = 2.0;
        tp.cut_depth = 4.0;
        tp.compute(&job, &[Item::new(Guid::from(1), Shape::Rect(Rect::new([100.0, 100.0], 60.0, 40.0)))]);
        (tp, job)
    }

    /// How often the cutter comes up out of the material (a rapid move up from below the surface).
    fn lifts(tp: &Toolpath) -> usize {
        tp.moves.windows(2).filter(|w| w[1].rapid && w[0].to[2] < 0.0 && w[1].to[2] > w[0].to[2]).count()
    }

    #[test]
    fn neighbouring_offset_rings_are_joined_without_lifting() {
        let (tp, _) = pocket(Clearing::Offset);
        let depths = 2;
        assert!(tp.moves.len() > 20);
        assert_eq!(lifts(&tp), depths, "only once per depth, at its end: {} lifts", lifts(&tp));
    }

    #[test]
    fn a_spiral_pocket_never_starts_again_within_a_depth() {
        let (tp, _) = pocket(Clearing::Spiral);
        assert_eq!(lifts(&tp), 2, "one entry per depth");
        // the cutter never jumps sideways at depth: every feed move is short
        let longest = tp.moves.windows(2).filter(|w| !w[1].rapid && w[1].to[2] < 0.0 && (w[1].to[2] - w[0].to[2]).abs() < 1e-9).map(|w| dist([w[0].to[0], w[0].to[1]], [w[1].to[0], w[1].to[1]])).fold(0.0, f64::max);
        assert!(longest < 60.0, "no move across the whole pocket: {longest}");
    }

    #[test]
    fn an_open_vector_goes_down_pass_by_pass_without_lifting() {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let mut tp = default_toolpath("slot", &lib, &job, vec![Guid::from(1)]);
        tp.strategy = Strategy::Slot { side: Side::On, climb: true, caps: Cap::Outer };
        tp.tool.stepdown = 1.0;
        tp.cut_depth = 3.0;
        tp.compute(&job, &[Item::new(Guid::from(1), Shape::Path(shape_edit::Path::new(vec![[10.0, 10.0], [80.0, 10.0]], false)))]);
        assert_eq!(lifts(&tp), 1, "only at the very end");
        // it ramps in: no feed straight down into the material
        let straight = (1..tp.moves.len()).filter(|&i| plunges(&tp.moves, i)).count();
        assert_eq!(straight, 0);
    }

    /// A pocket over the closed outline `pts`, cleared as `clearing`, 2 mm cutter, 1 mm stepover,
    /// two passes.
    fn pocket_of(pts: Vec<Pt>, clearing: Clearing) -> (Toolpath, Job) {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let mut tp = default_toolpath("pocket", &lib, &job, vec![Guid::from(1)]);
        let (raster, spiral) = clearing.switches();
        tp.strategy = Strategy::Pocket { raster, climb: true, raster_angle: 0.0, spiral };
        tp.tool.diameter = 2.0;
        tp.tool.stepover = 1.0;
        tp.tool.stepdown = 1.0;
        tp.cut_depth = 2.0;
        tp.compute(&job, &[Item::new(Guid::from(1), Shape::Path(shape_edit::Path::new(pts, true)))]);
        (tp, job)
    }

    /// How often the cutter goes over the line x = `x` at safe height or in the air (a rapid).
    fn rapid_crossings(tp: &Toolpath, x: f64) -> usize {
        tp.moves.windows(2).filter(|w| w[1].rapid && (w[0].to[0] - x).signum() != (w[1].to[0] - x).signum()).count()
    }

    #[test]
    fn separate_pieces_are_cleared_one_after_the_other_at_every_depth() {
        // two squares far apart, as one selection (like two letters of a word): each is finished,
        // both passes, before the cutter goes over to the other — never back and forth per pass
        let lib = ToolLibrary::load();
        let job = Job::default();
        for clearing in [Clearing::Offset, Clearing::Raster, Clearing::Spiral] {
            let mut tp = default_toolpath("pocket", &lib, &job, vec![Guid::from(1), Guid::from(2)]);
            let (raster, spiral) = clearing.switches();
            tp.strategy = Strategy::Pocket { raster, climb: true, raster_angle: 0.0, spiral };
            tp.tool.diameter = 2.0;
            tp.tool.stepover = 1.0;
            tp.tool.stepdown = 1.0;
            tp.cut_depth = 3.0;
            let items = [Item::new(Guid::from(1), Shape::Rect(Rect::new([40.0, 50.0], 30.0, 30.0))), Item::new(Guid::from(2), Shape::Rect(Rect::new([160.0, 50.0], 30.0, 30.0)))];
            tp.compute(&job, &items);
            assert!(tp.moves.iter().any(|m| m.to[0] > 100.0 && m.to[2] <= -3.0 + 1e-9), "{clearing:?}: the second square is cleared");
            assert_eq!(rapid_crossings(&tp, 100.0), 1, "{clearing:?}: over to the other square once only");
        }
    }

    #[test]
    fn an_area_that_splits_further_in_is_cleared_branch_by_branch() {
        // a dumbbell: two 20 mm squares joined by a 4 mm bar. Further in the bar is gone and the
        // area splits; each lobe is finished before the cutter moves over to the other one
        let bell = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 8.0], [40.0, 8.0], [40.0, 0.0], [60.0, 0.0], [60.0, 20.0], [40.0, 20.0], [40.0, 12.0], [20.0, 12.0], [20.0, 20.0], [0.0, 20.0]];
        let (tp, _) = pocket_of(bell, Clearing::Offset);
        // per pass: over from one lobe to the other once in the air, then the rings round both
        // lobes, which are fed (not crossings in the air)
        assert!(rapid_crossings(&tp, 30.0) <= 2, "{} crossings in the air for two passes", rapid_crossings(&tp, 30.0));
    }

    #[test]
    fn a_hop_over_cleared_ground_lifts_only_just_over_the_floor() {
        struct HopOnly;
        impl Links for HopOnly {
            fn stay_down(&self, _: Pt, _: Pt) -> bool {
                false
            }
            fn hop(&self, _: Pt, _: Pt) -> bool {
                true
            }
        }
        let job = Job::default();
        let mut out = Out { moves: vec![], job: &job, ramp_tan: 0.0, top: 0.0, start_top: 0.0, ring_end: None };
        let ring_a = vec![[10.0, 10.0], [14.0, 10.0], [14.0, 14.0], [10.0, 14.0]];
        let ring_b = vec![[30.0, 10.0], [34.0, 10.0], [34.0, 14.0], [30.0, 14.0]];
        out.set_top(-2.0);
        out.cut_ring_linked(&ring_a, -3.0, &HopOnly);
        let before = out.moves.len();
        out.cut_ring_linked(&ring_b, -3.0, &HopOnly);
        let highest = out.moves[before..].iter().map(|m| m.to[2]).fold(f64::MIN, f64::max);
        assert!((highest - (-2.0 + HOP_CLEARANCE)).abs() < 1e-9, "hops at {highest}, just over the floor at -2");
        assert!(out.moves[before..].iter().any(|m| m.to[0] >= 30.0 && (m.to[2] + 3.0).abs() < 1e-9), "and cuts the next ring");
    }

    #[test]
    fn a_raster_pocket_ramps_in_instead_of_plunging() {
        let (tp, _) = pocket(Clearing::Raster);
        let straight = (1..tp.moves.len()).filter(|&i| plunges(&tp.moves, i)).count();
        assert_eq!(straight, 0, "every entry ramps");
    }

    /// XY length walked from the first feed into the material until the cutter first reaches `z`.
    fn ramp_length_until(tp: &Toolpath, z: f64) -> f64 {
        let start = tp.moves.iter().position(|m| !m.rapid).unwrap().saturating_sub(1);
        let mut walked = 0.0;
        for w in tp.moves[start..].windows(2) {
            walked += dist([w[0].to[0], w[0].to[1]], [w[1].to[0], w[1].to[1]]);
            if (w[1].to[2] - z).abs() < 1e-9 {
                break;
            }
        }
        walked
    }

    #[test]
    fn a_ring_ramp_is_at_most_one_round_and_steeper_on_short_rings() {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let mut tp = default_toolpath("profile", &lib, &job, vec![Guid::from(1)]);
        tp.strategy = Strategy::Profile { side: Side::On, climb: true, tabs: false, tab_count: 0 };
        tp.tool.stepdown = 3.0;
        tp.cut_depth = 3.0;
        tp.ramp_angle = 5.0;
        tp.compute(&job, &[Item::new(Guid::from(1), Shape::Rect(Rect::new([50.0, 50.0], 4.0, 4.0)))]);
        // 3.5 mm down at 5° would need 40 mm; the square is 16 mm round: one round, steeper
        let walked = ramp_length_until(&tp, -3.0);
        assert!((walked - 16.0).abs() < 1e-6, "{walked}");
    }

    #[test]
    fn a_zigzag_ramp_goes_out_and_back_by_half_the_depth_per_leg() {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let mut tp = default_toolpath("slot", &lib, &job, vec![Guid::from(1)]);
        tp.strategy = Strategy::Slot { side: Side::On, climb: true, caps: Cap::Outer };
        tp.tool.stepdown = 1.0;
        tp.cut_depth = 1.0;
        tp.ramp_angle = 5.0;
        tp.compute(&job, &[Item::new(Guid::from(1), Shape::Path(shape_edit::Path::new(vec![[10.0, 10.0], [90.0, 10.0]], false)))]);
        // from 0.5 mm over the surface to -1 mm: 1.5 mm, leg = 0.75 / tan 5°
        let leg = 0.75 / 5f64.to_radians().tan();
        let walked = ramp_length_until(&tp, -1.0);
        assert!((walked - 2.0 * leg).abs() < 1e-6, "{walked} vs {}", 2.0 * leg);
        let farthest = tp.moves.iter().filter(|m| !m.rapid && m.to[2] > -1.0 + 1e-9).map(|m| m.to[0] - 10.0).fold(0.0, f64::max);
        assert!((farthest - leg).abs() < 1e-6);
    }

    #[test]
    fn with_a_start_depth_no_rapid_goes_below_the_surface_before_the_first_pass_cut_there() {
        // the area above the start depth may still stand (an outside profile beside an earlier
        // pocket): the first pass comes down and hops only just over the surface; later passes go
        // down to just over the floor the pass before left
        let lib = ToolLibrary::load();
        let job = Job::default();
        for (kind, strategy) in [
            ("profile", Strategy::Profile { side: Side::Outside, climb: true, tabs: false, tab_count: 0 }),
            ("pocket", Strategy::Pocket { raster: false, climb: true, raster_angle: 0.0, spiral: false }),
            ("pocket", Strategy::Pocket { raster: true, climb: true, raster_angle: 0.0, spiral: false }),
            ("slot", Strategy::Slot { side: Side::On, climb: true, caps: Cap::Outer }),
        ] {
            let mut tp = default_toolpath(kind, &lib, &job, vec![Guid::from(1), Guid::from(2)]);
            tp.strategy = strategy.clone();
            tp.tool.diameter = 3.0;
            tp.tool.stepover = 1.2;
            tp.tool.stepdown = 2.0;
            tp.start_depth = 5.0;
            tp.cut_depth = 9.0;
            tp.ramp_angle = 0.0;
            tp.compute(&job, &[Item::new(Guid::from(1), Shape::Rect(Rect::new([50.0, 50.0], 20.0, 20.0))), Item::new(Guid::from(2), Shape::Rect(Rect::new([90.0, 50.0], 10.0, 10.0)))]);
            // until the cutter has been down to the first pass (-7), nothing above the start depth
            // is cleared by this toolpath
            let first_floor = tp.moves.iter().position(|m| m.to[2] < -7.0 + 1e-6).expect("cuts below the first pass");
            let mut cut_first: Vec<Pt> = vec![];
            for m in &tp.moves[..first_floor] {
                if m.rapid && m.to[2] < HOP_CLEARANCE - 1e-9 {
                    let p = [m.to[0], m.to[1]];
                    assert!(cut_first.iter().any(|q| dist(*q, p) < 1e-6), "{strategy:?}: rapid to {:?} into uncut material", m.to);
                }
                if !m.rapid && m.to[2] < -5.0 - 1e-6 {
                    cut_first.push([m.to[0], m.to[1]]);
                }
            }
            for (i, m) in tp.moves.iter().enumerate() {
                if m.rapid && m.to[2] < HOP_CLEARANCE - 1e-9 {
                    let prev = tp.moves[i - 1].to;
                    // below the surface a rapid only goes up, or across over a floor this toolpath cut
                    assert!(m.to[2] >= -5.0 + HOP_CLEARANCE - 1e-9 || m.to[2] >= prev[2] - 1e-9 || i > first_floor, "{strategy:?}: {:?}", m.to);
                }
            }
        }
    }

    #[test]
    fn pecks_are_equal_steps() {
        use super::strategies::peck_depths;
        // 10 mm with 3 mm pecks: round(3.33) = 3, the rest 1 mm is over 1 % of 3, so 4 steps of 2.5
        assert_eq!(peck_depths(0.0, 10.0, 3.0), vec![-2.5, -5.0, -7.5, -10.0]);
        // exactly divisible: no extra step
        assert_eq!(peck_depths(0.0, 6.0, 2.0), vec![-2.0, -4.0, -6.0]);
        // shallower than one peck: one step
        assert_eq!(peck_depths(-1.0, 1.5, 3.0), vec![-2.5]);
    }

    #[test]
    fn the_drill_comes_right_out_of_the_hole_after_every_step() {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let mut tp = default_toolpath("drill", &lib, &job, vec![Guid::from(1)]);
        tp.tool.stepdown = 2.0;
        tp.cut_depth = 7.0;
        tp.compute(&job, &[Item::new(Guid::from(1), Shape::Circle(shape_edit::Circle::new([50.0, 50.0], 3.0)))]);
        let bottoms: Vec<f64> = tp.moves.iter().filter(|m| !m.rapid && m.to[2] < -1e-9).map(|m| m.to[2]).collect();
        assert_eq!(bottoms, vec![-1.75, -3.5, -5.25, -7.0], "7 mm in round(7/2) = 4 equal steps");
        let outs = tp.moves.iter().filter(|m| m.rapid && (m.to[2] - RETRACT_GAP).abs() < 1e-9).count();
        assert_eq!(outs, 3, "out of the hole between the four steps");
    }

    /// Where the drill goes down (one point per hole, top of the first plunge).
    fn holes(tp: &Toolpath) -> Vec<[f64; 2]> {
        let mut out: Vec<[f64; 2]> = vec![];
        for w in tp.moves.windows(2) {
            if !w[1].rapid && w[1].to[2] < -1e-9 && w[0].to[2] > -1e-9 {
                out.push([w[1].to[0], w[1].to[1]]);
            }
        }
        out
    }

    fn drill(shapes: &[Item]) -> Toolpath {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let mut tp = default_toolpath("drill", &lib, &job, shapes.iter().map(|s| s.id).collect());
        tp.tool.stepdown = 20.0;
        tp.cut_depth = 5.0;
        tp.compute(&job, shapes);
        tp
    }

    #[test]
    fn a_washer_is_drilled_once_at_its_centre() {
        let tp = drill(&[Item::new(Guid::from(1), Shape::Circle(shape_edit::Circle::new([50.0, 50.0], 10.0))), Item::new(Guid::from(2), Shape::Circle(shape_edit::Circle::new([50.0, 50.0], 4.0)))]);
        let h = holes(&tp);
        assert_eq!(h.len(), 1, "{h:?}");
        assert!(dist(h[0], [50.0, 50.0]) < 1e-6);
        assert!(tp.problems.is_empty(), "{:?}", tp.problems);
    }

    #[test]
    fn a_drilling_toolpath_takes_only_shapes_with_a_circle() {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let circle = Item::new(Guid::from(1), Shape::Circle(shape_edit::Circle::new([50.0, 50.0], 3.0)));
        let rect = Item::new(Guid::from(2), Shape::Rect(Rect::new([100.0, 50.0], 10.0, 10.0)));
        let line = Item::new(Guid::from(3), Shape::Path(shape_edit::Path::new(vec![[0.0, 0.0], [20.0, 10.0], [40.0, 0.0]], false)));
        let drilling = default_toolpath("drill", &lib, &job, vec![]);
        assert!(drilling.takes(&circle));
        assert!(!drilling.takes(&rect) && !drilling.takes(&line));
        let pocket = default_toolpath("pocket", &lib, &job, vec![]);
        assert!(pocket.takes(&rect));
    }

    #[test]
    fn a_pocket_and_a_profile_take_only_closed_shapes_a_slot_open_ones_too() {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let rect = Item::new(Guid::from(2), Shape::Rect(Rect::new([100.0, 50.0], 10.0, 10.0)));
        let line = Item::new(Guid::from(3), Shape::Path(shape_edit::Path::new(vec![[0.0, 0.0], [20.0, 10.0], [40.0, 0.0]], false)));
        for kind in ["pocket", "profile"] {
            let tp = default_toolpath(kind, &lib, &job, vec![]);
            assert!(tp.takes(&rect) && !tp.takes(&line), "{kind}");
        }
        let slot = default_toolpath("slot", &lib, &job, vec![]);
        assert!(slot.takes(&rect) && slot.takes(&line));
    }

    #[test]
    fn a_pocket_or_profile_on_an_open_line_cuts_nothing_and_names_the_line() {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let line = Item::new(Guid::from(3), Shape::Path(shape_edit::Path::new(vec![[0.0, 0.0], [20.0, 10.0], [40.0, 0.0]], false)));
        let rect = Item::new(Guid::from(2), Shape::Rect(Rect::new([100.0, 50.0], 30.0, 30.0)));
        for kind in ["pocket", "profile"] {
            let mut tp = default_toolpath(kind, &lib, &job, vec![Guid::from(3)]);
            tp.compute(&job, std::slice::from_ref(&line));
            assert_eq!(tp.open_shapes, vec![Guid::from(3)], "{kind}");
            assert!(tp.moves.iter().all(|m| m.rapid || m.to[2] >= 0.0), "{kind}: the line is not cut");
            assert!(tp.problems.iter().all(|p| !p.contains("zu groß")), "{kind}: not the tool's fault: {:?}", tp.problems);
            let mut tp = default_toolpath(kind, &lib, &job, vec![Guid::from(2)]);
            tp.compute(&job, std::slice::from_ref(&rect));
            assert!(tp.open_shapes.is_empty(), "{kind}");
        }
    }

    #[test]
    fn only_circles_are_drilled_the_rest_is_named() {
        let tp = drill(&[
            Item::new(Guid::from(1), Shape::Circle(shape_edit::Circle::new([50.0, 50.0], 3.0))),
            Item::new(Guid::from(2), Shape::Rect(Rect::new([100.0, 50.0], 10.0, 10.0))),
            Item::new(Guid::from(3), Shape::Path(shape_edit::Path::new(vec![[150.0, 50.0], [170.0, 50.0], [170.0, 70.0]], false))),
        ]);
        let h = holes(&tp);
        assert_eq!(h.len(), 1, "only the circle: {h:?}");
        assert!(dist(h[0], [50.0, 50.0]) < 1e-6);
        assert!(tp.problems.iter().any(|w| w.starts_with('2')), "the rectangle and the line are named: {:?}", tp.problems);
    }

    #[test]
    fn no_rapid_goes_below_the_safe_height_only_straight_up_out_of_a_cut() {
        let job = Job::default();
        let shapes = [Item::new(Guid::from(1), Shape::Rect(Rect::new([50.0, 50.0], 20.0, 20.0))), Item::new(Guid::from(2), Shape::Rect(Rect::new([90.0, 50.0], 10.0, 10.0)))];
        for kind in ["pocket", "profile", "slot", "drill", "vcarve"] {
            let mut tp = default_toolpath(kind, &ToolLibrary::load(), &job, vec![Guid::from(1), Guid::from(2)]);
            tp.cut_depth = 4.0;
            tp.compute(&job, &shapes);
            for w in tp.moves.windows(2) {
                let (a, b) = (w[0].to, w[1].to);
                if w[1].rapid && (a[2] < job.safe_z - 1e-9 || b[2] < job.safe_z - 1e-9) {
                    let up = (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6 && b[2] >= a[2];
                    assert!(up, "{kind}: a rapid below safe height from {a:?} to {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_rapid_is_split_where_it_crosses_the_safe_height() {
        let r = |to: [f64; 3]| Move { to, rapid: true };
        let moves = slow_below_safe(vec![r([0.0, 0.0, 10.0]), r([0.0, 0.0, 0.5]), r([0.0, 0.0, 5.0]), r([0.0, 0.0, 0.5]), r([4.0, 0.0, 0.5]), r([8.0, 0.0, 10.0])], 5.0);
        let got: Vec<([f64; 3], bool)> = moves.iter().map(|m| (m.to, m.rapid)).collect();
        assert_eq!(
            got,
            [
                ([0.0, 0.0, 10.0], true),
                ([0.0, 0.0, 5.0], true),
                ([0.0, 0.0, 0.5], false),
                ([0.0, 0.0, 5.0], true),
                ([0.0, 0.0, 0.5], false),
                ([4.0, 0.0, 0.5], false),
                ([4.0 + 4.0 * 4.5 / 9.5, 0.0, 5.0], false),
                ([8.0, 0.0, 10.0], true),
            ]
        );
    }

    #[test]
    fn a_pocket_whose_passes_lie_further_apart_than_the_cutter_is_wide_is_named() {
        let job = Job::default();
        let square = [Item::new(Guid::from(1), Shape::Rect(Rect::new([100.0, 100.0], 40.0, 40.0)))];
        let problems = |kind: &str, stepover: f64| {
            let mut tp = default_toolpath(kind, &ToolLibrary::load(), &job, vec![Guid::from(1)]);
            (tp.tool.diameter, tp.tool.stepover, tp.cut_depth) = (6.0, stepover, 2.0);
            tp.compute(&job, &square);
            tp.problems
        };
        assert!(problems("pocket", 6.0).is_empty(), "as wide as the cutter");
        let wide = problems("pocket", 7.0);
        assert_eq!(wide.len(), 1, "{wide:?}");
        assert!(wide[0].contains("7 mm") && wide[0].contains("6 mm"), "{wide:?}");
        // a profile has no passes side by side
        assert!(problems("profile", 7.0).is_empty());
    }

    #[test]
    fn a_cut_deeper_than_the_material_is_named_a_through_cut_is_not() {
        let mut job = Job::default();
        job.thickness = 18.0;
        let square = [Item::new(Guid::from(1), Shape::Rect(Rect::new([100.0, 100.0], 40.0, 40.0)))];
        let problems = |job: &Job, depth: f64| {
            let mut tp = default_toolpath("profile", &ToolLibrary::load(), job, vec![Guid::from(1)]);
            tp.cut_depth = depth;
            tp.compute(job, &square);
            tp.problems
        };
        assert!(problems(&job, 18.0).is_empty());
        assert!(problems(&job, 18.5).is_empty(), "a through cut");
        let deep = problems(&job, 20.0);
        assert_eq!(deep.len(), 1, "{deep:?}");
        assert!(deep[0].contains("20 mm") && deep[0].contains("18 mm") && deep[0].contains("Opferplatte"), "{deep:?}");
        job.z_zero = ZZero::MachineBed;
        assert!(problems(&job, 20.0)[0].contains("Maschinentisch"));
    }
}

#[cfg(test)]
mod depth_limit_tests {
    use super::*;
    use shape_edit::{Circle, Path, Rect, Text};

    #[test]
    fn no_toolpath_ever_cuts_below_its_set_depth() {
        let lib = ToolLibrary::load();
        let job = Job::default();
        let shapes = [
            Item::new(Guid::from(1), Rect::new([60.0, 60.0], 60.0, 40.0)),
            Item::new(Guid::from(2), Circle::new([160.0, 60.0], 15.0)),
            Item::new(Guid::from(3), Path::new(vec![[20.0, 150.0], [120.0, 150.0]], false)),
            Item::new(Guid::from(4), Text::new([200.0, 150.0], "Te", 60.0)),
        ];
        for kind in ["profile", "pocket", "drill", "vcarve", "slot", "cutout"] {
            for depth in [1.5, 4.0] {
                let mut tp = default_toolpath(kind, &lib, &job, vec![Guid::from(1), Guid::from(2), Guid::from(3), Guid::from(4)]);
                tp.cut_depth = depth;
                tp.ramp_angle = 5.0;
                tp.compute(&job, &shapes);
                let deepest = tp.moves.iter().map(|m| m.to[2]).fold(0.0, f64::min);
                assert!(deepest >= -depth - 1e-9, "{kind}, {depth} mm set: cut to {deepest}");
            }
        }
    }
}


