//! Undo and redo, as snapshots of the whole document.

use crate::app::App;
use crate::core::IRect;
use crate::doc::Sprite;

const MAX_UNDO_BYTES: usize = 512 << 20;

#[derive(Clone)]
pub(crate) struct Snapshot {
    doc: Sprite,
    layer: usize,
    frame: usize,
    selection: Option<IRect>,
}

impl Snapshot {
    fn bytes(&self) -> usize {
        self.doc.w * self.doc.h * 4 * self.doc.layers.len() * self.doc.frames.len()
    }
}

impl App {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot { doc: self.doc.clone(), layer: self.layer, frame: self.frame, selection: self.selection }
    }

    pub(crate) fn restore(&mut self, s: Snapshot) {
        self.doc = s.doc;
        self.layer = s.layer.min(self.doc.layers.len() - 1);
        self.frame = s.frame.min(self.doc.frames.len() - 1);
        self.selection = s.selection;
    }

    /// Records the current state before an edit.
    pub fn push_undo(&mut self) {
        self.redo.clear();
        self.undo.push(self.snapshot());
        let mut total: usize = self.undo.iter().map(Snapshot::bytes).sum();
        while self.undo.len() > self.undo_limit || (total > MAX_UNDO_BYTES && self.undo.len() > 1) {
            total -= self.undo.remove(0).bytes();
        }
        self.dirty = true;
    }

    pub(crate) fn undo(&mut self) {
        self.floating = None;
        if let Some(s) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.restore(s);
            self.dirty = true;
            self.set_status("Undo");
        }
    }

    pub(crate) fn redo(&mut self) {
        self.floating = None;
        if let Some(s) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.restore(s);
            self.dirty = true;
            self.set_status("Redo");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;

    #[test]
    fn undo_limit_is_respected() {
        let mut app = App::new();
        app.undo_limit = 3;
        for _ in 0..5 {
            app.run(Cmd::LayerNew);
        }
        assert_eq!(app.undo.len(), 3);
    }

    #[test]
    fn undo_restores_layers() {
        let mut app = App::new();
        app.run(Cmd::LayerNew);
        assert_eq!(app.doc.layers.len(), 2);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers.len(), 1);
        app.run(Cmd::Redo);
        assert_eq!(app.doc.layers.len(), 2);
    }
}
