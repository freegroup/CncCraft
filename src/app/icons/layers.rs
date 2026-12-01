//! The symbol of the layer list.

use super::*;

/// Two stacked sheets: the symbol of the layer list.
pub(in crate::app) fn paint_layers_symbol(p: &Painter, c: Pos2, k: Colours) {
    let sheet = |dy: f32| vec![c + Vec2::new(-8.0, dy + 3.5), c + Vec2::new(-4.5, dy - 3.5), c + Vec2::new(8.0, dy - 3.5), c + Vec2::new(4.5, dy + 3.5)];
    let (back, front) = (sheet(-3.5), sheet(2.5));
    fill_gradient(p, &back, k.top, k.bottom);
    p.add(Shape::closed_line(back, Stroke::new(LINE, k.line)));
    fill_gradient(p, &front, k.back, k.back);
    p.add(Shape::closed_line(front, Stroke::new(LINE, k.line)));
}
