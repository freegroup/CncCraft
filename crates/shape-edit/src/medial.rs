//! Centre lines of a filled area: its medial axis, the lines that run down the middle of every
//! stroke, each point with its distance to the nearest edge ("reach"). A V-bit run along them with
//! its depth set by the reach cuts the whole area to a clean V without ever cutting past an edge.
//!
//! Approximated from a fine constrained triangulation ([`Region::constrained_triangles`]): every
//! triangle stands for the centre of its circumcircle (the circle through its three corners, which
//! for densely sampled edges touches both walls of the stroke, so its centre lies on the axis), and
//! triangles that share an inner edge are linked. A triangle with two edges on the outline (an
//! "ear") runs on into its corner when that is a real corner of the outline. Side branches that
//! carve nothing the main line doesn't already (they stay inside the junction's circle) only come
//! from the sampling and are pruned. The reach of every point is measured exactly against the
//! outline, so a line slightly off the true axis is still safe: it only cuts less.

use crate::geometry::dist;
use crate::region::Region;
use crate::Pt;
use std::collections::{BTreeMap, HashMap};

/// A corner of the outline sharper than this (inner angle, degrees) gets a centre line running
/// into it, so a V-bit carves the corner out sharp; flatter ones are only the edge's sampling.
pub const CORNER_ANGLE: f64 = 150.0;
/// A side branch is pruned when every circle along it (centre on the branch, radius its reach)
/// stays inside the junction's circle grown by this share of its radius: it would carve nothing
/// new. A 90° corner reaches √2 × the junction's reach, a 120° one 1.15 ×, so both stay.
pub const PRUNE_SHARE: f64 = 0.08;

/// One centre line: its points and, for each, the distance to the nearest edge.
#[derive(Clone, Debug, PartialEq)]
pub struct CentreLine {
    pub pts: Vec<Pt>,
    pub reach: Vec<f64>,
    /// A line that comes back to its start (the middle of an "O").
    pub closed: bool,
}

/// The centre lines of `region`, sampled at least every `spacing`.
pub fn centre_lines(region: &Region, spacing: f64) -> Vec<CentreLine> {
    let spacing = spacing.max(1e-3);
    let edges: Vec<(Pt, Pt)> = region.rings().iter().flat_map(|r| (0..r.pts.len()).map(move |i| (r.pts[i], r.pts[(i + 1) % r.pts.len()]))).collect();
    let reach = |p: Pt| edges.iter().map(|&(a, b)| dist_to_segment(p, a, b)).fold(f64::MAX, f64::min);
    let mut graph = Graph::of(&region.constrained_triangles(spacing), &|p| region.contains(p));
    graph.prune(&reach);
    graph
        .chains()
        .into_iter()
        .filter_map(|(pts, closed)| {
            let pts = resample(&pts, closed, spacing);
            (pts.len() >= 2).then(|| CentreLine { reach: pts.iter().map(|&p| reach(p)).collect(), pts, closed })
        })
        .collect()
}

fn dist_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let dd = dx * dx + dy * dy;
    let t = if dd > 1e-18 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / dd).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, [a[0] + dx * t, a[1] + dy * t])
}

/// Points along a line no further apart than `step` (the line's own corners kept).
fn resample(pts: &[Pt], closed: bool, step: f64) -> Vec<Pt> {
    let mut out = vec![];
    let n = pts.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let k = (dist(a, b) / step).ceil().max(1.0) as usize;
        out.extend((0..k).map(|j| {
            let t = j as f64 / k as f64;
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
        }));
    }
    if !closed {
        out.extend(pts.last().copied());
    }
    out
}

/// The chordal axis as a graph: points and the links between them.
#[derive(Default)]
struct Graph {
    pts: Vec<Pt>,
    /// The neighbours of every point (removed links are taken out of both ends).
    links: Vec<Vec<usize>>,
    /// Points that are corners of the outline: a branch ending there is a real one, never pruned.
    corner: Vec<bool>,
}

