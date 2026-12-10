//! Pocket tool: clear the inside of a region. How it is cleared is its own file: concentric
//! offset rings (`pocket_offset`), a raster fill at a chosen angle (`pocket_raster`) or one
//! continuous spiral (`pocket_spiral`). This file holds what they share.
//!
//! The order of the work keeps the cutter's travel short, however many pieces the pocket has (a
//! word has one per letter; a textured font such as a chalk face has hundreds of specks): each
//! separate piece is cleared completely, every depth, before the cutter moves on to the nearest piece
//! not yet cleared. Within a piece the offset rings form a tree — where the area splits further in,
//! each branch is finished before the next one — so the cutter never hops between branches either.

use super::{pocket_offset, pocket_raster, pocket_spiral};
use crate::geom::{dist, Pt, Region, Ring};
use crate::toolpath::{ring_dir, Keep, stays_inside, CutContext, Links, Out, ToolpathKind};
use crate::tools::ToolKind;

/// How a pocket is cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clearing {
    /// Concentric rings, from the middle outwards, joined without lifting where they neighbour.
    Offset,
    /// Back-and-forth lines, then a round along the wall.
    Raster,
    /// One continuous spiral from the middle out to the wall: never a new start, each turn goes
    /// over into the next one smoothly.
    Spiral,
}

impl Clearing {
    /// From the strategy's stored switches (raster wins over spiral).
    pub fn of(raster: bool, spiral: bool) -> Clearing {
        if raster {
            Clearing::Raster
        } else if spiral {
            Clearing::Spiral
        } else {
            Clearing::Offset
        }
    }

    /// The stored switches for this way of clearing: (raster, spiral).
    pub fn switches(self) -> (bool, bool) {
        (self == Clearing::Raster, self == Clearing::Spiral)
    }
}

pub struct PocketTool {
    pub clearing: Clearing,
    pub climb: bool,
    /// Raster fill direction in degrees (0 = along X).
    pub raster_angle: f64,
}

/// What every way of clearing works from.
pub(super) struct Pocket {
    /// Where the cutter's centre may go: the pocket shrunk by the tool radius.
    pub inset: Region,
    /// The same a hair bigger, so a way along its very edge still counts as inside.
    reach: Region,
    pub step: f64,
    pub climb: bool,
    /// The longest way the cutter may feed over to the next pass without lifting.
    max_link: f64,
}

/// How far `reach` lies outside `inset` (mm): far below what a machine resolves.
const EDGE_TOLERANCE: f64 = 0.005;

impl Links for Pocket {
    /// The neighbouring pass, close by, and the way across stays where the cutter's centre may go.
    fn stay_down(&self, a: Pt, b: Pt) -> bool {
        dist(a, b) <= self.max_link && stays_inside(&self.reach, a, b)
    }

    /// The whole way stays where the cutter's centre may go: a piece is cleared every ring of a
    /// depth before the next depth, so the pass before cleared all of that ground.
    fn hop(&self, a: Pt, b: Pt) -> bool {
        self.reach.contains_segment(a, b)
    }
}

impl Pocket {
    /// Whether `p` lies where the cutter's centre may go.
    pub fn may_go(&self, p: Pt) -> bool {
        self.reach.contains(p)
    }

    /// The concentric passes as a tree: the inset's edge rings, then the area one stepover further in
    /// — and where that falls apart, one branch for each piece. Each area is shrunk from the one
    /// before, so it stays quick.
    pub fn offset_tree(&self) -> RingTree {
        let mut tree = RingTree { nodes: vec![], roots: vec![] };
        // (node, its area, how far in it lies): the areas still to shrink further
        let mut todo: Vec<(usize, Region, usize)> = vec![];
        for part in self.inset.parts() {
            let id = tree.add(&part);
            tree.roots.push(id);
            todo.push((id, part, 0));
        }
        while let Some((id, area, level)) = todo.pop() {
            if level >= MAX_LEVELS {
                continue;
            }
            for part in area.offset(-self.step).parts() {
                let child = tree.add(&part);
                tree.nodes[id].inner.push(child);
                todo.push((child, part, level + 1));
            }
        }
        tree
    }
}

/// The most rings deep a pocket is cleared (a safety cap: 2000 stepovers in).
const MAX_LEVELS: usize = 2000;

/// One connected area of a pocket at one offset: its edge (and island edges), and the areas one
/// stepover further in that it holds.
pub(super) struct RingNode {
    pub rings: Vec<Ring>,
    pub inner: Vec<usize>,
}

/// The offset rings of a pocket as a tree (see [`Pocket::offset_tree`]); `roots` are the outermost
/// areas.
pub(super) struct RingTree {
    pub nodes: Vec<RingNode>,
    pub roots: Vec<usize>,
}

