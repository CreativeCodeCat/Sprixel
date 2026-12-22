//! Layers: the `Layer` type and layer operations on a sprite (add, remove,
//! reorder, merge, opacity).

use crate::doc::{with_opacity, Image, Layer, Sprite};
use std::ops::Range;
use std::sync::Arc;

impl Sprite {
    pub fn unique_layer_name(&self) -> String {
        let mut n = self.layers.len() + 1;
        loop {
            let name = format!("Layer {n}");
            if !self.layers.iter().any(|l| l.name == name) {
                return name;
            }
            n += 1;
        }
    }

    pub fn insert_layer(&mut self, at: usize, layer: Layer, cels: Option<Vec<Arc<Image>>>) {
        self.layers.insert(at, layer);
        for (fi, f) in self.frames.iter_mut().enumerate() {
            let cel = match &cels {
                Some(c) => c[fi].clone(),
                None => Arc::new(Image::new(self.w, self.h)),
            };
            f.cels.insert(at, cel);
            if !f.hidden.is_empty() {
                f.hidden.insert(at, false);
            }
            if !f.links.is_empty() {
                f.links.insert(at, None);
            }
            if !f.grids.is_empty() {
                f.grids.insert(at, None);
            }
            if !f.cel_opacity.is_empty() {
                f.cel_opacity.insert(at, 255);
            }
        }
    }

    pub fn remove_layer(&mut self, at: usize) {
        self.layers.remove(at);
        for f in &mut self.frames {
            f.cels.remove(at);
            if !f.hidden.is_empty() {
                f.hidden.remove(at);
            }
            if !f.links.is_empty() {
                f.links.remove(at);
            }
            if !f.grids.is_empty() {
                f.grids.remove(at);
            }
            if !f.cel_opacity.is_empty() {
                f.cel_opacity.remove(at);
            }
        }
    }

    /// Composites layer `at` onto the layer below it and removes it.
    pub fn merge_down(&mut self, at: usize) {
        if at == 0 {
            return;
        }
        let (opacity, mode) = (self.layers[at].opacity, self.layers[at].blend);
        for f in 0..self.frames.len() {
            // Both cels are merged as they are shown, so effects on either layer are baked into the result.
            let mut merged = self.shown_cel(f, at - 1).into_owned();
            let mut top = self.shown_cel(f, at).into_owned();
            top.map_pixels(|p| with_opacity(p, opacity));
            if mode == crate::core::BlendMode::Normal {
                merged.stamp(&top, 0, 0);
            } else {
                for i in 0..merged.pixel_count() {
                    let s = top.pixel(i);
                    if s[3] > 0 {
                        let d = merged.pixel(i);
                        merged.set_pixel(i, crate::core::blend(d, s, mode));
                    }
                }
            }
            self.frames[f].cels[at - 1] = Arc::new(merged);
        }
        self.layers[at - 1].effects.clear();
        self.remove_layer(at);
    }

    /// Pastes copied layers (from this sprite or another) at `at`, with the outermost at `depth`, and
    /// returns the index of the top one. Each cel keeps its top-left corner and is cropped or padded to
    /// this sprite's size; frames past the copy's last get empty cels, and extra ones are dropped. The
    /// copies are plain layers: not linked, not tilemaps, and not the background.
    pub fn paste_layers(&mut self, at: usize, depth: u8, mut items: Vec<StackedLayer>) -> usize {
        let base = items.iter().map(|i| i.layer.depth).min().unwrap_or(0);
        let (w, h, nf) = (self.w, self.h, self.frames.len());
        for it in &mut items {
            it.layer.depth = it.layer.depth - base + depth;
            it.layer.tilemap = false;
            it.layer.background = false;
            it.cels = (0..nf)
                .map(|f| match it.cels.get(f) {
                    Some(c) if (c.w, c.h) == (w, h) => c.clone(),
                    Some(c) => {
                        let mut fitted = Image::new(w, h);
                        fitted.stamp(c, 0, 0);
                        Arc::new(fitted)
                    }
                    None => Arc::new(Image::new(w, h)),
                })
                .collect();
            it.hidden.resize(nf, false);
            it.links = vec![None; nf];
            it.grids = vec![None; nf];
            it.cel_opacity.resize(nf, 255);
        }
        let len = items.len();
        self.put_layers(at, items);
        at + len - 1
    }

