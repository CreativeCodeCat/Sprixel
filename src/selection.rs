//! Selections, floating pixels (lifted or pasted blocks) and the clipboard.

use crate::app::App;
use crate::core::IRect;
use crate::doc::Image;
use crate::tools::Tool;

/// A pixel block lifted off the current cel by the Move tool or a paste.
/// `base` is the cel without the block; the cel always shows base + block.
pub struct Floating {
    pub(crate) base: Image,
    pub(crate) pixels: Image,
    pub(crate) x: i32,
    pub(crate) y: i32,
}

impl App {
    pub fn has_clipboard(&self) -> bool {
        self.clipboard.is_some()
    }

    pub fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    pub(crate) fn commit_floating(&mut self) {
        self.floating = None;
    }

    pub(crate) fn apply_floating(&mut self) {
        if let Some(f) = &self.floating {
            let mut cel = f.base.clone();
            cel.stamp(&f.pixels, f.x, f.y);
            let sel = IRect::new(f.x, f.y, f.pixels.w as i32, f.pixels.h as i32);
            *self.cel_mut() = cel;
            self.selection = Some(sel);
        }
    }

    /// Lifts the selection (or whole cel) into a floating block.
    pub(crate) fn lift(&mut self) -> bool {
        let r = self.selection.unwrap_or(self.doc.bounds()).intersect(&self.doc.bounds());
        if r.is_empty() {
            return false;
        }
        self.push_undo();
        let pixels = self.cel().crop(r);
        let mut base = self.cel().clone();
        base.clear_rect(r);
        self.floating = Some(Floating { base, pixels, x: r.x, y: r.y });
        self.apply_floating();
        true
    }

    pub(crate) fn move_floating(&mut self, dx: i32, dy: i32) {
        if self.floating.is_none() && !self.lift() {
            return;
        }
        if let Some(f) = &mut self.floating {
            f.x += dx;
            f.y += dy;
        }
        self.apply_floating();
    }

    /// Copies the floating pixels, the selection, or the whole cel; with
    /// `cut`, also clears what was copied.
    pub(crate) fn copy(&mut self, cut: bool) {
        let clip = match &self.floating {
            Some(f) => Some((f.pixels.clone(), f.x, f.y)),
            None => {
                let r = self.selection.unwrap_or(self.doc.bounds()).intersect(&self.doc.bounds());
                (!r.is_empty()).then(|| (self.cel().crop(r), r.x, r.y))
            }
        };
        if clip.is_some() {
            self.clipboard = clip;
            if cut {
                if self.floating.is_none() && self.selection.is_none() {
                    self.push_undo();
                    let b = self.doc.bounds();
                    self.cel_mut().clear_rect(b);
                } else {
                    self.delete_selection();
                }
                self.set_status("Cut");
            } else {
                self.set_status("Copied");
            }
        }
    }

    pub(crate) fn paste(&mut self) {
        if let Some((img, cx, cy)) = self.clipboard.clone() {
            self.push_undo();
            let x = cx.clamp(0, (self.doc.w as i32 - img.w as i32).max(0));
            let y = cy.clamp(0, (self.doc.h as i32 - img.h as i32).max(0));
            let base = self.cel().clone();
            self.floating = Some(Floating { base, pixels: img, x, y });
            self.apply_floating();
            self.tool = Tool::Move;
            self.set_status("Pasted — drag to position, Enter or Esc to drop");
        }
    }

    pub(crate) fn delete_selection(&mut self) {
        if let Some(f) = self.floating.take() {
            *self.cel_mut() = f.base;
            self.selection = None;
        } else if let Some(r) = self.selection {
            self.push_undo();
            self.cel_mut().clear_rect(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;
    use crate::core::CLEAR;

    #[test]
    fn move_and_delete_floating() {
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(1, 1, [9, 9, 9, 255]);
        app.selection = Some(IRect::new(0, 0, 2, 2));
        app.tool = Tool::Move;
        app.run(Cmd::Nudge(1, 0));
        assert_eq!(app.cel().get(2, 1), [9, 9, 9, 255]);
        assert_eq!(app.cel().get(1, 1), CLEAR);
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(1, 1), [9, 9, 9, 255]);
    }

    #[test]
    fn copy_paste_creates_floating_block() {
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(0, 0, [1, 2, 3, 255]);
        app.selection = Some(IRect::new(0, 0, 1, 1));
        app.run(Cmd::Copy);
        app.run(Cmd::LayerNew);
        app.run(Cmd::Paste);
        assert_eq!(app.tool, Tool::Move);
        assert_eq!(app.cel().get(0, 0), [1, 2, 3, 255]);
        app.run(Cmd::Nudge(2, 0));
        assert_eq!(app.cel().get(2, 0), [1, 2, 3, 255]);
        assert_eq!(app.cel().get(0, 0), CLEAR);
    }
}
