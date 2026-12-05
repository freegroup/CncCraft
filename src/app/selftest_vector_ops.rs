//! Self-test stages for the vector operations: each clicks in the drawing as a person would and
//! checks what became of the vectors. Each starts from an empty drawing and lays out its own
//! vectors (see [`vectors`]), so none depends on what another left behind.

use super::selftest::Check;
use super::{App, DrawTool};
use egui::{Event, Modifiers, PointerButton};
use shape_edit::{CornerKind, Path, Pt, Shape};

/// A click at drawing point `p`.
fn click(app: &App, p: Pt) -> Vec<Event> {
    let at = app.to_screen(p);
    vec![
        Event::PointerMoved(at),
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::default() },
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::default() },
    ]
}

/// The paths of the drawing, in order.
fn paths(app: &App) -> Vec<Path> {
    app.doc.shapes.iter().filter_map(|s| match &s.shape {
        Shape::Path(p) => Some(p.clone()),
        _ => None,
    }).collect()
}

/// The drawing holds just `paths` (2D, nothing chosen) for the tool `tool`.
fn vectors(app: &mut App, paths: Vec<Path>, tool: DrawTool) {
    app.mode = super::ViewMode::TwoD;
    app.sim = None;
    app.doc.shapes.clear();
    app.doc.toolpaths.clear();
    app.edit.selection.clear();
    for p in paths {
        app.add_shape(p);
    }
    app.tool = tool;
    app.recompute_all();
}

/// The vertical line every stage's drawing has beside its pieces (from the trim stage).
fn upright() -> Path {
    Path::new(vec![[150.0, 50.0], [150.0, 150.0]], false)
}

/// The triangle 100/160 – 100/100 – 150/100 with the given corners (node, kind, radius).
fn triangle(corners: &[(usize, CornerKind, f64)]) -> Path {
    let mut t = Path::new(vec![[100.0, 160.0], [100.0, 100.0], [150.0, 100.0]], true);
    for (node, kind, radius) in corners {
        t.set_corner(*node, Some((*kind, *radius, None)));
    }
    t
}

fn result(ok: bool, msg: String) -> Result<String, String> {
    if ok {
        Ok(msg)
    } else {
        Err(msg)
    }
}

/// Trennen: a line crossed by another falls apart into two pieces at the crossing.
pub(super) fn trim_splits_at_crossing(app: &mut App) -> (Vec<Event>, Check) {
    // the vector tools work in the 2D drawing
    app.mode = super::ViewMode::TwoD;
    app.sim = None;
    app.doc.shapes.clear();
    app.doc.toolpaths.clear();
    app.edit.selection.clear();
    app.add_shape(Path::new(vec![[100.0, 100.0], [200.0, 100.0]], false));
    app.add_shape(Path::new(vec![[150.0, 50.0], [150.0, 150.0]], false));
    app.tool = DrawTool::Trim;
    let events = click(app, [120.0, 100.0]);
    let check: Check = Box::new(|app| {
        let p = paths(app);
        let ends: Vec<(Pt, Pt)> = p.iter().map(|p| (p.points[0], *p.points.last().unwrap())).collect();
        let left = ends.contains(&([100.0, 100.0], [150.0, 100.0]));
        let right = ends.contains(&([150.0, 100.0], [200.0, 100.0]));
        result(p.len() == 3 && left && right, format!("{} Vektoren, linkes Stück: {left}, rechtes Stück: {right}", p.len()))
    });
    (events, check)
}

/// Löschen: the piece clicked is gone, the others stay.
pub(super) fn erase_deletes_the_vector_clicked(app: &mut App) -> (Vec<Event>, Check) {
    // the crossed line after trimming: two pieces and the upright
    vectors(app, vec![Path::new(vec![[100.0, 100.0], [150.0, 100.0]], false), Path::new(vec![[150.0, 100.0], [200.0, 100.0]], false), upright()], DrawTool::Erase);
    let events = click(app, [180.0, 100.0]);
    let check: Check = Box::new(|app| {
        let p = paths(app);
        let gone = !p.iter().any(|p| p.points.contains(&[200.0, 100.0]));
        result(p.len() == 2 && gone, format!("{} Vektoren, rechtes Stück gelöscht: {gone}", p.len()))
    });
    (events, check)
}

