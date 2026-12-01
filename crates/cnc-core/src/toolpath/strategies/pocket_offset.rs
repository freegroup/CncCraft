//! Pocket cleared by concentric offset rings, from the middle out to the wall. Between
//! neighbouring rings the cutter stays down and feeds straight over to the next one; it only
//! lifts (and ramps in again) where a ring is not next to the last one, and for a new depth. Where
//! the area splits further in, each branch is cleared out to its edge before the next one (see
//! [`super::pocket::RingTree`]).

use super::pocket::Pocket;
use crate::toolpath::{CutContext, Out};

pub(super) fn cut(out: &mut Out, cx: &CutContext, pocket: &Pocket, depths: &[f64]) {
    let tree = pocket.offset_tree();
    for (i, &z) in depths.iter().enumerate() {
        out.set_top(cx.top_of(depths, i));
        tree.cut(out, pocket, &tree.roots, z);
        out.retract();
    }
}
