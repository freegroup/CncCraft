//! V-carving on the line: the cutter runs right on every outline (closed or open), the groove centred
//! on the line — no area fill, no floor clearing.

use super::vcarve::Carve;
use crate::geom::Pt;
use crate::toolpath::{CutContext, Out};

pub(super) fn cut(carve: &Carve, out: &mut Out, cx: &CutContext) {
    for c in cx.contours.iter().filter(|c| c.pts.len() >= 2) {
        on_line(carve, out, &c.pts, c.closed);
    }
}

/// Follow a contour: the cutter runs right on it, pass after pass down to full depth, the
/// V-groove centred on the line. A closed contour is cut round (back to its first point); an
/// open one end to end, back and forth.
fn on_line(carve: &Carve, out: &mut Out, pts: &[Pt], closed: bool) {
    for (i, (pass, _)) in carve.passes().into_iter().enumerate() {
        let z = pass.top - pass.deepest;
        let mut ring: Vec<(Pt, f64)> = pts.iter().map(|&p| (p, z)).collect();
        if closed {
            ring.push((pts[0], z));
        } else if i % 2 == 1 {
            ring.reverse();
        }
        carve.cut_along(out, &ring);
    }
}

#[cfg(test)]
mod tests {
    use crate::toolpath::strategies::vcarve::tests::{carve_mode, cuts};
    use crate::toolpath::strategies::vcarve::VMode;
    use crate::toolpath::Toolpath;

    #[test]
    fn on_line_follows_the_outline_at_full_depth_instead_of_filling() {
        // a circle of radius 20: "fill" carves its area (the cutter stays well inside the rim);
        // "on the line" runs the cutter right on the rim at full depth
        let circle = shape_edit::Circle::new([50.0, 50.0], 20.0);
        let fill = carve_mode(circle.clone(), 4.0, 0.0, VMode::Fill);
        let line = carve_mode(circle, 4.0, 0.0, VMode::OnLine);
        let radius = |tp: &Toolpath| -> (f64, f64) {
            let rs: Vec<f64> = tp.moves.iter().filter(|m| !m.rapid).map(|m| ((m.to[0] - 50.0).powi(2) + (m.to[1] - 50.0).powi(2)).sqrt()).collect();
            (rs.iter().cloned().fold(f64::MAX, f64::min), rs.iter().cloned().fold(0.0, f64::max))
        };
        // on the line: every cut sits on the rim (r ≈ 20)
        let (lo, hi) = radius(&line);
        assert!(lo > 19.5 && hi < 20.5, "on-line cuts hug the rim: {lo}..{hi}");
        assert!(cuts(&line).iter().all(|p| [-2.0, -4.0].iter().any(|z| (p[2] - z).abs() < 1e-6)), "two passes of 2 mm");
        // fill: the cutter reaches the centre area (small radii appear)
        let (flo, _) = radius(&fill);
        assert!(flo < 10.0, "fill reaches inward, min radius {flo}");
    }
}
