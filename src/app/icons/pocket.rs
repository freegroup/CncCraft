//! The icon `Icon::Pocket`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let w = pen.wood();
    let slab = pen.slab();
    let pit: Vec<Pos2> = [(-0.62, -0.62), (0.62, -0.62), (0.62, 0.62), (-0.62, 0.62)].iter().map(|&(u, v)| slab.p(u, v)).collect();
    fill_gradient(pen.p, &pit, w.pit.0, w.pit.1);
    // the walls: dark on the far sides, a light lip on the near ones
    let line = |a: (f32, f32), b: (f32, f32), wd: f32, c: Color32| pen.p.line_segment([slab.p(a.0, a.1), slab.p(b.0, b.1)], Stroke::new(pen.w(wd), c));
    line((-0.62, -0.62), (0.62, -0.62), 2.0, w.groove);
    line((-0.62, -0.62), (-0.62, 0.62), 2.0, w.groove);
    line((0.62, -0.62), (0.62, 0.62), 1.2, w.lip);
    line((-0.62, 0.62), (0.62, 0.62), 1.2, w.lip);
}
