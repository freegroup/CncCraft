//! Blend: a soft link from the end of an open line to another end (or a free point). Unlike
//! [`connect`](super::connect)'s straight line it is a Bezier curve that leaves the first end in
//! the direction the line runs there and arrives at the second the way that line goes on, so the
//! run has no kink. The lines it links become one spline with it; their own points stay corners.

use super::connect::End;
use crate::forms::{Shape, Spline, SplineNode};
use crate::geometry::dist;
use crate::Pt;

/// How far the curve's handles reach, as a share of the distance it bridges.
const ARM: f64 = 0.4;

/// The nodes of an open line that can be blended: a polyline (without rounded corners, which a
/// spline cannot keep) as corner nodes, or a spline as it is.
pub fn open_nodes(shape: &Shape) -> Option<Vec<SplineNode>> {
    match shape {
        Shape::Path(p) if !p.closed && p.points.len() >= 2 && p.corners.is_empty() => Some(p.points.iter().map(|q| SplineNode::corner(*q)).collect()),
        Shape::Spline(s) if !s.closed && s.nodes.len() >= 2 => Some(s.nodes.clone()),
        _ => None,
    }
}

/// Which end of an open, blendable `shape` lies at `p` (within `tol`).
pub fn end_at(shape: &Shape, p: Pt, tol: f64) -> Option<End> {
    let nodes = open_nodes(shape)?;
    if dist(nodes[0].pos, p) <= tol {
        Some(End::Start)
    } else if dist(nodes[nodes.len() - 1].pos, p) <= tol {
        Some(End::Finish)
    } else {
        None
    }
}

/// The nodes the other way round (handles swap sides).
fn reversed(nodes: &[SplineNode]) -> Vec<SplineNode> {
    nodes.iter().rev().map(|n| SplineNode { pos: n.pos, cp_in: n.cp_out, cp_out: n.cp_in, smooth: n.smooth }).collect()
}

/// The nodes turned so that `end` is their last one.
fn ending_at(nodes: &[SplineNode], end: End) -> Vec<SplineNode> {
    match end {
        End::Finish => nodes.to_vec(),
        End::Start => reversed(nodes),
    }
}

fn unit(v: Pt) -> Option<Pt> {
    let l = (v[0] * v[0] + v[1] * v[1]).sqrt();
    (l > 1e-12).then(|| [v[0] / l, v[1] / l])
}

/// The way the line runs out of its last node: along its incoming handle, or from the node
/// before where the handle sits on the point.
fn heading_out(nodes: &[SplineNode]) -> Option<Pt> {
    let last = nodes.last()?;
    let back = if dist(last.cp_in, last.pos) > 1e-9 { last.cp_in } else { nodes.get(nodes.len().checked_sub(2)?)?.pos };
    unit([last.pos[0] - back[0], last.pos[1] - back[1]])
}

/// Give the last node of `a` and the first of `b` (in the direction of travel) the handles of
/// the blend between them.
fn bend(a: &mut SplineNode, out: Pt, b: &mut SplineNode, into: Pt) {
    let arm = dist(a.pos, b.pos) * ARM;
    a.cp_out = [a.pos[0] + out[0] * arm, a.pos[1] + out[1] * arm];
    b.cp_in = [b.pos[0] - into[0] * arm, b.pos[1] - into[1] * arm];
}

/// `a` (ending at `a_end`) blended into `b` (starting at `b_end`): one open spline.
pub fn between(a: &[SplineNode], a_end: End, b: &[SplineNode], b_end: End) -> Option<Spline> {
    let mut first = ending_at(a, a_end);
    // `b` must start at the blended end: the end it is clicked at becomes its first node
    let mut second = reversed(&ending_at(b, b_end));
    let out = heading_out(&first)?;
    let into = heading_out(&reversed(&second)).map(|d| [-d[0], -d[1]])?;
    let last = first.len() - 1;
    bend(&mut first[last], out, &mut second[0], into);
    first.extend(second);
    Some(Spline::new(first, false))
}

