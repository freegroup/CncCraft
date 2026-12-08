//! Zusammenfügen (join): weld the loose ends of several open vectors into one shape. Unlike
//! [`connect`](crate::vector::connect), which draws a new line between two chosen points, join looks
//! at which endpoints already sit close enough together — within a distance the user gives — to act
//! as one, and merges each such cluster to a single point in the middle of it. Pieces that then share
//! a point are chained into one path; if the chain's own two ends meet, it closes into a loop (so the
//! area can be pocketed). An arc among the pieces comes in already sampled to a polyline at a good
//! resolution (every shape offers its outline through [`Form::contours`](crate::forms)), so a mixed
//! run of lines and arcs welds into one clean polyline. Plain geometry, no UI.

use crate::geometry::{dist, Contour};
use crate::{Compound, Path, Pt, Shape};

/// Weld the endpoints of the `contours` that lie within `tol` of each other, then chain the pieces
/// into as few paths as possible. Returns one [`Shape`]: a single [`Path`] when everything joins into
/// one run, a [`Compound`] when it falls into several. A single piece whose own two ends lie within
/// `tol` closes. `None` when there is nothing to join: no end met another one. Already-closed
/// contours are kept as their own closed paths.
pub fn join(contours: &[Contour], tol: f64) -> Option<Shape> {
    // closed contours pass straight through as closed paths; open ones are the pieces we weld
    let mut closed_paths: Vec<Path> = Vec::new();
    let mut pieces: Vec<Vec<Pt>> = Vec::new();
    for c in contours {
        if c.pts.len() < 2 {
            continue;
        }
        if c.closed {
            closed_paths.push(Path::new(c.pts.clone(), true));
        } else {
            pieces.push(c.pts.clone());
        }
    }
    if pieces.is_empty() {
        return None;
    }
    let count = pieces.len();

    // weld the endpoints: cluster the two ends of every piece that fall within `tol`, then move each
    // end to the middle of its cluster so shared ends become exactly one point.
    weld_ends(&mut pieces, tol);

    // chain pieces that now share an endpoint into longer runs
    let mut paths: Vec<Path> = chain(pieces, tol);
    // WHY: with nothing welded or closed the result would only be the pieces again (an arc made a
    // polyline); the shapes are better left as they are
    if paths.len() == count && paths.iter().all(|p| !p.closed) {
        return None;
    }
    paths.append(&mut closed_paths);
    match paths.len() {
        0 => None,
        1 => Some(Shape::Path(paths.remove(0))),
        _ => Some(Shape::Compound(Compound::new(paths))),
    }
}

/// Move every piece's two endpoints that cluster within `tol` to the centre of their cluster, so
/// loose ends that were merely near each other become a single shared point.
fn weld_ends(pieces: &mut [Vec<Pt>], tol: f64) {
    // gather the endpoints as (piece, which-end)
    let ends: Vec<(usize, bool)> = (0..pieces.len()).flat_map(|i| [(i, false), (i, true)]).collect();
    let at = |pieces: &[Vec<Pt>], (i, last): (usize, bool)| -> Pt {
        let p = &pieces[i];
        if last { p[p.len() - 1] } else { p[0] }
    };
    // union-find style clustering by proximity
    let n = ends.len();
    let mut cluster: Vec<usize> = (0..n).collect();
    fn root(cluster: &mut [usize], mut i: usize) -> usize {
        while cluster[i] != i {
            cluster[i] = cluster[cluster[i]];
            i = cluster[i];
        }
        i
    }
    for a in 0..n {
        for b in (a + 1)..n {
            if ends[a].0 == ends[b].0 {
                continue; // the two ends of one and the same piece never weld together here
            }
            if dist(at(pieces, ends[a]), at(pieces, ends[b])) <= tol {
                let (ra, rb) = (root(&mut cluster, a), root(&mut cluster, b));
                cluster[ra] = rb;
            }
        }
    }
    // the centre of each cluster, then move every clustered end there
    let mut sum: std::collections::HashMap<usize, (Pt, usize)> = std::collections::HashMap::new();
    for e in 0..n {
        let r = root(&mut cluster, e);
        let p = at(pieces, ends[e]);
        let s = sum.entry(r).or_insert(([0.0, 0.0], 0));
        s.0[0] += p[0];
        s.0[1] += p[1];
        s.1 += 1;
    }
    for e in 0..n {
        let r = root(&mut cluster, e);
        let (s, k) = sum[&r];
        if k < 2 {
            continue; // a lone end is not welded to anything
        }
        let mid = [s[0] / k as f64, s[1] / k as f64];
        let (i, last) = ends[e];
        let p = &mut pieces[i];
        if last {
            let n = p.len();
            p[n - 1] = mid;
        } else {
            p[0] = mid;
        }
    }
}

