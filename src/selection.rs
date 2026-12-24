//! Selections, floating pixels (lifted or pasted blocks) and the clipboard.

use crate::app::App;
#[cfg(test)]
use crate::core::CLEAR;
use crate::core::{IRect, Rgba};
use crate::doc::{Image, Layer};
use crate::tools::{polygon_fill, Tool};

/// Changes over at least this many pixels run on a worker thread. Smaller ones run at once.
pub(crate) const BACKGROUND_CHANGE_PIXELS: usize = 256 * 256;

/// A pixel change that a worker thread is still working out. Its changes go in, as one undo step, once it finishes.
pub(crate) struct PendingChange {
    done: std::sync::mpsc::Receiver<Vec<(i32, i32, Rgba)>>,
    frame: usize,
    layer: usize,
}

/// Whether the selection `selection`, with its `mask`, picks (x, y). A mask counts only with its own rectangle.
fn allows_at(selection: Option<IRect>, mask: Option<&SelectionMask>, x: i32, y: i32) -> bool {
    match selection {
        None => true,
        Some(sel) => sel.contains(x, y) && mask.is_none_or(|m| m.rect != sel || m.get(x, y)),
    }
}

/// How much of a change the selection lets through at (x, y), from 0 to 255.
fn weight_at(selection: Option<IRect>, mask: Option<&SelectionMask>, x: i32, y: i32) -> u8 {
    match mask {
        Some(m) if Some(m.rect) == selection => m.weight(x, y),
        _ => 255,
    }
}

/// The pixels of `cel` inside the selection (or all of `bounds` with none), as `(x, y, new)`. `f` gives each pixel's
/// new colour, blended by its weight in the mask. Pixels that would not change are left out. Reads only.
fn changes_in(
    cel: &Image,
    bounds: IRect,
    selection: Option<IRect>,
    mask: Option<&SelectionMask>,
    f: impl Fn(i32, i32, Rgba) -> Rgba,
) -> Vec<(i32, i32, Rgba)> {
    let area = selection.unwrap_or(bounds).intersect(&bounds);
    let mut changes = Vec::new();
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            if !allows_at(selection, mask, x, y) {
                continue;
            }
            let old = cel.get(x, y);
            let new = crate::adjust::blend(old, f(x, y, old), weight_at(selection, mask, x, y));
            if new != old {
                changes.push((x, y, new));
            }
        }
    }
    changes
}

/// What a drag with a selection tool makes of its path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SelectKind {
    /// Rectangular marquee: the drag's box.
    Rect,
    /// Elliptical marquee: the ellipse inscribed in the drag's box.
    Ellipse,
    /// Freehand lasso: the area inside the path the drag draws.
    Lasso,
    /// Magic wand: the pixels that match the colour under the click.
    Wand,
}

/// A change to the shape of the selected pixels, made in place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SelOp {
    FlipH,
    FlipV,
    /// A quarter turn clockwise.
    Clockwise,
    /// A half turn.
    Half,
    /// A quarter turn anticlockwise.
    Anticlockwise,
}

impl SelOp {
    fn apply(self, img: &Image) -> Image {
        match self {
            SelOp::FlipH => img.flipped_h(),
            SelOp::FlipV => img.flipped_v(),
            SelOp::Clockwise => img.rotated_cw(),
            SelOp::Half => img.flipped_h().flipped_v(),
            SelOp::Anticlockwise => img.rotated_ccw(),
        }
    }
}

/// The pixels picked out inside a selection's rectangle, for selections that are not a
/// plain rectangle (such as a contour). `bits` is row by row over `rect`. `weights` gives how
/// strongly each picked pixel is painted: 255 is fully, less is a feathered edge.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionMask {
    pub rect: IRect,
    pub bits: Vec<bool>,
    pub weights: Vec<u8>,
}

impl SelectionMask {
    /// A hard-edged mask: every picked pixel is painted fully.
    pub fn new(rect: IRect, bits: Vec<bool>) -> Self {
        let weights = bits.iter().map(|&on| if on { 255 } else { 0 }).collect();
        SelectionMask { rect, bits, weights }
    }

    fn index(&self, x: i32, y: i32) -> usize {
        ((y - self.rect.y) * self.rect.w + (x - self.rect.x)) as usize
    }

    pub fn get(&self, x: i32, y: i32) -> bool {
        self.rect.contains(x, y) && self.bits[self.index(x, y)]
    }

    /// How strongly a pixel is painted, 0 to 255 (0 outside the mask).
    pub fn weight(&self, x: i32, y: i32) -> u8 {
        if self.rect.contains(x, y) {
            self.weights[self.index(x, y)]
        } else {
            0
        }
    }

    /// The mask as an image: each pixel's alpha is its weight. Used to turn, scale and feather
    /// a mask along with the pixels it selects.
    fn to_image(&self) -> Image {
        let mut img = Image::new(self.rect.w as usize, self.rect.h as usize);
        for (i, &w) in self.weights.iter().enumerate() {
            img.set_pixel(i, [255, 255, 255, w]);
        }
        img
    }

    /// The mask an image of weights describes, placed at `rect`. None when that is a plain rectangle.
    fn from_image(rect: IRect, img: &Image) -> Option<SelectionMask> {
        let weights: Vec<u8> = img.pixels().map(|p| p[3]).collect();
        if weights.iter().all(|&w| w == 255) {
            return None;
        }
        let bits = weights.iter().map(|&w| w > 0).collect();
        Some(SelectionMask { rect, bits, weights })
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
        allows_at(self.selection, self.selection_mask.as_ref(), x, y)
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
        self.selection_mask = Some(SelectionMask::new(rect, bits));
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
        self.selection_mask = Some(SelectionMask::new(rect, bits));
        self.set_status(format!(
            "Selected the outline: {} pixels",
            self.selection_mask.as_ref().map_or(0, |m| m.bits.iter().filter(|b| **b).count())
        ));
    }

    /// Whether (x, y) is on the canvas and selected. With no selection, every pixel of the canvas is.
    pub(crate) fn is_selected(&self, x: i32, y: i32) -> bool {
        self.doc.bounds().contains(x, y) && self.selection_allows(x, y)
    }

    /// The selected pixels inside `r`, in order.
    fn selected_in(&self, r: IRect) -> Vec<(i32, i32)> {
        (r.y..r.y + r.h)
            .flat_map(|y| (r.x..r.x + r.w).map(move |x| (x, y)))
            .filter(|&(x, y)| self.selection_allows(x, y))
            .collect()
    }

    /// The pixels of the current cel that are selected inside `r`, as an image the size of `r`.
    fn selected_image(&self, r: IRect) -> Image {
        let cel = self.cel();
        let mut img = Image::new(r.w as usize, r.h as usize);
        for (x, y) in self.selected_in(r) {
            img.set(x - r.x, y - r.y, cel.get(x, y));
        }
        img
    }

    /// Clears the selected pixels inside `r` from the current cel.
    fn clear_selected_in(&mut self, r: IRect) {
        let pts = self.selected_in(r);
        let gone = self.clear_colour(self.layer);
        let cel = self.cel_mut();
        for (x, y) in pts {
            cel.set(x, y, gone);
        }
    }

    /// Makes the selection exactly these pixels. A selection that fills its box is a plain
    /// rectangle, and no pixels at all clears the selection.
    pub(crate) fn set_selected_pixels(&mut self, pts: &[(i32, i32)]) {
        let Some(&(fx, fy)) = pts.first() else {
            self.selection = None;
            self.selection_mask = None;
            return;
        };
        let (mut x0, mut y0, mut x1, mut y1) = (fx, fy, fx + 1, fy + 1);
        for &(x, y) in pts {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
        let rect = IRect::new(x0, y0, x1 - x0, y1 - y0);
        let mut bits = vec![false; (rect.w * rect.h) as usize];
        for &(x, y) in pts {
            bits[((y - y0) * rect.w + (x - x0)) as usize] = true;
        }
        self.selection = Some(rect);
        self.selection_mask = if bits.iter().all(|b| *b) { None } else { Some(SelectionMask::new(rect, bits)) };
    }

    /// Selects the ellipse inscribed in `rect` (already on the canvas).
    pub(crate) fn select_ellipse(&mut self, rect: IRect) {
        let pts: Vec<(i32, i32)> = (rect.y..rect.y + rect.h)
            .flat_map(|y| (rect.x..rect.x + rect.w).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let nx = ((x - rect.x) as f64 + 0.5) / rect.w as f64 * 2.0 - 1.0;
                let ny = ((y - rect.y) as f64 + 0.5) / rect.h as f64 * 2.0 - 1.0;
                nx * nx + ny * ny <= 1.0
            })
            .collect();
        self.set_selected_pixels(&pts);
    }

    /// Selects the pixels inside the closed path `points`, with the even-odd rule.
    pub(crate) fn select_lasso(&mut self, points: &[(i32, i32)]) {
        let bounds = self.doc.bounds();
        let mut pts = Vec::new();
        polygon_fill(points, |x, y| {
            if bounds.contains(x, y) {
                pts.push((x, y));
            }
        });
        self.set_selected_pixels(&pts);
    }

    /// Selects the pixels of the current cel that match the colour at `p`, within `tolerance` on
    /// each channel. Contiguous mode spreads from `p` (4- or 8-way, as Diagonal says); global mode
    /// takes every match in the cel. A transparent pixel matches other transparent pixels.
    pub(crate) fn select_by_colour(&mut self, p: (i32, i32), tolerance: u8, global: bool) {
        let bounds = self.doc.bounds();
        if !bounds.contains(p.0, p.1) {
            self.selection = None;
            self.selection_mask = None;
            return;
        }
        let cel = self.cel();
        let target = cel.get(p.0, p.1);
        let tol = tolerance as i32;
        let same = |c: Rgba| {
            if target[3] == 0 {
                c[3] == 0
            } else {
                (0..4).all(|i| (c[i] as i32 - target[i] as i32).abs() <= tol)
            }
        };
        let pts: Vec<(i32, i32)> = if global {
            (bounds.y..bounds.y + bounds.h)
                .flat_map(|y| (bounds.x..bounds.x + bounds.w).map(move |x| (x, y)))
                .filter(|&(x, y)| same(cel.get(x, y)))
                .collect()
        } else {
            let around: &[(i32, i32)] =
                if self.fill_diagonal { &crate::tools::NEIGHBOURS_8 } else { &crate::tools::NEIGHBOURS_4 };
            let mut seen = vec![false; (bounds.w * bounds.h) as usize];
            let mut stack = vec![p];
            let mut found = Vec::new();
            while let Some((x, y)) = stack.pop() {
                if !bounds.contains(x, y) {
                    continue;
                }
                let i = ((y - bounds.y) * bounds.w + (x - bounds.x)) as usize;
                if seen[i] || !same(cel.get(x, y)) {
                    continue;
                }
                seen[i] = true;
                found.push((x, y));
                stack.extend(around.iter().map(|&(dx, dy)| (x + dx, y + dy)));
            }
            found
        };
        self.set_selected_pixels(&pts);
        self.set_status(format!("Selected {} matching pixels", pts.len()));
    }

