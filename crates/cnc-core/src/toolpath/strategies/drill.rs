//! Drill tool: at each hole the drill goes down in steps and comes right out of the hole after each
//! one, so the chips are carried out. Never in one go. The holes are what the shapes mean (see
//! [`holes_of_shape`]): the centre of each circle; two holes on
//! the same spot (a washer's two circles) are drilled once.
//!
//! The peck rules (see MECHANICS.md):
//! - the depth is split into n equal steps: n = max(1, round(depth / peck)), one more when the rest
//!   depth − n·peck is over 1 % of the peck; each step is depth / n (never longer than asked for by
//!   more than the rounding allows, and no short last step);
//! - every step is one plunge at plunge feed from where the drill is down to the step's depth;
//! - after every step but the last it goes straight up at rapid to the retract height above the
//!   material ("Retract above model"), which is never higher than safe Z;
//! - after the last step no extra lift: the hole's normal retract follows.

use crate::geom::{bounds_of, dist, Contour, Item, Pt};
use crate::toolpath::{CutContext, Out, ToolpathKind, RETRACT_GAP};
use shape_edit::Shape;

/// Two holes closer than this (mm) are one.
const SAME_HOLE: f64 = 0.01;

/// Where to drill a shape, and how many of its outlines have nowhere to drill: the centre of a
/// circle. Any other outline (a rectangle, a polygon, a line, a letter) has no place a hole
/// obviously belongs, so it is left out.
pub fn holes_of_shape(item: &Item) -> (Vec<Pt>, usize) {
    match &item.shape {
        Shape::Circle(c) => (vec![c.center], 0),
        _ => holes_of_contours(&item.outlines()),
    }
}

/// The holes of outlines known only by their points (a plugin's circle is traced): each circle's
/// centre; the count of the others.
pub fn holes_of_contours(contours: &[Contour]) -> (Vec<Pt>, usize) {
    let mut holes = vec![];
    let mut skipped = 0;
    for c in contours {
        match centre_of(c) {
            Some(p) => holes.push(p),
            None => skipped += 1,
        }
    }
    (holes, skipped)
}

/// The centre of an outline that is a circle (every point equally far from the middle, within
/// 2 %), none for any other.
fn centre_of(c: &Contour) -> Option<Pt> {
    if !c.closed || c.pts.len() < 8 {
        return None;
    }
    let (lo, hi) = bounds_of(std::slice::from_ref(c))?;
    let m = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let r = c.pts.iter().map(|p| dist(*p, m)).sum::<f64>() / c.pts.len() as f64;
    (r > SAME_HOLE && c.pts.iter().all(|p| (dist(*p, m) - r).abs() <= (0.02 * r).max(SAME_HOLE))).then_some(m)
}

/// A step longer than the peck by less than this share of it doesn't need another step (1 %).
const PECK_TOLERANCE: f64 = 0.01;
/// The least a drill goes down per stroke.
pub const MIN_PECK: f64 = 0.5;

/// The depths below `top` the drill steps to: `total` split into equal steps no longer than about `peck`.
pub fn peck_depths(top: f64, total: f64, peck: f64) -> Vec<f64> {
    if total <= 1e-9 {
        return vec![];
    }
    // WHY: a tiny peck makes millions of strokes and hangs the app (#5); the dialogs hold it there too
    let peck = peck.max(MIN_PECK);
    let mut n = ((total / peck + 0.5) as i64).max(1);
    if total - peck * n as f64 > peck * PECK_TOLERANCE {
        n += 1;
    }
    let step = total / n as f64;
    (1..=n).map(|i| top - step * i as f64).collect()
}

pub struct DrillTool;

impl ToolpathKind for DrillTool {
    fn label(&self) -> String {
        t!("Bohren")
    }

    fn cut(&self, out: &mut Out, cx: &CutContext) -> Option<String> {
        let top = -cx.start_depth;
        let steps = peck_depths(top, cx.cut_depth - cx.start_depth, cx.tool.stepdown);
        let retract_z = out.safe_z().min(RETRACT_GAP);
        let mut holes: Vec<Pt> = vec![];
        for p in cx.contours.iter().flat_map(|c| c.pts.iter().copied()) {
            if !holes.iter().any(|h| dist(*h, p) < SAME_HOLE) {
                holes.push(p);
            }
        }
        for p in holes {
            out.go_to([p[0], p[1], top]);
            for (i, &z) in steps.iter().enumerate() {
                out.feed([p[0], p[1], z]);
                if i + 1 < steps.len() {
                    out.rapid([p[0], p[1], retract_z]);
                }
            }
            out.retract();
        }
        None
    }
}