/// Chain the pieces that share an endpoint (exactly, after welding — within `tol` as a guard) into
/// as few paths as possible; a run whose two free ends meet becomes a closed path.
fn chain(mut pieces: Vec<Vec<Pt>>, tol: f64) -> Vec<Path> {
    let same = |a: Pt, b: Pt| dist(a, b) <= tol.max(1e-9);
    let mut out: Vec<Path> = Vec::new();
    while let Some(first) = pieces.pop() {
        let mut run = first;
        // keep extending both ends of the run with any remaining piece that touches it
        let mut grew = true;
        while grew {
            grew = false;
            let mut i = 0;
            while i < pieces.len() {
                let p = &pieces[i];
                let (rs, re) = (run[0], run[run.len() - 1]);
                let (ps, pe) = (p[0], p[p.len() - 1]);
                if same(re, ps) {
                    run.extend_from_slice(&p[1..]);
                } else if same(re, pe) {
                    run.extend(p.iter().rev().skip(1).copied());
                } else if same(rs, pe) {
                    let mut new = p.clone();
                    new.extend_from_slice(&run[1..]);
                    run = new;
                } else if same(rs, ps) {
                    let mut new: Vec<Pt> = p.iter().rev().copied().collect();
                    new.extend_from_slice(&run[1..]);
                    run = new;
                } else {
                    i += 1;
                    continue;
                }
                pieces.remove(i);
                grew = true;
                i = 0;
            }
        }
        // if the run's two ends meet, close it: they become one point in their middle (the same
        // one after welding; a single piece's own ends are not welded, see `weld_ends`)
        let closed = run.len() > 2 && same(run[0], run[run.len() - 1]);
        if closed {
            let last = run.pop().unwrap_or(run[0]);
            run[0] = [(run[0][0] + last[0]) / 2.0, (run[0][1] + last[1]) / 2.0];
        }
        out.push(Path::new(run, closed));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_lines_with_near_ends_weld_into_one_open_path() {
        // two separate lines whose inner ends are 0.3 mm apart: with a 0.5 mm tolerance they weld to
        // the midpoint and the two become one open polyline
        let a = Contour::open(vec![[0.0, 0.0], [10.0, 0.0]]);
        let b = Contour::open(vec![[10.3, 0.0], [20.0, 0.0]]);
        let shape = join(&[a, b], 0.5).expect("they join");
        let Shape::Path(p) = shape else { panic!("one open path") };
        assert!(!p.closed, "an open run, not closed");
        // the two welded ends became ONE shared point, so the run is [0,0] [10.15,0] [20,0]
        assert_eq!(p.points.len(), 3, "the welded end is a single shared point");
        assert!((p.points[1][0] - 10.15).abs() < 1e-9, "welded to the middle: {:?}", p.points);
    }

    #[test]
    fn a_loop_of_pieces_closes_into_one_path() {
        // three pieces whose ends meet round a triangle (within tolerance) → one closed path
        let a = Contour::open(vec![[0.0, 0.0], [10.0, 0.0]]);
        let b = Contour::open(vec![[10.0, 0.0], [5.0, 8.0]]);
        let c = Contour::open(vec![[5.0, 8.0], [0.02, 0.0]]); // last end 0.02 from the first start
        let shape = join(&[a, b, c], 0.1).expect("they join");
        let Shape::Path(p) = shape else { panic!("one path") };
        assert!(p.closed, "the loop closes");
        assert_eq!(p.points.len(), 3, "a closed triangle of three distinct points");
    }

    #[test]
    fn ends_too_far_apart_leave_nothing_to_join() {
        // the inner ends are 2 mm apart but the tolerance is 0.5 mm → nothing to do, the shapes stay
        let a = Contour::open(vec![[0.0, 0.0], [10.0, 0.0]]);
        let b = Contour::open(vec![[12.0, 0.0], [20.0, 0.0]]);
        assert!(join(&[a, b], 0.5).is_none(), "nothing welded, nothing to replace");
    }

    #[test]
    fn a_single_nearly_closed_path_closes_in_the_middle_of_its_gap() {
        // one polyline round a square whose ends are 0.05 mm apart (#53): it closes, so it can be pocketed
        let square = Contour::open(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.05]]);
        let Some(Shape::Path(p)) = join(&[square], 0.1) else { panic!("one closed path") };
        assert!(p.closed, "the gap is closed");
        assert_eq!(p.points.len(), 4, "the two ends became one point");
        assert!((p.points[0][1] - 0.025).abs() < 1e-9, "welded to the middle of the gap: {:?}", p.points);
    }

    #[test]
    fn a_single_path_with_a_wide_gap_or_a_short_line_is_left_alone() {
        let open = Contour::open(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 2.0]]);
        assert!(join(&[open], 0.1).is_none(), "the gap is wider than the distance");
        let line = Contour::open(vec![[0.0, 0.0], [0.05, 0.0]]);
        assert!(join(&[line], 0.1).is_none(), "a line has no area to close round");
    }

    #[test]
    fn an_arc_sampled_to_points_welds_like_any_other_piece() {
        // an arc already sampled to a polyline (as contours() gives it) joins a line at its end
        let arc = Contour::open(vec![[0.0, 10.0], [7.07, 7.07], [10.0, 0.0]]);
        let line = Contour::open(vec![[10.05, 0.0], [20.0, 0.0]]);
        let shape = join(&[arc, line], 0.1).expect("they join");
        let Shape::Path(p) = shape else { panic!("one path") };
        assert!(!p.closed);
        assert_eq!(p.points.len(), 4, "arc points plus the line, welded at the shared end");
    }
}
