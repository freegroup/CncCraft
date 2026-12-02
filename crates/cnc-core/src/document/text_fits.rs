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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;
    use shape_edit::{Ellipse, Text};

    fn text(doc: &Document) -> &Text {
        match &doc.shapes[0].shape {
            Shape::Text(t) => t,
            other => panic!("no text any more: {other:?}"),
        }
    }

    #[test]
    fn a_poured_text_stays_a_text_follows_its_words_and_comes_through_an_undo() {
        let mut doc = Document::default();
        let (words, oval) = (Guid::new(), Guid::new());
        doc.shapes.push(Item::new(words, Text::new([100.0, 100.0], "Hallo", 20.0)));
        doc.shapes.push(Item::new(oval, Ellipse::new([100.0, 100.0], 60.0, 25.0)));
        doc.cons.text_fits.push(TextFit { text: words, outline: oval });
        doc.apply_text_fits();
        let poured = doc.shapes[0].fitted.clone().expect("poured");
        assert_eq!(text(&doc).text, "Hallo", "still a text with its words");
        assert!(!doc.shapes[0].resizable, "pulled at by its outline only");
        // other words: poured anew, still a text
        let mut history = History::new(10);
        let before = doc.state();
        if let Shape::Text(t) = &mut doc.shapes[0].shape {
            (t.text, t.font) = ("Welt".into(), "Some Font".into());
        }
        history.record(before);
        doc.apply_text_fits();
        assert!(doc.shapes[0].fitted.as_ref().is_some_and(|f| *f != poured), "the new words poured");
        // back to the old words: as they were poured, text and all
        history.undo(&mut doc);
        doc.apply_text_fits();
        assert_eq!((text(&doc).text.as_str(), text(&doc).font.as_str()), ("Hallo", ""));
        assert_eq!(doc.shapes[0].fitted.as_ref(), Some(&poured));
        // let go: the text as it always was, to be changed like any other
        doc.cons.text_fits.clear();
        doc.apply_text_fits();
        assert!(doc.shapes[0].fitted.is_none() && doc.shapes[0].resizable);
        assert_eq!(*text(&doc), Text::new([100.0, 100.0], "Hallo", 20.0));
    }
}
