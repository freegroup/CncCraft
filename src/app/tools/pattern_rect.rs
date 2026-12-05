//! The rectangular **pattern** tool ("Vervielfältigen"): a click on a shape makes a grid of its
//! copies, columns and rows; their counts and distances are then changed under "Eigenschaften".
//! What all patterns share (the group, the ghost copies, the marker, the panel) is in `pattern`.

use super::pattern::fmt_mm;
use super::*;

impl App {
    /// The pattern of shape `source`, shown under "Eigenschaften" (the panel opens): one it has
    /// already, or else a new one made at once with sensible starting values (distance = size, so
    /// the copies sit edge to edge) — the copies show while the values are changed.
    pub(super) fn show_pattern_form(&mut self, source: Guid) {
        if let Some(group) = self.doc.patterns.iter().find(|p| p.source == source).map(|p| p.group) {
            self.choose_pattern(group);
            return;
        }
        let (w, h) = self.doc.shapes.iter().find(|s| s.id == source).and_then(|s| s.bounds()).map(|(lo, hi)| (hi[0] - lo[0], hi[1] - lo[1])).unwrap_or((20.0, 20.0));
        let form = PatternForm { source, group: None, cols: "3".into(), rows: "2".into(), dist_x: fmt_mm(w.max(1.0)), dist_y: fmt_mm(h.max(1.0)), circular: None, error: None };
        self.apply_pattern_form(&form);
    }
}
