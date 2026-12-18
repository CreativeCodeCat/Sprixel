//! Selections, floating pixels (lifted or pasted blocks) and the clipboard.

use crate::app::App;
use crate::core::IRect;
use crate::doc::Image;
use crate::tools::Tool;

/// The pixels picked out inside a selection's rectangle, for selections that are not a
/// plain rectangle (such as a contour). `bits` is row by row over `rect`.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionMask {
    pub rect: IRect,
    pub bits: Vec<bool>,
}

impl SelectionMask {
    pub fn get(&self, x: i32, y: i32) -> bool {
        self.rect.contains(x, y) && self.bits[((y - self.rect.y) * self.rect.w + (x - self.rect.x)) as usize]
    }
}

/// A pixel block lifted off the current cel by the Move tool or a paste.
/// `base` is the cel without the block; the cel always shows base + block.
pub struct Floating {
    pub(crate) base: Image,
    pub(crate) pixels: Image,
    pub(crate) x: i32,
    pub(crate) y: i32,
}

impl App {
    /// Whether drawing may touch (x, y): inside the selection, and inside its mask if it has one.
    pub(crate) fn selection_allows(&self, x: i32, y: i32) -> bool {
        match self.selection {
            None => true,
            Some(sel) => {
                sel.contains(x, y)
                    && match &self.selection_mask {
                        Some(m) if m.rect == sel => m.get(x, y),
                        _ => true,
                    }
            }
        }
    }

    /// Selects the cluster of connected pixels that have the colour at `p`, found 4- or 8-way
    /// as the Diagonal option says. A transparent pixel selects nothing.
    pub(crate) fn select_cluster(&mut self, p: (i32, i32)) {
        let bounds = self.doc.bounds();
        if !bounds.contains(p.0, p.1) {
            self.selection = None;
            self.selection_mask = None;
            return;
        }
        let cel = self.cel();
        let target = cel.get(p.0, p.1);
        if target[3] == 0 {
            self.selection = None;
            self.selection_mask = None;
            return;
        }
        let around: &[(i32, i32)] =
            if self.fill_diagonal { &crate::tools::NEIGHBOURS_8 } else { &crate::tools::NEIGHBOURS_4 };
        let mut seen = vec![false; bounds.w as usize * bounds.h as usize];
        let mut stack = vec![p];
        let mut cluster = Vec::new();
        while let Some((x, y)) = stack.pop() {
            if !bounds.contains(x, y) {
                continue;
            }
            let i = y as usize * bounds.w as usize + x as usize;
            if seen[i] || cel.get(x, y) != target {
                continue;
            }
            seen[i] = true;
            cluster.push((x, y));
            stack.extend(around.iter().map(|&(dx, dy)| (x + dx, y + dy)));
        }
        let (mut x0, mut y0, mut x1, mut y1) = (p.0, p.1, p.0 + 1, p.1 + 1);
        for &(x, y) in &cluster {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
        let rect = IRect::new(x0, y0, x1 - x0, y1 - y0);
        let mut bits = vec![false; (rect.w * rect.h) as usize];
        for &(x, y) in &cluster {
            bits[((y - y0) * rect.w + (x - x0)) as usize] = true;
        }
        self.set_status(format!("Selected a cluster of {} pixels", cluster.len()));
        self.selection = Some(rect);
        self.selection_mask = Some(SelectionMask { rect, bits });
    }

    /// Selects the outer edge of the artwork in the current cel: the opaque pixels that touch
    /// a transparent pixel (or the edge of the sprite) on one of their four sides. The search
    /// stays inside the current selection, if there is one.
    pub(crate) fn select_contour(&mut self) {
        let area = self.selection.unwrap_or(self.doc.bounds()).intersect(&self.doc.bounds());
        let cel = self.cel();
        let opaque = |x: i32, y: i32| self.doc.bounds().contains(x, y) && cel.get(x, y)[3] != 0;
        let mut edge = Vec::new();
        for y in area.y..area.y + area.h {
            for x in area.x..area.x + area.w {
                if !opaque(x, y) {
                    continue;
                }
                let touches_clear = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(dx, dy)| !opaque(x + dx, y + dy));
                if touches_clear {
                    edge.push((x, y));
                }
            }
        }
        let Some(first) = edge.first().copied() else {
            self.set_status("No outline to select");
            return;
        };
        let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0 + 1, first.1 + 1);
        for &(x, y) in &edge {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
        let rect = IRect::new(x0, y0, x1 - x0, y1 - y0);
        let mut bits = vec![false; (rect.w * rect.h) as usize];
        for (x, y) in edge {
            bits[((y - y0) * rect.w + (x - x0)) as usize] = true;
        }
        self.selection = Some(rect);
        self.selection_mask = Some(SelectionMask { rect, bits });
        self.set_status(format!(
            "Selected the outline: {} pixels",
            self.selection_mask.as_ref().map_or(0, |m| m.bits.iter().filter(|b| **b).count())
        ));
    }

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

#[cfg(test)]
mod contour_tests {
    use super::*;
    use crate::app::Cmd;
    use crate::doc::Sprite;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    /// A 5×5 sprite with a solid 3×3 square in the middle.
    fn square_app() -> App {
        let mut app = App::new();
        app.doc = Sprite::new(5, 5);
        for y in 1..4 {
            for x in 1..4 {
                app.doc.cel_mut(0, 0).set(x, y, RED);
            }
        }
        app
    }