    /// Keeps the background flag where it belongs: only on the bottom layer, and never on a folder.
    pub fn tidy_background(&mut self) {
        for (li, l) in self.layers.iter_mut().enumerate() {
            if li > 0 || l.folder || l.depth > 0 {
                l.background = false;
            }
        }
    }

    /// Whether the bottom layer is the background layer.
    pub fn has_background(&self) -> bool {
        self.layers.first().is_some_and(|l| l.background)
    }

    /// Makes layer 0 the background layer: opaque, Normal, at full opacity, with every clear or
    /// see-through pixel laid over `fill` (made opaque).
    pub fn make_background(&mut self, fill: crate::core::Rgba) {
        let fill = [fill[0], fill[1], fill[2], 255];
        let l = &mut self.layers[0];
        l.background = true;
        l.opacity = 255;
        l.blend = crate::core::BlendMode::Normal;
        l.reference = false;
        for f in &mut self.frames {
            Arc::make_mut(&mut f.cels[0]).map_pixels(|p| crate::core::over(fill, p));
        }
    }

    /// Flattens the sprite into one layer, "Flattened": each frame becomes what its visible layers show
    /// together. Hidden layers, reference layers and folders are dropped, and no cel stays linked.
    pub fn flatten(&mut self) {
        let pictures: Vec<Image> = (0..self.frames.len()).map(|f| self.artwork(f)).collect();
        self.layers = vec![Layer::new("Flattened")];
        self.tileset = None;
        for (f, picture) in self.frames.iter_mut().zip(pictures) {
            f.cels = vec![Arc::new(picture)];
            f.hidden = Vec::new();
            f.links = Vec::new();
            f.grids = Vec::new();
            f.cel_opacity = Vec::new();
        }
    }
}

/// A layer with its cel, hidden flag and link group in every frame: what moving, copying and
/// deleting a block of layers works with.
#[derive(Clone)]
pub struct StackedLayer {
    pub layer: Layer,
    /// One cel per frame. Shared with the document, so a copied layer costs no pixels until one is changed.
    pub cels: Vec<Arc<Image>>,
    /// Whether the layer is hidden in each frame.
    pub hidden: Vec<bool>,
    /// The link group of each frame's cel.
    pub links: Vec<Option<u32>>,
    /// The tile grid of each frame, for a tilemap layer.
    pub grids: Vec<Option<Vec<u32>>>,
    /// The opacity of each frame's cel, 255 being opaque.
    pub cel_opacity: Vec<u8>,
}

/// Opacities multiply: a layer at half opacity inside a folder at half opacity is a quarter.
fn mul_opacity(a: u8, b: u8) -> u8 {
    ((a as u32 * b as u32 + 127) / 255) as u8
}

impl Sprite {
    /// The layers inside folder `li`: the ones directly below it that are deeper. Empty for a layer
    /// that isn't a folder.
    pub fn folder_children(&self, li: usize) -> Range<usize> {
        if !self.layers[li].folder {
            return li..li;
        }
        let d = self.layers[li].depth;
        let mut start = li;
        while start > 0 && self.layers[start - 1].depth > d {
            start -= 1;
        }
        start..li
    }

    /// The layers a move, copy or delete of layer `li` takes along: a folder and everything inside
    /// it, or just the layer.
    pub fn block(&self, li: usize) -> Range<usize> {
        self.folder_children(li).start..li + 1
    }

    /// The folders that hold layer `li`, nearest first.
    pub fn ancestors(&self, li: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut d = self.layers[li].depth;
        for (j, layer) in self.layers.iter().enumerate().skip(li + 1) {
            if d == 0 {
                break;
            }
            if layer.depth < d {
                if layer.folder {
                    out.push(j);
                }
                d = layer.depth;
            }
        }
        out
    }

    /// Whether layer `li` is visible in the Layers list, with every folder it sits in visible too.
    pub fn layer_visible(&self, li: usize) -> bool {
        self.layers[li].visible && self.ancestors(li).iter().all(|&a| self.layers[a].visible)
    }

