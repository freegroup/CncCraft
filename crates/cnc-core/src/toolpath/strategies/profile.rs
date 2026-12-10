//! Profile tool: cut along a contour, offset to one side by the tool radius, with optional
//! holding tabs. Open vectors are cut as a zig-zag.

use crate::toolpath::{ring_dir, Keep, tab_spans, CutContext, Out, Side, ToolpathKind, TAB_LENGTH, TAB_THICKNESS};
use crate::geom::{Pt, Region, Ring};

pub struct ProfileTool {
    pub side: Side,
    pub climb: bool,
    pub tabs: bool,
    pub tab_count: u32,
}

impl ToolpathKind for ProfileTool {
    fn label(&self) -> String {
        t!("Profil")
    }

    fn cut(&self, out: &mut Out, cx: &CutContext) -> Option<String> {
        let mut warning = None;
        let depths = cx.depths();
        let closed = cx.closed();
        let region = Region::from_contours(&closed);
        let off = match self.side {
            Side::Outside => cx.radius(),
            Side::Inside => -cx.radius(),
            Side::On => 0.0,
        };
        let rings = inside_first(region.offset(off).rings());
        if rings.is_empty() && !closed.is_empty() {
            warning = Some(t!("Werkzeug zu groß für diese Form"));
        }
        let tab_top = -(cx.cut_depth - TAB_THICKNESS.min(cx.cut_depth));
        for ring in &rings {
            let keep = if self.side == Side::Inside { Keep::Around } else { Keep::Inside };
            let pts = ring_dir(ring, self.climb, keep);
            let spans = if self.tabs { tab_spans(&pts, self.tab_count, TAB_LENGTH + cx.tool.diameter) } else { vec![] };
            if self.tabs && self.tab_count > 0 && spans.is_empty() {
                warning = Some(t!("Haltestege passen nicht auf diese Form: das Teil wird ganz freigeschnitten"));
            }
            for (i, &z) in depths.iter().enumerate() {
                out.set_top(cx.top_of(&depths, i));
                let t = (!spans.is_empty() && z < tab_top).then_some((tab_top, spans.as_slice()));
                out.cut_ring(&pts, z, t);
            }
            out.retract();
        }
        // open vectors: cut as a back-and-forth so the tool doesn't fly back each pass
        for c in cx.contours.iter().filter(|c| !c.closed) {
            for (i, &z) in depths.iter().enumerate() {
                out.set_top(cx.top_of(&depths, i));
                if i % 2 == 0 {
                    out.cut_open(&c.pts, z);
                } else {
                    let rev: Vec<Pt> = c.pts.iter().rev().copied().collect();
                    out.cut_open(&rev, z);
                }
            }
            out.retract();
        }
        warning
    }
}

/// The rings ordered part by part: for each outermost ring, first the rings lying inside it,
/// deepest first (the hole of an "e" before its outer edge, an island in a hole before the hole),
/// then the ring itself, and only then the next part. Parts keep their order.
// WHY: in a through-cut the part comes loose with its outer edge; a hole cut after that cuts a
// part that can shift or be caught by the cutter (#141). Part by part, not all holes first: the
// cutter crosses the sheet once, and each part is done before the next begins (#142)
fn inside_first(rings: Vec<Ring>) -> Vec<Ring> {
    let around = |i: usize| -> Vec<usize> {
        let p = rings[i].pts[0];
        (0..rings.len()).filter(|&j| j != i && shape_edit::geometry::point_in_ring(p, &rings[j].pts)).collect()
    };
    let arounds: Vec<Vec<usize>> = (0..rings.len()).map(around).collect();
    // the part a ring belongs to: the outermost ring around it, or itself
    let part = |i: usize| arounds[i].iter().copied().find(|&j| arounds[j].is_empty()).unwrap_or(i);
    let mut order = Vec::with_capacity(rings.len());
    for top in (0..rings.len()).filter(|&i| arounds[i].is_empty()) {
        let mut inner: Vec<usize> = (0..rings.len()).filter(|&i| i != top && part(i) == top).collect();
        inner.sort_by(|&a, &b| arounds[b].len().cmp(&arounds[a].len()).then(a.cmp(&b)));
        order.extend(inner);
        order.push(top);
    }
    order.into_iter().map(|i| rings[i].clone()).collect()
}

