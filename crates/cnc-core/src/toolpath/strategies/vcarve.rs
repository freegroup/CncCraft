//! V-carve tool. With a V-bit the depth at a point is its distance from the nearest edge divided by
//! tan(half the tip angle): the cone then just touches the edge, so the groove's rim is the outline.
//!
//! It works in one of two ways, each in a file of its own: filling an area (`vcarve_fill`) or running
//! on the line (`vcarve_on_line`). This file holds what they share. Like every cutter it goes down in
//! passes no deeper than its stepdown, until the depth is reached.

use super::{vcarve_fill, vcarve_on_line};
use crate::geom::{dist, Pt};
use crate::toolpath::{pass_depths, CutContext, Out, ToolpathKind};
use serde::{Deserialize, Serialize};

pub struct VCarveTool {
    /// Flat-depth limit: the deepest the V may go before the floor is cleared flat (0 = no limit,
    /// only the cutter and the toolpath's depth limit it).
    pub max_depth: f64,
    /// Whether the cutter fills a shape's area or just follows its outline (see [`VMode`]).
    pub mode: VMode,
}

/// How a V-carve treats a closed shape.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum VMode {
    /// Fill the area: run the centre lines of every stroke, deepen by the distance to the edge, and
    /// clear the floor flat where it is wider than the cutter reaches. For lettering and signs.
    #[default]
    Fill,
    /// Follow the outline: the cutter runs right on the line (centre of the groove on the outline),
    /// pass after pass down to full depth, like engraving a contour — for cutting a circle or a
    /// shape's edge, not its area.
    OnLine,
}

impl ToolpathKind for VCarveTool {
    fn label(&self) -> String {
        t!("V-Carving")
    }

    fn cut(&self, out: &mut Out, cx: &CutContext) -> Option<String> {
        let carve = Carve::of(self, cx);
        out.set_top(carve.top);
        match self.mode {
            VMode::OnLine => vcarve_on_line::cut(&carve, out, cx),
            VMode::Fill => vcarve_fill::cut(&carve, out, cx),
        }
        out.retract();
        None
    }
}

/// How deep the cutter goes for a given distance to the edge.
#[derive(Clone, Copy)]
pub(super) struct Carve<'a> {
    /// tan(half the tip angle): horizontal reach per mm of depth.
    pub(super) tan: f64,
    /// The material's top here (the start depth).
    pub(super) top: f64,
    /// The deepest the V goes, below `top`.
    pub(super) deepest: f64,
    pub(super) tool: &'a crate::tools::Tool,
}

impl<'a> Carve<'a> {
    fn of(tool: &VCarveTool, cx: &CutContext<'a>) -> Self {
        let tan = (cx.tool.angle.max(10.0) / 2.0).to_radians().tan();
        let top = -cx.start_depth;
        // the cone is only as deep as the cutter is wide; the toolpath's depth and the flat-depth
        // limit stop it sooner
        let mut deepest = cx.radius() / tan;
        deepest = deepest.min((cx.cut_depth - cx.start_depth).max(0.01));
        if tool.max_depth > 0.0 {
            deepest = deepest.min(tool.max_depth);
        }
        Carve { tan, top, deepest, tool: cx.tool }
    }

    /// The passes down to `deepest`, each no deeper than the stepdown: the carve limited to the
    /// pass's depth, and the depth the passes before it reached.
    pub(super) fn passes(&self) -> Vec<(Carve<'a>, f64)> {
        let mut done = 0.0;
        pass_depths(0.0, self.deepest, self.tool.stepdown)
            .into_iter()
            .map(|z| {
                let pass = (Carve { deepest: -z, ..*self }, done);
                done = -z;
                pass
            })
            .collect()
    }

    /// The cutter's height where the nearest edge is `reach` away.
    pub(super) fn z(&self, reach: f64) -> f64 {
        self.top - (reach / self.tan).min(self.deepest)
    }

    /// Come down at the first point and feed through the rest, each at its own depth.
    pub(super) fn cut_along(&self, out: &mut Out, pts: &[(Pt, f64)]) {
        let Some(&(p, z)) = pts.first() else { return };
        let cur = out.cur();
        // the next line starts where the last one ended (a junction): go on without lifting
        if !(dist([cur[0], cur[1]], p) < 1e-6 && cur[2] <= self.top + 1e-6) {
            out.go_to([p[0], p[1], z]);
        } else if (cur[2] - z).abs() > 1e-9 {
            // the next pass starts here: down to its depth first, not sloping along the line
            out.feed([p[0], p[1], z]);
        }
        for &(p, z) in &pts[1..] {
            out.feed([p[0], p[1], z]);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use shape_edit::Guid;
    use super::VMode;
    use crate::tools::{Tool, ToolKind, ToolLibrary};
    use crate::toolpath::{default_toolpath, Job, Strategy, Toolpath};
    use shape_edit::Item;

    pub(in crate::toolpath::strategies) fn vbit() -> Tool {
        Tool { name: "V".into(), kind: ToolKind::VBit, diameter: 12.0, angle: 90.0, feed: 1000.0, plunge: 300.0, rpm: 13000, stepdown: 2.0, stepover: 0.5 }
    }

    pub(in crate::toolpath::strategies) fn carve(shape: impl Into<shape_edit::Shape>, depth: f64, flat: f64) -> Toolpath {
        carve_mode(shape, depth, flat, VMode::Fill)
    }

    pub(in crate::toolpath::strategies) fn carve_mode(shape: impl Into<shape_edit::Shape>, depth: f64, flat: f64, mode: VMode) -> Toolpath {
        let job = Job::default();
        let mut tp = default_toolpath("vcarve", &ToolLibrary::load(), &job, vec![Guid::from(1)]);
        tp.strategy = Strategy::VCarve { max_depth: flat, mode };
        tp.tool = vbit();
        tp.start_depth = 0.0;
        tp.cut_depth = depth;
        tp.compute(&job, &[Item::new(Guid::from(1), shape)]);
        tp
    }

    pub(in crate::toolpath::strategies) fn cuts(tp: &Toolpath) -> Vec<[f64; 3]> {
        tp.moves.iter().filter(|m| !m.rapid).map(|m| m.to).collect()
    }

    #[test]
    fn both_modes_go_down_in_passes_of_the_stepdown() {
        // 5 mm with a 2 mm stepdown: three equal passes
        let levels = [-5.0 / 3.0, -10.0 / 3.0, -5.0];
        let circle = shape_edit::Circle::new([50.0, 50.0], 20.0);
        for mode in [VMode::OnLine, VMode::Fill] {
            let tp = carve_mode(circle.clone(), 5.0, 0.0, mode);
            let c = cuts(&tp);
            let first = |z: f64| c.iter().position(|p| p[2] < z + 1e-6).unwrap_or_else(|| panic!("{mode:?}: never down to {z}"));
            assert!(first(levels[0]) < first(levels[1]) && first(levels[1]) < first(levels[2]), "{mode:?}: level after level");
            assert!(c.iter().all(|p| p[2] >= -5.0 - 1e-9), "{mode:?}");
            // before a level is reached, the one above it was cut
            let (a, b) = (first(levels[0]), first(levels[1]));
            assert!(c[a..b].iter().filter(|p| (p[2] - levels[0]).abs() < 1e-6).count() > 20, "{mode:?}: the first pass goes all round");
        }
        // on the line every pass runs round completely, without sloping into the next one
        let c = cuts(&carve_mode(circle, 5.0, 0.0, VMode::OnLine));
        assert!(c.iter().all(|p| levels.iter().any(|z| (p[2] - z).abs() < 1e-6)));
    }
}
