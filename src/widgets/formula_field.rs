//! A size field that takes a number, a formula or variables, like the size fields in the drawing
//! (#40): at rest it shows "ƒ 3/8 = 0.375 in" (or "0.375 in"), while it is edited the text as typed.
//! What is typed goes back only when it was changed, on Enter or when the field is left; Escape
//! throws it away. The displayed number is never written back, so rounding never creeps in.

use egui::Id;

/// What is shown at rest for the text `typed`, whose length in mm is `mm`.
pub fn at_rest(typed: &str, mm: f64) -> String {
    let len = shape_edit::units::len(mm);
    if shape_edit::calc::is_formula(typed) || !shape_edit::calc::names_in(typed).is_empty() {
        format!("ƒ {} = {len}", typed.trim())
    } else {
        len
    }
}

/// The field for the size whose text is `typed` and whose length is `mm`. `check` says what a
/// text gives in mm, or why it can't be used. Returns the new text when one was taken.
pub fn show(ui: &mut egui::Ui, id: Id, typed: &str, mm: f64, check: &dyn Fn(&str) -> Result<f64, String>) -> Option<String> {
    let editing: Option<String> = ui.data(|d| d.get_temp(id));
    let focused = ui.memory(|m| m.has_focus(id));
    // WHY the text as typed only once the field has the cursor: at rest it shows the result too
    let mut text = match (&editing, focused) {
        (Some(t), _) => t.clone(),
        (None, true) => typed.trim().to_string(),
        (None, false) => at_rest(typed, mm),
    };
    let resp = ui.add(egui::TextEdit::singleline(&mut text).id(id).desired_width(f32::INFINITY));
    let mut taken = None;
    if resp.has_focus() {
        // just clicked into: it showed the text at rest, it is edited as typed
        if editing.is_none() && !focused {
            text = typed.trim().to_string();
            ui.ctx().request_repaint();
        }
        let bad = check(&text).err();
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
        if let Some(why) = bad {
            ui.label(egui::RichText::new(why).small().color(crate::theme::error()));
        }
    } else if let Some(was) = editing {
        ui.data_mut(|d| d.remove::<String>(id));
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if !escaped && was.trim() != typed.trim() && check(&was).is_ok() {
            taken = Some(was.trim().to_string());
        }
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;
    use shape_edit::units::{self, Unit};

    #[test]
    fn at_rest_a_formula_shows_with_its_result_a_number_with_its_unit() {
        units::set(Unit::Inch);
        assert_eq!(at_rest("3/8", 9.525), "ƒ 3/8 = 0.375 in");
        assert_eq!(at_rest("0.375", 9.525), "0.375 in");
        units::set(Unit::Mm);
        assert_eq!(at_rest("platte_d / 2", 9.0), "ƒ platte_d / 2 = 9 mm");
    }
}