    /// Whether layer `li` is locked, directly or through a folder. A folder itself has no pixels to
    /// paint, so it counts as locked.
    pub fn layer_locked(&self, li: usize) -> bool {
        self.layers[li].folder
            || self.layers[li].locked
            || self.layers[li].reference
            || self.ancestors(li).iter().any(|&a| self.layers[a].locked)
    }

    /// The opacity of layer `li` with the opacity of every folder it sits in applied.
    pub fn layer_opacity(&self, li: usize) -> u8 {
        self.ancestors(li).iter().fold(self.layers[li].opacity, |o, &a| mul_opacity(o, self.layers[a].opacity))
    }

    /// The layer indices in the order the Layers panel and the timeline list them, top first. The
    /// layers inside a collapsed folder are left out.
    pub fn visible_rows(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut hide_below: Option<u8> = None;
        for li in (0..self.layers.len()).rev() {
            let d = self.layers[li].depth;
            if let Some(hd) = hide_below {
                if d > hd {
                    continue;
                }
                hide_below = None;
            }
            out.push(li);
            if self.layers[li].folder && self.layers[li].collapsed {
                hide_below = Some(d);
            }
        }
        out
    }

    pub fn copy_layers(&self, range: Range<usize>) -> Vec<StackedLayer> {
        range
            .map(|li| StackedLayer {
                layer: self.layers[li].clone(),
                cels: self.frames.iter().map(|f| f.cels[li].clone()).collect(),
                hidden: self.frames.iter().map(|f| f.hidden.get(li).copied().unwrap_or(false)).collect(),
                links: self.frames.iter().map(|f| f.links.get(li).copied().flatten()).collect(),
                grids: self.frames.iter().map(|f| f.grids.get(li).cloned().flatten()).collect(),
                cel_opacity: self.frames.iter().map(|f| f.cel_alpha(li)).collect(),
            })
            .collect()
    }

    fn take_layers(&mut self, range: Range<usize>) -> Vec<StackedLayer> {
        let items = self.copy_layers(range.clone());
        for li in range.rev() {
            self.remove_layer(li);
        }
        items
    }

    fn put_layers(&mut self, at: usize, items: Vec<StackedLayer>) {
        for (k, mut item) in items.into_iter().enumerate() {
            let li = at + k;
            // A copy of the background layer is an ordinary layer: there is only one background.
            item.layer.background = false;
            self.insert_layer(li, item.layer, Some(item.cels));
            let n = self.layers.len();
            for (f, frame) in self.frames.iter_mut().enumerate() {
                if item.hidden.get(f).copied().unwrap_or(false) {
                    if frame.hidden.is_empty() {
                        frame.hidden = vec![false; n];
                    }
                    frame.hidden[li] = true;
                }
                if let Some(id) = item.links.get(f).copied().flatten() {
                    if frame.links.is_empty() {
                        frame.links = vec![None; n];
                    }
                    frame.links[li] = Some(id);
                }
                if let Some(grid) = item.grids.get(f).cloned().flatten() {
                    if frame.grids.is_empty() {
                        frame.grids = vec![None; n];
                    }
                    frame.grids[li] = Some(grid);
                }
                let alpha = item.cel_opacity.get(f).copied().unwrap_or(255);
                frame.set_cel_alpha(li, alpha, n);
            }
        }
    }

    /// Moves `block` to sit directly below the layer at index `row`, taking that layer's depth. A
    /// folder row takes the block inside it, as its top layer. `row` equal to the layer count puts the
    /// block at the top of the stack, at depth 0. Returns the new index of the block's top layer, or
    /// None when the move isn't possible (onto itself or its own contents).
    pub fn move_block(&mut self, block: Range<usize>, row: usize) -> Option<usize> {
        if block.contains(&row) {
            return None;
        }
        let (at, depth) = self.insertion(row, false, u8::MAX);
        self.drop_block(block, at, depth)
    }

