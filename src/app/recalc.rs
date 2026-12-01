//! The recalculation service: the toolpaths' moves (the G-code) and the 2D "Show G-code motion"
//! bands are worked out on ONE long-lived background thread, driven by document-change events.
//!
//! **The source of the events is the document.** Its history, the [`CommandStack`], counts every
//! change it records — a command done, undone, redone, taken back, the history cleared
//! ([`CommandStack::revision`]). The service listens to that counter. Changes that follow from a
//! command without being one themselves (constraints settling, a poured text following its outline,
//! an offset ghost rebuilt, a toolpath created or edited in its dialog, a variable changed) call
//! [`App::recompute_all`], which only notes that the document changed. At the end of every frame the
//! listener ([`App::publish_document_changes`]) turns whatever changed in that frame into ONE event
//! carrying a snapshot of the document — so a gesture that touches many things is still one event.
//!
//! **The worker never stops half-way.** It takes an event, then drains every further event already
//! waiting in the queue and keeps the newest (they all describe the same document, the newest most
//! recently), computes every toolpath and every band to the end, sends the result back, and waits
//! for the next event. So a burst of changes costs at most the computation running plus one after
//! it, and the drawing shows the last finished result meanwhile — it never waits and never blanks.
//!
//! [`CommandStack`]: crate::commandstack::CommandStack
//! [`CommandStack::revision`]: crate::commandstack::CommandStack::revision

use super::*;
use std::collections::HashMap;

/// One toolpath's band area: triangles in world coordinates and the fill colour.
pub(super) type BandArea = (Vec<[shape_edit::Pt; 3]>, Color32);

/// What a toolpath's moves depend on besides the drawing (the settings a computation used). The
/// result of a computation is matched to the toolpaths by it, so a reorder or a toolpath edited
/// while the worker ran never gets moves that are not its own. Name and visibility don't change
/// the moves, so hiding a toolpath or renaming it costs no computation.
pub(super) fn compute_key(tp: &Toolpath) -> String {
    serde_json::to_string(&(&tp.strategy, &tp.tool, tp.start_depth, tp.cut_depth, &tp.shape_ids, tp.ramp_angle)).unwrap_or_default()
}

/// A document-change event: everything the worker needs, owned, as the document stood at the end
/// of the frame that changed it.
struct Snapshot {
    seq: u64,
    job: Job,
    shapes: Vec<Item>,
    /// Each toolpath to compute (its shapes with pattern children), the key of the stored
    /// toolpath, and the colour of its band.
    toolpaths: Vec<(Toolpath, String, Color32)>,
}

/// One finished computation: per toolpath key its moves, warning and band area.
struct Outcome {
    seq: u64,
    paths: HashMap<String, (Vec<Move>, Option<String>, Option<BandArea>)>,
}

/// The service's state on the app side: the event queue to the worker, the answers coming back, and
/// the last finished bands.
#[derive(Default)]
pub(super) struct Recalc {
    tx: Option<mpsc::Sender<Snapshot>>,
    rx: Option<mpsc::Receiver<Outcome>>,
    /// The number of the last event sent, and of the last event whose outcome came back.
    sent: u64,
    done: u64,
    /// The history revision the last event was published for; a higher one means the document
    /// changed and its toolpaths and bands are worked out again. The other trigger is the document
    /// itself no longer being what was published (see [`App::document_drifted`]).
    seen_revision: u64,
    /// The document the last event described: the job, the shapes and the toolpaths' keys.
    published: Option<(Job, Vec<Item>, Vec<String>)>,
    /// The ready band area of each toolpath, by its key (drawn every frame; cheap).
    bands: HashMap<String, BandArea>,
    /// The toolpath just created or edited, to report its moves and time once they are there.
    announce: Option<usize>,
}

impl Recalc {
    /// Whether a change is still on its way through the service (published but not answered yet):
    /// the moves and bands on screen may be about to change.
    pub(super) fn busy(&self) -> bool {
        self.sent != self.done
    }

    /// The history revision the last published event was for (so the app can tell whether a change
    /// is noted but not yet published).
    pub(super) fn published_revision(&self) -> u64 {
        self.seen_revision
    }
}

/// How far (mm) an outline may move without its toolpaths counting as out of date: a solver that
/// trembles below this must not recalculate for ever.
const DRIFT_TOL: f64 = 1e-6;

