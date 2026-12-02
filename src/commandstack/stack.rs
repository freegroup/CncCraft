use shape_edit::Guid;
use crate::layers::Layers;
use crate::toolpath::Toolpath;
use crate::guides::Guide;
use shape_edit::Item;

pub type Snapshot = (Vec<Item>, Layers, Vec<crate::app::Pattern>);

/// All the geometric constraints of the document, bundled so an undo step restores them together.
/// A single-shape edit snapshots these alongside the shapes, so an edit that drops a constraint
/// (a parallel-line dimension gone non-parallel, or a tangent/point-on-line whose segment was
/// deleted) is undone with the constraint brought back. The commands that touch layers, guides or
/// toolpaths leave it untouched.
/// The relations as the undo system restores them: the document's own [`shape_edit::ConstraintSet`].
pub use shape_edit::ConstraintSet as Constraints;

pub trait Command: std::fmt::Debug {
    fn execute(&mut self, shapes: &mut Vec<Item>, layers: &mut Layers, toolpaths: &mut Vec<Toolpath>, guides: &mut Vec<Guide>, patterns: &mut Vec<crate::app::Pattern>, cons: &mut Constraints);
    fn undo(&mut self, shapes: &mut Vec<Item>, layers: &mut Layers, toolpaths: &mut Vec<Toolpath>, guides: &mut Vec<Guide>, patterns: &mut Vec<crate::app::Pattern>, cons: &mut Constraints);
    #[allow(dead_code)]
    fn description(&self) -> &str;
}

/// What an undo or redo changed, so the host can refresh only the caches it owns (the selection,
/// the derived variables, the toolpath simulation) without reaching into the stack's bookkeeping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryChange {
    /// Whether anything was applied at all (false when there was nothing to undo/redo).
    pub changed: bool,
    /// Whether undoing dropped pasted shapes and so truncated the toolpaths (view caches stale).
    pub toolpaths_truncated: bool,
}

pub struct CommandStack {
    undo: Vec<Box<dyn Command>>,
    redo: Vec<Box<dyn Command>>,
    limit: usize,
    /// Paste bookkeeping the stack owns: each entry is (the ids a paste added, the toolpaths it grew
    /// while they are set aside by an undo). Toolpaths are not part of the edit snapshot, so the
    /// history tracks them here: undoing the paste's shapes drops those toolpaths (keeping them in
    /// the entry), and redoing the shapes puts them back — so paste → undo → redo restores the
    /// toolpaths too, not only the shapes. A paste's own toolpaths are the ones whose shapes are all
    /// among its ids, so they are found by identity, never by a position that later pastes shift.
    paste_log: Vec<(Vec<Guid>, Vec<Toolpath>)>,
    /// Counts every change of the document the history records (a command done, undone, redone,
    /// taken back, the history cleared). The recalculation service listens to it: whenever it moved
    /// since the last look, the document changed and its toolpaths and bands are worked out again.
    revision: u64,
}

impl CommandStack {
    pub fn new(limit: usize) -> Self {
        Self { undo: Vec::new(), redo: Vec::new(), limit, paste_log: Vec::new(), revision: 0 }
    }

    /// Record that a paste added `ids`. Its toolpaths are recognised later by those ids, so no count
    /// is kept.
    pub fn note_paste(&mut self, ids: Vec<Guid>) {
        self.paste_log.push((ids, Vec::new()));
    }