/// Verbinden: a line from the end of a polyline to a free point grows the polyline.
pub(super) fn connect_grows_the_polyline(app: &mut App) -> (Vec<Event>, Check) {
    vectors(app, vec![Path::new(vec![[100.0, 100.0], [150.0, 100.0]], false), upright()], DrawTool::Connect);
    let mut events = click(app, [100.0, 100.0]);
    events.extend(click(app, [100.0, 160.0]));
    let check: Check = Box::new(|app| {
        let p = paths(app);
        // a free point comes from the screen and is only as exact as a pixel's position
        let near = |a: &[Pt], b: &[Pt]| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| shape_edit::geometry::dist(*p, *q) < 1e-3);
        let grown = p.iter().any(|p| near(&p.points, &[[100.0, 160.0], [100.0, 100.0], [150.0, 100.0]]));
        result(p.len() == 2 && grown, format!("{} Vektoren, Linienzug verlängert: {grown}", p.len()))
    });
    (events, check)
}

/// Verbinden: a line between the two ends of one polyline closes it.
pub(super) fn connect_closes_the_polyline(app: &mut App) -> (Vec<Event>, Check) {
    vectors(app, vec![Path::new(vec![[100.0, 160.0], [100.0, 100.0], [150.0, 100.0]], false), upright()], DrawTool::Connect);
    let mut events = click(app, [100.0, 160.0]);
    events.extend(click(app, [150.0, 100.0]));
    let check: Check = Box::new(|app| {
        let p = paths(app);
        let closed = p.iter().any(|p| p.closed && p.points.len() == 3);
        result(p.len() == 2 && closed, format!("{} Vektoren, Dreieck geschlossen: {closed}", p.len()))
    });
    (events, check)
}

/// Abrunden: the corner clicked gets a rounded corner with the form's radius; its point stays.
pub(super) fn fillet_inner_rounds_the_corner(app: &mut App) -> (Vec<Event>, Check) {
    vectors(app, vec![triangle(&[]), upright()], DrawTool::FilletInner);
    app.vops.radius_text = "5".into();
    let events = click(app, [100.0, 100.0]);
    let check: Check = Box::new(|app| {
        let p = paths(app);
        let tri = p.iter().find(|p| p.closed);
        let corner = tri.and_then(|t| t.corner(1)).map(|c| (c.kind, c.radius));
        let kept = tri.is_some_and(|t| t.points.contains(&[100.0, 100.0]));
        result(corner == Some((CornerKind::Round, 5.0)) && kept, format!("Ecke: {corner:?}, Eckpunkt erhalten: {kept}"))
    });
    (events, check)
}

/// Ohr: another corner gets an ear, the rounded one stays.
pub(super) fn fillet_outer_gives_an_ear(app: &mut App) -> (Vec<Event>, Check) {
    vectors(app, vec![triangle(&[(1, CornerKind::Round, 5.0)]), upright()], DrawTool::FilletOuter);
    app.vops.radius_text = "3".into();
    let events = click(app, [150.0, 100.0]);
    let check: Check = Box::new(|app| {
        let p = paths(app);
        let tri = p.iter().find(|p| p.closed);
        let ear = tri.and_then(|t| t.corner(2)).map(|c| (c.kind, c.radius));
        let round_kept = tri.and_then(|t| t.corner(1)).map(|c| c.kind);
        result(ear == Some((CornerKind::Ear, 3.0)) && round_kept == Some(CornerKind::Round), format!("Ohr: {ear:?}, abgerundete Ecke bleibt: {round_kept:?}"))
    });
    (events, check)
}

/// Abrunden: a click on the rounded corner picks it, so the form shows and changes its radius.
pub(super) fn fillet_click_picks_the_corner(app: &mut App) -> (Vec<Event>, Check) {
    vectors(app, vec![triangle(&[(1, CornerKind::Round, 5.0), (2, CornerKind::Ear, 3.0)]), upright()], DrawTool::FilletInner);
    app.vops.radius_text = "1".into();
    let events = click(app, [100.0, 100.0]);
    let check: Check = Box::new(|app| {
        let picked = app.vops.picked.map(|(_, path, node)| (path, node));
        let p = paths(app);
        let radius = p.iter().find(|p| p.closed).and_then(|t| t.corner(1)).map(|c| c.radius);
        result(picked == Some((0, 1)) && radius == Some(5.0) && app.vops.radius_text == "5", format!("gewählt: {picked:?}, Radius bleibt {radius:?}, Formular zeigt {}", app.vops.radius_text))
    });
    (events, check)
}

