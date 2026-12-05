//! The icon `Icon::Offset`.

use super::*;

pub(super) fn draw(pen: &Pen) {
    // a rounded corner (grey, the shape it starts from) and the same corner again, parallel at a
    // distance inside it (blue, what the offset makes)
    let mut from = vec![(-9.0, 9.0)];
    from.extend(pen.quarter(-1.5, -1.5, 7.5, PI));
    from.push((9.0, -9.0));
    pen.ghost_line(&from);
    let mut to = vec![(-3.0, 9.0)];
    to.extend(pen.quarter(0.0, 0.0, 3.0, PI));
    to.push((9.0, -3.0));
    pen.line(&to);
}
