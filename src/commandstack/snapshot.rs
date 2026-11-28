use super::{Command, Constraints, Snapshot};
use crate::app::Pattern;
use crate::layers::Layers;
use crate::toolpath::Toolpath;
use crate::guides::Guide;
use shape_edit::Item;

#[derive(Debug)]
pub struct SnapshotCommand {
    #[allow(dead_code)]
    description: &'static str,
    before: Option<Snapshot>,
    after: Option<Snapshot>,
    // the geometric constraints before and after the edit, kept with the snapshot so that undo/redo
    // restores them too — in particular a constraint the edit dropped (a parallel-line dimension
    // whose lines stopped being parallel, or a tangent/point-on-line whose segment was deleted)
    // comes back on undo.
    before_cons: Constraints,
    after_cons: Option<Constraints>,
}

impl SnapshotCommand {
    pub fn new(description: &'static str, before_shapes: Vec<Item>, before_layers: Layers, before_patterns: Vec<Pattern>, before_cons: Constraints) -> Self {
        Self {
            description,
            before: Some((before_shapes, before_layers, before_patterns)),
            after: None,
            before_cons,
            after_cons: None,
        }
    }

    pub fn capture_after(&mut self, shapes: &[Item], layers: &Layers, patterns: &[Pattern], cons: &Constraints) {
        self.after = Some((shapes.to_vec(), layers.clone(), patterns.to_vec()));
        self.after_cons = Some(cons.clone());
    }
}

impl Command for SnapshotCommand {
    fn execute(&mut self, shapes: &mut Vec<Item>, layers: &mut Layers, _toolpaths: &mut Vec<Toolpath>, _guides: &mut Vec<Guide>, patterns: &mut Vec<Pattern>, cons: &mut Constraints) {
        if let Some((s, l, p)) = &self.after {
            *shapes = s.clone();
            *layers = l.clone();
            *patterns = p.clone();
        }
        if let Some(c) = &self.after_cons {
            *cons = c.clone();
        }
    }

    fn undo(&mut self, shapes: &mut Vec<Item>, layers: &mut Layers, _toolpaths: &mut Vec<Toolpath>, _guides: &mut Vec<Guide>, patterns: &mut Vec<Pattern>, cons: &mut Constraints) {
        if self.after.is_none() {
            self.after = Some((shapes.clone(), layers.clone(), patterns.clone()));
            self.after_cons = Some(cons.clone());
        }
        if let Some((s, l, p)) = &self.before {
            *shapes = s.clone();
            *layers = l.clone();
            *patterns = p.clone();
        }
        *cons = self.before_cons.clone();
    }

    fn description(&self) -> &str {
        self.description
    }
}
