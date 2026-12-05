//! The history of the document: every change is one step that can be taken back and done again.
//!
//! A step is the whole document as it was before the change ([`Document::state`]), so nothing
//! that belongs to the document can be left out of it, whatever the change touched. Whoever wants
//! to know of a change (the recalculation of the toolpaths, say) asks for a [`Change`] receiver
//! with [`History::subscribe`]; the history tells each of them and does not know who they are.

use crate::document::Document;
use std::sync::mpsc::{channel, Receiver, Sender};

/// What happened to the document by way of the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// A change was made and is now a step.
    Done,
    Undone,
    Redone,
    /// The last step was dropped: what it began was cancelled and put back by its own hand.
    TakenBack,
    /// All steps are gone (a new or opened document).
    Cleared,
}

pub struct History {
    undo: Vec<Document>,
    redo: Vec<Document>,
    /// How many steps are kept.
    limit: usize,
    listeners: Vec<Sender<Change>>,
    /// What the last step's recording dropped: the steps to redo and the oldest step (when the
    /// limit pushed it out). WHY: a step taken back right after (a press that moved nothing) must
    /// leave the history as it was, so a stray press does not cost the redo.
    dropped: Option<(Vec<Document>, Option<Document>)>,
}

impl History {
    pub fn new(limit: usize) -> History {
        History { undo: vec![], redo: vec![], limit, listeners: vec![], dropped: None }
    }

    /// Hear of every change from now on.
    pub fn subscribe(&mut self) -> Receiver<Change> {
        let (tx, rx) = channel();
        self.listeners.push(tx);
        rx
    }

    /// A change was made to the document; `before` is the document as it was before it.
    pub fn record(&mut self, before: Document) {
        self.undo.push(before);
        let oldest = (self.undo.len() > self.limit).then(|| self.undo.remove(0));
        self.dropped = Some((std::mem::take(&mut self.redo), oldest));
        self.tell(Change::Done);
    }

    /// Take the last step back. Returns whether there was one.
    pub fn undo(&mut self, doc: &mut Document) -> bool {
        let Some(before) = self.undo.pop() else { return false };
        self.dropped = None;
        self.redo.push(doc.state());
        doc.restore(before);
        self.tell(Change::Undone);
        true
    }

    /// Do the step taken back last again. Returns whether there was one.
    pub fn redo(&mut self, doc: &mut Document) -> bool {
        let Some(after) = self.redo.pop() else { return false };
        self.dropped = None;
        self.undo.push(doc.state());
        doc.restore(after);
        self.tell(Change::Redone);
        true
    }