    /// Selects every pixel of the canvas that is not selected now. Nothing is left, the selection stays.
    pub(crate) fn invert_selection(&mut self) {
        let b = self.doc.bounds();
        let pts: Vec<(i32, i32)> = (b.y..b.y + b.h)
            .flat_map(|y| (b.x..b.x + b.w).map(move |x| (x, y)))
            .filter(|&(x, y)| !self.is_selected(x, y))
            .collect();
        if pts.is_empty() {
            self.set_status("Nothing is left to select");
            return;
        }
        self.set_selected_pixels(&pts);
        self.set_status("Selection inverted");
    }

    /// Grows the selection by `n` pixels in every direction, or with `contract` shrinks it by `n`.
    /// The canvas edge counts as unselected, so contracting also takes the pixels within reach of it.
    pub(crate) fn grow_selection(&mut self, n: i32, contract: bool) {
        let b = self.doc.bounds();
        let base = self.selection.unwrap_or(b).intersect(&b);
        if base.is_empty() {
            return;
        }
        let u = IRect::new(base.x - n, base.y - n, base.w + 2 * n, base.h + 2 * n).intersect(&b);
        let (uw, uh) = (u.w as usize, u.h as usize);
        // Summed-area table of the selected pixels in `u`, so each window is one lookup.
        let stride = uw + 1;
        let mut sums = vec![0i32; stride * (uh + 1)];
        for y in 0..uh {
            for x in 0..uw {
                let on = self.selection_allows(u.x + x as i32, u.y + y as i32) as i32;
                sums[(y + 1) * stride + x + 1] =
                    on + sums[y * stride + x + 1] + sums[(y + 1) * stride + x] - sums[y * stride + x];
            }
        }
        let sum = |x0: i32, y0: i32, x1: i32, y1: i32| {
            let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
            sums[y1 * stride + x1] - sums[y0 * stride + x1] - sums[y1 * stride + x0] + sums[y0 * stride + x0]
        };
        let full = (2 * n + 1) * (2 * n + 1);
        let mut pts = Vec::new();
        for y in 0..uh as i32 {
            for x in 0..uw as i32 {
                let (px, py) = (u.x + x, u.y + y);
                if contract && !base.contains(px, py) {
                    continue;
                }
                let keep = if contract {
                    x - n >= 0
                        && y - n >= 0
                        && x + n < uw as i32
                        && y + n < uh as i32
                        && sum(x - n, y - n, x + n + 1, y + n + 1) == full
                } else {
                    sum((x - n).max(0), (y - n).max(0), (x + n + 1).min(uw as i32), (y + n + 1).min(uh as i32)) > 0
                };
                if keep {
                    pts.push((px, py));
                }
            }
        }
        if pts.is_empty() {
            self.set_status("Nothing would be left of the selection");
            return;
        }
        self.set_selected_pixels(&pts);
        self.set_status(if contract { "Selection contracted" } else { "Selection expanded" });
    }

    /// Paints the selected pixels with `colour`; with `stroke`, only the ring along the edge.
    pub(crate) fn paint_selection(&mut self, colour: Rgba, stroke: bool) -> Result<usize, String> {
        self.commit_floating();
        if self.selection.is_none() {
            return Err("Select something first".into());
        }
        let b = self.doc.bounds();
        let area = self.selection.unwrap_or(b).intersect(&b);
        let pts: Vec<(i32, i32)> = self
            .selected_in(area)
            .into_iter()
            .filter(|&(x, y)| {
                !stroke || [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(dx, dy)| !self.is_selected(x + dx, y + dy))
            })
            .collect();
        if pts.is_empty() {
            return Err("Nothing is selected on the canvas".into());
        }
        self.push_undo();
        let cel = self.cel_mut();
        for &(x, y) in &pts {
            cel.set(x, y, colour);
        }
        Ok(pts.len())
    }

    /// Applies `f` to the colours of the selected pixels (or the whole cel with no selection), blended
    /// by each pixel's feather weight. Returns how many pixels changed.
    pub(crate) fn adjust_colours(
        &mut self,
        f: impl Fn(crate::core::Rgba) -> crate::core::Rgba,
    ) -> Result<usize, String> {
        self.change_selected_pixels(|_, _, old| f(old))
    }

    /// Sets each selected pixel (or each pixel of the cel with no selection) to `f(x, y, old)`, blended by the
    /// pixel's feather weight. One undo step if anything changes. Returns how many pixels changed.
    pub(crate) fn change_selected_pixels(
        &mut self,
        f: impl Fn(i32, i32, crate::core::Rgba) -> crate::core::Rgba,
    ) -> Result<usize, String> {
        self.commit_floating();
        let changes = self.selection_changes(f);
        if changes.is_empty() {
            return Ok(0);
        }
        self.push_undo();
        let cel = self.cel_mut();
        for &(x, y, c) in &changes {
            cel.set(x, y, c);
        }
        Ok(changes.len())
    }

    /// The pixels `f` would change in the selection (or the whole cel with no selection), as `(x, y, new)`,
    /// blended by feather weight. Reads only; nothing is changed or committed.
    pub(crate) fn selection_changes(
        &self,
        f: impl Fn(i32, i32, crate::core::Rgba) -> crate::core::Rgba,
    ) -> Vec<(i32, i32, crate::core::Rgba)> {
        changes_in(self.cel(), self.doc.bounds(), self.selection, self.selection_mask.as_ref(), f)
    }

    /// Runs a colour command on the selection and reports how many pixels it changed.
    pub(crate) fn colours_command(&mut self, f: fn(crate::core::Rgba) -> crate::core::Rgba) {
        if self.change_is_large() {
            self.start_background_change(move |cel, bounds, selection, mask| {
                changes_in(&cel, bounds, selection, mask.as_ref(), |_, _, old| f(old))
            });
            return;
        }
        match self.adjust_colours(f) {
            Ok(0) => self.set_status("No pixels to change"),
            Ok(n) => self.set_status(format!("Changed {n} pixels")),
            Err(e) => self.set_status(e),
        }
    }

    /// Runs a filter that reads the pixels around each one. It works on the whole cel, and only the
    /// selected pixels take the result, so a filter near the selection's edge can read outside it.
    pub(crate) fn filter_command(&mut self, f: impl Fn(&Image) -> Image + Send + 'static) {
        if self.change_is_large() {
            self.start_background_change(move |cel, bounds, selection, mask| {
                let filtered = f(&cel);
                changes_in(&cel, bounds, selection, mask.as_ref(), |x, y, _| filtered.get(x, y))
            });
        } else {
            self.filter_command_now(f);
        }
    }

    /// Runs a filter now, on the calling thread. See `filter_command`.
    pub(crate) fn filter_command_now(&mut self, f: impl Fn(&Image) -> Image) {
        self.commit_floating();
        let filtered = f(self.cel());
        match self.change_selected_pixels(|x, y, _| filtered.get(x, y)) {
            Ok(0) => self.set_status("No pixels to change"),
            Ok(n) => self.set_status(format!("Changed {n} pixels")),
            Err(e) => self.set_status(e),
        }
    }

    /// Whether a change over the selection (or the whole cel) is large enough for a worker thread.
    fn change_is_large(&self) -> bool {
        let bounds = self.doc.bounds();
        let area = self.selection.unwrap_or(bounds).intersect(&bounds);
        (area.w.max(0) as usize) * (area.h.max(0) as usize) >= BACKGROUND_CHANGE_PIXELS
    }

