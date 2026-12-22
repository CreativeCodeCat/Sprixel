//! Cel operations on the timeline: linking and unlinking the cels of one layer across a run of frames,
//! copying, pasting, duplicating, moving and deleting them, and a cel's own opacity and position. The
//! `Sprite` methods work on the document alone; the `App` methods at the end run them as commands, with undo.

use std::ops::Range;
use std::sync::Arc;

use crate::app::{App, CelDrag, Cmd, TagDrag};
use crate::doc::{Image, Sprite};

impl Sprite {
    /// Makes the cels of layer `li` in `frames` linked: they take the picture of the first one, and share
    /// it from now on, so editing any of them changes all of them. Returns false when there is nothing to link.
    pub fn link_cels(&mut self, li: usize, frames: Range<usize>) -> bool {
        if frames.len() < 2 {
            return false;
        }
        let picture = self.cel(frames.start, li).clone();
        let id = self.link_of(frames.start, li).unwrap_or_else(|| self.new_link_id());
        for f in frames {
            self.set_link(f, li, Some(id));
            self.frames[f].cels[li] = Arc::new(picture.clone());
        }
        true
    }

    /// Unlinks the cels of layer `li` in `frames`, so each goes its own way from now on. Their pictures stay.
    /// Returns false when none of them was linked.
    pub fn unlink_cels(&mut self, li: usize, frames: Range<usize>) -> bool {
        let mut any = false;
        for f in frames {
            any |= self.link_of(f, li).is_some();
            self.set_link(f, li, None);
        }
        any
    }

    /// The pictures of the cels of layer `li` in `frames`, in frame order.
    pub fn copy_cels(&self, li: usize, frames: Range<usize>) -> Vec<Image> {
        frames.map(|f| self.cel(f, li).clone()).collect()
    }

    /// Writes `pictures` into the cels of layer `li` from frame `at` on. Each written cel is unlinked first,
    /// so the paste doesn't change any other cel. Stops at the last frame. Returns how many cels were written.
    pub fn paste_cels(&mut self, li: usize, at: usize, pictures: &[Image]) -> usize {
        let mut written = 0;
        for (k, picture) in pictures.iter().enumerate() {
            let f = at + k;
            if f >= self.frames.len() {
                break;
            }
            self.set_link(f, li, None);
            self.frames[f].cels[li] = Arc::new(picture.clone());
            written += 1;
        }
        written
    }

    /// Copies the cels of layer `li` in `frames` onto the cels straight after them, which are overwritten.
    /// Only frames of the same animation are used. Returns how many cels were written, which is 0 when
    /// there is no room after the selection in its animation.
    pub fn duplicate_cels(&mut self, li: usize, frames: Range<usize>) -> usize {
        let end = self.anim_range(self.anim_of(frames.start)).end;
        let room = (end - frames.end).min(frames.len());
        let pictures = self.copy_cels(li, frames.clone());
        self.paste_cels(li, frames.end, &pictures[..room])
    }

    /// Moves the cels of layer `li` in `frames` one frame later (or earlier, when `later` is false), by
    /// swapping them with the cel next to them in the same animation. Each cel keeps its link, its opacity
    /// and its picture. Returns false when the cel next to the selection is outside its animation.
    pub fn move_cels(&mut self, li: usize, frames: Range<usize>, later: bool) -> bool {
        if !self.can_move_cels(frames.clone(), later) {
            return false;
        }
        // The window is the selection plus the one cel it swaps with.
        let window = if later { frames.start..frames.end + 1 } else { frames.start - 1..frames.end };
        let n = self.layers.len();
        let mut cels: Vec<(Image, Option<u32>, u8)> = window
            .clone()
            .map(|f| (self.cel(f, li).clone(), self.link_of(f, li), self.frames[f].cel_alpha(li)))
            .collect();
        if later {
            cels.rotate_right(1);
        } else {
            cels.rotate_left(1);
        }
        for (f, (picture, link, alpha)) in window.zip(cels) {
            self.frames[f].cels[li] = Arc::new(picture);
            self.set_link(f, li, link);
            self.frames[f].set_cel_alpha(li, alpha, n);
        }
        true
    }