impl Graph {
    fn of(triangles: &[[Pt; 3]], inside: &dyn Fn(Pt) -> bool) -> Self {
        // flat slivers along a straight edge carry no area and would fake corners
        let triangles: Vec<[Pt; 3]> = triangles.iter().filter(|t| ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])).abs() > 1e-9).copied().collect();
        // the triangulation's corners are shared exactly: number them by their bits
        let mut ids: HashMap<(u64, u64), usize> = HashMap::new();
        let mut verts: Vec<Pt> = vec![];
        let tris: Vec<[usize; 3]> = triangles
            .iter()
            .map(|t| {
                t.map(|p| {
                    *ids.entry((p[0].to_bits(), p[1].to_bits())).or_insert_with(|| {
                        verts.push(p);
                        verts.len() - 1
                    })
                })
            })
            .collect();
        let key = |a: usize, b: usize| (a.min(b), a.max(b));
        // in a fixed order: the links are read from it, and a hash map's order differs from run to run,
        // which gave the same letters other toolpaths every time
        let mut uses: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (ti, t) in tris.iter().enumerate() {
            for k in 0..3 {
                uses.entry(key(t[k], t[(k + 1) % 3])).or_default().push(ti);
            }
        }
        let mut g = Graph::default();
        // one point per triangle: its circumcentre, or its centroid where that falls outside
        for t in &triangles {
            let c = circumcentre(t).filter(|c| inside(*c)).unwrap_or_else(|| [0, 1].map(|d| (t[0][d] + t[1][d] + t[2][d]) / 3.0));
            g.pts.push(c);
            g.links.push(vec![]);
            g.corner.push(false);
        }
        for list in uses.values() {
            if let [a, b] = list[..] {
                g.link(a, b);
            }
        }
        // ears run on into their corner when it is a real one
        for (ti, t) in tris.iter().enumerate() {
            for k in 0..3 {
                let (prev, apex, next) = (t[(k + 2) % 3], t[k], t[(k + 1) % 3]);
                let outline = |a: usize, b: usize| uses[&key(a, b)].len() == 1;
                if outline(prev, apex) && outline(apex, next) && !outline(prev, next) && inner_angle(verts[apex], verts[prev], verts[next]) < CORNER_ANGLE {
                    g.pts.push(verts[apex]);
                    g.links.push(vec![]);
                    g.corner.push(true);
                    let v = g.pts.len() - 1;
                    g.link(ti, v);
                }
            }
        }
        g
    }

    fn link(&mut self, a: usize, b: usize) {
        if a != b && !self.links[a].contains(&b) {
            self.links[a].push(b);
            self.links[b].push(a);
        }
    }

    fn unlink(&mut self, a: usize, b: usize) {
        self.links[a].retain(|&n| n != b);
        self.links[b].retain(|&n| n != a);
    }

    /// Take off the twigs: side branches that end in no corner and are shorter than
    /// [`PRUNE_SHARE`] × the reach where they join. Repeated until none is left, since taking one
    /// off can turn a junction into a plain point of a longer branch.
    fn prune(&mut self, reach: &dyn Fn(Pt) -> f64) {
        loop {
            let mut cut = false;
            for leaf in 0..self.pts.len() {
                if self.links[leaf].len() != 1 || self.corner[leaf] {
                    continue;
                }
                // walk to the junction
                let mut path = vec![leaf];
                let (mut prev, mut cur) = (leaf, self.links[leaf][0]);
                while self.links[cur].len() == 2 {
                    path.push(cur);
                    let next = if self.links[cur][0] == prev { self.links[cur][1] } else { self.links[cur][0] };
                    (prev, cur) = (cur, next);
                }
                if self.links[cur].len() < 3 {
                    continue;
                }
                let (j, rj) = (self.pts[cur], reach(self.pts[cur]));
                if path.iter().any(|&n| dist(self.pts[n], j) + reach(self.pts[n]) > rj * (1.0 + PRUNE_SHARE)) {
                    continue;
                }
                path.push(cur);
                for w in path.windows(2) {
                    self.unlink(w[0], w[1]);
                }
                cut = true;
            }
            if !cut {
                return;
            }
        }
    }

    /// The graph cut into lines between its ends and junctions; loops with no junction come as
    /// closed lines.
    fn chains(&self) -> Vec<(Vec<Pt>, bool)> {
        let mut used: std::collections::HashSet<(usize, usize)> = Default::default();
        let key = |a: usize, b: usize| (a.min(b), a.max(b));
        let mut out = vec![];
        let walk = |start: usize, first: usize, used: &mut std::collections::HashSet<(usize, usize)>| {
            let mut line = vec![self.pts[start]];
            let (mut prev, mut cur) = (start, first);
            used.insert(key(prev, cur));
            loop {
                line.push(self.pts[cur]);
                if self.links[cur].len() != 2 || cur == start {
                    break;
                }
                let next = if self.links[cur][0] == prev { self.links[cur][1] } else { self.links[cur][0] };
                if !used.insert(key(cur, next)) {
                    break;
                }
                (prev, cur) = (cur, next);
            }
            line
        };
        for n in 0..self.pts.len() {
            if self.links[n].len() == 2 || self.links[n].is_empty() {
                continue;
            }
            for &m in &self.links[n] {
                if !used.contains(&key(n, m)) {
                    out.push((walk(n, m, &mut used), false));
                }
            }
        }
        // what is left is loops of plain points
        for n in 0..self.pts.len() {
            if self.links[n].len() == 2 && !used.contains(&key(n, self.links[n][0])) {
                let mut line = walk(n, self.links[n][0], &mut used);
                if line.len() > 1 && line.first() == line.last() {
                    line.pop();
                }
                out.push((line, true));
            }
        }
        out
    }
}

