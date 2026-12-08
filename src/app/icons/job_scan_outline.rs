//! The icon `Icon::ScanOutline`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a sheet seen from the side, a wrench on it, a camera above looking down
    pen.line(&[(-11.0, 10.0), (11.0, 10.0)]);
    pen.solid(vec![pen.at(-7.0, 7.5), pen.at(5.0, 7.5), pen.at(7.0, 6.0), pen.at(9.0, 7.5), pen.at(9.0, 8.5), pen.at(-7.0, 8.5)]);
    pen.solid(pen.rrect(-5.0, -11.0, 10.0, 7.0, 1.5));
    pen.p.circle_filled(pen.at(0.0, -7.5), 2.0 * pen.scale, pen.k.back);
    pen.dashed(&[pen.at(-3.0, -3.0), pen.at(-8.0, 5.0)]);
    pen.dashed(&[pen.at(3.0, -3.0), pen.at(8.0, 5.0)]);
}