    /// Whether the cels in `frames` can move one frame later (or earlier) and stay in their animation.
    pub fn can_move_cels(&self, frames: Range<usize>, later: bool) -> bool {
        let anim = self.anim_range(self.anim_of(frames.start));
        if later {
            frames.end < anim.end
        } else {
            frames.start > anim.start
        }
    }

    /// Clears the cels of layer `li` in `frames`, unlinking each first so that no other cel is cleared with
    /// it. Returns how many cels were cleared.
    pub fn delete_cels(&mut self, li: usize, frames: Range<usize>) -> usize {
        let (w, h, n) = (self.w, self.h, self.layers.len());
        let count = frames.len();
        for f in frames {
            self.set_link(f, li, None);
            self.frames[f].cels[li] = Arc::new(Image::new(w, h));
            self.frames[f].set_cel_alpha(li, 255, n);
        }
        count
    }

    /// Sets the opacity of the cels of layer `li` in `frames`. 255 is opaque.
    pub fn set_cels_opacity(&mut self, li: usize, frames: Range<usize>, alpha: u8) {
        let n = self.layers.len();
        for f in frames {
            self.frames[f].set_cel_alpha(li, alpha, n);
        }
    }

    /// Moves the picture of the cel at (`frame`, `li`) by `dx`, `dy` pixels. Pixels that leave the sprite
    /// are lost, and the cels linked with it show the same move.
    pub fn shift_cel(&mut self, frame: usize, li: usize, dx: i32, dy: i32) {
        let mut moved = Image::new(self.w, self.h);
        moved.stamp(self.cel(frame, li), dx, dy);
        self.frames[frame].cels[li] = Arc::new(moved);
        if self.link_of(frame, li).is_some() {
            self.sync_links(frame);
        }
    }
}

impl App {
    /// The current layer and the selected frames, for a cel command. A command that changes pixels
    /// (`change`) also refuses a locked layer. Folders and tilemap layers are refused, with a reason.
    fn cel_selection(&mut self, change: bool) -> Option<(usize, Range<usize>)> {
        let li = self.layer;
        if self.doc.layers[li].folder {
            self.set_status("Folders have no cels");
            return None;
        }
        if self.doc.layers[li].tilemap {
            self.set_status("Tilemap cels can't be changed with these commands yet");
            return None;
        }
        if change && self.doc.layer_locked(li) {
            self.set_status("This layer is locked");
            return None;
        }
        Some((li, self.frame_range()))
    }