/// Whether the two items are milled along the same outlines (to within [`DRIFT_TOL`]).
fn same_outlines(a: &Item, b: &Item) -> bool {
    if a.hidden != b.hidden {
        return false;
    }
    if a.shape == b.shape && a.fitted == b.fitted {
        return true;
    }
    let (a, b) = (a.outlines(), b.outlines());
    a.len() == b.len()
        && a.iter().zip(&b).all(|(x, y)| {
            x.closed == y.closed && x.pts.len() == y.pts.len() && x.pts.iter().zip(&y.pts).all(|(p, q)| !((p[0] - q[0]).abs() > DRIFT_TOL || (p[1] - q[1]).abs() > DRIFT_TOL))
        })
}

/// The worker: one event at a time, the queue flushed before each computation, nothing cancelled.
fn worker(events: mpsc::Receiver<Snapshot>, answers: mpsc::Sender<Outcome>, ctx: egui::Context) {
    while let Ok(mut snap) = events.recv() {
        let mut skipped = 0;
        while let Ok(newer) = events.try_recv() {
            snap = newer;
            skipped += 1;
        }
        trace_compute(|| format!("recalc #{}: {} toolpaths ({} older events flushed)", snap.seq, snap.toolpaths.len(), skipped));
        let started = std::time::Instant::now();
        let mut paths = HashMap::new();
        for (mut tp, key, colour) in snap.toolpaths {
            let t = std::time::Instant::now();
            tp.compute(&snap.job, &snap.shapes);
            let moves_ms = t.elapsed().as_secs_f64() * 1000.0;
            let band = toolpath_band_area(&tp, colour);
            trace_compute(|| format!("  {:?}: {} moves in {moves_ms:.1} ms, band in {:.1} ms", tp.name, tp.moves.len(), t.elapsed().as_secs_f64() * 1000.0 - moves_ms));
            paths.insert(key, (tp.moves, tp.warning, band));
        }
        trace_compute(|| format!("recalc #{} done in {:.1} ms", snap.seq, started.elapsed().as_secs_f64() * 1000.0));
        if answers.send(Outcome { seq: snap.seq, paths }).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

impl App {
    /// The document changed without a command recording it (a constraint settled, a poured text
    /// followed its outline, an offset ghost was rebuilt, variables changed, shapes removed by a
    /// cleanup): drop toolpaths whose shapes are all gone, and tell the history the document changed
    /// (`CommandStack::touch`) so the listener recomputes. The history revision stays the single
    /// source of "must recompute". Without a window (tests) the toolpaths are worked out right here.
    pub(super) fn recompute_all(&mut self) {
        // a toolpath whose shapes are all gone goes too — but an offset ghost counts as there while
        // its relation lives: the ghost is not stored and is rebuilt from its source every frame, so
        // right after loading it is missing for a moment, and a cut-out on it was deleted then
        let ghosts: Vec<u64> = self.cons.offsets.iter().map(|o| o.ghost).collect();
        self.toolpaths.retain(|tp| tp.shape_ids.iter().any(|sid| ghosts.contains(sid) || self.shapes.iter().any(|s| s.id == *sid)));
        self.image_textures.retain(|&lid, _| self.shapes.iter().any(|s| matches!(&s.shape, shape_edit::Shape::RefImage(r) if r.layer_id == lid)));
        self.sim = None;
        if self.egui_ctx.is_some() {
            self.undo.touch();
            return;
        }
        let job = self.job.clone();
        let shapes = self.shapes.clone();
        for tp in &mut self.toolpaths {
            let orig = tp.shape_ids.clone();
            tp.shape_ids = Self::toolpath_ids_with_children(&orig, &self.patterns, &shapes);
            tp.compute(&job, &shapes);
            tp.shape_ids = orig;
        }
    }

    /// A toolpath was created (`index` = None) or edited in its dialog: it goes into the list at
    /// once, and its moves follow from the recalculation service; they are reported when they are
    /// there.
    pub(super) fn compute_in_background(&mut self, mut tp: Toolpath, index: Option<usize>, _ctx: &egui::Context) {
        trace_compute(|| format!("toolpath {:?} {}", tp.name, if index.is_some() { "edited" } else { "added" }));
        tp.moves.clear();
        tp.warning = None;
        let i = match index {
            Some(i) if i < self.toolpaths.len() => {
                self.toolpaths[i] = tp;
                i
            }
            _ => {
                self.toolpaths.push(tp);
                self.toolpaths.len() - 1
            }
        };
        self.sim = None;
        self.recalc.announce = Some(i);
        self.undo.touch();
        self.status = t!("Berechne Werkzeugweg…");
    }

    /// Whether the toolpaths on screen may be out of date: a document change has been noted but not
    /// yet published to the worker (`revision` moved past the last published one), the worker is
    /// still computing a published change (`Recalc::busy`), variables wait to be worked out, or the
    /// document is not what was published. The export guard waits on this, so it also covers a
    /// change made in the very frame of the export, before the end-of-frame publish.
    pub(super) fn recompute_pending(&self) -> bool {
        self.undo.revision() != self.recalc.published_revision() || self.recalc.busy() || self.vars_dirty || !self.var_events.is_empty() || self.document_drifted()
    }

    /// Whether the document differs from the one last published in anything the moves depend on,
    /// however it came about: constraints move shapes without a command recording it.
    fn document_drifted(&self) -> bool {
        let Some((job, shapes, keys)) = &self.recalc.published else { return !self.toolpaths.is_empty() };
        *job != self.job
            || shapes.len() != self.shapes.len()
            || shapes.iter().zip(&self.shapes).any(|(a, b)| a.id != b.id || !same_outlines(a, b))
            || keys.len() != self.toolpaths.len()
            || keys.iter().zip(&self.toolpaths).any(|(k, tp)| *k != compute_key(tp))
    }

    /// Apply everything that follows from the document, so it is complete: variables, constraints,
    /// offset outlines and the copies of a pattern whose source moved. The recalculation and the
    /// export both start from here, so preview and file come from the same shapes.
    pub(super) fn settle_document(&mut self) {
        self.refresh_vars();
        self.apply_constraints();
        self.sync_offsets();
        let moved = |id: u64| {
            let find = |list: &[Item]| list.iter().position(|s| s.id == id);
            let Some((_, old, _)) = &self.recalc.published else { return true };
            match (find(old), find(&self.shapes)) {
                (Some(i), Some(k)) => !same_outlines(&old[i], &self.shapes[k]),
                (before, now) => before.is_some() != now.is_some(),
            }
        };
        if self.patterns.iter().any(|p| moved(p.source)) {
            self.sync_patterns();
        }
    }

    /// The listener on the document, at the end of every frame: when the history's revision moved
    /// since the last event, or the document is not what the last event described, ONE event with a
    /// snapshot of the document goes to the worker (started on the first event). Nothing is computed here.
    pub(super) fn publish_document_changes(&mut self) {
        let Some(ctx) = self.egui_ctx.clone() else {
            self.recalc.seen_revision = self.undo.revision();
            return;
        };
        // a drag changes the shapes every frame: it is computed once, when the button is let go
        let dragging = ctx.input(|i| i.pointer.any_down());
        if self.undo.revision() == self.recalc.seen_revision && (dragging || !self.document_drifted()) {
            return;
        }
        self.settle_document();
        let revision = self.undo.revision();
        self.recalc.seen_revision = revision;
        self.recalc.published = Some((self.job.clone(), self.shapes.clone(), self.toolpaths.iter().map(compute_key).collect()));
        if self.recalc.tx.is_none() {
            let (tx, events) = mpsc::channel();
            let (answers, rx) = mpsc::channel();
            std::thread::spawn(move || worker(events, answers, ctx));
            self.recalc.tx = Some(tx);
            self.recalc.rx = Some(rx);
        }
        // compute copies cut the source and all its pattern children; the stored toolpaths keep the
        // source only, so the list and the selection stay unchanged
        let toolpaths = self
            .toolpaths
            .iter()
            .map(|tp| (self.with_pattern_children(tp.without_moves()), compute_key(tp), self.tp_layer_color(tp)))
            .collect();
        self.recalc.sent += 1;
        let snap = Snapshot { seq: self.recalc.sent, job: self.job.clone(), shapes: self.shapes.clone(), toolpaths };
        trace_compute(|| format!("event #{} published (history revision {revision})", snap.seq));
        if let Some(tx) = &self.recalc.tx {
            let _ = tx.send(snap);
        }
    }

    /// Take the newest finished computation, if one came back: every toolpath whose settings it was
    /// computed for gets its moves, warning and band. A toolpath it does not know (added or edited
    /// after the event left) keeps what it has until the next answer.
    pub(super) fn take_recalc_outcome(&mut self) {
        let Some(rx) = &self.recalc.rx else { return };
        let mut latest = None;
        while let Ok(outcome) = rx.try_recv() {
            latest = Some(outcome);
        }
        let Some(outcome) = latest else { return };
        self.recalc.done = outcome.seq;
        let mut changed = false;
        let mut bands = HashMap::new();
        for tp in &mut self.toolpaths {
            let key = compute_key(tp);
            let Some((moves, warning, band)) = outcome.paths.get(&key) else { continue };
            if tp.moves != *moves || tp.warning != *warning {
                tp.moves = moves.clone();
                tp.warning = warning.clone();
                changed = true;
            }
            if let Some(band) = band {
                bands.insert(key, band.clone());
            }
        }
        // bands of toolpaths the answer did not cover stay until their own answer comes
        for (key, band) in std::mem::take(&mut self.recalc.bands) {
            bands.entry(key).or_insert(band);
        }
        self.recalc.bands = bands;
        if changed {
            self.sim = None;
        }
        trace_compute(|| format!("outcome #{} taken (moves changed: {changed}, still busy: {})", outcome.seq, self.recalc.busy()));
        if !self.recalc.busy() {
            if let Some(i) = self.recalc.announce.take() {
                if let Some(tp) = self.toolpaths.get(i) {
                    let st = tp.stats();
                    self.status = format!("{} berechnet: {} Bewegungen, ca. {}", tp.name, tp.moves.len(), fmt_time(st.minutes));
                }
            }
        }
    }

    /// Draw, in the 2D view, the area every shown toolpath's cutter sweeps — like Estlcam's yellow
    /// marker: the swept area as one polygon union (overlapping passes don't stack into dark
    /// artefacts), in the tool's colour at 20 %, as wide as the cutter (a V-bit as wide as it
    /// engraves at that depth). Rapid moves are left out. Only the last finished bands are mapped to
    /// the screen here; working them out is the recalculation service's job.
    pub(super) fn draw_toolpath_bands(&self, painter: &egui::Painter) {
        for i in self.preview_indices() {
            let Some((tris, col)) = self.toolpaths.get(i).and_then(|tp| self.recalc.bands.get(&compute_key(tp))) else { continue };
            let mut mesh = egui::epaint::Mesh::default();
            for tri in tris {
                let base = mesh.vertices.len() as u32;
                for p in tri {
                    mesh.colored_vertex(self.to_screen(*p), *col);
                }
                mesh.add_triangle(base, base + 1, base + 2);
            }
            painter.add(egui::epaint::Shape::mesh(mesh));
        }
    }
}

/// The swept-area triangles (world coordinates) and fill colour of one toolpath's cutter path, or
/// `None` when it sweeps nothing. The heavy part (sweeping each run and unioning them) — run on the
/// recalculation thread, never while drawing.
fn toolpath_band_area(tp: &Toolpath, colour: Color32) -> Option<BandArea> {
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
    // group the cutting moves into polylines, bucketed by cutter radius (a V-bit's radius grows with
    // depth; a flat cutter has one bucket). Each bucket's polylines are swept and the buckets are
    // unioned into one area.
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
        region = region.union(&shape_edit::Region::swept(&footprint_runs(polylines), r));
    }
    if region.is_empty() {
        return None;
    }
    Some((region.triangles(), colour.gamma_multiply(0.2)))
}

/// How close a run must lie to what is already swept to add nothing to the band (mm).
const RETRACE_TOL: f64 = 0.01;
/// The cell size of the grid that finds the swept segments near a point (mm).
const GRID_CELL: f64 = 1.0;

/// The runs of one band bucket that add to its footprint: a run that only retraces the path of the
/// runs before it — the same contour at the next depth, a cut-out's ten passes — is left out. Its
/// cutter covers nothing new, and handing the polygon library ten nearly-coincident copies of one
/// ring (each pass ramps in at another point, so they split differently) made one cut-out band take
/// 20–60 s. A run counts as retraced when every point and every segment middle lies within
/// [`RETRACE_TOL`] of a segment already kept, found through a grid of [`GRID_CELL`] cells.
fn footprint_runs(runs: &[Vec<shape_edit::Pt>]) -> Vec<Vec<shape_edit::Pt>> {
    type P = shape_edit::Pt;
    let cell = |p: P| ((p[0] / GRID_CELL).floor() as i64, (p[1] / GRID_CELL).floor() as i64);
    let mut segs: Vec<(P, P)> = Vec::new();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let near = |segs: &[(P, P)], grid: &HashMap<(i64, i64), Vec<usize>>, p: P| -> bool {
        let (cx, cy) = cell(p);
        (cx - 1..=cx + 1).any(|x| (cy - 1..=cy + 1).any(|y| grid.get(&(x, y)).is_some_and(|ids| ids.iter().any(|&i| shape_edit::geometry::dist_to_segment(p, segs[i].0, segs[i].1) <= RETRACE_TOL))))
    };
    let mut kept = Vec::new();
    for run in runs {
        let retraced = !segs.is_empty()
            && run.iter().all(|p| near(&segs, &grid, *p))
            && run.windows(2).all(|w| near(&segs, &grid, [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0]));
        if retraced {
            continue;
        }
        for w in run.windows(2) {
            let i = segs.len();
            segs.push((w[0], w[1]));
            // the segment goes into every cell its box touches, so a point near it finds it from
            // its own cell or a neighbour
            let ((x0, y0), (x1, y1)) = (cell([w[0][0].min(w[1][0]), w[0][1].min(w[1][1])]), cell([w[0][0].max(w[1][0]), w[0][1].max(w[1][1])]));
            for x in x0..=x1 {
                for y in y0..=y1 {
                    grid.entry((x, y)).or_default().push(i);
                }
            }
        }
        kept.push(run.clone());
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_or_hidden_shape_counts_as_changed_and_solver_noise_does_not() {
        let at = |x: f64| Item::new(1, shape_edit::Rect::new([x, 10.0], 20.0, 10.0));
        assert!(same_outlines(&at(50.0), &at(50.0)));
        assert!(same_outlines(&at(50.0), &at(50.0 + 1e-9)), "noise");
        assert!(!same_outlines(&at(50.0), &at(50.01)), "moved");
        let mut hidden = at(50.0);
        hidden.hidden = true;
        assert!(!same_outlines(&at(50.0), &hidden));
    }

    #[test]
    fn a_retraced_pass_adds_nothing_and_a_new_one_stays() {
        let ring = vec![[0.0, 0.0], [50.0, 0.0], [50.0, 30.0], [0.0, 30.0], [0.0, 0.0]];
        // the same ring again, started at another point (as a ramped pass does)
        let again = vec![[25.0, 0.0], [50.0, 0.0], [50.0, 30.0], [0.0, 30.0], [0.0, 0.0], [25.0, 0.0]];
        let elsewhere = vec![[0.0, 40.0], [50.0, 40.0]];
        let kept = footprint_runs(&[ring.clone(), again, elsewhere.clone()]);
        assert_eq!(kept, vec![ring, elsewhere]);
    }

    #[test]
    fn a_cut_out_on_a_round_offset_outline_gets_its_band_quickly() {
        // the person's case (picture-217): a cut-out on an offset ghost — ten ramped passes around
        // a rounded outline. Its band took 20–60 s before the retraced passes were left out.
        use crate::toolpath::{default_toolpath, Job};
        use crate::tools::ToolLibrary;
        let lib = ToolLibrary::load();
        let job = Job { width: 300.0, height: 200.0, thickness: 18.0, ..Job::default() };
        let outline = shape_edit::Path::new(vec![[20.0, 95.0], [150.0, 85.0], [280.0, 95.0], [280.0, 125.0], [150.0, 135.0], [20.0, 125.0]], true);
        let ghost = shape_edit::Offset::outline_of(&outline.into(), 5.0).expect("an offset outline");
        let mut tp = default_toolpath("cutout", &lib, &job, vec![1]);
        tp.compute(&job, &[Item::new(1, ghost)]);
        assert!(tp.moves.len() > 100);
        // write the real cutting run so a buffer experiment can read it
        let mut run: Vec<[f64;2]>=vec![];
        for w in tp.moves.windows(2){ if w[1].rapid { continue;} if run.is_empty(){run.push([w[0].to[0],w[0].to[1]]);} run.push([w[1].to[0],w[1].to[1]]); }
        let dump: String = run.iter().map(|p| format!("{} {}", p[0], p[1])).collect::<Vec<_>>().join("\n");
        std::fs::write("/tmp/cutrun.txt", dump).unwrap();
        eprintln!("DUMPED {} pts; bbox {:?}", run.len(), run.iter().fold(([f64::MAX;2],[f64::MIN;2]), |(lo,hi),p| ([lo[0].min(p[0]),lo[1].min(p[1])],[hi[0].max(p[0]),hi[1].max(p[1])])));
        let t = std::time::Instant::now();
        let band = toolpath_band_area(&tp, Color32::YELLOW);
        assert!(band.is_some_and(|b| !b.0.is_empty()));
        assert!(t.elapsed().as_secs_f64() < 2.0, "band took {:?}", t.elapsed());
    }
}