    /// Where a layer dropped on the layer at index `row` goes: the index it is inserted before, and the
    /// depth it takes. Dropped above, it goes directly over the row, at the row's own depth. Dropped below
    /// (`above` false), it goes under the row, and when the layer is shallower than the rows under the
    /// row, it goes past those rows, so a folder's contents stay with their folder. `depth` is capped at
    /// what the row allows: a folder row takes one level deeper below it, and otherwise the row's own
    /// level. `row` equal to the layer count puts it at the top of the stack, at depth 0.
    pub fn insertion(&self, row: usize, above: bool, depth: u8) -> (usize, u8) {
        let n = self.layers.len();
        if row >= n {
            return (n, 0);
        }
        let t = &self.layers[row];
        let max = if t.folder && !above { t.depth.saturating_add(1) } else { t.depth };
        let depth = depth.min(max);
        if above {
            // Directly above the row: a folder above it keeps its contents, which stay between it and this one.
            (row + 1, depth)
        } else {
            let mut p = row;
            while p > 0 && self.layers[p - 1].depth > depth {
                p -= 1;
            }
            (p, depth)
        }
    }

    /// Whether `block` may be inserted before index `at`: not into the middle of itself.
    pub fn drop_allowed(&self, block: Range<usize>, at: usize) -> bool {
        !(block.start < at && at < block.end)
    }

    /// Moves `block` to sit before index `at`, at `depth`, as `insertion` works out. Returns the new
    /// index of the block's top layer, or None when the block can't go there.
    pub fn drop_block(&mut self, block: Range<usize>, at: usize, depth: u8) -> Option<usize> {
        if at > self.layers.len() || !self.drop_allowed(block.clone(), at) {
            return None;
        }
        let len = block.len();
        let top = block.end - 1;
        let at = if at >= block.end { at - len } else { at };
        let delta = depth as i32 - self.layers[top].depth as i32;
        let mut items = self.take_layers(block);
        for it in &mut items {
            it.layer.depth = (it.layer.depth as i32 + delta).clamp(0, 255) as u8;
        }
        self.put_layers(at, items);
        Some(at + len - 1)
    }

    /// Swaps two neighbouring blocks, `upper` directly above `lower`. Returns the index the upper block
    /// now starts at.
    pub fn swap_blocks(&mut self, lower: Range<usize>, upper: Range<usize>) -> usize {
        let ll = lower.len();
        let mut all = self.take_layers(lower.start..upper.end);
        let mut new = all.split_off(ll);
        new.extend(all);
        self.put_layers(lower.start, new);
        lower.start
    }

    /// Copies `block` above itself, with " copy" added to each name and no links shared with the
    /// original. Returns the new index of the copy's top layer.
    pub fn duplicate_block(&mut self, block: Range<usize>) -> usize {
        let mut copies = self.copy_layers(block.clone());
        let len = copies.len();
        for c in &mut copies {
            c.layer.name = format!("{} copy", c.layer.name);
            c.links = vec![None; c.links.len()];
        }
        self.put_layers(block.end, copies);
        block.end + len - 1
    }