    /// Runs one of the cel commands on the selected frames of the current layer.
    pub(crate) fn run_cel(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::CelLink => {
                let Some((li, frames)) = self.cel_selection(false) else { return };
                if frames.len() < 2 {
                    self.set_status("Select two or more frames to link their cels");
                    return;
                }
                self.push_undo();
                self.doc.link_cels(li, frames.clone());
                self.set_status(format!("Linked {} cels", frames.len()));
            }
            Cmd::CelUnlink => {
                let Some((li, frames)) = self.cel_selection(false) else { return };
                if !frames.clone().any(|f| self.doc.link_of(f, li).is_some()) {
                    self.set_status("These cels aren't linked");
                    return;
                }
                self.push_undo();
                self.doc.unlink_cels(li, frames.clone());
                self.set_status(format!("Unlinked {} cels", frames.len()));
            }
            Cmd::CelCopy => {
                let Some((li, frames)) = self.cel_selection(false) else { return };
                self.set_status(format!("Copied {} cels", frames.len()));
                self.cel_clip = Some(self.doc.copy_cels(li, frames));
            }
            Cmd::CelPaste => {
                let Some(pictures) = self.cel_clip.clone() else {
                    self.set_status("Copy some cels first");
                    return;
                };
                let Some((li, frames)) = self.cel_selection(true) else { return };
                if pictures.first().is_some_and(|p| (p.w, p.h) != (self.doc.w, self.doc.h)) {
                    self.set_status("The copied cels are from a sprite of another size");
                    return;
                }
                self.push_undo();
                let n = self.doc.paste_cels(li, frames.start, &pictures);
                self.set_status(format!("Pasted {n} cels"));
            }
            Cmd::CelDuplicate => {
                let Some((li, frames)) = self.cel_selection(true) else { return };
                let end = self.doc.anim_range(self.doc.anim_of(frames.start)).end;
                if end <= frames.end {
                    self.set_status("There is no room after the selection in its animation");
                    return;
                }
                self.push_undo();
                let n = self.doc.duplicate_cels(li, frames);
                self.set_status(format!("Duplicated {n} cels"));
            }
            Cmd::CelDelete if !self.cel_picks.is_empty() => self.delete_picked_cels(),
            Cmd::CelDelete => {
                let Some((li, frames)) = self.cel_selection(true) else { return };
                self.push_undo();
                let n = self.doc.delete_cels(li, frames);
                self.set_status(format!("Deleted {n} cels"));
            }
            Cmd::CelMoveLater | Cmd::CelMoveEarlier => {
                let later = matches!(cmd, Cmd::CelMoveLater);
                let Some((li, frames)) = self.cel_selection(true) else { return };
                if !self.doc.can_move_cels(frames.clone(), later) {
                    self.set_status("The cels are at the edge of their animation");
                    return;
                }
                self.push_undo();
                self.doc.move_cels(li, frames.clone(), later);
                let way = if later { "later" } else { "earlier" };
                self.set_status(format!("Moved {} cels one frame {way}", frames.len()));
            }
            Cmd::CelProperties => {
                if self.cel_selection(false).is_none() {
                    return;
                }
                let li = self.layer;
                let pct = (self.doc.frames[self.frame].cel_alpha(li) as u32 * 100 + 127) / 255;
                let fields = vec![pct.to_string(), "0".into(), "0".into()];
                self.modal = Some(crate::app::Modal::new(crate::app::ModalKind::CelProperties, fields));
            }
            _ => {}
        }
    }

    /// Applies the Cel Properties dialog: the opacity goes to every selected cel, and the move to the
    /// current cel only. A move that pushes pixels off the sprite loses them.
    pub(crate) fn apply_cel_properties(&mut self, fields: &[String]) -> Result<(), String> {
        let pct = match fields[0].trim().parse::<u32>() {
            Ok(p) if p <= 100 => p,
            _ => return Err("Opacity must be 0 to 100%".into()),
        };
        let (dx, dy) = match (fields[1].trim().parse::<i32>(), fields[2].trim().parse::<i32>()) {
            (Ok(x), Ok(y)) => (x, y),
            _ => return Err("Move X and Y must be whole numbers of pixels".into()),
        };
        let li = self.layer;
        if self.doc.layers[li].folder || self.doc.layers[li].tilemap {
            return Err("These cels can't be changed".into());
        }
        let moved = (dx, dy) != (0, 0);
        if moved && self.doc.layer_locked(li) {
            return Err("This layer is locked".into());
        }
        let alpha = ((pct * 255 + 50) / 100) as u8;
        let frames = self.frame_range();
        let faded = frames.clone().any(|f| self.doc.frames[f].cel_alpha(li) != alpha);
        if faded || moved {
            self.push_undo();
            self.doc.set_cels_opacity(li, frames, alpha);
            if moved {
                self.doc.shift_cel(self.frame, li, dx, dy);
            }
            self.set_status("Updated the cel");
        }
        Ok(())
    }
}

impl App {
    /// Starts dragging the cel of layer `li` in frame `frame`, if the layer's cels can change. A folder,
    /// a tilemap and a locked layer keep their cels where they are.
    pub(crate) fn begin_cel_drag(&mut self, li: usize, frame: usize) {
        let layer = &self.doc.layers[li];
        if layer.folder || layer.tilemap || self.doc.layer_locked(li) {
            return;
        }
        self.panels.cel_drag = Some(CelDrag { layer: li, frame, changed: false });
    }

    /// Moves the dragged cel one frame at a time until it is in `frame`, swapping it with the cels it
    /// passes. The first move pushes one undo step. The selection follows the cel, and it stops at the
    /// edge of its animation.
    pub(crate) fn drag_cel_to(&mut self, frame: usize) {
        let Some(d) = self.panels.cel_drag else { return };
        let target = frame.min(self.doc.frames.len().saturating_sub(1));
        let (mut cur, mut changed) = (d.frame, d.changed);
        while cur != target {
            let later = target > cur;
            if !self.doc.can_move_cels(cur..cur + 1, later) {
                break;
            }
            if !changed {
                self.push_undo();
                changed = true;
            }
            self.doc.move_cels(d.layer, cur..cur + 1, later);
            cur = if later { cur + 1 } else { cur - 1 };
        }
        self.panels.cel_drag = Some(CelDrag { layer: d.layer, frame: cur, changed });
        self.frame = cur;
        self.frame_anchor = cur;
    }