/// The centre of the circle through a triangle's corners (none for a flat triangle).
fn circumcentre(t: &[Pt; 3]) -> Option<Pt> {
    let ([ax, ay], [bx, by], [cx, cy]) = (t[0], t[1], t[2]);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-12 {
        return None;
    }
    let (a2, b2, c2) = (ax * ax + ay * ay, bx * bx + by * by, cx * cx + cy * cy);
    Some([(a2 * (by - cy) + b2 * (cy - ay) + c2 * (ay - by)) / d, (a2 * (cx - bx) + b2 * (ax - cx) + c2 * (bx - ax)) / d])
}

/// The angle at `apex` between the lines to `a` and `b`, in degrees.
fn inner_angle(apex: Pt, a: Pt, b: Pt) -> f64 {
    let (u, v) = ([a[0] - apex[0], a[1] - apex[1]], [b[0] - apex[0], b[1] - apex[1]]);
    let l = (u[0].hypot(u[1]) * v[0].hypot(v[1])).max(1e-18);
    ((u[0] * v[0] + u[1] * v[1]) / l).clamp(-1.0, 1.0).acos().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::{Circle, Rect, Shape};

    fn region(shape: Shape) -> Region {
        Region::of(&shape)
    }

    #[test]
    fn the_same_region_always_gives_the_same_lines() {
        let region = Region::of(&crate::Text::new([100.0, 50.0], "Craft 8", 40.0).into());
        let lines = || centre_lines(&region, 0.25).into_iter().map(|l| (l.pts, l.reach, l.closed)).collect::<Vec<_>>();
        let first = lines();
        for _ in 0..5 {
            assert!(lines() == first);
        }
    }

    #[test]
    fn a_long_bar_has_one_centre_line_down_its_middle_and_runs_into_its_corners() {
        // 40 × 6: the middle line at y = 3 with reach 3, plus a branch into each of the four corners
        let lines = centre_lines(&region(Rect::new([20.0, 3.0], 40.0, 6.0).into()), 0.2);
        let middle: Vec<&Pt> = lines.iter().flat_map(|l| l.pts.iter()).filter(|p| p[0] > 6.0 && p[0] < 34.0).collect();
        assert!(!middle.is_empty());
        assert!(middle.iter().all(|p| (p[1] - 3.0).abs() < 0.15), "the middle runs down the middle");
        let deepest = lines.iter().flat_map(|l| l.reach.iter()).fold(0.0_f64, |a, &b| a.max(b));
        assert!((deepest - 3.0).abs() < 0.05, "reach {deepest}");
        for corner in [[0.0, 0.0], [40.0, 0.0], [40.0, 6.0], [0.0, 6.0]] {
            assert!(lines.iter().flat_map(|l| l.pts.iter()).any(|p| dist(*p, corner) < 0.05), "into {corner:?}");
        }
    }

    #[test]
    fn a_ring_has_a_closed_centre_line_halfway_between_its_edges() {
        let ring = region(Circle::new([0.0, 0.0], 10.0).into()).difference(&region(Circle::new([0.0, 0.0], 6.0).into()));
        let lines = centre_lines(&ring, 0.2);
        assert!(lines.iter().any(|l| l.closed));
        for l in &lines {
            for (p, r) in l.pts.iter().zip(&l.reach) {
                let d = p[0].hypot(p[1]);
                assert!((d - 8.0).abs() < 0.3, "at {d}");
                assert!((r - 2.0).abs() < 0.3, "reach {r}");
            }
        }
    }

    #[test]
    fn every_point_lies_inside_and_its_reach_is_its_distance_to_the_edge() {
        let shape: Shape = crate::forms::Text::new([0.0, 0.0], "Te", 30.0).into();
        let area = Region::of(&shape);
        let lines = centre_lines(&area, 0.25);
        assert!(lines.len() >= 2);
        for l in &lines {
            for (p, r) in l.pts.iter().zip(&l.reach) {
                assert!(*r >= 0.0 && *r < 6.0, "reach {r}");
                assert!(*r < 1e-6 || area.contains(*p), "{p:?} outside");
            }
        }
    }
}