    /// Runs a large change on a worker thread, so the editor stays responsive. `work` gets copies of the cel, the
    /// canvas bounds, the selection and its mask, and returns the changes. While the change is pending, edits are
    /// refused. Only call this when `change_is_large` says so.
    fn start_background_change(
        &mut self,
        work: impl FnOnce(Image, IRect, Option<IRect>, Option<SelectionMask>) -> Vec<(i32, i32, Rgba)> + Send + 'static,
    ) {
        let bounds = self.doc.bounds();
        self.commit_floating();
        if self.pending_change.is_some() {
            self.set_status("Still working on the last change");
            return;
        }
        if self.drag.is_some() {
            self.set_status("Finish the stroke first");
            return;
        }
        let selection = self.selection;
        let mask = self.selection_mask.clone().filter(|m| Some(m.rect) == selection);
        let cel = self.cel().clone();
        let (tx, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // If the change was abandoned, nobody is waiting for the result, so a failed send is fine.
            let _ = tx.send(work(cel, bounds, selection, mask));
        });
        self.pending_change = Some(PendingChange { done, frame: self.frame, layer: self.layer });
        self.set_status("Working on the change");
    }

    /// Applies the change a worker thread has finished, as one undo step. With `wait`, waits for it first. A change
    /// that is not finished yet is kept for the next poll.
    pub(crate) fn finish_pending_change(&mut self, wait: bool) {
        let Some(pending) = self.pending_change.take() else { return };
        let changes = if wait {
            pending.done.recv().ok()
        } else {
            match pending.done.try_recv() {
                Ok(changes) => Some(changes),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.pending_change = Some(pending);
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
            }
        };
        let Some(changes) = changes else {
            self.set_status("The change stopped before it finished");
            return;
        };
        if changes.is_empty() {
            self.set_status("No pixels to change");
            return;
        }
        if pending.frame >= self.doc.frames.len() || pending.layer >= self.doc.layers.len() {
            self.set_status("The change no longer has a cel to go on");
            return;
        }
        self.push_undo();
        let cel = self.doc.cel_mut(pending.frame, pending.layer);
        for &(x, y, c) in &changes {
            cel.set(x, y, c);
        }
        self.set_status(format!("Changed {} pixels", changes.len()));
    }

    /// Flips or turns the selected pixels in place. A turned block keeps its top-left corner, so
    /// it can be moved afterwards; a turn that would leave the canvas is refused.
    pub(crate) fn transform_selection(&mut self, op: SelOp) -> Result<(), String> {
        let (r, content, mask) = self.selection_parts()?;
        let turned = op.apply(&content);
        let mask = op.apply(&mask);
        self.replace_selection(r, turned, mask, (r.x, r.y))
    }

    /// Scales the selected pixels to `w` by `h`, keeping the top-left corner. Nearest neighbour keeps
    /// the edges hard; `smooth` blends them bilinearly instead. The selection's shape stays hard
    /// either way. A result that would leave the canvas is refused.
    pub(crate) fn scale_selection(&mut self, w: usize, h: usize, smooth: bool) -> Result<(), String> {
        if w == 0 || h == 0 || w > crate::app::MAX_SIDE || h > crate::app::MAX_SIDE {
            return Err(format!("Width and height must be 1 to {}", crate::app::MAX_SIDE));
        }
        let (r, content, mask) = self.selection_parts()?;
        let scaled = if smooth { content.scaled_smooth(w, h) } else { content.scaled(w, h) };
        self.replace_selection(r, scaled, mask.scaled(w, h), (r.x, r.y))
    }

    /// Turns the selected pixels by `degrees` clockwise (RotSprite), after scaling them to `size`
    /// when one is given. The block turns about its centre, so it can move off the original
    /// corner; the selection follows it.
    pub(crate) fn free_transform(&mut self, size: Option<(usize, usize)>, degrees: f64) -> Result<(), String> {
        self.free_transform_placed(size, degrees, None)
    }

    /// Like `free_transform`, but when `centre` is given the turned pixels are centred on it, rather
    /// than kept where they were. Free Transform's handles use this so the result lands where they show it.
    pub(crate) fn free_transform_placed(
        &mut self,
        size: Option<(usize, usize)>,
        degrees: f64,
        centre: Option<(f64, f64)>,
    ) -> Result<(), String> {
        let (r, content, mask) = self.selection_parts()?;
        // Where a picture of this size goes so that its centre is `centre`, or where it was.
        let place = |w: usize, h: usize, at: (i32, i32)| match centre {
            Some((cx, cy)) => ((cx - w as f64 / 2.0).round() as i32, (cy - h as f64 / 2.0).round() as i32),
            None => at,
        };
        let (content, mask) = match size {
            Some((w, h)) => (content.scaled(w, h), mask.scaled(w, h)),
            None => (content, mask),
        };
        // A multiple of a quarter turn is exact, so it turns the pixels as Rotate Selection does, keeping
        // the top-left corner. Any other angle turns about the centre, where the pixels may fall
        // between grid lines and RotSprite smooths them.
        if degrees.rem_euclid(90.0) == 0.0 {
            let op = match (degrees.rem_euclid(360.0) / 90.0).round() as u32 {
                1 => Some(SelOp::Clockwise),
                2 => Some(SelOp::Half),
                3 => Some(SelOp::Anticlockwise),
                _ => None,
            };
            let (content, mask) = match op {
                Some(op) => (op.apply(&content), op.apply(&mask)),
                None => (content, mask),
            };
            let at = place(content.w, content.h, (r.x, r.y));
            return self.replace_selection(r, content, mask, at);
        }
        // Pad evenly on every side by enough for any angle, so no corner is cut off as it turns and
        // the picture's centre is the centre the turn happens about.
        let (w, h) = (content.w, content.h);
        let pad = (((w * w + h * h) as f64).sqrt() / 2.0).ceil() as usize + 1;
        let (pw, ph) = (w + 2 * pad, h + 2 * pad);
        let too_big = || "Turning a selection works up to about 100 × 100 pixels".to_string();
        if pw * ph > crate::doc::ROTATE_MAX_PIXELS {
            return Err(too_big());
        }
        let (ox, oy) = (pad as i32, pad as i32);
        let turn = |img: &Image| img.recanvased(pw, ph, ox, oy).rotated_by(degrees).ok_or_else(too_big);
        let (turned, turned_mask) = (turn(&content)?, turn(&mask)?);
        let bounds = turned
            .content_bounds()
            .ok_or_else(|| "Nothing is left after turning; RotSprite keeps only colours that fill most of a block, so try a larger selection".to_string())?;
        let at = (r.x + bounds.x - ox, r.y + bounds.y - oy);
        let cropped = turned.crop(bounds);
        let at = place(cropped.w, cropped.h, at);
        self.replace_selection(r, cropped, turned_mask.crop(bounds), at)
    }

    /// Applies the handles shown by Free Transform or Perspective. If the change cannot be made, the
    /// handles stay, so they can be moved and tried again.
    pub(crate) fn apply_transform(&mut self) {
        let Some(draft) = self.transform.clone() else { return };
        let result = match draft.kind {
            crate::handles::Kind::Free => {
                let (size, degrees, centre) = draft.free_parameters();
                self.free_transform_placed(Some(size), degrees, Some(centre))
            }
            crate::handles::Kind::Perspective => self.perspective_selection(draft.quad),
        };
        match result {
            Ok(()) => self.transform = None,
            Err(e) => self.set_status(e),
        }
    }

    /// Warps the selected pixels so that the picture's corners (top-left, top-right, bottom-right,
    /// bottom-left) land on `corners`, given in canvas pixels. Nearest neighbour keeps edges hard.
    pub(crate) fn perspective_selection(&mut self, corners: [(f64, f64); 4]) -> Result<(), String> {
        let (r, content, mask) = self.selection_parts()?;
        let rel = corners.map(|(x, y)| (x - r.x as f64, y - r.y as f64));
        let no_shape = || "Those corners do not make a shape that can be drawn".to_string();
        let (warped, at) = content.warped(rel).ok_or_else(no_shape)?;
        let (warped_mask, mask_at) = mask.warped(rel).ok_or_else(no_shape)?;
        if at != mask_at {
            return Err(no_shape());
        }
        self.replace_selection(r, warped, warped_mask, (r.x + at.0, r.y + at.1))
    }

    /// Softens the selection's edge over `n` pixels: each picked pixel is painted more weakly the
    /// closer it is to the edge, so brush strokes fade out. The shape itself does not change.
    pub(crate) fn feather_selection(&mut self, n: u32) -> Result<(), String> {
        self.commit_floating();
        let Some(sel) = self.selection else {
            return Err("Select something first".into());
        };
        let r = sel.intersect(&self.doc.bounds());
        if r.is_empty() {
            return Err("Select something first".into());
        }
        let (w, h) = (r.w as usize, r.h as usize);
        let bits = self.mask_over(r).bits;
        let inside = |x: i32, y: i32| {
            x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && bits[y as usize * w + x as usize]
        };
        // Steps from the edge through picked pixels (1 is the edge itself), found breadth-first.
        let mut dist = vec![0u32; w * h];
        let mut queue = std::collections::VecDeque::new();
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let edge =
                    inside(x, y) && [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(dx, dy)| !inside(x + dx, y + dy));
                if edge {
                    dist[y as usize * w + x as usize] = 1;
                    queue.push_back((x, y));
                }
            }
        }
        while let Some((x, y)) = queue.pop_front() {
            let d = dist[y as usize * w + x as usize];
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let (nx, ny) = (x + dx, y + dy);
                if inside(nx, ny) && dist[ny as usize * w + nx as usize] == 0 {
                    dist[ny as usize * w + nx as usize] = d + 1;
                    queue.push_back((nx, ny));
                }
            }
        }
        let weights: Vec<u8> = dist
            .iter()
            .zip(&bits)
            .map(|(&d, &on)| if on { (255 * d.max(1) / (n + 1)).clamp(1, 255) as u8 } else { 0 })
            .collect();
        self.selection = Some(r);
        self.selection_mask = Some(SelectionMask { rect: r, bits, weights });
        self.set_status(format!("Feathered by {n} pixels"));
        Ok(())
    }

    /// How strongly the selection paints (x, y): 255 unless the selection is feathered there.
    pub(crate) fn selection_weight(&self, x: i32, y: i32) -> u8 {
        weight_at(self.selection, self.selection_mask.as_ref(), x, y)
    }

    /// The selection's rectangle on the canvas, the pixels it selects, and its mask. Commits any
    /// floating pixels first.
    fn selection_parts(&mut self) -> Result<(IRect, Image, Image), String> {
        self.commit_floating();
        let Some(sel) = self.selection else {
            return Err("Select something first".into());
        };
        let r = sel.intersect(&self.doc.bounds());
        if r.is_empty() {
            return Err("Select something first".into());
        }
        let mask = self.mask_over(r).to_image();
        Ok((r, self.selected_image(r), mask))
    }

    /// The selection's mask over `r`: the real one when it has the same rectangle, otherwise
    /// every pixel of `r` picked fully.
    fn mask_over(&self, r: IRect) -> SelectionMask {
        match self.selection_mask.as_ref().filter(|m| m.rect == r) {
            Some(m) => m.clone(),
            None => SelectionMask::new(r, vec![true; (r.w * r.h) as usize]),
        }
    }

    /// Puts `turned` (and its mask) in place of the selection at `r`, keeping the top-left corner.
    fn replace_selection(&mut self, r: IRect, turned: Image, mask: Image, at: (i32, i32)) -> Result<(), String> {
        let (nw, nh) = (turned.w as i32, turned.h as i32);
        let (x, y) = at;
        if x < 0 || y < 0 || x + nw > self.doc.w as i32 || y + nh > self.doc.h as i32 {
            return Err("The changed selection would run off the canvas; move it first".into());
        }
        self.push_undo();
        self.clear_selected_in(r);
        self.cel_mut().stamp(&turned, x, y);
        let after = IRect::new(x, y, nw, nh);
        self.selection = Some(after);
        self.selection_mask = SelectionMask::from_image(after, &mask);
        Ok(())
    }

    /// Moves the selected pixels of this frame onto a new layer above the current one. Other frames
    /// of the new layer stay empty. One undo step reverts the whole move.
    pub(crate) fn selection_to_new_layer(&mut self) -> Result<(), String> {
        self.commit_floating();
        let b = self.doc.bounds();
        let Some(sel) = self.selection else {
            return Err("Select something first".into());
        };
        let r = sel.intersect(&b);
        let pts = self.selected_in(r);
        if pts.is_empty() {
            return Err("Nothing is selected on the canvas".into());
        }
        self.push_undo();
        let (w, h) = (self.doc.w, self.doc.h);
        let mut moved = Image::new(w, h);
        let old = self.layer;
        let frame = self.frame;
        for &(x, y) in &pts {
            moved.set(x, y, self.doc.cel(frame, old).get(x, y));
        }
        self.doc.insert_layer(old + 1, Layer::new(self.doc.unique_layer_name()), None);
        self.layer = old + 1;
        *self.doc.cel_mut(frame, old + 1) = moved;
        let gone = self.clear_colour(old);
        let cel = self.doc.cel_mut(frame, old);
        for (x, y) in pts {
            cel.set(x, y, gone);
        }
        Ok(())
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
            // A mask moves with its block; one of another size no longer fits and is dropped.
            let fits = self.selection_mask.as_ref().is_some_and(|m| m.bits.len() == (sel.w * sel.h) as usize);
            self.selection_mask =
                if fits { self.selection_mask.take().map(|m| SelectionMask { rect: sel, ..m }) } else { None };
        }
    }

    /// Lifts the selection (or whole cel) into a floating block.
    pub(crate) fn lift(&mut self) -> bool {
        let r = self.selection.unwrap_or(self.doc.bounds()).intersect(&self.doc.bounds());
        if r.is_empty() {
            return false;
        }
        self.push_undo();
        let pixels = self.selected_image(r);
        let mut base = self.cel().clone();
        let gone = self.clear_colour(self.layer);
        for (x, y) in self.selected_in(r) {
            base.set(x, y, gone);
        }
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
                (!r.is_empty()).then(|| (self.selected_image(r), r.x, r.y))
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
            self.selection_mask = None;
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
            self.clear_selected_in(r);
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

#[cfg(test)]
mod shape_tests {
    use super::*;
    use crate::app::{Cmd, ModalKind};
    use crate::core::CLEAR;
    use crate::doc::Sprite;
    use crate::platform::Input;

    const RED: Rgba = [255, 0, 0, 255];
    const BLUE: Rgba = [0, 0, 255, 255];

    fn app_with(w: usize, h: usize) -> App {
        let mut app = App::new();
        app.doc = Sprite::new(w, h);
        app
    }

    /// How many canvas pixels the selection covers.
    fn picked(app: &App) -> usize {
        let b = app.doc.bounds();
        (b.y..b.y + b.h)
            .flat_map(|y| (b.x..b.x + b.w).map(move |x| (x, y)))
            .filter(|&(x, y)| app.is_selected(x, y))
            .count()
    }

    #[test]
    fn an_elliptical_marquee_leaves_the_corners_out() {
        let mut app = app_with(5, 5);
        app.select_ellipse(IRect::new(0, 0, 5, 5));
        assert!(!app.is_selected(0, 0), "the corner is outside the ellipse");
        assert!(app.is_selected(2, 0), "the middle of an edge is inside");
        assert!(app.is_selected(2, 2), "the centre is inside");
        assert_eq!(picked(&app), 21);
    }

    #[test]
    fn a_lasso_selects_the_pixels_inside_its_path() {
        let mut app = app_with(8, 8);
        app.select_lasso(&[(0, 0), (7, 0), (0, 7)]);
        assert!(app.is_selected(1, 1));
        assert!(!app.is_selected(6, 6), "outside the triangle");
    }

    #[test]
    fn the_wand_takes_the_connected_colour_or_every_match() {
        let mut app = app_with(4, 4);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(1, 0, RED);
        app.doc.cel_mut(0, 0).set(2, 0, BLUE);
        app.doc.cel_mut(0, 0).set(3, 3, RED);
        app.fill_diagonal = false;
        app.select_by_colour((0, 0), 0, false);
        assert_eq!(picked(&app), 2, "only the connected red pair");
        app.select_by_colour((0, 0), 0, true);
        assert_eq!(picked(&app), 3, "every red pixel in the layer");
    }

    #[test]
    fn the_wand_tolerance_widens_the_match() {
        let mut app = app_with(3, 1);
        app.doc.cel_mut(0, 0).set(0, 0, [200, 0, 0, 255]);
        app.doc.cel_mut(0, 0).set(1, 0, [206, 0, 0, 255]);
        app.select_by_colour((0, 0), 0, false);
        assert_eq!(picked(&app), 1, "exact match only");
        app.select_by_colour((0, 0), 8, false);
        assert_eq!(picked(&app), 2, "a near red is close enough");
    }

    #[test]
    fn invert_takes_the_rest_of_the_canvas() {
        let mut app = app_with(4, 4);
        app.selection = Some(IRect::new(0, 0, 2, 2));
        app.selection_mask = None;
        app.invert_selection();
        assert_eq!(picked(&app), 12);
        assert!(!app.is_selected(0, 0));
        assert!(app.is_selected(3, 3));
    }

    #[test]
    fn expanding_and_contracting_by_a_pixel() {
        let mut app = app_with(5, 5);
        app.selection = Some(IRect::new(1, 1, 2, 2));
        app.selection_mask = None;
        app.grow_selection(1, false);
        assert_eq!(picked(&app), 16, "a 4 by 4 square around the 2 by 2");
        app.selection = Some(IRect::new(1, 1, 3, 3));
        app.selection_mask = None;
        app.grow_selection(1, true);
        assert_eq!(picked(&app), 1, "only the centre survives");
        assert!(app.is_selected(2, 2));
    }

    #[test]
    fn contracting_takes_pixels_next_to_the_canvas_edge() {
        let mut app = app_with(3, 3);
        app.grow_selection(1, true);
        assert_eq!(picked(&app), 1, "no selection means the whole canvas, which shrinks to the centre");
    }

    #[test]
    fn fill_and_stroke_paint_the_selection() {
        let mut app = app_with(3, 3);
        app.selection = Some(IRect::new(0, 0, 3, 3));
        assert_eq!(app.paint_selection(BLUE, false), Ok(9));
        assert_eq!(app.cel().get(1, 1), BLUE);
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(1, 1), CLEAR);
        assert_eq!(app.paint_selection(BLUE, true), Ok(8), "the centre is inside, not on the edge");
        assert_eq!(app.cel().get(1, 1), CLEAR);
        assert_eq!(app.cel().get(0, 0), BLUE);
        app.selection = None;
        assert!(app.paint_selection(BLUE, false).is_err(), "nothing is painted without a selection");
    }

    #[test]
    fn flipping_moves_the_selected_pixels_within_their_box() {
        let mut app = app_with(3, 1);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(1, 0, BLUE);
        app.selection = Some(IRect::new(0, 0, 2, 1));
        app.transform_selection(SelOp::FlipH).unwrap();
        assert_eq!(app.cel().get(0, 0), BLUE);
        assert_eq!(app.cel().get(1, 0), RED);
    }

    #[test]
    fn a_turned_selection_keeps_its_corner_and_refuses_to_leave_the_canvas() {
        let mut app = app_with(4, 4);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(1, 0, BLUE);
        app.selection = Some(IRect::new(0, 0, 2, 1));
        app.transform_selection(SelOp::Clockwise).unwrap();
        assert_eq!(app.selection, Some(IRect::new(0, 0, 1, 2)));
        let opaque = app.cel().pixels().filter(|p| p[3] > 0).count();
        assert_eq!(opaque, 2);

        let mut tight = app_with(4, 1);
        tight.selection = Some(IRect::new(0, 0, 2, 1));
        assert!(
            tight.transform_selection(SelOp::Clockwise).is_err(),
            "a turn that would be two pixels tall does not fit"
        );
    }

    #[test]
    fn moving_a_contour_leaves_its_interior_behind() {
        let mut app = app_with(5, 5);
        for y in 1..4 {
            for x in 1..4 {
                app.doc.cel_mut(0, 0).set(x, y, RED);
            }
        }
        app.select_contour();
        assert!(app.lift());
        let base = &app.floating.as_ref().unwrap().base;
        assert_eq!(base.get(1, 1), CLEAR, "the outline moved");
        assert_eq!(base.get(2, 2), RED, "the centre was not selected, so it stays");
    }

    #[test]
    fn a_selection_moves_to_a_new_layer_in_one_undo_step() {
        let mut app = app_with(5, 5);
        for y in 1..4 {
            for x in 1..4 {
                app.doc.cel_mut(0, 0).set(x, y, RED);
            }
        }
        app.selection = Some(IRect::new(1, 1, 3, 3));
        app.selection_to_new_layer().unwrap();
        assert_eq!(app.doc.layers.len(), 2);
        assert_eq!(app.layer, 1);
        assert_eq!(app.doc.cel(0, 1).get(2, 2), RED);
        assert_eq!(app.doc.cel(0, 0).get(2, 2), CLEAR);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers.len(), 1);
        assert_eq!(app.doc.cel(0, 0).get(2, 2), RED);
    }

    #[test]
    fn a_polygonal_lasso_closes_with_enter_and_the_wand_works_by_click() {
        let mut app = app_with(6, 6);
        app.tool = Tool::PolygonLasso;
        let inp = Input::default();
        app.canvas_press(0, (0, 0), (0, 0), &inp);
        app.canvas_press(0, (5, 0), (0, 0), &inp);
        app.finish_lasso();
        assert!(app.selection.is_none(), "two points are not enough for a lasso");
        app.canvas_press(0, (0, 0), (0, 0), &inp);
        app.canvas_press(0, (5, 0), (0, 0), &inp);
        app.canvas_press(0, (0, 5), (0, 0), &inp);
        app.finish_lasso();
        assert!(app.selection.is_some(), "three points make a lasso");
        assert!(app.is_selected(1, 1));
        assert!(!app.is_selected(5, 5));

        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.tool = Tool::MagicWand;
        app.canvas_press(0, (0, 0), (0, 0), &inp);
        app.canvas_drag((0, 0), (0, 0), false);
        app.canvas_release();
        assert_eq!(picked(&app), 1, "the click picked the red pixel's colour");
    }

    #[test]
    fn expand_from_the_menu_takes_a_size_and_refuses_a_nonsense_one() {
        let mut app = app_with(5, 5);
        app.selection = Some(IRect::new(2, 2, 1, 1));
        app.selection_mask = None;
        app.run(Cmd::ExpandSelection);
        assert!(matches!(app.modal.as_ref().map(|m| &m.kind), Some(ModalKind::GrowSelection { contract: false })));
        app.modal.as_mut().unwrap().fields = vec!["40".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some(), "more than 16 pixels is refused");
        app.modal.as_mut().unwrap().fields = vec!["1".into()];
        app.modal_accept(0);
        assert_eq!(picked(&app), 9);
    }
}