    /// Ctrl-click on the cel of layer `li` in frame `f`: picks it, or takes it out again if it was a pick
    /// other than the current cel. The current frame and layer move to it. Frame and layer picks are dropped.
    pub(crate) fn pick_cel(&mut self, f: usize, li: usize) {
        if f >= self.doc.frames.len() || li >= self.doc.layers.len() {
            return;
        }
        if (f, li) != (self.frame, self.layer) && self.cel_picks.remove(&(f, li)) {
            return;
        }
        self.frame_picks.clear();
        self.layer_picks.clear();
        self.cel_picks.insert((self.frame, self.layer));
        self.cel_picks.insert((f, li));
        self.frame = f;
        self.frame_anchor = f;
        self.layer = li;
    }

    /// Deletes every picked cel, and the current one. A folder, a tilemap or a locked layer keeps its cels.
    /// One undo step covers them all.
    pub(crate) fn delete_picked_cels(&mut self) {
        let mut picked: Vec<(usize, usize)> = self.cel_picks.iter().copied().collect();
        picked.push((self.frame, self.layer));
        picked.sort_unstable();
        picked.dedup();
        picked.retain(|&(_, li)| {
            let layer = &self.doc.layers[li];
            !layer.folder && !layer.tilemap && !self.doc.layer_locked(li)
        });
        self.cel_picks.clear();
        if picked.is_empty() {
            self.set_status("No cels to delete on these layers");
            return;
        }
        self.push_undo();
        for &(f, li) in &picked {
            self.doc.delete_cels(li, f..f + 1);
        }
        self.set_status(format!("Deleted {} cels", picked.len()));
    }

    /// Starts dragging the edge of tag `tag`: its first frame if `left`, else its last.
    pub(crate) fn begin_tag_drag(&mut self, tag: usize, left: bool) {
        self.panels.tag_drag = Some(TagDrag { tag, left, changed: false });
    }

    /// Moves the dragged edge of a tag to `frame`. The tag keeps at least one frame: its first frame can't
    /// pass its last, nor the reverse. Undo is pushed once, when the edge first moves.
    pub(crate) fn drag_tag_edge(&mut self, frame: usize) {
        let Some(d) = self.panels.tag_drag else { return };
        let Some(t) = self.doc.tags.get(d.tag) else { return };
        let f = frame.min(self.doc.frames.len().saturating_sub(1));
        let (from, to) = if d.left { (f.min(t.to), t.to) } else { (t.from, f.max(t.from)) };
        if (from, to) == (t.from, t.to) {
            return;
        }
        if !d.changed {
            self.push_undo();
            self.panels.tag_drag = Some(TagDrag { changed: true, ..d });
        }
        let t = &mut self.doc.tags[d.tag];
        t.from = from;
        t.to = to;
    }
}

#[cfg(test)]
mod tests {
    use crate::app::{App, Cmd};
    use crate::doc::Sprite;

    /// A sprite of `frames` frames, one layer, with a red pixel at (0, 0) in each frame's cel as its number.
    fn sprite(frames: usize) -> Sprite {
        let mut s = Sprite::new(2, 2);
        for i in 1..frames {
            s.frames.push(s.frames[0].clone());
            s.animations[0].len = i + 1;
        }
        for (f, fr) in s.frames.iter_mut().enumerate() {
            std::sync::Arc::make_mut(&mut fr.cels[0]).set(0, 0, [f as u8 + 1, 0, 0, 255]);
        }
        s
    }

    fn pixel(s: &Sprite, f: usize) -> u8 {
        s.cel(f, 0).get(0, 0)[0]
    }

    #[test]
    fn linked_cels_take_the_first_picture_and_change_together() {
        let mut s = sprite(3);
        assert!(s.link_cels(0, 0..3));
        assert_eq!((pixel(&s, 1), pixel(&s, 2)), (1, 1), "they take the first one's picture");
        s.cel_mut(1, 0).set(1, 1, [9, 9, 9, 255]);
        s.sync_links(1);
        assert_eq!(s.cel(2, 0).get(1, 1), [9, 9, 9, 255], "an edit to one shows in the others");
    }