/// Fase: the third corner is cut off straight; the rounded corner and the ear stay.
pub(super) fn chamfer_cuts_the_corner(app: &mut App) -> (Vec<Event>, Check) {
    vectors(app, vec![triangle(&[(1, CornerKind::Round, 5.0), (2, CornerKind::Ear, 3.0)]), upright()], DrawTool::Chamfer);
    app.vops.radius_text = "4".into();
    let events = click(app, [100.0, 160.0]);
    let check: Check = Box::new(|app| {
        let p = paths(app);
        let tri = p.iter().find(|p| p.closed);
        let kinds: Vec<_> = (0..3).map(|n| tri.and_then(|t| t.corner(n)).map(|c| (c.kind, c.radius))).collect();
        let straight = tri.is_some_and(|t| t.pieces().iter().all(|p| !matches!(p, shape_edit::vector::Piece::Arc(a) if a.sweep == 0.0)));
        result(kinds[0] == Some((CornerKind::Chamfer, 4.0)) && kinds[1].is_some() && kinds[2].is_some() && straight, format!("Ecken: {kinds:?}, Fase gerade: {straight}"))
    });
    (events, check)
}

/// Übergang (Blend): the end of one line, then the start of another: one spline, which leaves the
/// first line straight on and arrives along the second.
pub(super) fn blend_links_two_lines(app: &mut App) -> (Vec<Event>, Check) {
    app.doc.shapes.clear();
    app.doc.toolpaths.clear();
    app.edit.selection.clear();
    app.add_shape(Path::new(vec![[40.0, 40.0], [80.0, 40.0]], false));
    app.add_shape(Path::new(vec![[120.0, 80.0], [160.0, 80.0]], false));
    app.tool = DrawTool::Blend;
    app.vops.connect_from = None;
    // a few pixels beside each end: the end in reach is taken, whatever snapping is switched on
    let px = 4.0 / app.zoom as f64;
    let mut events = click(app, [80.0 + px, 40.0 - px]);
    events.extend(click(app, [120.0 - px, 80.0 + px]));
    let check: Check = Box::new(move |app| {
        let near = app.line_end_near([160.0 + px, 80.0], true, None);
        let splines: Vec<_> = app.doc.shapes.iter().filter_map(|s| if let Shape::Spline(sp) = &s.shape { Some(sp.clone()) } else { None }).collect();
        let one = app.doc.shapes.len() == 1 && splines.len() == 1;
        let pos: Vec<Pt> = splines.first().map(|s| s.nodes.iter().map(|n| n.pos).collect()).unwrap_or_default();
        let smooth = splines.first().is_some_and(|s| s.nodes[1].cp_out[1] == 40.0 && s.nodes[1].cp_out[0] > 80.0 && s.nodes[2].cp_in[1] == 80.0 && s.nodes[2].cp_in[0] < 120.0);
        result(one && pos == vec![[40.0, 40.0], [80.0, 40.0], [120.0, 80.0], [160.0, 80.0]] && smooth && near == Some([160.0, 80.0]), format!("{} Formen, Knoten {pos:?}, ohne Knick: {smooth}, Ende neben dem Zeiger: {near:?}, Status: {}", app.doc.shapes.len(), app.status))
    });
    (events, check)
}

/// Zusammenfügen (Join): two separate lines whose inner ends are closer than the set distance weld
/// into one open polyline; the shared end sits in the middle of the two.
pub(super) fn join_welds_loose_ends(app: &mut App) -> (Vec<Event>, Check) {
    app.mode = super::ViewMode::TwoD;
    app.sim = None;
    app.doc.shapes.clear();
    app.doc.toolpaths.clear();
    app.edit.selection.clear();
    let a = app.add_shape(Path::new(vec![[40.0, 40.0], [100.0, 40.0]], false));
    let b = app.add_shape(Path::new(vec![[100.3, 40.0], [160.0, 40.0]], false));
    app.edit.selection = vec![a, b];
    app.join_dist = 0.5;
    app.join_weld_selection();
    let check: Check = Box::new(|app| {
        let p = paths(app);
        let one = p.len() == 1;
        let pts = p.first().map(|p| p.points.clone()).unwrap_or_default();
        // the two near ends (100 and 100.3) welded to their middle 100.15 → one run of three points
        let welded = pts.len() == 3 && (pts[1][0] - 100.15).abs() < 1e-6;
        result(one && welded, format!("{} Form(en), {} Punkte, Naht bei {:?}", p.len(), pts.len(), pts.get(1)))
    });
    (Vec::new(), check)
}

