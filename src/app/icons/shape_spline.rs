//! The icon of the drawing tool `DrawTool::Spline`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    let curve: Vec<(f32, f32)> = (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            let u = 1.0 - t;
            let (u2, t2) = (u * u, t * t);
            let (u3, t3) = (u2 * u, t2 * t);
            let x = u3 * (-10.0) + 3.0 * u2 * t * (-6.0) + 3.0 * u * t2 * 6.0 + t3 * 10.0;
            let y = u3 * (-8.0) + 3.0 * u2 * t * 9.0 + 3.0 * u * t2 * (-9.0) + t3 * 8.0;
            (x, y)
        })
        .collect();
    pen.line(&curve);
    pen.dot(-10.0, -8.0);
    pen.dot(10.0, 8.0);
}