    #[test]
    fn a_single_cel_cannot_be_linked() {
        let mut s = sprite(2);
        assert!(!s.link_cels(0, 0..1));
        assert_eq!(s.link_of(0, 0), None);
    }

    #[test]
    fn unlinked_cels_keep_their_pictures_and_stop_sharing() {
        let mut s = sprite(2);
        s.link_cels(0, 0..2);
        assert!(s.unlink_cels(0, 0..2));
        assert!(!s.unlink_cels(0, 0..2), "nothing left to unlink");
        s.cel_mut(1, 0).set(1, 1, [9, 9, 9, 255]);
        s.sync_links(1);
        assert_eq!(s.cel(0, 0).get(1, 1)[3], 0, "the unlinked cel is not changed");
        assert_eq!(pixel(&s, 0), 1, "but it keeps its picture");
    }

    #[test]
    fn a_paste_writes_over_cels_and_unlinks_them() {
        let mut s = sprite(3);
        s.link_cels(0, 1..3);
        let pictures = s.copy_cels(0, 0..1);
        assert_eq!(s.paste_cels(0, 1, &pictures), 1);
        assert_eq!(pixel(&s, 1), 1);
        assert_eq!(s.link_of(1, 0), None, "the pasted cel is no longer linked");
        assert!(s.link_of(2, 0).is_some(), "the cel next to it keeps its link");
        assert_eq!(s.paste_cels(0, 3, &pictures), 0, "nothing is written past the last frame");
    }

    #[test]
    fn duplicates_stay_inside_their_animation() {
        let mut s = sprite(4);
        s.animations = vec![
            crate::doc::Animation { name: "A".into(), len: 2, looping: true },
            crate::doc::Animation { name: "B".into(), len: 2, looping: true },
        ];
        assert_eq!(s.duplicate_cels(0, 0..2), 0, "the first animation has no room after its two frames");
        assert_eq!(s.duplicate_cels(0, 0..1), 1);
        assert_eq!(pixel(&s, 1), 1, "the first cel goes over the second");
        assert_eq!(pixel(&s, 2), 3, "and the next animation is left alone");
    }

    #[test]
    fn cels_move_one_frame_later_and_back() {
        let mut s = sprite(4);
        assert!(s.move_cels(0, 0..2, true));
        assert_eq!([pixel(&s, 0), pixel(&s, 1), pixel(&s, 2), pixel(&s, 3)], [3, 1, 2, 4]);
        assert!(s.move_cels(0, 1..3, false));
        assert_eq!([pixel(&s, 0), pixel(&s, 1), pixel(&s, 2), pixel(&s, 3)], [1, 2, 3, 4]);
    }

    #[test]
    fn cels_do_not_move_out_of_their_animation() {
        let mut s = sprite(3);
        assert!(!s.move_cels(0, 2..3, true), "the last frame can't go later");
        assert!(!s.move_cels(0, 0..1, false), "the first frame can't go earlier");
        assert_eq!([pixel(&s, 0), pixel(&s, 1), pixel(&s, 2)], [1, 2, 3], "nothing moved");
    }

    #[test]
    fn a_moved_cel_keeps_its_link_and_opacity() {
        let mut s = sprite(3);
        s.link_cels(0, 0..2);
        s.set_cels_opacity(0, 0..1, 100);
        assert!(s.move_cels(0, 0..1, true));
        assert_eq!(s.frames[1].cel_alpha(0), 100, "the opacity moves with the cel");
        assert_eq!(s.frames[0].cel_alpha(0), 255);
        assert!(s.link_of(1, 0).is_some(), "the link moves with the cel");
    }

    #[test]
    fn delete_clears_the_cels_and_unlinks_them() {
        let mut s = sprite(3);
        s.link_cels(0, 0..3);
        assert_eq!(s.delete_cels(0, 0..1), 1);
        assert_eq!(s.cel(0, 0).get(0, 0)[3], 0, "the deleted cel is empty");
        assert_eq!(pixel(&s, 1), 1, "the cels linked with it keep their picture");
        s.sync_links(1);
        assert_eq!(s.cel(0, 0).get(0, 0)[3], 0, "and are not cleared by the link");
    }

