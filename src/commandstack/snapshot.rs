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
    /// The toolpaths before and after, for an edit that changes which shapes they cut.
    toolpaths: Option<(Vec<Toolpath>, Vec<Toolpath>)>,
}

impl SnapshotCommand {
    pub fn new(description: &'static str, before_shapes: Vec<Item>, before_layers: Layers, before_patterns: Vec<Pattern>, before_cons: Constraints) -> Self {
        Self {
            description,
            before: Some((before_shapes, before_layers, before_patterns)),
            after: None,
            before_cons,
            after_cons: None,
            toolpaths: None,
        }
    }

    /// The edit changed the toolpaths too: undo and redo set them back.
    pub fn with_toolpaths(mut self, before: Vec<Toolpath>, after: Vec<Toolpath>) -> Self {
        self.toolpaths = Some((before, after));
        self
    }

    pub fn capture_after(&mut self, shapes: &[Item], layers: &Layers, patterns: &[Pattern], cons: &Constraints) {
        self.after = Some((shapes.to_vec(), layers.clone(), patterns.to_vec()));
        self.after_cons = Some(cons.clone());
    }
}

impl Command for SnapshotCommand {
    fn execute(&mut self, shapes: &mut Vec<Item>, layers: &mut Layers, toolpaths: &mut Vec<Toolpath>, _guides: &mut Vec<Guide>, patterns: &mut Vec<Pattern>, cons: &mut Constraints) {
        if let Some((_, after)) = &self.toolpaths {
            *toolpaths = after.clone();
        }
        if let Some((s, l, p)) = &self.after {
            *shapes = s.clone();
            *layers = l.clone();
            *patterns = p.clone();
        }
        if let Some(c) = &self.after_cons {
            *cons = c.clone();
        }
    }

    fn undo(&mut self, shapes: &mut Vec<Item>, layers: &mut Layers, toolpaths: &mut Vec<Toolpath>, _guides: &mut Vec<Guide>, patterns: &mut Vec<Pattern>, cons: &mut Constraints) {
        if let Some((before, _)) = &self.toolpaths {
            *toolpaths = before.clone();
        }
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

#[cfg(test)]
mod tests {
    use shape_edit::Guid;
    use super::*;
    use shape_edit::Circle;

    #[test]
    fn toolpaths_go_back_and_forth_only_when_they_are_with_it() {
        let job = crate::toolpath::Job::default();
        let tp = |id| crate::toolpath::default_toolpath("drill", &crate::tools::ToolLibrary::load(), &job, vec![id]);
        let shapes = vec![Item::new(Guid::from(1), Circle::new([0.0, 0.0], 1.0))];
        let (mut s, mut l, mut g, mut p, mut c) = (shapes.clone(), Layers::default(), vec![], vec![], Constraints::default());
        let mut tps = vec![tp(Guid::from(2))];
        let mut cmd = SnapshotCommand::new("edit", shapes.clone(), l.clone(), vec![], c.clone()).with_toolpaths(vec![tp(Guid::from(1))], tps.clone());
        cmd.capture_after(&s, &l, &p, &c);
        cmd.undo(&mut s, &mut l, &mut tps, &mut g, &mut p, &mut c);
        assert_eq!(tps[0].shape_ids, [Guid::from(1)]);
        cmd.execute(&mut s, &mut l, &mut tps, &mut g, &mut p, &mut c);
        assert_eq!(tps[0].shape_ids, [Guid::from(2)]);
        let mut plain = SnapshotCommand::new("edit", shapes, l.clone(), vec![], c.clone());
        plain.undo(&mut s, &mut l, &mut tps, &mut g, &mut p, &mut c);
        assert_eq!(tps[0].shape_ids, [Guid::from(2)], "a plain edit leaves them");
    }
}