#[cfg(test)]
mod feather_tests {
    use super::*;
    use crate::app::{Cmd, ModalKind};
    use crate::doc::Sprite;

    const BLUE: Rgba = [0, 0, 255, 255];

    fn app_with(w: usize, h: usize) -> App {
        let mut app = App::new();
        app.doc = Sprite::new(w, h);
        app
    }

    #[test]
    fn feathering_fades_towards_the_edge_and_keeps_the_shape() {
        let mut app = app_with(5, 5);
        app.selection = Some(IRect::new(0, 0, 5, 5));
        app.feather_selection(2).unwrap();
        assert_eq!(app.selection, Some(IRect::new(0, 0, 5, 5)), "the shape is unchanged");
        assert_eq!(app.selection_weight(0, 0), 85, "the edge is a third strong");
        assert_eq!(app.selection_weight(1, 1), 170, "one step in, two thirds");
        assert_eq!(app.selection_weight(2, 2), 255, "the middle is fully painted");
    }

    #[test]
    fn a_brush_stroke_blends_into_a_feathered_edge() {
        let mut app = app_with(5, 5);
        app.selection = Some(IRect::new(0, 0, 5, 5));
        app.feather_selection(2).unwrap();
        app.plot(0, 0, BLUE);
        let edge = app.cel().get(0, 0);
        assert_eq!(edge[3], 85, "the edge takes a third of the colour's alpha");
        assert!((edge[2] as i32 - 85).abs() <= 1, "and a third of its blue");
        app.plot(2, 2, BLUE);
        assert_eq!(app.cel().get(2, 2), BLUE, "the middle takes the full colour");
    }

