//! The fields for a length and a feed: they show and take the value in the document's unit,
//! while the value itself stays mm (mm/min) (#40).

use shape_edit::units::{self, Unit};

/// A drag field for the length `mm`, from `min` to `max` mm, in the unit in use.
pub fn length(mm: &mut f64, min: f64, max: f64) -> egui::DragValue<'_> {
    shown(mm, min, max, units::current(), false)
}

/// A drag field for the feed `mm_per_min`, from `min` to `max` mm/min, in the unit in use.
pub fn feed(mm_per_min: &mut f64, min: f64, max: f64) -> egui::DragValue<'_> {
    shown(mm_per_min, min, max, units::current(), true)
}

fn shown(mm: &mut f64, min: f64, max: f64, unit: Unit, per_min: bool) -> egui::DragValue<'_> {
    let max = max.max(min);
    let (speed, decimals, suffix) = match (unit, per_min) {
        (Unit::Mm, false) => (0.1, 3, " mm"),
        (Unit::Inch, false) => (0.005, 4, " in"),
        (Unit::Mm, true) => (10.0, 0, " mm/min"),
        (Unit::Inch, true) => (0.5, 1, " in/min"),
    };
    // WHY a getter/setter: the value stays mm; only the field speaks the unit. It is set only when
    // the person changes it, so the rounded number shown is never written back
    egui::DragValue::from_get_set(move |new| {
        if let Some(v) = new {
            *mm = taken(unit, v, min, max);
        }
        unit.shown(*mm)
    })
    .speed(speed)
    .range(unit.shown(min)..=unit.shown(max))
    .max_decimals(decimals)
    .suffix(suffix)
}

/// A slider for the length `mm` over `range` mm, in the unit in use, with `decimals` decimals in
/// mm (one more in inches); `square` makes it an area (mm², in²).
pub fn length_slider(mm: &mut f64, range: std::ops::RangeInclusive<f64>, decimals: usize, square: bool) -> egui::Slider<'_> {
    let unit = units::current();
    let k = if square { unit.mm() * unit.mm() } else { unit.mm() };
    let (lo, hi) = (*range.start(), *range.end());
    let suffix = match (unit, square) {
        (Unit::Mm, false) => " mm",
        (Unit::Inch, false) => " in",
        (Unit::Mm, true) => " mm²",
        (Unit::Inch, true) => " in²",
    };
    let extra = if unit == Unit::Inch { 2 } else { 0 };
    // WHY a getter/setter: as in `shown`, the value stays mm
    egui::Slider::from_get_set(lo / k..=hi / k, move |new| {
        if let Some(v) = new {
            *mm = (v * k).clamp(lo, hi);
        }
        *mm / k
    })
    .suffix(suffix)
    .max_decimals(decimals + extra)
}

/// What a field in `unit` keeps when `v` is typed: mm, within `min`…`max` mm.
fn taken(unit: Unit, v: f64, min: f64, max: f64) -> f64 {
    unit.stored(v).clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_inch_field_shows_inches_keeps_mm_and_writes_nothing_back_when_only_drawn() {
        let ctx = egui::Context::default();
        let mut mm = 3.0;
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add(shown(&mut mm, 0.5, 100.0, Unit::Inch, false));
            });
        });
        assert_eq!(mm, 3.0, "drawing the field writes nothing back");
        assert!((taken(Unit::Inch, 0.25, 0.5, 100.0) - 6.35).abs() < 1e-9, "a quarter inch is kept as 6.35 mm");
        assert_eq!(taken(Unit::Inch, 0.001, 0.5, 100.0), 0.5, "the limits are mm in every unit");
        assert_eq!(taken(Unit::Mm, 7.5, 0.5, 100.0), 7.5);
    }
}
