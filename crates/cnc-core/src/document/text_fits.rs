//! Texts poured into an outline: the letters follow the text and the outline.

use super::*;
use shape_edit::vector::envelope::TextFit;
use shape_edit::{Contour, Shape};

/// The poured letters of one relation and the two shapes they were worked out from: as long as
/// neither changes, the letters are taken from here instead of being poured again.
pub struct Fitted {
    fit: TextFit,
    text: Shape,
    outline: Shape,
    letters: Vec<Contour>,
}

impl Document {
    /// Put every attached text's poured letters on it and take them off every other shape. Runs
    /// every frame: a text follows each change of its outline (or of itself) at once. Relations
    /// whose text or outline is gone are dropped; the shape left over stays as it is.
    pub fn apply_text_fits(&mut self) {
        {
            let shapes = &self.shapes;
            let there = |id: Guid| shapes.iter().any(|s| s.id == id);
            self.cons.text_fits.retain(|f| there(f.text) && there(f.outline));
        }
        let mut cache = std::mem::take(&mut self.derived.text_fit_cache);
        let mut next = Vec::with_capacity(self.cons.text_fits.len());
        let mut changed = false;
        for fit in &self.cons.text_fits {
            let (Some(text), Some(outline)) = (self.shapes.iter().find(|s| s.id == fit.text), self.shapes.iter().find(|s| s.id == fit.outline)) else { continue };
            let kept = cache.iter().position(|c| c.fit == *fit && c.text == text.shape && c.outline == outline.shape);
            let letters = match kept {
                Some(i) => Some(cache.swap_remove(i).letters),
                None => {
                    changed = true;
                    fit.fitted(&self.shapes)
                }
            };
            if let Some(letters) = letters {
                next.push(Fitted { fit: fit.clone(), text: text.shape.clone(), outline: outline.shape.clone(), letters });
            }
        }
        // a relation that went away (taken off, undone) changes the picture too
        changed |= !cache.is_empty();
        for s in &mut self.shapes {
            let poured = next.iter().find(|f| f.fit.text == s.id).map(|f| &f.letters);
            if s.fitted.as_ref() != poured {
                s.fitted = poured.cloned();
            }
            // a poured text is driven by its outline: selectable and movable, but not resized (that
            // would bake it into curves). Only texts are touched here — other shapes' resizability
            // belongs to their own owners (an offset ghost to sync_offsets), so the two never fight.
            if matches!(s.shape, Shape::Text(_)) {
                s.resizable = s.fitted.is_none();
            }
        }
        self.derived.text_fit_cache = next;
        let _ = changed; // the letters are updated for display; a command (not this) triggers recompute
    }
}
