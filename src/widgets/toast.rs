//! A toast: a short message that appears at the bottom of the window, stays a moment and fades
//! out on its own. Anything can post one (`post`, or `post_error` for a failure, in the error
//! colour); the app shows the current one once a frame (`show`). A new message replaces the one
//! showing.

use egui::{Align2, Color32, Context, Id, RichText, Vec2};

/// How long a toast stays, seconds (the last part fades out).
const STAYS: f64 = 2.8;
/// How long a toast telling of a failure stays: it names what failed and why, which takes longer
/// to read.
const STAYS_ERROR: f64 = 6.0;
const FADE: f64 = 0.5;

fn key() -> Id {
    Id::new("cnccraft_toast")
}

/// The toast showing: its text, whether it tells of a failure, and since when (egui time).
type Shown = (String, bool, f64);

/// Show `text` as a toast now.
pub fn post(ctx: &Context, text: impl Into<String>) {
    put(ctx, text.into(), false);
}

/// Show `text` as a toast in the error colour now: something the person asked for failed.
pub fn post_error(ctx: &Context, text: impl Into<String>) {
    put(ctx, text.into(), true);
}

fn put(ctx: &Context, text: String, error: bool) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp::<Shown>(key(), (text, error, now)));
    ctx.request_repaint();
}

/// The toast showing, if any: its text and whether it tells of a failure.
#[cfg(test)]
fn current(ctx: &Context) -> Option<(String, bool)> {
    ctx.data(|d| d.get_temp::<Shown>(key())).map(|(text, error, _)| (text, error))
}

/// Fill, edge and text colour of a toast.
fn colours(dark: bool, error: bool) -> (Color32, Color32, Color32) {
    if error {
        // WHY the same on both themes: the error red stands out from either, white reads on it
        (crate::theme::error(), crate::theme::error(), Color32::WHITE)
    } else if dark {
        // on the dark theme the toast takes the app's yellow accent (dark text on it), on the light
        // theme a dark box with white text: either way it stands out from the window around it
        (crate::theme::ACCENT, crate::theme::ACCENT_DEEP, crate::theme::INK)
    } else {
        (Color32::from_rgb(0x2b, 0x2d, 0x31), Color32::from_rgb(0x2b, 0x2d, 0x31), Color32::WHITE)
    }
}

/// Draw the toast that is showing, if any (call once a frame).
pub fn show(ctx: &Context) {
    let Some((text, error, since)) = ctx.data(|d| d.get_temp::<Shown>(key())) else { return };
    let age = ctx.input(|i| i.time) - since;
    let stays = if error { STAYS_ERROR } else { STAYS };
    if age > stays {
        ctx.data_mut(|d| d.remove::<Shown>(key()));
        return;
    }
    let alpha = ((stays - age) / FADE).clamp(0.0, 1.0) as f32;
    let (fill, edge, ink) = colours(ctx.style().visuals.dark_mode, error);
    egui::Area::new(key().with("area"))
        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -56.0))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(fill.gamma_multiply(0.97 * alpha))
                .stroke(egui::Stroke::new(1.0_f32, edge.gamma_multiply(alpha)))
                .rounding(8.0)
                .inner_margin(egui::Margin::symmetric(16.0, 10.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(text).color(ink.gamma_multiply(alpha)).size(13.5));
                });
        });
    ctx.request_repaint_after(std::time::Duration::from_millis(30));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_toast_is_kept_as_an_error_and_drawn_in_the_error_colour() {
        crate::theme::apply(&Context::default(), false);
        let ctx = Context::default();
        post(&ctx, "Kopiert");
        assert_eq!(current(&ctx), Some(("Kopiert".to_string(), false)));
        post_error(&ctx, "Export fehlgeschlagen");
        assert_eq!(current(&ctx), Some(("Export fehlgeschlagen".to_string(), true)));
        for dark in [false, true] {
            assert_eq!(colours(dark, true).0, crate::theme::error());
            assert_ne!(colours(dark, false).0, crate::theme::error());
        }
    }
}