    pub fn execute(&mut self, mut cmd: Box<dyn Command>, shapes: &mut Vec<Item>, layers: &mut Layers, toolpaths: &mut Vec<Toolpath>, guides: &mut Vec<Guide>, patterns: &mut Vec<crate::app::Pattern>, cons: &mut Constraints) {
        cmd.execute(shapes, layers, toolpaths, guides, patterns, cons);
        self.revision += 1;
        self.undo.push(cmd);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn push_executed(&mut self, cmd: Box<dyn Command>) {
        self.revision += 1;
        self.undo.push(cmd);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, shapes: &mut Vec<Item>, layers: &mut Layers, toolpaths: &mut Vec<Toolpath>, guides: &mut Vec<Guide>, patterns: &mut Vec<crate::app::Pattern>, cons: &mut Constraints) -> HistoryChange {
        let Some(mut cmd) = self.undo.pop() else { return HistoryChange::default() };
        cmd.undo(shapes, layers, toolpaths, guides, patterns, cons);
        self.revision += 1;
        self.redo.push(cmd);
        // undoing may have removed pasted shapes: drop the toolpaths those pastes grew
        let truncated = self.truncate_undone_pastes(shapes, toolpaths);
        HistoryChange { changed: true, toolpaths_truncated: truncated }
    }

    pub fn redo(&mut self, shapes: &mut Vec<Item>, layers: &mut Layers, toolpaths: &mut Vec<Toolpath>, guides: &mut Vec<Guide>, patterns: &mut Vec<crate::app::Pattern>, cons: &mut Constraints) -> HistoryChange {
        let Some(mut cmd) = self.redo.pop() else { return HistoryChange::default() };
        cmd.execute(shapes, layers, toolpaths, guides, patterns, cons);
        self.revision += 1;
        self.undo.push(cmd);
        // redoing may have brought a paste's shapes back: put the toolpaths it grew back too (they
        // were set aside when the paste was undone), so a redo restores paths, not only shapes
        let restored = self.restore_redone_pastes(shapes, toolpaths);
        HistoryChange { changed: true, toolpaths_truncated: restored }
    }

    /// A paste's shapes are all back (redone): put the toolpaths it had grown back and clear them
    /// from the entry. Returns whether any toolpaths were restored. Every entry is checked (not only
    /// the newest), so undoing and redoing several pastes restores each one's toolpaths.
    fn restore_redone_pastes(&mut self, shapes: &[Item], toolpaths: &mut Vec<Toolpath>) -> bool {
        let mut restored = false;
        for (ids, stashed) in self.paste_log.iter_mut() {
            if !stashed.is_empty() && ids.iter().all(|id| shapes.iter().any(|s| s.id == *id)) {
                toolpaths.append(stashed);
                restored = true;
            }
        }
        restored
    }

    /// A paste's shapes are all gone (undone): set the toolpaths it grew aside in its log entry (so a
    /// later redo can put them back) and drop them from the list. Returns whether any were removed.
    /// Toolpaths are matched by the paste's own shape ids — not by a position — so undoing an older
    /// paste while newer ones stay removes only its own toolpaths. Every entry is checked (not only
    /// the newest). The entry stays; a new edit (which clears the redo stack) makes it harmless.
    fn truncate_undone_pastes(&mut self, shapes: &[Item], toolpaths: &mut Vec<Toolpath>) -> bool {
        let mut truncated = false;
        for (ids, stashed) in self.paste_log.iter_mut() {
            if stashed.is_empty() && !ids.is_empty() && ids.iter().all(|id| !shapes.iter().any(|s| s.id == *id)) {
                // a paste's toolpaths are exactly those whose shapes are all among its pasted ids
                let mut i = 0;
                while i < toolpaths.len() {
                    let mine = !toolpaths[i].shape_ids.is_empty() && toolpaths[i].shape_ids.iter().all(|id| ids.contains(id));
                    if mine {
                        stashed.push(toolpaths.remove(i));
                    } else {
                        i += 1;
                    }
                }
                truncated = truncated || !stashed.is_empty();
            }
        }
        truncated
    }

    pub fn pop_last(&mut self) -> Option<Box<dyn Command>> {
        self.revision += 1;
        self.undo.pop()
    }

    pub fn clear(&mut self) {
        self.revision += 1;
        self.undo.clear();
        self.redo.clear();
        self.paste_log.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The document's change counter (see the field): a listener compares it with the value it saw
    /// last to learn that the document changed.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Mark the document changed without a command (shapes removed by a cleanup, a job resized, a
    /// variable edited): the recalculation listener then works the toolpaths out again. The history
    /// stays the only source of "must recompute" — everything funnels through this counter.
    pub fn touch(&mut self) {
        self.revision += 1;
    }
}