impl RingTree {
    fn add(&mut self, area: &Region) -> usize {
        self.nodes.push(RingNode { rings: area.rings(), inner: vec![] });
        self.nodes.len() - 1
    }

    /// How far the cutter at `p` is from node `id`'s nearest edge point.
    fn distance(&self, id: usize, p: Pt) -> f64 {
        self.nodes[id].rings.iter().flat_map(|r| r.pts.iter()).map(|q| dist(*q, p)).fold(f64::MAX, f64::min)
    }

    /// Cut the areas `from` and everything inside them at depth `z`: each branch innermost first,
    /// out to its edge, then on to the nearest branch not yet cut — the cutter finishes one branch
    /// before it moves over to the next. Rings that neighbour the last one are joined without
    /// lifting.
    pub fn cut(&self, out: &mut Out, pocket: &Pocket, from: &[usize], z: f64) {
        // (area, the areas inside it not yet cut)
        let mut stack: Vec<(usize, Vec<usize>)> = vec![];
        let mut left: Vec<usize> = from.to_vec();
        loop {
            let pending = match stack.last_mut() {
                Some((_, pending)) => pending,
                None if left.is_empty() => break,
                None => &mut left,
            };
            if pending.is_empty() {
                // everything inside is cut: this area's own rings, nearest first
                let (id, _) = stack.pop().expect("an area with nothing left inside is on the stack");
                let mut rings: Vec<&Ring> = self.nodes[id].rings.iter().collect();
                while !rings.is_empty() {
                    let c = out.cur();
                    let k = nearest(rings.iter().map(|r| r.pts.as_slice()), [c[0], c[1]]);
                    out.cut_ring_linked(&ring_dir(rings.swap_remove(k), pocket.climb, Keep::Around), z, pocket);
                }
                continue;
            }
            let c = out.cur();
            let k = (0..pending.len()).min_by(|&a, &b| self.distance(pending[a], [c[0], c[1]]).total_cmp(&self.distance(pending[b], [c[0], c[1]]))).expect("not empty");
            let id = pending.swap_remove(k);
            stack.push((id, self.nodes[id].inner.clone()));
        }
    }
}

/// Which of the point lists `lists` has the point nearest to `p` (0 when there are none).
fn nearest<'a>(lists: impl Iterator<Item = &'a [Pt]>, p: Pt) -> usize {
    lists
        .map(|pts| pts.iter().map(|q| dist(*q, p)).fold(f64::MAX, f64::min))
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(i, _)| i)
}

impl ToolpathKind for PocketTool {
    fn label(&self) -> String {
        t!("Tasche")
    }

    fn cut(&self, out: &mut Out, cx: &CutContext) -> Option<String> {
        let region = Region::from_contours(cx.contours);
        let depths = cx.depths();
        if cx.tool.kind == ToolKind::VBit {
            return self.cut_with_v_bit(out, cx, &region, &depths);
        }
        let inset = region.offset(-cx.radius());
        let warning = (inset.is_empty() && !cx.contours.is_empty()).then(|| t!("Werkzeug zu groß für diese Tasche"));
        self.clear(out, cx, &inset, &depths, cx.tool.stepover);
        warning
    }
}

impl PocketTool {
    /// Clear `inset` (where the cutter's centre may go) at every depth of `depths`.
    /// `step` is the way between neighbouring passes.
    fn clear(&self, out: &mut Out, cx: &CutContext, inset: &Region, depths: &[f64], step: f64) {
        // each separate piece cleared completely, every depth, then on to the nearest one left
        // (piece, its outer edge — what "nearest" is measured to)
        let mut pieces: Vec<(Region, Vec<Pt>)> = inset
            .parts()
            .into_iter()
            .map(|p| {
                let edge = p.rings().into_iter().next().map_or(vec![], |r| r.pts);
                (p, edge)
            })
            .collect();
        while !pieces.is_empty() {
            let c = out.cur();
            let k = nearest(pieces.iter().map(|(_, edge)| edge.as_slice()), [c[0], c[1]]);
            let (inset, _) = pieces.swap_remove(k);
            let pocket = Pocket {
                reach: inset.offset(EDGE_TOLERANCE),
                inset,
                step: step.max(0.05),
                climb: self.climb,
                max_link: cx.tool.diameter.max(cx.tool.stepover),
            };
            match self.clearing {
                Clearing::Offset => pocket_offset::cut(out, cx, &pocket, depths),
                Clearing::Raster => pocket_raster::cut(out, cx, &pocket, depths, self.raster_angle),
                Clearing::Spiral => pocket_spiral::cut(out, cx, &pocket, depths),
            }
        }
    }