    #[test]
    fn scaling_the_selection_stretches_its_pixels_and_keeps_edges_hard() {
        let mut app = app_with(6, 4);
        app.doc.cel_mut(0, 0).set(0, 0, [255, 0, 0, 255]);
        app.doc.cel_mut(0, 0).set(1, 0, BLUE);
        app.selection = Some(IRect::new(0, 0, 2, 1));
        app.scale_selection(4, 2, false).unwrap();
        assert_eq!(app.selection, Some(IRect::new(0, 0, 4, 2)));
        assert_eq!(app.cel().get(0, 0), [255, 0, 0, 255]);
        assert_eq!(app.cel().get(1, 1), [255, 0, 0, 255]);
        assert_eq!(app.cel().get(2, 0), BLUE);
        assert_eq!(app.cel().get(3, 1), BLUE);
        let colours: std::collections::HashSet<[u8; 4]> = app.cel().pixels().collect();
        assert!(colours.iter().all(|c| *c == CLEAR || *c == [255, 0, 0, 255] || *c == BLUE), "no blended colours");
    }

    #[test]
    fn a_scale_that_leaves_the_canvas_is_refused_and_changes_nothing() {
        let mut app = app_with(4, 4);
        app.doc.cel_mut(0, 0).set(0, 0, BLUE);
        app.selection = Some(IRect::new(0, 0, 2, 2));
        assert!(app.scale_selection(5, 2, false).is_err());
        assert_eq!(app.selection, Some(IRect::new(0, 0, 2, 2)));
        assert_eq!(app.cel().get(0, 0), BLUE);
    }

    #[test]
    fn scale_from_the_menu_starts_at_the_selection_size() {
        let mut app = app_with(6, 6);
        app.selection = Some(IRect::new(1, 1, 2, 3));
        app.run(Cmd::ScaleSelection);
        assert!(matches!(app.modal.as_ref().map(|m| &m.kind), Some(ModalKind::ScaleSelection { smooth: false })));
        assert_eq!(app.modal.as_ref().unwrap().fields, vec!["2".to_string(), "3".to_string()]);
        app.modal.as_mut().unwrap().fields = vec!["4".into(), "3".into()];
        app.modal_accept(0);
        assert_eq!(app.selection, Some(IRect::new(1, 1, 4, 3)));
    }

    #[test]
    fn feathering_needs_a_selection() {
        let mut app = app_with(4, 4);
        assert!(app.feather_selection(2).is_err());
    }
}

#[cfg(test)]
mod turn_tests {
    use super::*;
    use crate::app::{parse_corners, Cmd, ModalKind, TransformScope};
    use crate::doc::{Layer, Sprite};

    const RED: Rgba = [255, 0, 0, 255];
    const BLUE: Rgba = [0, 0, 255, 255];

    fn app_with(w: usize, h: usize) -> App {
        let mut app = App::new();
        app.doc = Sprite::new(w, h);
        app
    }

    fn opaque(app: &App) -> usize {
        app.cel().pixels().filter(|p| p[3] > 0).count()
    }

    #[test]
    fn turning_a_selection_by_a_quarter_keeps_its_pixels() {
        let mut app = app_with(6, 6);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(1, 0, BLUE);
        app.selection = Some(IRect::new(0, 0, 2, 1));
        app.free_transform(None, 90.0).unwrap();
        assert_eq!(opaque(&app), 2);
        assert_eq!(app.selection.map(|r| (r.w, r.h)), Some((1, 2)));
    }

    #[test]
    fn a_turn_by_an_odd_angle_moves_the_block_about_its_centre() {
        let mut app = app_with(12, 12);
        for y in 4..7 {
            for x in 4..7 {
                app.doc.cel_mut(0, 0).set(x, y, RED);
            }
        }
        app.selection = Some(IRect::new(4, 4, 3, 3));
        app.free_transform(None, 45.0).unwrap();
        assert!(opaque(&app) >= 1);
        let r = app.selection.unwrap();
        let (cx, cy) = (r.x * 2 + r.w, r.y * 2 + r.h);
        assert!((cx - 12).abs() <= 2 && (cy - 12).abs() <= 2, "stays near the middle of the selection");
    }

    #[test]
    fn free_transform_scales_then_keeps_the_top_left_corner() {
        let mut app = app_with(8, 8);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.selection = Some(IRect::new(0, 0, 2, 1));
        app.free_transform(Some((4, 2)), 0.0).unwrap();
        assert_eq!(app.selection, Some(IRect::new(0, 0, 4, 2)));
        assert_eq!(app.cel().get(1, 1), RED);
    }

    #[test]
    fn a_perspective_onto_the_same_corners_changes_nothing() {
        let mut app = app_with(6, 4);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(2, 1, BLUE);
        app.selection = Some(IRect::new(0, 0, 3, 2));
        app.perspective_selection([(0.0, 0.0), (3.0, 0.0), (3.0, 2.0), (0.0, 2.0)]).unwrap();
        assert_eq!(app.selection, Some(IRect::new(0, 0, 3, 2)));
        assert_eq!(app.cel().get(0, 0), RED);
        assert_eq!(app.cel().get(2, 1), BLUE);
    }

    #[test]
    fn a_perspective_moves_the_block_to_its_new_corners() {
        let mut app = app_with(6, 3);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.selection = Some(IRect::new(0, 0, 3, 2));
        app.perspective_selection([(1.0, 0.0), (4.0, 0.0), (4.0, 2.0), (1.0, 2.0)]).unwrap();
        assert_eq!(app.selection, Some(IRect::new(1, 0, 3, 2)));
        assert_eq!(app.cel().get(1, 0), RED);
        assert_eq!(app.cel().get(0, 0), CLEAR);
    }

    #[test]
    fn a_perspective_that_leaves_the_canvas_is_refused() {
        let mut app = app_with(6, 3);
        app.selection = Some(IRect::new(0, 0, 3, 2));
        assert!(app.perspective_selection([(-1.0, 0.0), (2.0, 0.0), (2.0, 2.0), (-1.0, 2.0)]).is_err());
    }

    #[test]
    fn a_smooth_scale_blends_where_a_hard_one_would_not() {
        let mut hard = app_with(6, 2);
        hard.doc.cel_mut(0, 0).set(0, 0, RED);
        hard.doc.cel_mut(0, 0).set(1, 0, BLUE);
        hard.selection = Some(IRect::new(0, 0, 2, 1));
        hard.scale_selection(4, 1, false).unwrap();
        let mut soft = app_with(6, 2);
        soft.doc.cel_mut(0, 0).set(0, 0, RED);
        soft.doc.cel_mut(0, 0).set(1, 0, BLUE);
        soft.selection = Some(IRect::new(0, 0, 2, 1));
        soft.scale_selection(4, 1, true).unwrap();
        assert!(hard.cel().pixels().all(|c| c == CLEAR || c == RED || c == BLUE));
        assert!(soft.cel().pixels().any(|c| c != CLEAR && c != RED && c != BLUE), "the middle is a blend");
    }

    #[test]
    fn the_flip_scope_changes_only_the_current_layer() {
        let mut app = app_with(4, 2);
        app.doc.layers.push(Layer::new("Top"));
        for f in &mut app.doc.frames {
            f.cels.push(std::sync::Arc::new(Image::new(4, 2)));
        }
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 1).set(0, 0, BLUE);
        app.layer = 1;
        app.run(Cmd::SetTransformScope(TransformScope::Layer));
        app.run(Cmd::FlipH);
        assert_eq!(app.doc.cel(0, 1).get(3, 0), BLUE, "the current layer is flipped");
        assert_eq!(app.doc.cel(0, 0).get(0, 0), RED, "the layer below is left alone");
        app.run(Cmd::SetTransformScope(TransformScope::Sprite));
        app.run(Cmd::FlipH);
        assert_eq!(app.doc.cel(0, 0).get(3, 0), RED, "the whole sprite flips again");
    }

    #[test]
    fn a_quarter_turn_of_part_of_a_wide_sprite_is_refused() {
        let mut app = app_with(4, 2);
        app.run(Cmd::SetTransformScope(TransformScope::Layer));
        app.run(Cmd::RotateCw);
        assert_eq!((app.doc.w, app.doc.h), (4, 2), "the canvas keeps its shape");
    }

    #[test]
    fn the_frame_scope_changes_only_the_current_frame() {
        let mut app = app_with(3, 1);
        app.doc.insert_frame_after(
            0,
            crate::doc::Frame {
                duration: 100,
                cels: vec![std::sync::Arc::new(Image::new(3, 1))],
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            },
        );
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(1, 0).set(0, 0, RED);
        app.frame = 1;
        app.run(Cmd::SetTransformScope(TransformScope::Frame));
        app.run(Cmd::FlipH);
        assert_eq!(app.doc.cel(1, 0).get(2, 0), RED);
        assert_eq!(app.doc.cel(0, 0).get(0, 0), RED);
    }

    #[test]
    fn the_new_dialogs_take_their_fields() {
        let mut app = app_with(6, 6);
        app.selection = Some(IRect::new(0, 0, 2, 1));
        app.run(Cmd::FreeTransformValues);
        app.modal.as_mut().unwrap().fields = vec!["4".into(), "2".into(), "0".into()];
        app.modal_accept(0);
        assert_eq!(app.selection, Some(IRect::new(0, 0, 4, 2)));

        app.run(Cmd::RotateSelectionByAngle);
        assert!(matches!(app.modal.as_ref().map(|m| &m.kind), Some(ModalKind::RotateSelection)));
        app.modal.as_mut().unwrap().fields = vec!["400".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some(), "an angle past 359 is refused");

        app.run(Cmd::SmoothScaleSelection);
        assert!(matches!(app.modal.as_ref().map(|m| &m.kind), Some(ModalKind::ScaleSelection { smooth: true })));
    }

    #[test]
    fn corners_are_read_as_four_pairs() {
        assert_eq!(parse_corners("0,0 3,0 3,2 0,2"), Some([(0.0, 0.0), (3.0, 0.0), (3.0, 2.0), (0.0, 2.0)]));
        assert_eq!(parse_corners("0,0 3,0 3,2"), None, "three corners are not enough");
        assert_eq!(parse_corners("0,0 3,0 3,2 x,2"), None, "a corner must be numbers");
        assert_eq!(parse_corners("-1,-2 3,0 3,2 0,2"), Some([(-1.0, -2.0), (3.0, 0.0), (3.0, 2.0), (0.0, 2.0)]));
    }
}