    #[test]
    fn a_shifted_cel_moves_its_pixels_and_loses_those_off_the_sprite() {
        let mut s = sprite(1);
        s.shift_cel(0, 0, 1, 1);
        assert_eq!(s.cel(0, 0).get(0, 0)[3], 0, "the old pixel is gone");
        assert_eq!(s.cel(0, 0).get(1, 1), [1, 0, 0, 255]);
        s.shift_cel(0, 0, -5, 0);
        assert!(s.cel(0, 0).px.iter().all(|p| p[3] == 0), "a pixel pushed off the sprite is lost");
    }

    #[test]
    fn a_cel_opacity_changes_its_composite() {
        let mut s = sprite(1);
        let full = s.composite(0).get(0, 0)[3];
        s.set_cels_opacity(0, 0..1, 128);
        assert_eq!(full, 255);
        assert_eq!(s.composite(0).get(0, 0)[3], 128, "half opacity halves the cel's alpha");
        s.set_cels_opacity(0, 0..1, 255);
        assert!(s.frames[0].cel_opacity.is_empty(), "back to opaque clears the list");
    }

    /// An app with `frames` frames, the first to the last selected, and a red pixel in frame n's cel as n.
    fn app_with(frames: usize) -> App {
        let mut app = App::new();
        for _ in 1..frames {
            app.run(Cmd::FrameNew);
        }
        for f in 0..frames {
            app.doc.cel_mut(f, 0).set(0, 0, [f as u8 + 1, 0, 0, 255]);
        }
        app.frame_anchor = 0;
        app.frame = frames - 1;
        app
    }

    #[test]
    fn a_dragged_cel_follows_the_pointer_and_undoes_in_one_step() {
        let mut app = app_with(4);
        app.begin_cel_drag(0, 0);
        app.drag_cel_to(2);
        assert_eq!(app.frame, 2, "the selection follows the cel");
        let red = |app: &App, f: usize| app.doc.cel(f, 0).get(0, 0)[0];
        assert_eq!([red(&app, 0), red(&app, 1), red(&app, 2), red(&app, 3)], [2, 3, 1, 4]);
        app.run(Cmd::Undo);
        assert_eq!([red(&app, 0), red(&app, 1), red(&app, 2)], [1, 2, 3], "one undo step takes the whole drag back");
    }

    #[test]
    fn a_dragged_cel_stops_at_its_animation_and_a_locked_layer_does_not_drag() {
        let mut app = app_with(4);
        app.doc.animations = vec![
            crate::doc::Animation { name: "A".into(), len: 2, looping: true },
            crate::doc::Animation { name: "B".into(), len: 2, looping: true },
        ];
        app.begin_cel_drag(0, 0);
        app.drag_cel_to(3);
        assert_eq!(app.frame, 1, "the cel stops at the end of its animation");
        app.panels.cel_drag = None;
        app.doc.layers[0].locked = true;
        app.begin_cel_drag(0, 0);
        assert!(app.panels.cel_drag.is_none(), "a locked layer's cels don't move");
    }

    #[test]
    fn a_tag_edge_moves_its_end_and_keeps_the_tag_in_order() {
        let mut app = app_with(4);
        app.doc.tags.push(crate::doc::Tag {
            name: "T".into(),
            from: 1,
            to: 2,
            direction: crate::doc::TagDirection::Forward,
            colour: None,
        });
        let span = |app: &App| (app.doc.tags[0].from, app.doc.tags[0].to);
        app.begin_tag_drag(0, true);
        app.drag_tag_edge(0);
        assert_eq!(span(&app), (0, 2));
        app.drag_tag_edge(3);
        assert_eq!(span(&app), (2, 2), "the first frame stops at the last");
        app.run(Cmd::Undo);
        assert_eq!(span(&app), (1, 2), "one undo step takes back the whole drag");
        app.begin_tag_drag(0, false);
        app.drag_tag_edge(3);
        assert_eq!(span(&app), (1, 3));
        app.drag_tag_edge(0);
        assert_eq!(span(&app), (1, 1), "the last frame stops at the first");
    }