    /// Drop the last step without going back to it: what it began was cancelled, and the document
    /// was put back by whoever cancelled it.
    pub fn take_back(&mut self) {
        if self.undo.pop().is_some() {
            // the history is as it was before that step was recorded
            if let Some((redo, oldest)) = self.dropped.take() {
                self.redo = redo;
                if let Some(oldest) = oldest {
                    self.undo.insert(0, oldest);
                }
            }
            self.tell(Change::TakenBack);
        }
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.dropped = None;
        self.tell(Change::Cleared);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Tell everyone who listens; one who stopped listening is forgotten.
    fn tell(&mut self, change: Change) {
        self.listeners.retain(|l| l.send(change).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolpath::default_toolpath;
    use shape_edit::{Circle, Editable, Guid, Item};

    fn heard(rx: &Receiver<Change>) -> Vec<Change> {
        rx.try_iter().collect()
    }

    /// A document with a circle and a toolpath on it.
    fn doc() -> (Document, Guid) {
        let mut doc = Document::default();
        let id = Guid::new();
        doc.shapes.push(Item::new(id, Circle::new([50.0, 50.0], 10.0)));
        doc.toolpaths.push(default_toolpath("cutout", &crate::tools::ToolLibrary::load(), &doc.job, vec![id]));
        (doc, id)
    }

    #[test]
    fn a_deleted_shape_comes_back_with_its_toolpath_and_goes_again() {
        let (mut doc, id) = doc();
        let mut history = History::new(10);
        let before = doc.state();
        doc.shapes.clear();
        doc.toolpaths.clear(); // a toolpath with no shape left goes with it
        history.record(before);
        assert!(history.undo(&mut doc));
        assert_eq!((doc.shapes[0].id, doc.toolpaths[0].shape_ids.clone()), (id, vec![id]));
        assert!(history.redo(&mut doc));
        assert!(doc.shapes.is_empty() && doc.toolpaths.is_empty());
        assert!(!history.redo(&mut doc), "nothing more to do again");
    }

    #[test]
    fn a_moved_guide_takes_its_shape_along_and_undo_puts_both_back() {
        use crate::guides::{Guide, GuideAxis, Side};
        let (mut doc, id) = doc();
        let mut guide = Guide::new(Guid::new(), GuideAxis::Vertical, 40.0);
        guide.attach(id, Side::Low);
        let line = guide.id;
        doc.guides.push(guide);
        let mut history = History::new(10);
        let before = doc.state();
        doc.apply_guide_move(line, 70.0);
        history.record(before);
        let left = |doc: &Document| doc.shapes[0].bounds().unwrap().0[0];
        assert!((left(&doc) - 70.0).abs() < 1e-9 && doc.guides[0].offset == 70.0);
        history.undo(&mut doc);
        assert!((left(&doc) - 40.0).abs() < 1e-9 && doc.guides[0].offset == 40.0);
    }

    #[test]
    fn everyone_who_listens_hears_of_each_change_and_one_who_stopped_is_forgotten() {
        let (mut doc, _) = doc();
        let mut history = History::new(10);
        let (a, b) = (history.subscribe(), history.subscribe());
        history.record(doc.state());
        history.undo(&mut doc);
        history.redo(&mut doc);
        history.take_back();
        history.take_back(); // nothing left to take back: nothing to tell
        drop(b);
        history.clear();
        assert_eq!(heard(&a), [Change::Done, Change::Undone, Change::Redone, Change::TakenBack, Change::Cleared]);
        assert_eq!(history.listeners.len(), 1);
        assert!(!history.undo(&mut doc), "nothing to undo after clearing");
        assert!(heard(&a).is_empty(), "nothing happened, nothing told");
    }

    #[test]
    fn a_new_change_ends_what_could_be_done_again_and_old_steps_fall_off() {
        let (mut doc, _) = doc();
        let mut history = History::new(2);
        for x in [1.0, 2.0, 3.0] {
            let before = doc.state();
            doc.job.width = x;
            history.record(before);
        }
        assert!(history.undo(&mut doc) && history.undo(&mut doc) && !history.undo(&mut doc), "two steps kept");
        assert_eq!(doc.job.width, 1.0);
        let before = doc.state();
        doc.job.width = 9.0;
        history.record(before);
        assert!(!history.can_redo());
    }

    #[test]
    fn a_step_taken_back_leaves_the_history_as_it_was_redo_and_oldest_step_included() {
        let (mut doc, _) = doc();
        let mut history = History::new(2);
        for x in [1.0, 2.0, 3.0] {
            let before = doc.state();
            doc.job.width = x;
            history.record(before);
        }
        history.undo(&mut doc);
        assert_eq!(doc.job.width, 2.0);
        // a press that moved nothing: recorded, then taken back
        history.record(doc.state());
        history.take_back();
        assert!(history.redo(&mut doc), "the redo is still there");
        assert_eq!(doc.job.width, 3.0);
        // at the limit: the step pushed out comes back too
        history.record(doc.state());
        history.take_back();
        assert!(history.undo(&mut doc) && history.undo(&mut doc) && !history.undo(&mut doc), "both steps kept");
        assert_eq!(doc.job.width, 1.0);
    }
}