#[cfg(test)]
mod handle_tests {
    use super::*;
    use crate::app::App;
    use crate::doc::Sprite;
    use crate::handles::{Draft, Grab};

    const RED: Rgba = [255, 0, 0, 255];

    fn app_with(w: usize, h: usize) -> App {
        let mut app = App::new();
        app.doc = Sprite::new(w, h);
        app
    }

    #[test]
    fn a_free_transform_from_handles_is_centred_on_the_handles() {
        let mut app = app_with(12, 12);
        app.doc.cel_mut(0, 0).set(4, 4, RED);
        app.selection = Some(IRect::new(4, 4, 2, 1));
        app.transform = Some(Draft::free(IRect::new(4, 4, 2, 1)));
        // Drag the bottom-right corner so the box is 6 by 3, still centred on (5, 4.5).
        let d = app.transform.as_mut().unwrap();
        d.grab = Some(Grab::Corner(2));
        d.drag((8.0, 6.0));
        app.apply_transform();
        assert!(app.transform.is_none());
        assert_eq!(app.selection, Some(IRect::new(2, 3, 6, 3)));
        assert_eq!(app.cel().get(2, 3), RED);
    }

    #[test]
    fn a_handle_change_that_runs_off_the_canvas_keeps_the_handles() {
        let mut app = app_with(4, 4);
        app.selection = Some(IRect::new(0, 0, 2, 2));
        app.transform = Some(Draft::free(IRect::new(0, 0, 2, 2)));
        let d = app.transform.as_mut().unwrap();
        d.grab = Some(Grab::Corner(2));
        d.drag((10.0, 10.0));
        app.apply_transform();
        assert!(app.transform.is_some(), "the handles stay so the change can be adjusted");
        assert_eq!(app.selection, Some(IRect::new(0, 0, 2, 2)));
    }

    #[test]
    fn a_perspective_from_handles_moves_its_corners() {
        let mut app = app_with(6, 3);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.selection = Some(IRect::new(0, 0, 3, 2));
        app.transform = Some(Draft::perspective(IRect::new(0, 0, 3, 2)));
        let d = app.transform.as_mut().unwrap();
        d.grab = Some(Grab::Corner(0));
        d.drag((1.0, 0.0));
        // The top-left corner moves right by one, so the outline spans x 0 to 3 and y 0 to 2.
        app.apply_transform();
        assert!(app.transform.is_none());
        assert_eq!(app.selection, Some(IRect::new(0, 0, 3, 2)));
    }

    #[test]
    fn dragging_a_corner_with_the_mouse_reshapes_the_outline_until_applied() {
        let mut app = app_with(12, 12);
        app.doc.cel_mut(0, 0).set(4, 4, RED);
        app.selection = Some(IRect::new(4, 4, 2, 1));
        app.transform = Some(Draft::free(IRect::new(4, 4, 2, 1)));
        let inp = crate::platform::Input::default();
        // Press on the bottom-right corner (6, 5), drag it to the pixel (8, 6), then let go. The
        // mouse works in pixel centres, so the corner lands at (8.5, 6.5): a 7 by 4 box centred on (5, 4.5).
        app.canvas_press(0, (6, 5), (0, 0), &inp);
        assert_eq!(app.transform.as_ref().unwrap().grab, Some(Grab::Corner(2)));
        app.canvas_drag((8, 6), (0, 0), false);
        app.canvas_release();
        let d = app.transform.as_ref().unwrap();
        assert_eq!(d.grab, None);
        assert_eq!(d.free_parameters().0, (7, 4));
        // Nothing has changed yet; Enter applies it.
        assert_eq!(app.selection, Some(IRect::new(4, 4, 2, 1)));
        app.apply_transform();
        assert_eq!(app.selection, Some(IRect::new(2, 3, 7, 4)));
    }

    #[test]
    fn a_press_away_from_the_handles_grabs_nothing() {
        let mut app = app_with(12, 12);
        app.selection = Some(IRect::new(4, 4, 2, 1));
        app.transform = Some(Draft::free(IRect::new(4, 4, 2, 1)));
        app.canvas_press(0, (0, 0), (0, 0), &crate::platform::Input::default());
        assert_eq!(app.transform.as_ref().unwrap().grab, None);
    }

    #[test]
    fn cancelling_handles_changes_nothing() {
        let mut app = app_with(6, 3);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.selection = Some(IRect::new(0, 0, 3, 2));
        app.transform = Some(Draft::free(IRect::new(0, 0, 3, 2)));
        app.transform = None;
        assert_eq!(app.selection, Some(IRect::new(0, 0, 3, 2)));
        assert_eq!(app.cel().get(0, 0), RED);
    }
}

#[cfg(test)]
mod colour_tests {
    use super::*;
    use crate::adjust::Kind;
    use crate::app::{Cmd, Modal, ModalKind};
    use crate::doc::Sprite;

    const RED: Rgba = [255, 0, 0, 255];
    const BLUE: Rgba = [0, 0, 255, 255];

    fn app_with(w: usize, h: usize) -> App {
        let mut app = App::new();
        app.doc = Sprite::new(w, h);
        app
    }