#[cfg(test)]
mod tests {
    use crate::geom::Ring;
    use shape_edit::Guid;
    use crate::toolpath::{default_toolpath, Job, Side, Strategy};
    use crate::tools::ToolLibrary;
    use shape_edit::{Item, Rect};

    /// The cutting points of a profile round the given rectangles (centre, size), outside, 6 mm cutter.
    fn cut(rects: &[([f64; 2], f64)]) -> Vec<[f64; 3]> {
        let job = Job::default();
        let ids: Vec<Guid> = (1..=rects.len() as u64).map(Guid::from).collect();
        let mut tp = default_toolpath("profile", &ToolLibrary::load(), &job, ids.clone());
        tp.strategy = Strategy::Profile { side: Side::Outside, climb: true, tabs: false, tab_count: 0 };
        tp.tool.diameter = 6.0;
        let items: Vec<Item> = rects.iter().zip(&ids).map(|(&(c, size), &id)| Item::new(id, Rect::new(c, size, size))).collect();
        tp.compute(&job, &items);
        crate::toolpath::cutting_points(&tp.moves)
    }

    #[test]
    fn a_hole_is_cut_before_its_outer_edge() {
        // a square with a square hole: the hole's path lies within 13 mm of the centre, the outer one beyond 50 mm
        let pts = cut(&[([100.0, 100.0], 100.0), ([100.0, 100.0], 20.0)]);
        let near = |p: &[f64; 3]| (p[0] - 100.0).abs() < 15.0 && (p[1] - 100.0).abs() < 15.0;
        let first_outer = pts.iter().position(|p| !near(p)).expect("the outer edge is cut");
        let last_hole = pts.iter().rposition(near).expect("the hole is cut");
        assert!(last_hole < first_outer, "the hole is cut after the outer edge");
    }

    #[test]
    fn each_part_is_finished_before_the_next_one_starts() {
        // two letters side by side, each with a hole: hole 1, outline 1, hole 2, outline 2 (#142)
        let square = |cx: f64, half: f64, hole: bool| Ring { pts: vec![[cx - half, -half], [cx + half, -half], [cx + half, half], [cx - half, half]], hole };
        let rings = vec![square(0.0, 20.0, false), square(100.0, 20.0, false), square(0.0, 5.0, true), square(100.0, 5.0, true)];
        let order: Vec<(f64, f64)> = super::inside_first(rings).iter().map(|r| ((r.pts[0][0] + r.pts[1][0]) / 2.0, r.pts[1][0] - r.pts[0][0])).collect();
        assert_eq!(order, [(0.0, 10.0), (0.0, 40.0), (100.0, 10.0), (100.0, 40.0)]);
    }

    #[test]
    fn an_island_in_a_hole_comes_before_the_hole() {
        let rings = |pts: &[(f64, bool)]| pts.iter().map(|&(half, hole)| Ring { pts: vec![[-half, -half], [half, -half], [half, half], [-half, half]], hole }).collect::<Vec<_>>();
        let order = super::inside_first(rings(&[(50.0, false), (30.0, true), (10.0, false)]));
        let halves: Vec<f64> = order.iter().map(|r| r.pts[1][0]).collect();
        assert_eq!(halves, [10.0, 30.0, 50.0]);
    }

    #[test]
    fn shapes_side_by_side_keep_their_order() {
        let rings = (0..3).map(|k| Ring { pts: vec![[k as f64 * 20.0, 0.0], [k as f64 * 20.0 + 10.0, 0.0], [k as f64 * 20.0 + 10.0, 10.0], [k as f64 * 20.0, 10.0]], hole: false }).collect();
        let order: Vec<f64> = super::inside_first(rings).iter().map(|r| r.pts[0][0]).collect();
        assert_eq!(order, [0.0, 20.0, 40.0]);
    }

    #[test]
    fn tabs_that_do_not_fit_are_warned_about() {
        let job = Job::default();
        let warning = |size: f64| {
            let mut tp = default_toolpath("profile", &ToolLibrary::load(), &job, vec![Guid::from(1)]);
            tp.strategy = Strategy::Profile { side: Side::Outside, climb: true, tabs: true, tab_count: 4 };
            tp.tool.diameter = 6.0;
            tp.compute(&job, &[Item::new(Guid::from(1), Rect::new([100.0, 100.0], size, size))]);
            tp.problems.first().cloned()
        };
        assert!(warning(10.0).is_some(), "four tabs do not fit round 10 x 10");
        assert!(warning(150.0).is_none());
    }
}