    #[test]
    fn contour_selects_the_edge_of_the_artwork() {
        let mut app = square_app();
        app.select_contour();
        assert_eq!(app.selection, Some(IRect::new(1, 1, 3, 3)));
        assert!(app.selection_allows(1, 1), "a corner is on the edge");
        assert!(app.selection_allows(2, 1), "an edge pixel is on the edge");
        assert!(!app.selection_allows(2, 2), "the centre is inside the shape");
        let picked = app.selection_mask.as_ref().map(|m| m.bits.iter().filter(|b| **b).count());
        assert_eq!(picked, Some(8));
    }

    #[test]
    fn drawing_is_clipped_to_the_contour_until_deselect() {
        let mut app = square_app();
        app.select_contour();
        app.plot(2, 2, BLUE);
        assert_eq!(app.cel().get(2, 2), RED, "the centre is outside the contour");
        app.plot(1, 1, BLUE);
        assert_eq!(app.cel().get(1, 1), BLUE);
        app.run(Cmd::Deselect);
        assert!(app.selection_mask.is_none());
        app.plot(2, 2, BLUE);
        assert_eq!(app.cel().get(2, 2), BLUE);
    }

    #[test]
    fn an_empty_cel_has_no_contour_to_select() {
        let mut app = App::new();
        app.doc = Sprite::new(4, 4);
        app.select_contour();
        assert_eq!(app.selection, None);
        assert!(app.selection_mask.is_none());
    }

    #[test]
    fn a_click_selects_the_cluster_of_its_colour() {
        let mut app = App::new();
        app.doc = Sprite::new(5, 5);
        // Two red pixels that touch only at a corner, and a blue one far away.
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(1, 1, RED);
        app.doc.cel_mut(0, 0).set(4, 4, BLUE);
        app.fill_diagonal = false;
        app.select_cluster((0, 0));
        assert_eq!(app.selection, Some(IRect::new(0, 0, 1, 1)), "corners do not join in 4-way mode");
        app.fill_diagonal = true;
        app.select_cluster((0, 0));
        assert_eq!(app.selection, Some(IRect::new(0, 0, 2, 2)), "corners join in 8-way mode");
        let picked = app.selection_mask.as_ref().map(|m| m.bits.iter().filter(|b| **b).count());
        assert_eq!(picked, Some(2));
    }

    #[test]
    fn a_click_on_empty_space_clears_the_selection() {
        let mut app = square_app();
        app.select_contour();
        app.select_cluster((0, 0));
        assert_eq!(app.selection, None);
        assert!(app.selection_mask.is_none());
    }
}