/// `a` blended from `a_end` to the free point `to`; the curve arrives there straight on.
pub fn to_point(a: &[SplineNode], a_end: End, to: Pt) -> Option<Spline> {
    let mut nodes = ending_at(a, a_end);
    let out = heading_out(&nodes)?;
    let last = nodes.len() - 1;
    let mut tip = SplineNode::corner(to);
    let at = nodes[last].pos;
    let into = unit([to[0] - at[0] - out[0] * dist(at, to) * ARM, to[1] - at[1] - out[1] * dist(at, to) * ARM])?;
    bend(&mut nodes[last], out, &mut tip, into);
    nodes.push(tip);
    Some(Spline::new(nodes, false))
}

/// The two ends of `a` blended into each other: a closed spline.
pub fn closing(a: &[SplineNode]) -> Option<Spline> {
    if a.len() < 3 {
        return None;
    }
    let mut nodes = a.to_vec();
    let out = heading_out(&nodes)?;
    let into = heading_out(&reversed(&nodes)).map(|d| [-d[0], -d[1]])?;
    let n = nodes.len();
    let mut first = nodes[0];
    bend(&mut nodes[n - 1], out, &mut first, into);
    nodes[0] = first;
    Some(Spline::new(nodes, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::Path;

    fn line(a: Pt, b: Pt) -> Vec<SplineNode> {
        open_nodes(&Shape::Path(Path::new(vec![a, b], false))).unwrap()
    }

    #[test]
    fn two_lines_become_one_spline_that_leaves_and_arrives_without_a_kink() {
        // ⟶ at the bottom left, ⟶ at the top right, as in the icon
        let s = between(&line([0.0, 0.0], [10.0, 0.0]), End::Finish, &line([20.0, 10.0], [30.0, 10.0]), End::Start).unwrap();
        let pos: Vec<Pt> = s.nodes.iter().map(|n| n.pos).collect();
        assert_eq!(pos, vec![[0.0, 0.0], [10.0, 0.0], [20.0, 10.0], [30.0, 10.0]]);
        // leaves to the right, arrives going right
        assert!(s.nodes[1].cp_out[1].abs() < 1e-9 && s.nodes[1].cp_out[0] > 10.0);
        assert!(s.nodes[2].cp_in[1] == 10.0 && s.nodes[2].cp_in[0] < 20.0);
        // the straight pieces stay straight
        assert_eq!(s.nodes[0].cp_out, [0.0, 0.0]);
        assert_eq!(s.nodes[3].cp_in, [30.0, 10.0]);
    }

    #[test]
    fn the_ends_clicked_decide_which_way_the_lines_are_taken() {
        // the first line clicked at its start, the second at its end: both are turned round
        let s = between(&line([10.0, 0.0], [0.0, 0.0]), End::Start, &line([30.0, 10.0], [20.0, 10.0]), End::Finish).unwrap();
        let pos: Vec<Pt> = s.nodes.iter().map(|n| n.pos).collect();
        assert_eq!(pos, vec![[0.0, 0.0], [10.0, 0.0], [20.0, 10.0], [30.0, 10.0]]);
    }

    #[test]
    fn a_polyline_closes_round_its_ends() {
        let u = open_nodes(&Shape::Path(Path::new(vec![[0.0, 10.0], [0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], false))).unwrap();
        let s = closing(&u).unwrap();
        assert!(s.closed);
        // up out of the right leg, down into the left one
        assert!(s.nodes[3].cp_out[1] > 10.0 && s.nodes[0].cp_in[1] > 10.0);
    }

    #[test]
    fn a_rounded_polyline_is_not_blended() {
        let mut p = Path::new(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], false);
        p.set_corner(1, Some((crate::vector::CornerKind::Round, 2.0, None)));
        assert!(open_nodes(&Shape::Path(p)).is_none());
    }

    #[test]
    fn to_a_free_point_the_line_runs_on_smoothly() {
        let s = to_point(&line([0.0, 0.0], [10.0, 0.0]), End::Finish, [20.0, 10.0]).unwrap();
        assert_eq!(s.nodes.len(), 3);
        assert!(s.nodes[1].cp_out[1].abs() < 1e-9 && s.nodes[1].cp_out[0] > 10.0);
    }
}