    #[test]
    fn ctrl_click_picks_cels_and_delete_takes_them_all() {
        let mut app = app_with(3);
        app.run(Cmd::CelPick(0, 0));
        assert_eq!(app.cel_picks.len(), 2, "the current cel and the picked one");
        app.run(Cmd::CelDelete);
        let alpha = |app: &App, f: usize| app.doc.cel(f, 0).get(0, 0)[3];
        assert_eq!((alpha(&app, 0), alpha(&app, 2)), (0, 0), "the picked cels are cleared");
        assert_eq!(app.doc.cel(1, 0).get(0, 0)[0], 2, "the cel between them is left alone");
        assert!(app.cel_picks.is_empty());
        app.run(Cmd::Undo);
        assert_eq!(app.doc.cel(0, 0).get(0, 0)[0], 1, "one undo step brings them back");
    }

    #[test]
    fn a_plain_frame_click_drops_the_picked_cels() {
        let mut app = app_with(3);
        app.run(Cmd::CelPick(0, 0));
        app.run(Cmd::FrameSelect(1));
        assert!(app.cel_picks.is_empty());
    }

    #[test]
    fn the_cel_commands_link_copy_paste_and_undo() {
        let mut app = app_with(3);
        app.run(Cmd::CelLink);
        assert!(app.doc.link_of(2, 0).is_some());
        assert_eq!(app.doc.cel(2, 0).get(0, 0)[0], 1, "the linked cels take the first one's picture");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.link_of(2, 0), None, "undo takes the link away");
        // Undo starts a new selection at the current frame, so the frames are selected again here.
        app.frame_anchor = 0;
        app.frame = 2;
        app.run(Cmd::CelCopy);
        app.frame_anchor = 1;
        app.frame = 1;
        app.run(Cmd::CelPaste);
        assert_eq!(app.doc.cel(1, 0).get(0, 0)[0], 1, "the copied cels are pasted from the selection's start");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.cel(1, 0).get(0, 0)[0], 2, "undo puts the pasted cel back");
    }

    #[test]
    fn a_locked_layer_refuses_changes_to_its_cels() {
        let mut app = app_with(2);
        app.doc.layers[0].locked = true;
        app.run(Cmd::CelDelete);
        assert_eq!(app.doc.cel(1, 0).get(0, 0)[3], 255, "the cel is still there");
        app.run(Cmd::CelLink);
        assert!(app.doc.link_of(1, 0).is_some(), "linking doesn't change pixels, so it still works");
    }

    #[test]
    fn cel_properties_set_opacity_and_move_the_current_cel() {
        let mut app = app_with(2);
        app.run(Cmd::CelProperties);
        assert_eq!(app.modal.as_ref().unwrap().fields[0], "100", "an opaque cel shows 100%");
        assert!(app.apply_cel_properties(&["50".into(), "1".into(), "0".into()]).is_ok());
        assert_eq!(app.doc.frames[1].cel_alpha(0), 128, "half opacity, rounded to the nearest step");
        assert_eq!(app.doc.cel(1, 0).get(1, 0)[3], 255, "the pixel moved one to the right");
        assert_eq!(app.doc.cel(1, 0).get(0, 0)[3], 0);
        assert!(app.apply_cel_properties(&["150".into(), "0".into(), "0".into()]).is_err());
        assert!(app.apply_cel_properties(&["50".into(), "x".into(), "0".into()]).is_err());
    }

    #[test]
    fn a_tag_can_be_renamed_moved_and_coloured() {
        let mut app = app_with(4);
        app.run(Cmd::TagAdd);
        let fields = app.modal.as_ref().map(|m| m.fields.clone());
        assert_eq!(fields, None, "adding a tag opens no dialog");
        app.run(Cmd::TagRename(0));
        {
            let m = app.modal.as_mut().unwrap();
            m.fields = vec!["Walk".into(), "2".into(), "4".into()];
        }
        app.modal_accept(0);
        let t = &app.doc.tags[0];
        assert_eq!((t.name.as_str(), t.from, t.to), ("Walk", 1, 3));
        app.run(Cmd::TagRename(0));
        app.modal.as_mut().unwrap().fields = vec!["Walk".into(), "4".into(), "2".into()];
        app.modal_accept(0);
        assert!(app.modal.is_some(), "a range that runs backwards is refused");
        app.modal = None;
        app.run(Cmd::TagColour(0, Some(2)));
        assert_eq!(app.doc.tags[0].colour, Some(2));
        app.run(Cmd::Undo);
        assert_eq!(app.doc.tags[0].colour, None, "undo takes the colour back");
    }
}