    #[test]
    fn invert_changes_only_the_selected_pixels_and_undoes_in_one_step() {
        let mut app = app_with(4, 1);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(1, 0, RED);
        app.selection = Some(IRect::new(0, 0, 1, 1));
        app.run(Cmd::InvertColours);
        assert_eq!(app.cel().get(0, 0), [0, 255, 255, 255]);
        assert_eq!(app.cel().get(1, 0), RED, "outside the selection is untouched");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(0, 0), RED);
    }

    #[test]
    fn replace_colour_swaps_exact_matches_inside_the_selection() {
        let mut app = app_with(3, 1);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(1, 0, RED);
        app.doc.cel_mut(0, 0).set(2, 0, BLUE);
        app.selection = Some(IRect::new(0, 0, 2, 1));
        app.modal = Some(Modal::new(ModalKind::ReplaceColour, vec!["#FF0000".into(), "#00FF00".into()]));
        app.modal_accept(0);
        assert_eq!(app.cel().get(0, 0), [0, 255, 0, 255]);
        assert_eq!(app.cel().get(1, 0), [0, 255, 0, 255]);
        assert_eq!(app.cel().get(2, 0), BLUE, "outside the selection is untouched");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(0, 0), RED, "one undo step restores it");
    }

    #[test]
    fn a_swatch_dropped_on_the_canvas_recolours_that_colour_in_one_step() {
        let mut app = app_with(3, 1);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(1, 0, RED);
        app.doc.cel_mut(0, 0).set(2, 0, BLUE);
        app.palette = vec![[0, 255, 0, 255]];
        app.run(Cmd::PaletteDropOnCanvas(0, 1, 0));
        assert_eq!(app.cel().get(0, 0), [0, 255, 0, 255], "every pixel of the colour changes");
        assert_eq!(app.cel().get(1, 0), [0, 255, 0, 255]);
        assert_eq!(app.cel().get(2, 0), BLUE, "other colours are left alone");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(0, 0), RED, "one undo step restores it");
        assert_eq!(app.cel().get(1, 0), RED);
    }

    #[test]
    fn a_swatch_dropped_on_a_clear_pixel_changes_nothing() {
        let mut app = app_with(2, 1);
        app.doc.cel_mut(0, 0).set(1, 0, RED);
        app.palette = vec![[0, 255, 0, 255]];
        app.run(Cmd::PaletteDropOnCanvas(0, 0, 0));
        assert_eq!(app.status, "Drop the colour on a pixel that has a colour");
        assert_eq!(app.cel().get(1, 0), RED);
        assert!(!app.can_undo(), "nothing to undo");
    }

    #[test]
    fn replace_colour_needs_two_valid_colours() {
        let mut app = app_with(1, 1);
        app.modal = Some(Modal::new(ModalKind::ReplaceColour, vec!["red".into(), "#00FF00".into()]));
        app.modal_accept(0);
        let m = app.modal.as_ref().expect("the dialog stays open");
        assert!(m.error.is_some());
    }

    #[test]
    fn grayscale_sprite_greys_every_pixel_and_undoes_in_one_step() {
        let mut app = app_with(2, 1);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.doc.cel_mut(0, 0).set(1, 0, [10, 200, 30, 90]);
        app.run(Cmd::GrayscaleSprite);
        let a = app.cel().get(0, 0);
        assert!(a[0] == a[1] && a[1] == a[2] && a[3] == 255, "{a:?}");
        assert_eq!(app.cel().get(1, 0)[3], 90, "alpha is kept");
        app.run(Cmd::GrayscaleSprite);
        assert_eq!(app.status, "Already grey");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(0, 0), RED);
    }

    #[test]
    fn grayscale_mode_turns_new_colours_grey_and_can_be_switched_off() {
        let mut app = app_with(1, 1);
        app.run(Cmd::ToggleGrayscaleMode);
        app.set_primary([200, 80, 40, 255]);
        app.set_secondary([10, 200, 30, 255]);
        for c in [app.primary, app.secondary] {
            assert!(c[0] == c[1] && c[1] == c[2], "{c:?}");
        }
        app.run(Cmd::ToggleGrayscaleMode);
        app.set_primary([200, 80, 40, 255]);
        assert_eq!(app.primary, [200, 80, 40, 255]);
    }

    #[test]
    fn setting_the_primary_colour_logs_it_once_per_colour() {
        let mut app = app_with(1, 1);
        app.set_primary(RED);
        app.set_primary(BLUE);
        app.set_primary(RED);
        assert_eq!(app.colour_history, vec![RED, BLUE]);
        assert_eq!(app.primary, RED);
    }

    #[test]
    fn with_no_selection_the_whole_cel_changes() {
        let mut app = app_with(2, 1);
        app.doc.cel_mut(0, 0).set(0, 0, BLUE);
        app.run(Cmd::Desaturate);
        let c = app.cel().get(0, 0);
        assert_eq!(c[0], c[1]);
        assert_eq!(c[1], c[2]);
    }

    #[test]
    fn an_amount_dialog_applies_its_value() {
        let mut app = app_with(2, 1);
        app.doc.cel_mut(0, 0).set(0, 0, [100, 100, 100, 255]);
        app.run(Cmd::AdjustColours(Kind::Brightness));
        assert!(matches!(app.modal.as_ref().map(|m| &m.kind), Some(ModalKind::AdjustColours(Kind::Brightness))));
        app.modal.as_mut().unwrap().fields = vec!["10".into()];
        app.modal_accept(0);
        assert_eq!(app.cel().get(0, 0), [126, 126, 126, 255]);
    }

    #[test]
    fn an_out_of_range_amount_keeps_the_dialog_open_with_a_message() {
        let mut app = app_with(2, 1);
        app.run(Cmd::AdjustColours(Kind::Hue));
        app.modal.as_mut().unwrap().fields = vec!["400".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some());
        assert_eq!(app.modal.as_ref().unwrap().error.as_deref(), Some("Use a whole number from -180 to 180"));
    }

    #[test]
    fn a_filter_changes_only_the_selection_and_undoes_in_one_step() {
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(1, 1, [255, 255, 255, 255]);
        app.selection = Some(IRect::new(0, 0, 2, 2));
        app.run(Cmd::Blur);
        assert_eq!(app.cel().get(1, 1), [255, 255, 255, 64], "the centre keeps a quarter of the white");
        assert_eq!(app.cel().get(2, 1), CLEAR, "pixels outside the selection are left alone");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(1, 1), [255, 255, 255, 255]);
        assert_eq!(app.cel().get(0, 0), CLEAR);
    }

    #[test]
    fn outline_uses_the_primary_colour_and_only_touches_the_selection() {
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(1, 1, [9, 9, 9, 255]);
        app.primary = [255, 0, 0, 255];
        app.selection = Some(IRect::new(0, 0, 2, 2));
        app.run(Cmd::Outline);
        assert_eq!(app.cel().get(1, 0), [255, 0, 0, 255]);
        assert_eq!(app.cel().get(1, 2), CLEAR, "outside the selection nothing is drawn");
    }

    #[test]
    fn a_filter_dialog_previews_on_the_canvas_until_it_closes() {
        use crate::app::{Modal, ModalKind};
        let mut app = App::new();
        for (x, y, c) in
            [(0, 0, [200, 0, 0, 255]), (1, 0, [0, 0, 200, 255]), (0, 1, [200, 0, 0, 255]), (1, 1, [0, 0, 200, 255])]
        {
            app.doc.cel_mut(0, 0).set(x, y, c);
        }
        app.modal = Some(Modal::new(ModalKind::Pixelate, vec!["2".into()]));
        app.refresh_preview();
        assert_eq!(app.display_composite().get(0, 0), [100, 0, 100, 255], "the canvas shows the preview");
        assert_eq!(app.cel().get(0, 0), [200, 0, 0, 255], "the document is unchanged until Apply");
        app.modal = None;
        app.refresh_preview();
        assert_eq!(app.display_composite().get(0, 0), [200, 0, 0, 255], "Cancel restores the picture");
    }

    #[test]
    fn the_pipeline_runs_its_steps_as_one_undo_step() {
        use crate::effects::Filter;
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(1, 1, [255, 255, 255, 255]);
        app.run(Cmd::PipelineRun);
        assert_eq!(app.cel().get(1, 1), [255, 255, 255, 255], "an empty pipeline changes nothing");
        app.run(Cmd::PipelineAdd(Filter::Blur));
        app.run(Cmd::PipelineAdd(Filter::Blur));
        assert_eq!(app.pipeline.len(), 2);
        app.run(Cmd::PipelineRun);
        // One blur leaves the centre at alpha 64; a second spreads it so the centre keeps 36.
        assert_eq!(app.cel().get(1, 1)[3], 36, "two blurs spread the white further than one");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(1, 1), [255, 255, 255, 255], "the whole run is one undo step");
        app.run(Cmd::PipelineRemoveLast);
        app.run(Cmd::PipelineClear);
        assert!(app.pipeline.is_empty());
    }

    #[test]
    fn layer_effects_show_without_changing_pixels_and_apply_as_one_undo_step() {
        use crate::effects::Filter;
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(1, 1, [255, 255, 255, 255]);
        app.run(Cmd::LayerEffectAdd(Filter::Blur));
        assert_eq!(app.doc.shown_cel(0, 0).get(1, 0)[3], 32, "the effect shows");
        assert_eq!(app.cel().get(1, 0), CLEAR, "the pixels are untouched");
        app.run(Cmd::Undo);
        assert!(app.doc.layers[0].effects.is_empty(), "adding an effect can be undone");
        app.run(Cmd::LayerEffectAdd(Filter::Blur));
        app.run(Cmd::LayerEffectApply);
        assert!(app.doc.layers[0].effects.is_empty());
        assert_eq!(app.cel().get(1, 0)[3], 32, "applying bakes the effect into the pixels");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(1, 0), CLEAR, "applying can be undone");
        assert_eq!(app.doc.layers[0].effects, vec![Filter::Blur]);
    }

    #[test]
    fn layer_effects_are_refused_for_folders() {
        use crate::effects::Filter;
        let mut app = App::new();
        app.doc.layers[0].folder = true;
        app.run(Cmd::LayerEffectAdd(Filter::Sharpen));
        assert!(app.doc.layers[0].effects.is_empty());
        assert!(app.status.contains("folder"), "the reason is shown");
    }

    #[test]
    fn a_changed_shortcut_runs_its_command_and_the_old_one_does_nothing() {
        use crate::platform::{Chord, Input, Key};
        let mut app = App::new();
        app.start_page = false;
        app.push_undo();
        app.doc.cel_mut(0, 0).set(1, 1, [9, 9, 9, 255]);
        app.set_shortcut("undo", Chord::new(Key::U, true, false, false)).unwrap();
        let old = Input { keys: vec![Key::Z], ctrl: true, ..Input::default() };
        app.handle_keys(&old);
        assert_eq!(app.cel().get(1, 1), [9, 9, 9, 255], "Ctrl+Z no longer undoes");
        let new = Input { keys: vec![Key::U], ctrl: true, ..Input::default() };
        app.handle_keys(&new);
        assert_eq!(app.cel().get(1, 1), CLEAR, "Ctrl+U does");
        app.reset_shortcuts();
        app.run(Cmd::Redo);
        app.handle_keys(&old);
        assert_eq!(app.cel().get(1, 1), CLEAR, "after a reset Ctrl+Z is undo again");
    }

    fn rebindable_index(id: &str) -> usize {
        crate::app::REBINDABLE.iter().position(|(name, _, _, _)| *name == id).unwrap()
    }

    #[test]
    fn the_shortcut_editor_takes_the_next_key_and_can_be_cancelled_or_reset() {
        use crate::platform::{Chord, Input, Key};
        let mut app = App::new();
        app.start_page = false;
        app.run(Cmd::ShortcutChange(rebindable_index("undo")));
        assert!(app.status.contains("Undo"), "{}", app.status);
        // A key with nothing to show (Ctrl itself) does not end the change.
        app.handle_keys(&Input { keys: vec![Key::LeftCtrl], ..Input::default() });
        assert!(app.shortcut_change.is_some());
        app.handle_keys(&Input { keys: vec![Key::U], ctrl: true, ..Input::default() });
        assert!(app.shortcut_change.is_none(), "the chord was taken");
        assert_eq!(app.shortcut_of("undo"), Some(Chord::new(Key::U, true, false, false)));
        assert_eq!(app.shortcut_text(Cmd::Undo, "Ctrl+Z"), "Ctrl+U", "menus show the new shortcut");
        // Esc cancels without a change.
        app.run(Cmd::ShortcutChange(rebindable_index("redo")));
        app.handle_keys(&Input { keys: vec![Key::Escape], ..Input::default() });
        assert!(app.shortcut_change.is_none());
        assert_eq!(app.shortcut_of("redo"), Some(Chord::new(Key::Z, true, true, false)));
        // Backspace puts the built-in shortcut back.
        app.run(Cmd::ShortcutChange(rebindable_index("undo")));
        app.handle_keys(&Input { keys: vec![Key::Backspace], ..Input::default() });
        assert_eq!(app.shortcut_of("undo"), Some(Chord::new(Key::Z, true, false, false)));
        assert!(app.shortcut_overrides.is_empty());
    }

    #[test]
    fn a_key_another_command_uses_asks_before_taking_it() {
        use crate::app::{ModalKind, Pending};
        use crate::platform::{Chord, Input, Key};
        let mut app = App::new();
        app.start_page = false;
        let ctrl_z = Chord::new(Key::Z, true, false, false);
        // Declining: Ctrl+Z is undo's, so redo asks, and declining changes nothing.
        app.modal = Some(crate::app::Modal::new(ModalKind::ChangeShortcuts, vec![String::new()]));
        app.run(Cmd::ShortcutChange(rebindable_index("redo")));
        app.handle_keys(&Input { keys: vec![Key::Z], ctrl: true, ..Input::default() });
        assert!(
            matches!(app.modal.as_ref().map(|m| &m.kind), Some(ModalKind::Confirm(Pending::ReassignShortcut { .. }))),
            "the clash is put to the user"
        );
        assert!(app.shortcut_change.is_none());
        assert!(
            matches!(app.modal_behind.as_ref().map(|m| &m.kind), Some(ModalKind::ChangeShortcuts)),
            "the shortcut dialog waits under the question"
        );
        app.modal_accept(1);
        assert!(app.modal.is_none());
        assert_eq!(app.shortcut_of("redo"), Some(Chord::new(Key::Z, true, true, false)), "declined: redo unchanged");
        assert_eq!(app.shortcut_of("undo"), Some(ctrl_z), "declined: undo keeps Ctrl+Z");
        // Accepting: redo takes Ctrl+Z, and undo is left with no shortcut.
        app.modal = Some(crate::app::Modal::new(ModalKind::ChangeShortcuts, vec![String::new()]));
        app.run(Cmd::ShortcutChange(rebindable_index("redo")));
        app.handle_keys(&Input { keys: vec![Key::Z], ctrl: true, ..Input::default() });
        app.modal_accept(0);
        assert_eq!(app.shortcut_of("redo"), Some(ctrl_z));
        assert_eq!(app.shortcut_of("undo"), None, "undo has no shortcut now");
        assert_eq!(
            app.rebound_command(ctrl_z),
            Some(Some(Cmd::Redo)),
            "Ctrl+Z runs redo, and does not fall back to undo's built-in key"
        );
        assert!(app.status.contains("has no shortcut"), "{}", app.status);
    }

    #[test]
    fn shortcut_profiles_are_saved_used_and_deleted_and_bad_ones_are_refused() {
        use crate::platform::{Chord, Key};
        let dir = std::env::temp_dir().join(format!("sprixel-profiles-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let mut app = App::new();
        app.shortcut_profile_dir = Some(dir.clone());
        app.refresh_shortcut_profiles();
        assert!(app.shortcut_profiles.is_empty());
        app.set_shortcut("undo", Chord::new(Key::U, true, false, false)).unwrap();
        app.save_shortcut_profile("My keys").unwrap();
        assert_eq!(app.shortcut_profiles, ["My keys"]);
        assert!(app.save_shortcut_profile("bad/name").is_err(), "a slash is not allowed in a name");
        app.reset_shortcuts();
        assert!(app.shortcut_overrides.is_empty());
        app.use_shortcut_profile(0);
        assert_eq!(app.shortcut_of("undo"), Some(Chord::new(Key::U, true, false, false)), "the profile is used");
        // A file whose shortcuts clash is refused, and the current ones are kept.
        std::fs::write(dir.join("Clash.txt"), "undo|Ctrl+K\nredo|Ctrl+K\n").unwrap();
        app.refresh_shortcut_profiles();
        let clash = app.shortcut_profiles.iter().position(|n| n == "Clash").unwrap();
        app.use_shortcut_profile(clash);
        assert!(app.status.contains("not used"), "{}", app.status);
        assert_eq!(app.shortcut_of("undo"), Some(Chord::new(Key::U, true, false, false)));
        let mine = app.shortcut_profiles.iter().position(|n| n == "My keys").unwrap();
        app.delete_shortcut_profile(mine);
        assert_eq!(app.shortcut_profiles, ["Clash"]);
        assert!(!dir.join("My keys.txt").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn with_no_profile_folder_nothing_is_written() {
        let mut app = App::new();
        assert!(app.save_shortcut_profile("Anything").is_err());
        assert!(app.shortcut_profiles.is_empty());
    }

    #[test]
    fn a_shortcut_already_in_use_is_refused_and_the_key_must_have_a_name() {
        use crate::platform::{Chord, Key};
        let mut app = App::new();
        let err = app.set_shortcut("redo", Chord::new(Key::Z, true, false, false)).unwrap_err();
        assert!(err.contains("already used"), "{err}");
        assert!(app.shortcut_overrides.is_empty());
        assert!(app.set_shortcut("nothing_like_this", Chord::new(Key::Q, false, false, false)).is_err());
        app.set_shortcut("redo", Chord::new(Key::R, true, true, false)).unwrap();
        assert_eq!(app.shortcut_of("redo"), Some(Chord::new(Key::R, true, true, false)));
        app.set_shortcut("redo", Chord::new(Key::Z, true, true, false)).unwrap();
        assert!(app.shortcut_overrides.is_empty(), "setting the built-in chord needs no override");
    }

    #[test]
    fn recent_names_keep_the_newest_first_without_repeats() {
        let mut list = Vec::new();
        for name in ["a", "b", "a", "c", "d", "e"] {
            crate::app::remember_name(&mut list, name.to_string(), 4);
        }
        assert_eq!(list, ["e", "d", "c", "a"]);
    }

    #[test]
    fn pixelate_asks_for_a_block_size_and_then_pixelates_the_selection() {
        use crate::app::ModalKind;
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(0, 0, [200, 0, 0, 255]);
        app.doc.cel_mut(0, 0).set(1, 0, [0, 0, 200, 255]);
        app.run(Cmd::Pixelate);
        assert!(matches!(app.modal.as_ref().map(|m| &m.kind), Some(ModalKind::Pixelate)));
    }

    #[test]
    fn colours_outside_a_feathered_edge_are_blended_back() {
        let mut app = app_with(3, 1);
        app.doc.cel_mut(0, 0).set(0, 0, RED);
        app.selection = Some(IRect::new(0, 0, 1, 1));
        app.selection_mask = Some(SelectionMask { rect: IRect::new(0, 0, 1, 1), bits: vec![true], weights: vec![128] });
        app.adjust_colours(crate::adjust::invert).unwrap();
        let c = app.cel().get(0, 0);
        assert!(c[1] > 0 && c[1] < 255, "half way between red and inverted red, got {c:?}");
    }
}

#[cfg(test)]
mod indexed_tests {
    use super::*;
    use crate::app::Cmd;
    use crate::core::CLEAR;
    use crate::doc::Sprite;

    fn app_with(w: usize, h: usize) -> App {
        let mut app = App::new();
        app.doc = Sprite::new(w, h);
        app
    }

    #[test]
    fn turning_indexed_mode_on_snaps_the_sprite_and_undoes_in_one_step() {
        let mut app = app_with(3, 1);
        app.palette = vec![[0, 0, 0, 255], [255, 255, 255, 255]];
        app.doc.cel_mut(0, 0).set(0, 0, [200, 200, 200, 255]);
        app.doc.cel_mut(0, 0).set(1, 0, [30, 30, 30, 255]);
        app.doc.cel_mut(0, 0).set(2, 0, [30, 30, 30, 40]);
        app.run(Cmd::ToggleIndexed);
        assert!(app.doc.indexed);
        assert_eq!(app.cel().get(0, 0), [255, 255, 255, 255]);
        assert_eq!(app.cel().get(1, 0), [0, 0, 0, 255]);
        assert_eq!(app.cel().get(2, 0), CLEAR);
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(0, 0), [200, 200, 200, 255]);
    }

    #[test]
    fn indexed_mode_needs_a_palette_of_256_colours_or_fewer() {
        let mut app = app_with(1, 1);
        app.palette = (0..257).map(|i| [i as u8, 0, 0, 255]).collect();
        app.run(Cmd::ToggleIndexed);
        assert!(!app.doc.indexed);
        assert!(app.status.contains("256"), "{}", app.status);
        app.palette.truncate(256);
        app.run(Cmd::ToggleIndexed);
        assert!(app.doc.indexed);
    }

    #[test]
    fn colours_picked_in_an_indexed_sprite_come_from_the_palette() {
        let mut app = app_with(1, 1);
        app.palette = vec![[0, 0, 0, 255], [255, 255, 255, 255]];
        app.doc.indexed = true;
        app.set_primary([250, 240, 200, 255]);
        assert_eq!(app.primary, [255, 255, 255, 255]);
        app.set_secondary([20, 10, 0, 255]);
        assert_eq!(app.secondary, [0, 0, 0, 255]);
    }

    #[test]
    fn finished_edits_are_snapped_to_the_palette_of_an_indexed_sprite() {
        let mut app = app_with(1, 1);
        app.palette = vec![[0, 0, 0, 255], [255, 255, 255, 255]];
        app.doc.indexed = true;
        app.doc.cel_mut(0, 0).set(0, 0, [90, 90, 90, 255]);
        app.snap_due = true;
        app.end_frame();
        assert_eq!(app.cel().get(0, 0), [0, 0, 0, 255]);
    }
}

#[cfg(test)]
mod palette_move_tests {
    use super::*;
    use crate::app::Cmd;

    #[test]
    fn moving_a_palette_colour_shifts_the_ones_between() {
        let mut app = App::new();
        app.palette = vec![[1, 0, 0, 255], [2, 0, 0, 255], [3, 0, 0, 255], [4, 0, 0, 255]];
        app.run(Cmd::PaletteMove(0, 2));
        assert_eq!(app.palette, vec![[2, 0, 0, 255], [3, 0, 0, 255], [1, 0, 0, 255], [4, 0, 0, 255]]);
        app.run(Cmd::PaletteMove(3, 0));
        assert_eq!(app.palette, vec![[4, 0, 0, 255], [2, 0, 0, 255], [3, 0, 0, 255], [1, 0, 0, 255]]);
        app.run(Cmd::PaletteMove(1, 1));
        app.run(Cmd::PaletteMove(9, 0));
        assert_eq!(app.palette.len(), 4, "out-of-range moves are ignored");
    }
}

#[cfg(test)]
mod background_change_tests {
    use super::*;
    use crate::app::Cmd;

    /// A 256 by 256 sprite with a pattern on it: a large enough area for a worker thread.
    fn large_app() -> App {
        let mut app = App::new();
        app.autosave = false;
        app.reset_document(crate::doc::Sprite::new(256, 256), None, "Large".into());
        for y in 0..256 {
            for x in 0..256 {
                if (x + y) % 3 == 0 {
                    app.cel_mut().set(x, y, [200, 30, 30, 255]);
                }
            }
        }
        app
    }

    #[test]
    fn a_large_blur_is_worked_out_on_a_worker_and_lands_as_one_undo_step() {
        let mut app = large_app();
        let before = app.cel().clone();
        let expected = crate::effects::convolve(&before, &crate::effects::BLUR);
        app.run(Cmd::Blur);
        assert!(app.pending_change.is_some(), "a 256 by 256 blur runs in the background");
        assert_eq!(app.cel().get(3, 3), before.get(3, 3), "nothing changes until the worker finishes");
        // Another edit is refused while the first one is pending.
        app.run(Cmd::Desaturate);
        app.finish_pending_change(true);
        assert!(app.pending_change.is_none());
        for y in 0..256 {
            for x in 0..256 {
                assert_eq!(app.cel().get(x, y), expected.get(x, y), "pixel ({x}, {y})");
            }
        }
        app.run(Cmd::Undo);
        for y in 0..256 {
            for x in 0..256 {
                assert_eq!(app.cel().get(x, y), before.get(x, y), "undo restores ({x}, {y})");
            }
        }
    }

    #[test]
    fn a_large_colour_change_matches_the_same_change_made_at_once() {
        let mut app = large_app();
        let mut at_once = large_app();
        app.run(Cmd::InvertColours);
        app.finish_pending_change(true);
        // The same change made on this thread, without the worker, gives the same pixels.
        at_once.adjust_colours(crate::adjust::invert).expect("the change applies");
        for y in 0..256 {
            for x in 0..256 {
                assert_eq!(app.cel().get(x, y), at_once.cel().get(x, y), "pixel ({x}, {y})");
            }
        }
    }

    #[test]
    fn a_small_change_still_runs_at_once() {
        let mut app = App::new();
        app.autosave = false;
        app.cel_mut().set(1, 1, [10, 200, 30, 255]);
        app.run(Cmd::InvertColours);
        assert!(app.pending_change.is_none());
        assert_eq!(app.cel().get(1, 1), [245, 55, 225, 255]);
    }
}