    /// Removes `block` from the sprite.
    pub fn delete_block(&mut self, block: Range<usize>) {
        self.take_layers(block);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Frame;

    #[test]
    fn merge_down_composites() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer::new("Top"), None);
        s.cel_mut(0, 1).set(0, 0, [255, 0, 0, 255]);
        s.merge_down(1);
        assert_eq!(s.layers.len(), 1);
        assert_eq!(s.cel(0, 0).get(0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn a_blend_mode_changes_how_a_layer_mixes_and_merge_down_keeps_it() {
        use crate::core::BlendMode;
        let mut s = Sprite::new(1, 1);
        s.cel_mut(0, 0).set(0, 0, [200, 100, 50, 255]);
        s.insert_layer(1, Layer { blend: BlendMode::Multiply, ..Layer::new("Shade") }, None);
        s.cel_mut(0, 1).set(0, 0, [128, 128, 128, 255]);
        assert_eq!(s.composite(0).get(0, 0), [100, 50, 25, 255], "multiplying by mid grey halves it");
        assert_eq!(s.sample(0, 0, 0), s.composite(0).get(0, 0), "thumbnails mix the same way");
        s.merge_down(1);
        assert_eq!(s.cel(0, 0).get(0, 0), [100, 50, 25, 255], "merge down bakes the blend in");
    }

    #[test]
    fn pasted_layers_fit_a_sprite_of_another_size_and_length() {
        let mut from = Sprite::new(3, 1);
        from.cel_mut(0, 0).set(2, 0, [1, 2, 3, 255]);
        let f = from.frames[0].clone();
        from.insert_frame_after(0, f);
        from.cel_mut(1, 0).set(0, 0, [4, 5, 6, 255]);
        let copied = from.copy_layers(0..1);

        let mut to = Sprite::new(2, 2);
        let f = to.frames[0].clone();
        to.insert_frame_after(0, f.clone());
        to.insert_frame_after(1, f);
        let top = to.paste_layers(1, 0, copied);
        assert_eq!(top, 1);
        assert_eq!(to.layers.len(), 2);
        assert_eq!(to.cel(1, 1).get(0, 0), [4, 5, 6, 255], "the cel keeps its top-left corner");
        assert_eq!((to.cel(0, 1).w, to.cel(0, 1).h), (2, 2), "and takes this sprite's size");
        assert!(to.cel(2, 1).content_bounds().is_none(), "a frame the copy didn't have is empty");
    }

    #[test]
    fn opacity_scales_compositing() {
        let mut s = Sprite::new(1, 1);
        s.cel_mut(0, 0).set(0, 0, [200, 100, 50, 255]);
        s.layers[0].opacity = 128;
        assert_eq!(s.composite(0).get(0, 0)[3], 128);
        assert_eq!(s.sample(0, 0, 0)[3], 128);
    }

    #[test]
    fn a_cel_opacity_follows_its_layer() {
        let mut s = Sprite::new(2, 2);
        s.frames[0].set_cel_alpha(0, 100, 1);
        s.insert_layer(0, Layer::new("Below"), None);
        assert_eq!(s.frames[0].cel_alpha(1), 100, "the old bottom layer moved up with its cel opacity");
        assert_eq!(s.frames[0].cel_alpha(0), 255, "the new layer is opaque");
        s.duplicate_block(1..2);
        assert_eq!(s.frames[0].cel_alpha(2), 100, "a copy keeps the opacity of the cel it copies");
        s.remove_layer(0);
        assert_eq!(s.frames[0].cel_alpha(0), 100, "removing a layer below keeps the rest aligned");
    }

    #[test]
    fn move_layer_and_frame() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer::new("B"), None);
        s.insert_layer(2, Layer::new("C"), None);
        s.move_block(0..1, 3);
        let names: Vec<_> = s.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["B", "C", "Layer 1"]);
        s.frames.push(Frame {
            duration: 7,
            cels: crate::doc::blank_cels(1, 1, 3),
            hidden: Vec::new(),
            links: Vec::new(),
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        });
        s.move_frame(1, 0);
        assert_eq!(s.frames[0].duration, 7);
    }

    /// A sprite with bottom-to-top layers "A", "Child" inside the folder "F" (which sits above "Child").
    fn with_folder() -> Sprite {
        let mut s = Sprite::new(1, 1);
        s.layers[0].name = "A".into();
        s.insert_layer(1, Layer { depth: 1, ..Layer::new("Child") }, None);
        s.insert_layer(2, Layer::folder("F"), None);
        s
    }

    #[test]
    fn merging_down_bakes_both_layers_effects_into_the_result() {
        use crate::effects::Filter;
        let mut s = Sprite::new(3, 1);
        s.insert_layer(1, Layer::new("Top"), None);
        std::sync::Arc::make_mut(&mut s.frames[0].cels[0]).set(1, 0, [200, 0, 0, 255]);
        s.layers[0].effects = vec![Filter::Pixelate(2)];
        let shown = s.shown_cel(0, 0).into_owned();
        s.merge_down(1);
        assert_eq!(s.layers.len(), 1);
        assert_eq!(
            s.frames[0].cels[0].to_pixels(),
            shown.to_pixels(),
            "the merged pixels are what the lower layer showed"
        );
        assert!(s.layers[0].effects.is_empty(), "the effects are now in the pixels");
    }

    #[test]
    fn flattening_keeps_what_the_visible_layers_show() {
        let mut s = with_folder();
        std::sync::Arc::make_mut(&mut s.frames[0].cels[0]).set(0, 0, [255, 0, 0, 255]);
        std::sync::Arc::make_mut(&mut s.frames[0].cels[1]).set(0, 0, [0, 0, 255, 255]);
        let shown = s.composite(0);
        s.flatten();
        assert_eq!(names(&s), ["Flattened"]);
        assert_eq!(s.frames[0].cels.len(), 1);
        assert_eq!(s.frames[0].cels[0].to_pixels(), shown.to_pixels());
        assert_eq!(s.frames[0].cels[0].get(0, 0), [0, 0, 255, 255], "the top layer's colour wins");
    }

    #[test]
    fn flattening_drops_hidden_layers() {
        let mut s = with_folder();
        std::sync::Arc::make_mut(&mut s.frames[0].cels[0]).set(0, 0, [255, 0, 0, 255]);
        std::sync::Arc::make_mut(&mut s.frames[0].cels[1]).set(0, 0, [0, 0, 255, 255]);
        s.layers[2].visible = false;
        s.flatten();
        assert_eq!(s.frames[0].cels[0].get(0, 0), [255, 0, 0, 255], "the hidden folder's layer is gone");
    }

    fn names(s: &Sprite) -> Vec<&str> {
        s.layers.iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn a_folder_holds_the_layers_directly_below_it() {
        let s = with_folder();
        assert_eq!(s.folder_children(2), 1..2);
        assert_eq!(s.block(2), 1..3);
        assert_eq!(s.block(1), 1..2);
        assert_eq!(s.ancestors(1), vec![2]);
        assert!(s.ancestors(0).is_empty());
    }

    #[test]
    fn a_folder_hides_and_locks_and_fades_what_is_inside_it() {
        let mut s = with_folder();
        s.layers[2].opacity = 128;
        s.layers[1].opacity = 128;
        assert_eq!(s.layer_opacity(1), 64);
        assert!(s.layer_locked(2), "a folder has no pixels to paint");
        s.layers[2].visible = false;
        assert!(!s.layer_visible(1));
        assert!(s.layer_visible(0));
        s.layers[2].locked = true;
        assert!(s.layer_locked(1));
        assert!(!s.layer_locked(0));
    }

    #[test]
    fn a_collapsed_folder_leaves_its_layers_out_of_the_list() {
        let mut s = with_folder();
        assert_eq!(s.visible_rows(), vec![2, 1, 0]);
        s.layers[2].collapsed = true;
        assert_eq!(s.visible_rows(), vec![2, 0]);
    }

    #[test]
    fn dropping_a_layer_onto_a_folder_puts_it_inside() {
        let mut s = with_folder();
        // "A" goes directly below the folder row, one level deeper: it becomes the folder's top layer.
        assert_eq!(s.move_block(0..1, 2), Some(1));
        assert_eq!(names(&s), vec!["Child", "A", "F"]);
        assert_eq!(s.layers[1].depth, 1);
        assert_eq!(s.folder_children(2), 0..2);
    }

    #[test]
    fn dropping_below_a_layer_takes_its_depth_and_the_top_takes_depth_zero() {
        let mut s = with_folder();
        // "Child" (depth 1) dropped below "A" (depth 0) leaves the folder.
        assert_eq!(s.move_block(1..2, 0), Some(0));
        assert_eq!(names(&s), vec!["Child", "A", "F"]);
        assert_eq!(s.layers[0].depth, 0);
        // The folder is now empty; dropping "A" on top puts it above everything, at depth 0.
        assert_eq!(s.move_block(1..2, 3), Some(2));
        assert_eq!(names(&s), vec!["Child", "F", "A"]);
        assert_eq!(s.layers[2].depth, 0);
    }

    #[test]
    fn dropping_below_a_folders_contents_at_a_shallower_depth_takes_the_layer_out() {
        // [A, Child, C, F] with the folder F holding Child and C.
        let mut s = with_folder();
        s.insert_layer(2, Layer::new("C"), None);
        s.layers[1].depth = 1;
        s.layers[2].depth = 1;
        // "A" moves to the top of the stack, above the folder.
        assert_eq!(s.move_block(0..1, 4), Some(3));
        assert_eq!(names(&s), vec!["Child", "C", "F", "A"]);
        // Dropped onto "C" at depth 0, "A" goes below the folder's contents, out of the folder: the rows
        // under "C" that are still inside the folder are passed over.
        assert_eq!(s.insertion(1, false, 0), (0, 0));
        assert_eq!(s.drop_block(3..4, 0, 0), Some(0));
        assert_eq!(names(&s), vec!["A", "Child", "C", "F"]);
        assert_eq!(s.layers[0].depth, 0, "A is outside the folder");
        assert_eq!(s.folder_children(3), 1..3, "the folder keeps its two layers");
    }

    #[test]
    fn dropping_at_the_folder_depth_puts_a_layer_inside_and_a_capped_depth_is_respected() {
        let mut s = with_folder();
        // A depth above what the row allows is capped: "A" onto the folder row goes in as its top layer.
        let (at, depth) = s.insertion(2, false, 9);
        assert_eq!(s.drop_block(0..1, at, depth), Some(1));
        assert_eq!(names(&s), vec!["Child", "A", "F"]);
        assert_eq!(s.layers[1].depth, 1);
        assert_eq!(s.folder_children(2), 0..2);
    }

    #[test]
    fn dropping_on_a_folders_top_edge_puts_the_layer_above_it_and_its_bottom_edge_below_its_contents() {
        // [A, Child, F]: "A" is outside, under the folder.
        let mut s = with_folder();
        let (at, depth) = s.insertion(2, true, 0);
        assert_eq!(s.drop_block(0..1, at, depth), Some(2));
        assert_eq!(names(&s), vec!["Child", "F", "A"], "above the folder, outside it");
        assert_eq!(s.layers[2].depth, 0);
        let mut s = with_folder();
        let (at, depth) = s.insertion(2, false, 0);
        assert_eq!(s.drop_block(0..1, at, depth), Some(0), "below the contents: a no-op position");
        assert_eq!(s.layers[0].depth, 0, "but outside the folder");
        assert_eq!(s.folder_children(2), 1..2, "the folder keeps Child");
    }

    #[test]
    fn a_folder_cannot_be_dropped_onto_itself_or_its_contents() {
        let mut s = with_folder();
        assert_eq!(s.move_block(1..3, 1), None);
        assert_eq!(s.move_block(1..3, 2), None);
        assert_eq!(names(&s), vec!["A", "Child", "F"]);
    }

    #[test]
    fn a_folder_moves_with_its_contents() {
        let mut s = with_folder();
        s.insert_layer(3, Layer::new("Top"), None);
        // The folder and "Child" move as one block, to sit directly below "A" at the bottom of the stack.
        assert_eq!(s.move_block(1..3, 0), Some(1));
        assert_eq!(names(&s), vec!["Child", "F", "A", "Top"]);
        assert_eq!(s.folder_children(1), 0..1);
    }

    #[test]
    fn duplicating_and_deleting_a_block() {
        let mut s = with_folder();
        let top = s.duplicate_block(1..3);
        assert_eq!(top, 4);
        assert_eq!(names(&s), vec!["A", "Child", "F", "Child copy", "F copy"]);
        assert!(s.layers[4].folder);
        assert_eq!(s.folder_children(4), 3..4);
        s.delete_block(1..3);
        assert_eq!(names(&s), vec!["A", "Child copy", "F copy"]);
        assert_eq!(s.cel(0, 0).w, 1);
        assert_eq!(s.frames[0].cels.len(), 3);
    }

    #[test]
    fn neighbouring_blocks_swap() {
        let mut s = with_folder();
        // Swap "A" (below) with the folder block above it.
        let start = s.swap_blocks(0..1, 1..3);
        assert_eq!(start, 0);
        assert_eq!(names(&s), vec!["Child", "F", "A"]);
        assert_eq!(s.folder_children(1), 0..1);
    }
}