    /// WHY: a V-bit is only as wide as the cone at the depth it cuts, not its full diameter. Each
    /// pass keeps its centre that cone's half width (depth below the material top × tan of half the
    /// tip angle) away from the outline: the floor is flat at every pass, the walls come out
    /// sloped at the tip angle, and the rim is the outline. Insetting by the full radius instead
    /// left nothing of strokes narrower than the cutter. Where a stroke is too narrow for a flat
    /// floor at a depth, that pass leaves it — V-carving follows such strokes at their own depth.
    fn cut_with_v_bit(&self, out: &mut Out, cx: &CutContext, region: &Region, depths: &[f64]) -> Option<String> {
        let tan = (cx.tool.angle.max(10.0) / 2.0).to_radians().tan();
        let surface = -cx.start_depth;
        let mut cut_any = false;
        for i in 0..depths.len() {
            let z = depths[i];
            let reach = ((surface - z) * tan).min(cx.radius());
            let inset = region.offset(-reach);
            if inset.is_empty() {
                continue;
            }
            cut_any = true;
            // the stepover is the same share of the cone's width here as of the cutter's diameter:
            // passes the full stepover apart left strips standing between them
            let share = if cx.tool.diameter > 0.0 { cx.tool.stepover / cx.tool.diameter } else { 0.4 };
            let step = cx.tool.stepover.min(2.0 * reach * share);
            // one pass on its own: the material stands as high as the pass before left it
            let pass = CutContext { tool: cx.tool, start_depth: -cx.top_of(depths, i), cut_depth: -z, contours: cx.contours };
            self.clear(out, &pass, &inset, &[z], step);
        }
        (!cut_any && !cx.contours.is_empty()).then(|| t!("Werkzeug zu groß für diese Tasche"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::vcarve::tests::{cuts, vbit};
    use crate::toolpath::{default_toolpath, Job};
    use crate::tools::ToolLibrary;
    use shape_edit::{Guid, Item, Rect};

    #[test]
    fn a_v_bit_pocket_clears_a_stroke_narrower_than_the_cutter_with_sloped_walls() {
        // a 4 mm stroke, 1 mm deep, with a 12 mm 90° V-bit: at 1 mm the cone is 2 mm wide, so the
        // flat floor runs 1 mm in from each edge — the full radius (6 mm) left nothing at all
        let job = Job::default();
        let mut tp = default_toolpath("pocket", &ToolLibrary::load(), &job, vec![Guid::from(1)]);
        tp.tool = vbit();
        tp.start_depth = 0.0;
        tp.cut_depth = 1.0;
        tp.compute(&job, &[Item::new(Guid::from(1), Rect::new([50.0, 50.0], 40.0, 4.0))]);
        let c = cuts(&tp);
        assert!(!c.is_empty(), "the stroke is cut: {:?}", tp.problems);
        let floor: Vec<_> = c.iter().filter(|p| (p[2] + 1.0).abs() < 1e-6).collect();
        assert!(!floor.is_empty(), "down to the full depth");
        assert!(c.iter().all(|p| p[1] > 49.0 - 1e-3 && p[1] < 51.0 + 1e-3), "the cone never cuts past the outline");
        assert!(floor.iter().any(|p| (p[1] - 49.0).abs() < 1e-3) && floor.iter().any(|p| (p[1] - 51.0).abs() < 1e-3), "the floor reaches out to the walls");
    }

    #[test]
    fn a_v_bit_pocket_clears_a_wide_area_without_strips_between_the_passes() {
        // 20 mm square, 1 mm deep, a 12 mm V-bit with 40 % stepover (4.8 mm): the cone is only
        // 2 mm wide at 1 mm, so the passes must lie closer than that or strips stay standing
        let job = Job::default();
        let mut tp = default_toolpath("pocket", &ToolLibrary::load(), &job, vec![Guid::from(1)]);
        tp.tool = vbit();
        tp.tool.stepover = 4.8;
        tp.start_depth = 0.0;
        tp.cut_depth = 1.0;
        tp.compute(&job, &[Item::new(Guid::from(1), Rect::new([50.0, 50.0], 20.0, 20.0))]);
        let floor: Vec<_> = cuts(&tp).into_iter().filter(|p| (p[2] + 1.0).abs() < 1e-6).collect();
        // along the middle line x = 50 every y the cone reaches must be cut by some pass
        let mut ys: Vec<f64> = floor.iter().filter(|p| (p[0] - 50.0).abs() < 1.0).map(|p| p[1]).collect();
        ys.sort_by(f64::total_cmp);
        assert!(ys.len() > 2, "rings cross the middle: {ys:?}");
        assert!(ys.windows(2).all(|w| w[1] - w[0] < 2.0), "no strip wider than the cone between passes: {ys:?}");
    }
}
