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
    /// Paste bookkeeping the stack owns: each entry is (the ids a paste added, the toolpath count
    /// before it). When an undo removes those shapes, the stack also truncates the toolpaths the
    /// paste grew — toolpaths are not part of the edit snapshot, so the history must track this
    /// itself rather than leave it to the host.
    paste_log: Vec<(Vec<u64>, usize)>,
    /// Counts every change of the document the history records (a command done, undone, redone,
    /// taken back, the history cleared). The recalculation service listens to it: whenever it moved
    /// since the last look, the document changed and its toolpaths and bands are worked out again.
    revision: u64,
}

impl CommandStack {
    pub fn new(limit: usize) -> Self {
        Self { undo: Vec::new(), redo: Vec::new(), limit, paste_log: Vec::new(), revision: 0 }
    }

    /// Record that a paste added `ids` while the toolpath list stood at `toolpaths_before`.
    pub fn note_paste(&mut self, ids: Vec<u64>, toolpaths_before: usize) {
        self.paste_log.push((ids, toolpaths_before));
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
        HistoryChange { changed: true, toolpaths_truncated: false }
    }

    /// While the newest paste's shapes are all gone (undone), roll the toolpaths back to the count
    /// before that paste. Returns whether any toolpaths were dropped.
    fn truncate_undone_pastes(&mut self, shapes: &[Item], toolpaths: &mut Vec<Toolpath>) -> bool {
        let mut truncated = false;
        while let Some((ids, before)) = self.paste_log.last() {
            if ids.iter().all(|id| !shapes.iter().any(|s| s.id == *id)) {
                toolpaths.truncate((*before).min(toolpaths.len()));
                truncated = true;
                self.paste_log.pop();
            } else {
                break;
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
