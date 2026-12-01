//! The icon `Icon::ClearRaster`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // Parallel horizontal lines with turn-arounds (top-down raster pattern)
    let s = Stroke::new(pen.w(1.0), pen.k.line);
    let dim = Stroke::new(pen.w(0.7), pen.k.line.gamma_multiply(0.45));
    // outer boundary
    pen.p.add(Shape::closed_line(vec![
        pen.at(-11.0, -9.0), pen.at(11.0, -9.0),
        pen.at(11.0, 9.0), pen.at(-11.0, 9.0),
    ], s));
    // horizontal raster lines
    let lines = 5;
    let top = -7.0_f32;
    let bot = 7.0_f32;
    let step = (bot - top) / (lines - 1) as f32;
    for i in 0..lines {
        let y = top + i as f32 * step;
        pen.p.line_segment([pen.at(-9.0, y), pen.at(9.0, y)], dim);
    }
    // small U-turns connecting alternating ends
    for i in 0..lines - 1 {
        let y0 = top + i as f32 * step;
        let y1 = y0 + step;
        let x = if i % 2 == 0 { 9.0 } else { -9.0 };
        let arc: Vec<Pos2> = (0..6).map(|j| {
            let a = if x > 0.0 { -FRAC_PI_2 + j as f32 / 5.0 * PI } else { FRAC_PI_2 - j as f32 / 5.0 * PI };
            pen.at(x + a.cos() * step / 2.0, (y0 + y1) / 2.0 + a.sin() * step / 2.0)
        }).collect();
        pen.p.add(Shape::line(arc, dim));
    }
}
