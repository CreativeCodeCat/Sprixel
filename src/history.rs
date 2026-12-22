//! Undo and redo, as snapshots of the whole document. Each cel is shared between the steps that don't change
//! it, so a step costs memory only for the cels it changed. The steps form a tree: undoing and then editing
//! starts a new branch, and the branch that was left stays in the history, so any state can be gone back to
//! from Edit › History. Each step has a short name for that list.

use crate::app::{App, Cmd, ModalKind};
use crate::core::{IRect, Rgba};
use crate::doc::Sprite;
use std::collections::HashSet;
use std::sync::Arc;

const MAX_UNDO_BYTES: usize = 512 << 20;

#[derive(Clone)]
pub(crate) struct Snapshot {
    doc: Sprite,
    layer: usize,
    frame: usize,
    selection: Option<IRect>,
    /// The palette, for the steps that change it along with the pixels. Other steps leave it alone.
    palette: Option<Vec<Rgba>>,
}

impl Snapshot {
    fn same_state(&self, other: &Snapshot) -> bool {
        self.layer == other.layer
            && self.frame == other.frame
            && self.selection == other.selection
            && self.palette == other.palette
            && self.doc == other.doc
    }
}

/// One state in the history tree.
#[derive(Clone)]
struct Node {
    parent: Option<usize>,
    children: Vec<usize>,
    /// The child that redo goes to: the branch most recently left or made.
    active: Option<usize>,
    /// The short name of the step that led to this state.
    label: &'static str,
    /// Whether that step changed the palette, so undoing or redoing it moves the palette too.
    with_palette: bool,
    /// The state after the step, palette included. `None` once the node has been pruned.
    snap: Option<Snapshot>,
}

/// The undo history of one document: a tree of states, the state the document is in, and a step that
/// has begun but whose result is not recorded yet.
#[derive(Clone, Default)]
pub(crate) struct History {
    /// Every node made this session. Pruned nodes stay as empty entries, so indices never change.
    nodes: Vec<Node>,
    root: Option<usize>,
    cursor: usize,
    /// A step that has begun: its name and whether it changes the palette. Its result is taken when the next
    /// step begins, or before an undo, a redo or a jump.
    pending: Option<(&'static str, bool)>,
    /// While a transaction is open, the step it began takes in every edit, until it ends.
    in_transaction: bool,
}

/// One row of the history list: a state, its step's name, how deep it is in the tree, and whether the
/// document is in it now.
pub(crate) struct HistoryEntry {
    pub node: usize,
    pub label: &'static str,
    pub depth: usize,
    pub current: bool,
    /// Whether this state is on a branch that was left: not the current state or one it came from.
    pub off_path: bool,
}

impl History {
    fn alive(&self, i: usize) -> bool {
        self.nodes.get(i).is_some_and(|n| n.snap.is_some())
    }

    fn parent(&self, i: usize) -> Option<usize> {
        self.nodes.get(i).and_then(|n| n.parent)
    }

    fn depth(&self, mut i: usize) -> usize {
        let mut d = 0;
        while let Some(p) = self.parent(i) {
            d += 1;
            i = p;
        }
        d
    }

    /// How many steps undo can go back: the depth of the current state, and the step that has begun.
    pub(crate) fn steps(&self) -> usize {
        match self.root {
            Some(_) => self.depth(self.cursor) + self.pending.is_some() as usize,
            None => 0,
        }
    }

    /// The memory the history holds. A cel shared by several steps, which is most of them, is counted once.
    pub(crate) fn bytes(&self) -> usize {
        let mut seen = HashSet::new();
        let mut total = 0;
        for snap in self.nodes.iter().filter_map(|n| n.snap.as_ref()) {
            for cel in snap.doc.frames.iter().flat_map(|f| &f.cels) {
                if seen.insert(Arc::as_ptr(cel)) {
                    total += cel.w * cel.h * 4;
                }
            }
        }
        total
    }

    /// Whether nothing was ever recorded.
    pub(crate) fn is_untouched(&self) -> bool {
        self.root.is_none() && self.pending.is_none()
    }

    /// The current state and the ones it came from, back to the oldest kept.
    fn path(&self) -> Vec<usize> {
        let mut out = vec![self.cursor];
        let mut i = self.cursor;
        while let Some(p) = self.parent(i) {
            out.push(p);
            i = p;
        }
        out
    }

    fn add_root(&mut self, snap: Snapshot) {
        self.nodes.push(Node {
            parent: None,
            children: Vec::new(),
            active: None,
            label: "Open",
            with_palette: false,
            snap: Some(snap),
        });
        self.root = Some(self.nodes.len() - 1);
        self.cursor = self.nodes.len() - 1;
    }

    fn add_child(&mut self, label: &'static str, with_palette: bool, snap: Snapshot) {
        let i = self.nodes.len();
        self.nodes.push(Node {
            parent: Some(self.cursor),
            children: Vec::new(),
            active: None,
            label,
            with_palette,
            snap: Some(snap),
        });
        let parent = &mut self.nodes[self.cursor];
        parent.children.push(i);
        parent.active = Some(i);
        self.cursor = i;
    }

    /// Empties node `i` and every node below it.
    fn free_below(&mut self, i: usize) {
        let mut stack = vec![i];
        while let Some(n) = stack.pop() {
            if let Some(node) = self.nodes.get_mut(n) {
                stack.append(&mut node.children);
                node.snap = None;
                node.parent = None;
                node.active = None;
            }
        }
    }

    /// Drops the oldest state, and the branches that grew from it, so its child on the way to the current state
    /// becomes the oldest. Refused when the current state is the oldest.
    fn drop_root(&mut self) -> bool {
        let Some(root) = self.root else { return false };
        if root == self.cursor {
            return false;
        }
        let path = self.path();
        let Some(&next) = path.iter().find(|&&n| self.parent(n) == Some(root)) else { return false };
        let others: Vec<usize> = self.nodes[root].children.iter().copied().filter(|&c| c != next).collect();
        for c in others {
            self.free_below(c);
        }
        let old = &mut self.nodes[root];
        old.children.clear();
        old.snap = None;
        old.active = None;
        self.nodes[next].parent = None;
        self.root = Some(next);
        true
    }

    /// Drops the oldest state at the end of a branch that was left, to free memory.
    fn drop_oldest_branch_end(&mut self) -> bool {
        let path = self.path();
        let found = (0..self.nodes.len()).find(|&i| {
            self.alive(i)
                && Some(i) != self.root
                && !path.contains(&i)
                && self.nodes[i].children.iter().all(|&c| !self.alive(c))
        });
        let Some(i) = found else { return false };
        if let Some(p) = self.parent(i) {
            let parent = &mut self.nodes[p];
            parent.children.retain(|&c| c != i);
            if parent.active == Some(i) {
                parent.active = parent.children.last().copied();
            }
        }
        self.free_below(i);
        true
    }

    /// The rows of the history list, oldest first: at most `limit` of the newest states. A step that has begun
    /// is the last row and the current one; its node is `usize::MAX`, since it is not recorded yet.
    pub(crate) fn entries(&self, limit: usize) -> Vec<HistoryEntry> {
        let path = self.path();
        let alive: Vec<usize> = (0..self.nodes.len()).filter(|&i| self.alive(i)).collect();
        let mut rows: Vec<HistoryEntry> = alive
            .iter()
            .map(|&i| HistoryEntry {
                node: i,
                label: self.nodes[i].label,
                depth: self.depth(i),
                current: i == self.cursor && self.pending.is_none(),
                off_path: !path.contains(&i),
            })
            .collect();
        if let (Some((label, _)), Some(_)) = (self.pending, self.root) {
            let depth = self.depth(self.cursor) + 1;
            rows.push(HistoryEntry { node: usize::MAX, label, depth, current: true, off_path: false });
        }
        let skip = rows.len().saturating_sub(limit);
        rows.split_off(skip)
    }

    /// How many rows of the history list `entries` leaves out.
    pub(crate) fn hidden_entries(&self, limit: usize) -> usize {
        let rows = (0..self.nodes.len()).filter(|&i| self.alive(i)).count() + self.pending.is_some() as usize;
        rows.saturating_sub(limit)
    }
}

impl App {
    pub fn can_undo(&self) -> bool {
        self.history.pending.is_some() || self.history.parent(self.history.cursor).is_some()
    }

    pub fn can_redo(&self) -> bool {
        self.history.pending.is_none()
            && self.history.nodes.get(self.history.cursor).and_then(|n| n.active).is_some_and(|c| self.history.alive(c))
    }

    /// How many steps undo can go back.
    #[cfg(test)]
    pub(crate) fn undo_steps(&self) -> usize {
        self.history.steps()
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot {
            doc: self.doc.clone(),
            layer: self.layer,
            frame: self.frame,
            selection: self.selection,
            palette: None,
        }
    }

    /// Like `snapshot`, but the palette is kept too.
    pub(crate) fn snapshot_with_palette(&self) -> Snapshot {
        Snapshot { palette: Some(self.palette.clone()), ..self.snapshot() }
    }

    /// Puts the document in state `s`. The palette is only taken from it when `with_palette` is set.
    fn restore_state(&mut self, s: Snapshot, with_palette: bool) {
        if let (true, Some(p)) = (with_palette, s.palette) {
            self.palette = p;
            self.palette_sel = self.palette_sel.min(self.palette.len().saturating_sub(1));
        }
        self.doc = s.doc;
        self.layer = s.layer.min(self.doc.layers.len() - 1);
        self.frame = s.frame.min(self.doc.frames.len() - 1);
        self.selection = s.selection;
        // A plain palette edit is not undone, so the sections may no longer fit the palette.
        self.tidy_sections();
    }

    /// Records the current state before an edit.
    pub fn push_undo(&mut self) {
        self.push_step(false);
    }

    /// Records the current state, palette included, before an edit that changes both.
    pub fn push_undo_with_palette(&mut self) {
        self.push_step(true);
    }

    /// Begins a transaction: one undo step that takes in every edit until `end_transaction`, however many
    /// steps those edits would record on their own. Beginning one that is already open does nothing.
    pub(crate) fn begin_transaction(&mut self) {
        if !self.history.in_transaction {
            self.push_undo();
            self.history.in_transaction = true;
        }
    }

    /// Ends the transaction; later edits record their own steps again.
    pub(crate) fn end_transaction(&mut self) {
        self.history.in_transaction = false;
    }

    /// Begins a step named after the command or tool that is running. The state now is the one undo goes back
    /// to; the state after is taken when the next step begins, or before an undo, a redo or a jump.
    fn push_step(&mut self, with_palette: bool) {
        if self.history.in_transaction {
            // The transaction's step already holds the state before it, and takes in this edit.
            self.history.pending = self.history.pending.map(|(label, p)| (label, p || with_palette));
            return;
        }
        self.commit_pending();
        if self.history.root.is_none() {
            let start = self.snapshot_with_palette();
            self.history.add_root(start);
        }
        self.history.pending = Some((self.step_label, with_palette));
        self.dirty = true;
        self.prune_history();
    }

    /// Forgets the step that has just begun, for an edit that turned out to change nothing.
    pub(crate) fn discard_undo_step(&mut self) {
        if self.history.in_transaction {
            return;
        }
        self.history.pending = None;
    }

    /// Records a step after its edit is made, from `before`, the state taken before the edit: for an edit that
    /// only finds out afterwards whether it changed anything. The edit must leave the palette alone.
    pub(crate) fn push_snapshot(&mut self, before: Snapshot) {
        if self.history.in_transaction {
            return;
        }
        let before = Snapshot { palette: Some(self.palette.clone()), ..before };
        // The step that was running ended in the state before this edit.
        self.commit_pending_as(before.clone());
        if self.history.root.is_none() {
            self.history.add_root(before);
        }
        self.history.pending = Some((self.step_label, false));
        self.dirty = true;
        self.prune_history();
    }

    /// Records the result of the step that has begun, if it changed anything.
    fn commit_pending(&mut self) {
        if self.history.pending.is_some() {
            let after = self.snapshot_with_palette();
            self.commit_pending_as(after);
        }
    }

    /// Records `after` as the result of the step that has begun, unless it is the state the step began in.
    fn commit_pending_as(&mut self, after: Snapshot) {
        let Some((label, with_palette)) = self.history.pending.take() else { return };
        let cursor = self.history.cursor;
        if self.history.nodes.get(cursor).and_then(|n| n.snap.as_ref()).is_some_and(|s| s.same_state(&after)) {
            return;
        }
        self.history.add_child(label, with_palette, after);
        self.prune_history();
    }

    /// Keeps the history within the undo step limit (0 for none) and the memory limit.
    fn prune_history(&mut self) {
        loop {
            let steps = self.history.steps();
            let over_steps = self.undo_limit > 0 && steps > self.undo_limit;
            let over_bytes = self.history.bytes() > MAX_UNDO_BYTES && steps > 1;
            if !(over_steps || over_bytes) || !self.history.drop_root() {
                break;
            }
        }
        while self.history.bytes() > MAX_UNDO_BYTES && self.history.drop_oldest_branch_end() {}
    }

    /// Drops the step that has just begun when it left the slices as they are, so a slice step that changed
    /// nothing is not left in the undo history.
    pub(crate) fn drop_undo_if_no_slice_change(&mut self) {
        let before = self.history.nodes.get(self.history.cursor).and_then(|n| n.snap.as_ref());
        if !self.history.in_transaction
            && self.history.pending.is_some()
            && before.is_some_and(|s| s.doc.slices == self.doc.slices)
        {
            self.history.pending = None;
        }
    }

    /// Whether a palette lock refuses going to `s`: it would change the palette the sprite has now.
    fn refused_by_lock(&self, s: &Snapshot) -> bool {
        let recolours_differ =
            || s.doc.frames.iter().map(|f| &f.recolours).ne(self.doc.frames.iter().map(|f| &f.recolours));
        self.palette_locked
            && s.palette.as_ref().is_some_and(|p| {
                *p != self.palette || s.doc.palette_sections != self.doc.palette_sections || recolours_differ()
            })
    }

    pub(crate) fn undo(&mut self) {
        self.history.in_transaction = false;
        self.commit_pending();
        if let Some(p) = self.history.parent(self.history.cursor) {
            self.go_to_state(p, "Undo");
        }
    }

    pub(crate) fn redo(&mut self) {
        self.history.in_transaction = false;
        self.commit_pending();
        let next = self.history.nodes.get(self.history.cursor).and_then(|n| n.active);
        if let Some(c) = next.filter(|&c| self.history.alive(c)) {
            self.go_to_state(c, "Redo");
        }
    }

    /// Goes to any state in the history, on this branch or another: the steps between are undone back to
    /// where the branches meet, then redone forward to `target`.
    pub(crate) fn go_to_state(&mut self, target: usize, status: &str) {
        self.history.in_transaction = false;
        self.commit_pending();
        let h = &self.history;
        if target == h.cursor || !h.alive(target) {
            return;
        }
        let mut to_target = vec![target];
        let mut i = target;
        while let Some(p) = h.parent(i) {
            to_target.push(p);
            i = p;
        }
        let mut up = Vec::new();
        let mut meet = h.cursor;
        while !to_target.contains(&meet) {
            up.push(meet);
            match h.parent(meet) {
                Some(p) => meet = p,
                None => return,
            }
        }
        let down: Vec<usize> = to_target.iter().copied().take_while(|&n| n != meet).collect();
        let with_palette = up.iter().chain(&down).any(|&n| h.nodes[n].with_palette);
        let Some(snap) = h.nodes[target].snap.clone() else { return };
        if with_palette && self.refused_by_lock(&snap) {
            self.set_status(crate::app::PALETTE_LOCKED_MSG);
            return;
        }
        // Redo from each state passed through goes the way this jump went.
        for &n in up.iter().chain(&down) {
            if let Some(p) = self.history.parent(n) {
                self.history.nodes[p].active = Some(n);
            }
        }
        self.history.cursor = target;
        self.floating = None;
        self.restore_state(snap, with_palette);
        self.dirty = true;
        self.set_status(status);
    }
}

/// The short name of the step a command makes, for the history list. Commands that change nothing in the
/// document are never recorded, so they need no name.
pub(crate) fn step_name(cmd: Cmd) -> &'static str {
    use Cmd::*;
    match cmd {
        Cut => "Cut",
        Paste => "Paste",
        Delete => "Delete",
        FillSelection => "Fill Selection",
        StrokeSelection => "Stroke Selection",
        AlignSelectionToGrid => "Align to Grid",
        AlignCel(_) => "Align Layer",
        InvertColours => "Invert Colours",
        Desaturate => "Desaturate",
        Sharpen => "Sharpen",
        Blur => "Blur",
        Outline => "Outline",
        DropShadow => "Drop Shadow",
        Glow => "Glow",
        GradientMap => "Gradient Map",
        PipelineRun => "Run Pipeline",
        LayerEffectAdd(_) => "Add Layer Effect",
        LayerEffectRemoveLast => "Remove Layer Effect",
        LayerEffectClear => "Clear Layer Effects",
        LayerEffectApply => "Apply Layer Effects",
        GrayscaleSprite => "Convert to Grayscale",
        ToggleIndexed => "Indexed Mode",
        ToggleGrayscaleMode => "Grayscale Mode",
        FlipSelectionH | FlipSelectionV => "Flip Selection",
        RotateSelectionCw | RotateSelectionHalf | RotateSelectionCcw => "Turn Selection",
        SelectionToNewLayer => "Selection to New Layer",
        CropSprite => "Crop",
        TrimSprite => "Trim",
        ClearCanvas => "Clear",
        FlipH | FlipV => "Flip Sprite",
        RotateCw | RotateCcw => "Turn Sprite",
        LayerNew | LayerNewOutside => "New Layer",
        LayerNewFolder => "New Folder",
        LayerDuplicate => "Duplicate Layer",
        LayerPaste => "Paste Layer",
        LayerImport => "Import Layers",
        LayerImportReference => "Import Reference",
        LayerImportTileset => "Import Tileset",
        TileFill => "Fill Tiles",
        TilemapFlipX | TilemapFlipY => "Flip Cells",
        TilemapTurn => "Turn Cells",
        LayerDelete => "Delete Layer",
        LayerUp | LayerDown | LayerDrop(..) => "Move Layer",
        LayerToggle(_) => "Toggle Layer Visibility",
        FrameLayerToggle(..) => "Toggle Cel Visibility",
        LayerLockToggle(_) => "Lock Layer",
        LayerMergeDown => "Merge Down",
        LayerBlend(_) => "Blend Mode",
        LayerFlatten => "Flatten Image",
        LayerReferenceToggle => "Reference Layer",
        LayerBackgroundToggle => "Background Layer",
        LayerToTilemap => "Convert to Tilemap",
        LayerToPixels => "Convert to Pixels",
        RemoveUnusedTiles => "Remove Unused Tiles",
        TileFlipX | TileFlipY => "Flip Tile",
        TileRotate => "Turn Tile",
        LayerModeSet(..) => "Frame Mode",
        ContinueFrames => "Continue Frames",
        FrameNew => "New Frame",
        FrameDuplicate => "Duplicate Frame",
        FramePaste => "Paste Frames",
        FrameReverse => "Reverse Frames",
        FrameDelete => "Delete Frame",
        FrameMove(..) => "Move Frame",
        SetDuration(_) => "Frame Duration",
        CelLink => "Link Cels",
        CelUnlink => "Unlink Cels",
        CelPaste => "Paste Cels",
        CelDuplicate => "Duplicate Cel",
        CelDelete => "Delete Cel",
        CelMoveLater | CelMoveEarlier => "Move Cel",
        AnimationSplit => "Split Animation",
        AnimationJoin => "Join Animations",
        TagAdd => "New Tag",
        TagDelete(_) => "Delete Tag",
        TagColour(..) => "Tag Colour",
        SetTagDirection(..) => "Tag Direction",
        ClearGuides => "Clear Guides",
        SliceDelete => "Delete Slice",
        SliceFromSelection => "New Slice",
        ImportSlices => "Import Slices",
        ImportSequence => "Import Sequence",
        PaletteAdd => "Add Colour",
        PaletteHarmony(_) => "Add Colours",
        PaletteRemove => "Remove Colour",
        PalettePaste => "Paste Colours",
        PaletteReset => "Reset Palette",
        PaletteDropOnCanvas(..) => "Recolour",
        PaletteMove(..) => "Move Colour",
        PaletteSort(_) => "Sort Palette",
        PalettePreset(_) => "Load Palette",
        PaletteImport => "Import Palette",
        PaletteSectionRemove => "Remove Section",
        PaletteSectionClear => "Clear Sections",
        PaletteHistory(_) => "Restore Palette",
        PaletteCycleRemove(_) => "Remove Cycle",
        FrameRecolourClear => "Clear Recolours",
        Nudge(..) => "Move",
        _ => "Edit",
    }
}

/// The short name of the step a dialog makes when it is applied.
pub(crate) fn dialog_step_name(kind: &ModalKind) -> &'static str {
    use crate::adjust::Kind;
    match kind {
        ModalKind::AdjustColours(Kind::Brightness) => "Brightness",
        ModalKind::AdjustColours(Kind::Contrast) => "Contrast",
        ModalKind::AdjustColours(Kind::Hue) => "Hue",
        ModalKind::AdjustColours(Kind::Saturation) => "Saturation",
        ModalKind::AdjustColours(Kind::Gamma) => "Gamma",
        ModalKind::AdjustColours(Kind::Posterize) => "Posterize",
        ModalKind::Noise => "Noise",
        ModalKind::Dither => "Dither",
        ModalKind::Pixelate => "Pixelate",
        ModalKind::Convolve => "Custom Kernel",
        ModalKind::ColourBalance => "Colour Balance",
        ModalKind::ReplaceColour => "Replace Colour",
        ModalKind::Pipeline => "Run Pipeline",
        ModalKind::CanvasSize => "Canvas Size",
        ModalKind::ResizeSprite => "Resize Sprite",
        ModalKind::RotateAngle => "Rotate",
        ModalKind::FeatherSelection => "Feather Selection",
        ModalKind::PaletteResize => "Resize Palette",
        ModalKind::CelProperties => "Cel Properties",
        _ => "Edit",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;

    #[test]
    fn a_palette_from_the_sprite_leaves_the_pixels_alone_and_undoes() {
        let mut app = App::new();
        let before = app.palette.clone();
        let cel = app.doc.cel_mut(0, 0);
        cel.set(0, 0, [0, 0, 0, 255]);
        cel.set(1, 0, [250, 250, 250, 255]);
        cel.set(2, 0, [250, 0, 0, 255]);
        app.palette_from_sprite(2);
        assert_eq!(app.palette.len(), 2);
        assert_eq!(app.cel().get(0, 0), [0, 0, 0, 255], "the pixels are not changed");
        assert_eq!(app.cel().get(2, 0), [250, 0, 0, 255]);
        app.run(Cmd::Undo);
        assert_eq!(app.palette, before);
    }

    #[test]
    fn resizing_the_palette_keeps_the_pixels_and_undoes() {
        let mut app = App::new();
        let before = app.palette.clone();
        app.palette_sel = before.len() - 1;
        app.doc.cel_mut(0, 0).set(0, 0, [1, 2, 3, 255]);
        assert_eq!(app.palette_resize(before.len()), format!("The palette already has {} colours", before.len()));
        app.palette_resize(3);
        assert_eq!(app.palette.len(), 3);
        assert_eq!(app.palette_sel, 2, "the selection stays in range");
        app.palette_resize(5);
        assert_eq!(app.palette[..3], before[..3]);
        assert_eq!(app.palette[4], [0, 0, 0, 255], "new swatches are opaque black");
        assert_eq!(app.cel().get(0, 0), [1, 2, 3, 255], "the pixels are not changed");
        app.run(Cmd::Undo);
        assert_eq!(app.palette.len(), 3);
        app.run(Cmd::Undo);
        assert_eq!(app.palette, before);
    }

    #[test]
    fn a_locked_palette_refuses_changes_but_the_pixels_can_still_be_painted() {
        let mut app = App::new();
        let before = app.palette.clone();
        app.run(Cmd::TogglePaletteLock);
        assert!(app.palette_locked);
        app.palette_sel = 1;
        app.run(Cmd::PaletteRemove);
        app.run(Cmd::PaletteResize);
        app.run(Cmd::PaletteSort(crate::palette::SortBy::Hue));
        app.run(Cmd::PaletteMove(0, 1));
        app.run(Cmd::PalettePreset(0));
        assert!(app.modal.is_none(), "a locked palette does not open its dialogs");
        assert_eq!(app.palette, before);
        assert_eq!(app.status, crate::app::PALETTE_LOCKED_MSG);

        app.doc.cel_mut(0, 0).set(0, 0, [1, 2, 3, 255]);
        assert_eq!(app.cel().get(0, 0), [1, 2, 3, 255]);

        app.run(Cmd::TogglePaletteLock);
        assert!(!app.palette_locked);
        app.run(Cmd::PaletteRemove);
        assert_eq!(app.palette.len(), before.len() - 1, "unlocked, the palette changes again");
    }

    #[test]
    fn a_locked_palette_also_refuses_undo_and_redo_that_would_change_it() {
        let mut app = App::new();
        let before = app.palette.clone();
        app.push_undo_with_palette();
        app.palette.pop();
        app.run(Cmd::TogglePaletteLock);
        app.push_undo();
        app.doc.cel_mut(0, 0).set(0, 0, [1, 2, 3, 255]);

        app.run(Cmd::Undo);
        assert_ne!(app.cel().get(0, 0), [1, 2, 3, 255], "undoing a pixel step still works while locked");
        app.run(Cmd::Undo);
        assert_eq!(app.palette.len(), before.len() - 1, "undo would bring the palette back, so it is refused");
        assert_eq!(app.status, crate::app::PALETTE_LOCKED_MSG);
        assert!(app.can_undo(), "the refused step stays on the undo stack");

        app.run(Cmd::Redo);
        assert_eq!(app.palette.len(), before.len() - 1, "redo of a pixel step still works while locked");
        app.run(Cmd::Undo);
        app.run(Cmd::TogglePaletteLock);
        app.run(Cmd::Undo);
        assert_eq!(app.palette, before, "unlocked, the palette undo goes through");
    }

    fn section(name: &str, start: usize) -> crate::doc::PaletteSection {
        crate::doc::PaletteSection { name: name.into(), start }
    }

    #[test]
    fn palette_sections_start_at_the_selected_swatch_and_follow_their_swatches() {
        let mut app = App::new();
        app.palette = (0..6).map(|i| [i as u8 * 10, 0, 0, 255]).collect();
        app.palette_sel = 2;
        app.modal = Some(crate::app::Modal::new(crate::app::ModalKind::PaletteSectionNew, vec!["Skin".into()]));
        app.modal_accept(0);
        assert_eq!(app.doc.palette_sections, vec![section("", 0), section("Skin", 2)]);

        app.palette_sel = 2;
        app.modal = Some(crate::app::Modal::new(crate::app::ModalKind::PaletteSectionNew, vec!["Again".into()]));
        app.modal_accept(0);
        assert_eq!(app.doc.palette_sections.len(), 2, "a second section cannot start at the same swatch");

        // Removing a swatch before the section moves the section up with it.
        app.palette_sel = 0;
        app.run(Cmd::PaletteRemove);
        assert_eq!(app.palette.len(), 5);
        assert_eq!(app.doc.palette_sections, vec![section("", 0), section("Skin", 1)]);

        // Removing the section keeps its swatches, which join the one before it.
        app.palette_sel = 3;
        app.run(Cmd::PaletteSectionRemove);
        assert_eq!(app.doc.palette_sections, vec![section("", 0)]);
    }

    #[test]
    fn sorting_is_refused_while_there_are_sections_and_undo_restores_them() {
        let mut app = App::new();
        let before = app.palette.clone();
        app.palette_sel = 1;
        app.modal = Some(crate::app::Modal::new(crate::app::ModalKind::PaletteSectionNew, vec!["Trim".into()]));
        app.modal_accept(0);
        app.run(Cmd::PaletteSort(crate::palette::SortBy::Hue));
        assert_eq!(app.status, "Remove the palette sections before sorting");
        assert_eq!(app.palette, before, "sorting changes nothing");

        app.run(Cmd::Undo);
        assert!(app.doc.palette_sections.is_empty(), "undo takes the section back out");
        assert_eq!(app.palette, before);
    }

    #[test]
    fn a_locked_palette_refuses_undo_that_would_change_its_sections() {
        let mut app = App::new();
        app.palette_sel = 1;
        app.modal = Some(crate::app::Modal::new(crate::app::ModalKind::PaletteSectionNew, vec!["Trim".into()]));
        app.modal_accept(0);
        assert_eq!(app.doc.palette_sections.len(), 2);
        app.run(Cmd::TogglePaletteLock);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.palette_sections.len(), 2, "the locked palette keeps its sections");
        assert_eq!(app.status, crate::app::PALETTE_LOCKED_MSG);
    }

    #[test]
    fn replaced_palettes_are_kept_in_the_history_and_can_come_back() {
        let mut app = App::new();
        let original = app.palette.clone();
        app.palette_presets = vec![crate::palette::PalettePreset {
            name: "Two".into(),
            colours: vec![[9, 9, 9, 255], [8, 8, 8, 255]],
            path: None,
        }];
        app.run(Cmd::PalettePreset(0));
        assert_eq!(app.palette.len(), 2);
        assert_eq!(app.palette_history, vec![original.clone()]);

        app.run(Cmd::PaletteHistory(0));
        assert_eq!(app.palette, original);
        assert_eq!(app.palette_history.len(), 2, "the palette it replaced is kept too, so it can flip back");
        app.run(Cmd::Undo);
        assert_eq!(app.palette.len(), 2, "undo takes the restore back");

        app.run(Cmd::TogglePaletteLock);
        app.run(Cmd::PaletteHistory(0));
        assert_eq!(app.palette.len(), 2, "a locked palette does not come back from the history");
    }

    #[test]
    fn flatten_image_needs_two_layers_and_undoes_in_one_step() {
        let mut app = App::new();
        app.run(Cmd::LayerFlatten);
        assert_eq!(app.status, "There is only one layer");
        app.doc.insert_layer(1, crate::doc::Layer::new("Top"), None);
        std::sync::Arc::make_mut(&mut app.doc.frames[0].cels[1]).set(0, 0, [9, 9, 9, 255]);
        app.layer = 1;
        app.run(Cmd::LayerFlatten);
        assert_eq!(app.doc.layers.len(), 1);
        assert_eq!(app.layer, 0);
        assert_eq!(app.cel().get(0, 0), [9, 9, 9, 255]);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers.len(), 2, "one undo brings the layers back");
    }

    #[test]
    fn colour_cycles_are_checked_follow_their_swatches_and_undo() {
        use crate::app::{Modal, ModalKind};
        use crate::doc::PaletteCycle;
        let mut app = App::new();
        app.palette = (0..6).map(|i| [i as u8 * 10, 0, 0, 255]).collect();
        app.modal = Some(Modal::new(ModalKind::PaletteCycle, vec!["2".into(), "4".into(), "100".into()]));
        app.modal_accept(0);
        assert_eq!(app.doc.palette_cycles, vec![PaletteCycle { from: 1, to: 3, step_ms: 100 }]);

        app.modal = Some(Modal::new(ModalKind::PaletteCycle, vec!["4".into(), "5".into(), "100".into()]));
        app.modal_accept(0);
        assert!(app.modal.as_ref().is_some_and(|m| m.error.is_some()), "overlapping cycles are refused");
        app.modal = Some(Modal::new(ModalKind::PaletteCycle, vec!["5".into(), "5".into(), "100".into()]));
        app.modal_accept(0);
        assert!(app.modal.as_ref().is_some_and(|m| m.error.is_some()), "a cycle needs two swatches");
        app.modal = None;

        // Removing a swatch before the cycle moves it along; one inside it shrinks it.
        app.palette_sel = 0;
        app.run(Cmd::PaletteRemove);
        assert_eq!(app.doc.palette_cycles, vec![PaletteCycle { from: 0, to: 2, step_ms: 100 }]);
        app.palette_sel = 1;
        app.run(Cmd::PaletteRemove);
        assert_eq!(app.doc.palette_cycles, vec![PaletteCycle { from: 0, to: 1, step_ms: 100 }]);
        app.palette_sel = 1;
        app.run(Cmd::PaletteRemove);
        assert!(app.doc.palette_cycles.is_empty(), "a cycle of one swatch is dropped");

        app.run(Cmd::Undo);
        assert_eq!(
            app.doc.palette_cycles,
            vec![PaletteCycle { from: 0, to: 1, step_ms: 100 }],
            "undo brings the removed swatch back into its cycle"
        );
        for _ in 0..3 {
            app.run(Cmd::Undo);
        }
        assert!(app.doc.palette_cycles.is_empty(), "undo goes back to before the cycle was added");
    }

    #[test]
    fn sorting_is_refused_while_there_are_colour_cycles() {
        let mut app = App::new();
        let before = app.palette.clone();
        app.doc.palette_cycles = vec![crate::doc::PaletteCycle { from: 0, to: 1, step_ms: 100 }];
        app.run(Cmd::PaletteSort(crate::palette::SortBy::Hue));
        assert_eq!(app.status, "Remove the colour cycles before sorting");
        assert_eq!(app.palette, before);
    }

    #[test]
    fn a_frame_recolour_follows_its_swatch_and_undoes() {
        use crate::app::{Modal, ModalKind};
        let mut app = App::new();
        app.palette = (0..4).map(|i| [i as u8 * 10, 0, 0, 255]).collect();
        app.doc.insert_frame_after(0, app.doc.frames[0].clone());
        app.frame = 1;
        app.palette_sel = 2;
        app.run(Cmd::FrameRecolour);
        assert!(matches!(app.modal, Some(ref m) if m.kind == ModalKind::FrameRecolour(2) && m.fields[0] == "#140000"));
        app.modal = Some(Modal::new(ModalKind::FrameRecolour(2), vec!["#FFFFFF".into()]));
        app.modal_accept(0);
        assert_eq!(app.doc.frames[1].recolours, vec![(2, [255, 255, 255, 255])]);
        assert!(app.doc.frames[0].recolours.is_empty(), "only the current frame changes");

        // The recolour moves with its swatch, and goes with it when it is removed.
        app.run(Cmd::PaletteMove(2, 0));
        assert_eq!(app.doc.frames[1].recolours, vec![(0, [255, 255, 255, 255])]);
        app.run(Cmd::PaletteSort(crate::palette::SortBy::Hue));
        assert_eq!(app.status, "Clear the frame recolours before sorting");
        app.palette_sel = 0;
        app.run(Cmd::PaletteRemove);
        assert!(app.doc.frames[1].recolours.is_empty());

        app.run(Cmd::Undo);
        assert_eq!(app.doc.frames[1].recolours, vec![(0, [255, 255, 255, 255])], "undo brings the swatch back");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.frames[1].recolours, vec![(2, [255, 255, 255, 255])], "and the move");
        app.run(Cmd::Undo);
        assert!(app.doc.frames[1].recolours.is_empty(), "undo goes back to before the recolour");
    }

    #[test]
    fn a_frame_recolour_set_to_the_swatch_colour_goes_away_and_the_lock_guards_it() {
        use crate::app::{Modal, ModalKind};
        let mut app = App::new();
        let own = hex_of(app.palette[1]);
        app.doc.frames[0].recolours = vec![(1, [1, 2, 3, 255])];
        app.modal = Some(Modal::new(ModalKind::FrameRecolour(1), vec![own]));
        app.modal_accept(0);
        assert!(app.doc.frames[0].recolours.is_empty());

        app.run(Cmd::TogglePaletteLock);
        app.palette_sel = 1;
        app.run(Cmd::FrameRecolour);
        assert!(app.modal.is_none(), "a locked palette does not open the dialog");
        app.run(Cmd::Undo);
        assert!(app.doc.frames[0].recolours.is_empty(), "undo would bring the recolour back, so it is refused");
        assert_eq!(app.status, crate::app::PALETTE_LOCKED_MSG);
    }

    fn hex_of(c: crate::core::Rgba) -> String {
        crate::palette::hex(c)
    }

    #[test]
    fn each_palette_edit_undoes_in_one_step() {
        use crate::app::{Modal, ModalKind};
        let mut app = App::new();
        let start = app.palette.clone();
        let mut steps = vec![start.clone()];

        app.primary = [1, 2, 3, 255];
        app.run(Cmd::PaletteAdd);
        steps.push(app.palette.clone());
        app.modal = Some(Modal::new(ModalKind::EditColor(0), vec!["#102030".into()]));
        app.modal_accept(0);
        steps.push(app.palette.clone());
        app.run(Cmd::PaletteMove(0, 1));
        steps.push(app.palette.clone());
        app.palette_sel = 0;
        app.run(Cmd::PaletteRemove);
        steps.push(app.palette.clone());
        app.palette_clip = Some([7, 7, 7, 255]);
        app.run(Cmd::PalettePaste);
        steps.push(app.palette.clone());
        app.run(Cmd::PaletteSort(crate::palette::SortBy::Lightness));
        steps.push(app.palette.clone());
        app.run(Cmd::PaletteReset);
        assert_eq!(app.palette.len(), start.len());

        // Each undo takes back exactly one of the edits, newest first.
        for expected in steps.iter().rev() {
            app.run(Cmd::Undo);
            assert_eq!(&app.palette, expected);
        }
    }

    #[test]
    fn a_layer_blend_mode_undoes_and_a_folder_refuses_one() {
        use crate::core::BlendMode;
        let mut app = App::new();
        app.run(Cmd::LayerBlend(BlendMode::Screen));
        assert_eq!(app.doc.layers[0].blend, BlendMode::Screen);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers[0].blend, BlendMode::Normal);
        app.doc.insert_layer(1, crate::doc::Layer::folder("F"), None);
        app.layer = 1;
        app.run(Cmd::LayerBlend(BlendMode::Multiply));
        assert_eq!(app.doc.layers[1].blend, BlendMode::Normal);
        assert_eq!(app.status, "A folder has no pixels to blend");
    }

    #[test]
    fn layer_properties_change_the_name_and_opacity_in_one_undo_step() {
        use crate::app::ModalKind;
        let mut app = App::new();
        app.doc.layers[0].blend = crate::core::BlendMode::Screen;
        app.doc.cel_mut(0, 0).set(0, 0, [1, 2, 3, 255]);
        app.run(Cmd::LayerProperties);
        let m = app.modal.as_mut().expect("the dialog opens");
        assert_eq!(m.kind, ModalKind::LayerProperties(0));
        assert_eq!(m.fields[1], "100");
        assert!(app.layer_properties(0)[0].contains("Screen"), "the summary names the blend mode");
        assert!(app.layer_properties(0)[0].contains("pixels on 1 of 1 frames"));

        let before = app.doc.layers[0].name.clone();
        let m = app.modal.as_mut().unwrap();
        m.fields = vec!["Ink".into(), "150".into()];
        app.modal_accept(0);
        assert!(app.modal.as_ref().is_some_and(|m| m.error.is_some()), "opacity over 100 is refused");
        app.modal.as_mut().unwrap().fields = vec!["Ink".into(), "50".into()];
        app.modal_accept(0);
        assert_eq!(app.doc.layers[0].name, "Ink");
        assert_eq!(app.doc.layers[0].opacity, 128);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers[0].name, before);
        assert_eq!(app.doc.layers[0].opacity, 255, "one undo puts both back");
    }

    #[test]
    fn a_reference_layer_refuses_paint_and_merging_and_its_toggle_undoes() {
        let mut app = App::new();
        app.doc.insert_layer(1, crate::doc::Layer::new("Ref"), None);
        app.layer = 1;
        app.run(Cmd::LayerReferenceToggle);
        assert!(app.doc.layers[1].reference);
        assert!(app.layer_blocked());
        assert_eq!(app.status, "The current layer is a reference layer");
        app.run(Cmd::LayerMergeDown);
        assert_eq!(app.doc.layers.len(), 2, "a reference layer is not merged");
        assert_eq!(app.status, "Reference layers are not merged");
        app.run(Cmd::Undo);
        assert!(!app.doc.layers[1].reference, "undo makes it an ordinary layer again");
    }

    #[test]
    fn a_background_layer_goes_to_the_bottom_is_filled_and_stays_there() {
        use crate::app::{Modal, ModalKind};
        let mut app = App::new();
        app.doc.insert_layer(1, crate::doc::Layer::new("Ground"), None);
        std::sync::Arc::make_mut(&mut app.doc.frames[0].cels[1]).set(0, 0, [10, 20, 30, 255]);
        app.secondary = [200, 210, 220, 0];
        app.layer = 1;
        app.run(Cmd::LayerBackgroundToggle);
        assert_eq!(app.layer, 0);
        assert!(app.doc.layers[0].background && app.doc.layers[0].name == "Ground");
        assert_eq!(app.cel().get(0, 0), [10, 20, 30, 255]);
        assert_eq!(app.cel().get(1, 1), [200, 210, 220, 255], "clear pixels take the secondary colour, opaque");

        app.run(Cmd::LayerUp);
        assert_eq!(app.status, "The background layer stays at the bottom");
        app.layer = 1;
        app.run(Cmd::LayerDown);
        assert_eq!(app.doc.layers[1].name, "Layer 1", "nothing goes below the background");
        let (at, depth) = app.doc.insertion(0, false, u8::MAX);
        app.run(Cmd::LayerDrop(1, at, depth));
        assert!(app.doc.layers[0].background);
        app.layer = 0;
        app.run(Cmd::LayerBlend(crate::core::BlendMode::Multiply));
        assert_eq!(app.doc.layers[0].blend, crate::core::BlendMode::Normal);
        app.run(Cmd::LayerReferenceToggle);
        assert!(!app.doc.layers[0].reference);
        app.modal = Some(Modal::new(ModalKind::LayerProperties(0), vec!["Ground".into(), "50".into()]));
        app.modal_accept(0);
        assert!(app.modal.as_ref().is_some_and(|m| m.error.is_some()), "its opacity stays at 100");
        app.modal = None;

        // Cutting a selection leaves the secondary colour, not clear pixels.
        app.selection = Some(crate::core::IRect::new(0, 0, 1, 1));
        app.secondary = [1, 1, 1, 255];
        app.run(Cmd::Cut);
        assert_eq!(app.cel().get(0, 0), [1, 1, 1, 255]);

        app.run(Cmd::LayerDuplicate);
        assert!(!app.doc.layers[1].background, "a copy of the background is an ordinary layer");

        app.layer = 0;
        app.run(Cmd::LayerBackgroundToggle);
        assert!(!app.doc.layers[0].background, "the toggle makes it ordinary again");
    }

    #[test]
    fn a_tilemap_layer_carries_edits_to_every_copy_and_undoes() {
        use crate::app::{Modal, ModalKind};
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 2);
        app.run(Cmd::LayerToTilemap);
        assert!(matches!(app.modal, Some(ref m) if m.kind == ModalKind::TilemapSize(0) && m.fields[0] == "16"));
        app.modal = Some(Modal::new(ModalKind::TilemapSize(0), vec!["2".into(), "2".into()]));
        app.modal_accept(0);
        assert!(app.doc.layers[0].tilemap);
        assert_eq!(app.doc.grid(0, 0), Some(&vec![0, 0]));

        // Paint one cell, which becomes a tile; copy it into the other cell by hand, as a stamp would.
        app.push_undo();
        app.doc.cel_mut(0, 0).set(0, 0, [9, 9, 9, 255]);
        app.tick(16.0);
        assert_eq!(app.doc.grid(0, 0), Some(&vec![1, 0]));
        app.doc.frames[0].grids[0] = Some(vec![1, 1]);
        app.doc.cel_mut(0, 0).set(2, 0, [9, 9, 9, 255]);
        app.tick(16.0);
        app.doc.cel_mut(0, 0).set(1, 1, [1, 1, 1, 255]);
        app.tick(16.0);
        assert_eq!(app.doc.cel(0, 0).get(3, 1), [1, 1, 1, 255], "the edit reached the other copy");

        app.run(Cmd::Undo);
        assert_eq!(app.doc.cel(0, 0).get(0, 0)[3], 0);
        app.run(Cmd::Undo);
        assert!(!app.doc.layers[0].tilemap, "undo takes the conversion back too");
    }

    #[test]
    fn flipping_every_frame_turns_a_tilemap_back_into_pixels() {
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 2);
        app.doc.cel_mut(0, 0).set(0, 0, [9, 9, 9, 255]);
        let f = app.doc.frames[0].clone();
        app.doc.insert_frame_after(0, f);
        app.doc.make_tilemap(0, 2, 2).unwrap();
        app.run(Cmd::SetTransformScope(crate::app::TransformScope::Sprite));
        app.run(Cmd::FlipH);
        assert!(!app.doc.layers[0].tilemap);
        assert!(app.status.contains("is an ordinary layer again"));
        assert_eq!(app.doc.cel(1, 0).get(3, 0), [9, 9, 9, 255], "the pixels are kept");
    }

    #[test]
    fn the_tile_tool_places_picks_and_empties_tiles() {
        use crate::tools::Tool;
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 2);
        app.doc.cel_mut(0, 0).set(0, 0, [9, 9, 9, 255]);
        app.doc.make_tilemap(0, 2, 2).unwrap();
        app.tool = Tool::Tile;
        let inp = crate::platform::Input::default();
        let alt = crate::platform::Input { alt: true, ..Default::default() };

        app.canvas_press(0, (0, 0), (0, 0), &alt);
        assert_eq!(app.tile_brush, 1, "Alt+click picks the cell's tile");
        app.canvas_press(0, (3, 1), (0, 0), &inp);
        app.drag = None;
        assert_eq!(app.doc.grid(0, 0), Some(&vec![1, 1]));
        assert_eq!(app.doc.cel(0, 0).get(2, 0), [9, 9, 9, 255]);
        app.canvas_press(1, (0, 0), (0, 0), &inp);
        app.drag = None;
        assert_eq!(app.doc.grid(0, 0), Some(&vec![0, 1]), "the right button empties the cell");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.grid(0, 0), Some(&vec![1, 1]), "each press is one undo step");

        app.doc.insert_layer(1, crate::doc::Layer::new("Plain"), None);
        app.layer = 1;
        app.canvas_press(0, (0, 0), (0, 0), &inp);
        app.drag = None;
        assert!(!app.doc.layers[1].tilemap, "an ordinary layer gets a copy, not a tilemap");
        assert_eq!(app.doc.cel(0, 1).get(0, 0), app.doc.tileset.as_ref().unwrap().tiles[1].get(0, 0));
    }

    #[test]
    fn a_copied_layer_pastes_above_the_current_one_and_undoes() {
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(0, 0, [7, 7, 7, 255]);
        app.run(Cmd::LayerPaste);
        assert_eq!(app.status, "Copy a layer first (Layer › Copy Layer)");
        app.run(Cmd::LayerCopy);
        app.doc.cel_mut(0, 0).set(0, 0, [1, 1, 1, 255]);
        app.run(Cmd::LayerPaste);
        assert_eq!(app.doc.layers.len(), 2);
        assert_eq!(app.layer, 1, "the copy is above, and selected");
        assert_eq!(app.cel().get(0, 0), [7, 7, 7, 255], "it is the layer as it was copied");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers.len(), 1);
    }

    #[test]
    fn an_imported_reference_is_a_reference_layer() {
        let dir = std::env::temp_dir().join(format!("sprixel-import-ref-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("Sketch.png");
        let mut img = crate::doc::Image::new(2, 2);
        img.set(0, 0, [9, 9, 9, 255]);
        crate::formats::save_png(&png, &img).unwrap();
        let mut app = App::new();
        app.run(Cmd::LayerImportReference);
        assert!(app.file_dialog.is_some(), "the dialog opens");
        app.file_dialog = None;
        app.dialog_done(crate::app::DialogFor::ImportReference, png);
        assert_eq!(app.doc.layers.len(), 2);
        assert!(app.doc.layers[1].reference, "the import is a reference layer");
        assert!(!app.doc.layers[0].reference);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn layers_import_from_png_and_sprixel_files() {
        let dir = std::env::temp_dir().join(format!("sprixel-import-layers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut img = crate::doc::Image::new(2, 2);
        img.set(1, 1, [3, 4, 5, 255]);
        let png = dir.join("Leaf.png");
        crate::formats::save_png(&png, &img).unwrap();
        let mut two = crate::doc::Sprite::new(2, 2);
        two.insert_layer(1, crate::doc::Layer::new("Top"), None);
        let project = dir.join("two.sprixel");
        crate::formats::save_project(&project, &two, &[]).unwrap();

        let mut app = App::new();
        app.import_layers(&png);
        assert_eq!(app.doc.layers.len(), 2);
        assert_eq!(app.doc.layers[1].name, "Leaf");
        let (cx, cy) = ((app.doc.w as i32 - 2) / 2, (app.doc.h as i32 - 2) / 2);
        assert_eq!(app.cel().get(cx + 1, cy + 1), [3, 4, 5, 255], "the image sits in the middle");

        // An image bigger than the sprite is shrunk to fit, and the status says so.
        let (w, h) = (app.doc.w, app.doc.h);
        let mut big = crate::doc::Image::new(2 * w, 2 * h);
        for (x, y) in [(0, 0), (2 * w - 1, 2 * h - 1)] {
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                big.set(x as i32 + dx - (x as i32 % 2), y as i32 + dy - (y as i32 % 2), [8, 8, 8, 255]);
            }
        }
        let big_png = dir.join("Big.png");
        crate::formats::save_png(&big_png, &big).unwrap();
        app.import_layers(&big_png);
        assert_eq!(app.cel().get(0, 0), [8, 8, 8, 255], "the whole image fits: its top-left corner…");
        assert_eq!(app.cel().get(w as i32 - 1, h as i32 - 1), [8, 8, 8, 255], "…and its bottom-right");
        assert!(app.status.contains("is shrunk to"), "{}", app.status);
        app.run(Cmd::Undo);
        app.import_layers(&project);
        assert_eq!(app.doc.layers.len(), 4, "every layer of the project comes in");
        assert_eq!(app.doc.layers[3].name, "Top");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers.len(), 2, "each import is one undo step");
        app.import_layers(&dir.join("notes.txt"));
        assert!(app.status.starts_with("Could not import layers"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_tile_tool_copies_tiles_onto_an_ordinary_layer() {
        use crate::tools::Tool;
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 2);
        app.doc.cel_mut(0, 0).set(0, 0, [9, 9, 9, 255]);
        app.doc.make_tilemap(0, 2, 2).unwrap();
        app.doc.insert_layer(1, crate::doc::Layer::new("Plain"), None);
        app.layer = 1;
        app.tool = Tool::Tile;
        let inp = crate::platform::Input::default();
        let alt = crate::platform::Input { alt: true, ..Default::default() };

        app.canvas_press(0, (0, 0), (0, 0), &alt);
        assert_eq!(app.tile_brush, 0, "the empty cell matches the empty tile");
        app.canvas_press(0, (0, 0), (0, 0), &inp);
        app.drag = None;
        app.tile_brush = 1;
        app.canvas_press(0, (3, 1), (0, 0), &inp);
        app.drag = None;
        assert_eq!(app.doc.cel(0, 1).get(2, 0), [9, 9, 9, 255], "the tile is copied into its cell");
        assert!(app.doc.grid(0, 1).is_none(), "no grid: the copy is not a tile");
        assert!(!app.doc.layers[1].tilemap);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.cel(0, 1).get(2, 0), [0, 0, 0, 0], "one undo removes the copy");
        assert_eq!(app.doc.grid(0, 0), Some(&vec![1, 0]), "the tilemap is left alone");
    }

    #[test]
    fn a_layer_dropped_at_a_shallower_depth_leaves_its_folder_and_undoes() {
        let mut app = App::new();
        app.doc.insert_layer(1, crate::doc::Layer { depth: 1, ..crate::doc::Layer::new("Child") }, None);
        app.doc.insert_layer(2, crate::doc::Layer::folder("F"), None);
        // [Layer 1, Child, F]: "Child" is inside F; dropped onto "Layer 1" at depth 0 it leaves.
        app.layer = 1;
        app.run(Cmd::LayerDrop(1, 0, 0));
        assert_eq!(app.doc.layers[0].depth, 0, "Child is outside the folder");
        assert_eq!(app.layer, 0, "the moved layer becomes the current one");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers[1].depth, 1, "one undo puts it back in the folder");
        // A layer dropped onto itself is refused, and nothing changes.
        app.run(Cmd::LayerDrop(1, 1, 1));
        assert_eq!(app.doc.layers[1].name, "Child");
        assert_eq!(app.doc.layers[1].depth, 1, "a drop onto its own place does nothing");
    }

    #[test]
    fn a_frame_copies_and_pastes_as_a_new_unlinked_frame_and_undoes() {
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(0, 0, [1, 2, 3, 255]);
        app.run(Cmd::FramePaste);
        assert!(app.status.starts_with("Copy a frame first"), "{}", app.status);
        app.run(Cmd::FrameCopy);
        app.run(Cmd::FrameNew);
        assert_eq!(app.doc.frames.len(), 2);
        app.run(Cmd::FramePaste);
        assert_eq!(app.doc.frames.len(), 3, "the paste is a new frame");
        assert_eq!(app.frame, 2, "the pasted frame is the current one");
        assert_eq!(app.doc.cel(2, 0).get(0, 0), [1, 2, 3, 255], "every cel is copied");
        assert!(app.doc.frames[2].links.is_empty(), "the paste starts unlinked");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.frames.len(), 2, "one undo removes the paste");
    }

    #[test]
    fn a_copied_frame_is_refused_when_the_sprite_has_other_layers_or_size() {
        let mut app = App::new();
        app.run(Cmd::FrameCopy);
        app.doc.insert_layer(1, crate::doc::Layer::new("Two"), None);
        app.run(Cmd::FramePaste);
        assert!(app.status.starts_with("The copied frame has 1 layers"), "{}", app.status);
        assert_eq!(app.doc.frames.len(), 1, "nothing is pasted");
        app.doc.remove_layer(1);
        app.doc.w += 1;
        app.run(Cmd::FramePaste);
        assert!(app.status.contains("another size"), "{}", app.status);
        assert_eq!(app.doc.frames.len(), 1);
    }

    #[test]
    fn a_layer_leaves_a_folder_through_the_top_or_bottom_edge_of_its_folders_row() {
        use crate::doc::Layer;
        // Bottom to top, as in the Layers list: Layer 58 inside SKINS, with the layers 4, 3, 2 and 1
        // above it, then SKINS, and the collapsed folders EYES and CLOTHERS.
        let mut base = App::new();
        base.doc.layers[0].name = "Layer 58".into();
        base.doc.layers[0].depth = 1;
        for (i, n) in ["4", "3", "2", "1"].iter().enumerate() {
            base.doc.insert_layer(i + 1, Layer { depth: 1, ..Layer::new(*n) }, None);
        }
        base.doc.insert_layer(5, Layer::folder("SKINS"), None);
        base.doc.insert_layer(6, Layer::folder("EYES"), None);
        base.doc.insert_layer(7, Layer::folder("CLOTHERS"), None);
        base.doc.layers[6].collapsed = true;
        base.doc.layers[7].collapsed = true;
        // Dropped on the top or bottom edge of any folder's row, Layer 58 comes out at depth 0, and the
        // drop is one undo step.
        for row in [5usize, 6, 7] {
            for above in [true, false] {
                let mut app = App::new();
                app.doc = base.doc.clone();
                let (at, depth) = app.doc.insertion(row, above, 0);
                app.run(Cmd::LayerDrop(0, at, depth));
                let i = app.doc.layers.iter().position(|l| l.name == "Layer 58").unwrap();
                assert_eq!(app.doc.layers[i].depth, 0, "row {row}, above {above}: out of the folder");
                assert_eq!(app.doc.frames.len(), 1);
                app.run(Cmd::Undo);
                assert_eq!(app.doc.layers[0].name, "Layer 58", "row {row}: one undo puts it back");
            }
        }
        // The bottom of the stack, below every folder, is index 0 at the root.
        let mut app = App::new();
        app.doc = base.doc.clone();
        let (at, depth) = app.doc.insertion(0, false, 0);
        assert_eq!((at, depth), (0, 0));
        app.run(Cmd::LayerDrop(0, at, depth));
        assert_eq!(app.doc.layers[0].depth, 0, "the bottom of the stack takes it out of SKINS");
    }

    #[test]
    fn a_new_layer_outside_a_folder_goes_at_the_root_above_the_outer_folder() {
        use crate::doc::Layer;
        // [Layer 1, Child, F]: "Child" is inside F.
        let mut app = App::new();
        app.doc.insert_layer(1, Layer { depth: 1, ..Layer::new("Child") }, None);
        app.doc.insert_layer(2, Layer::folder("F"), None);
        app.layer = 1;
        app.run(Cmd::LayerNewOutside);
        let names: Vec<_> = app.doc.layers.iter().map(|l| l.name.clone()).collect();
        assert_eq!(names, vec!["Layer 1", "Child", "F", "Layer 4"]);
        assert_eq!(app.doc.layers[3].depth, 0, "outside every folder");
        assert_eq!(app.doc.folder_children(2), 1..2, "the folder keeps its layer");
        assert_eq!(app.layer, 3);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers.len(), 3, "one undo removes it");
        // Selected at the root, the new layer goes above that layer.
        app.layer = 0;
        app.run(Cmd::LayerNewOutside);
        assert_eq!(app.doc.layers[1].depth, 0);
        assert_eq!(app.layer, 1);
    }

    #[test]
    fn deleting_a_folder_asks_first_and_a_layer_does_not() {
        use crate::doc::Layer;
        let mut app = App::new();
        app.doc.insert_layer(1, Layer { depth: 1, ..Layer::new("Child") }, None);
        app.doc.insert_layer(2, Layer::folder("F"), None);
        app.layer = 2;
        app.run(Cmd::LayerDelete);
        assert_eq!(app.doc.layers.len(), 3, "nothing goes until the folder is confirmed");
        assert!(matches!(app.modal, Some(ref m) if m.kind == crate::app::ModalKind::DeleteFolder(2)));
        app.modal = None; // Cancel closes the dialog without an action
        assert_eq!(app.doc.layers.len(), 3, "Cancel keeps it");
        app.run(Cmd::LayerDelete);
        app.modal_accept(0);
        assert_eq!(app.doc.layers.len(), 1, "Delete takes the folder and the layer in it");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.layers.len(), 3, "one undo brings them back");
        app.layer = 0;
        app.run(Cmd::LayerDelete);
        assert_eq!(app.doc.layers.len(), 2, "a single layer goes without asking");
        assert!(app.modal.is_none());
    }

    #[test]
    fn reversing_frames_flips_the_selection_and_undoes() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameNew);
        for f in 0..3 {
            app.doc.cel_mut(f, 0).set(0, 0, [f as u8 + 1, 0, 0, 255]);
        }
        app.doc.frames[0].duration = 50;
        app.frame = 0;
        app.frame_anchor = 0;
        app.frame = 2;
        app.run(Cmd::FrameReverse);
        assert_eq!(app.doc.cel(0, 0).get(0, 0), [3, 0, 0, 255], "the last frame is now first");
        assert_eq!(app.doc.cel(2, 0).get(0, 0), [1, 0, 0, 255]);
        assert_eq!(app.doc.frames[2].duration, 50, "durations go with their frames");
        assert_eq!(app.frame, 0, "the frame you were on stays selected");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.cel(0, 0).get(0, 0), [1, 0, 0, 255], "one undo restores the order");
        app.frame_anchor = 1;
        app.frame = 1;
        app.run(Cmd::FrameReverse);
        assert!(app.status.starts_with("Select two"), "{}", app.status);
    }

    #[test]
    fn stop_returns_to_the_frame_playback_started_from() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameNew);
        app.frame = 1;
        app.run(Cmd::PlayToggle);
        assert!(app.playing);
        app.frame = 2;
        app.run(Cmd::PlayStop);
        assert!(!app.playing);
        assert_eq!(app.frame, 1, "Stop goes back to where Play started");
        app.run(Cmd::PlayStop);
        assert_eq!(app.frame, 1, "Stop does nothing when not playing");
    }

    #[test]
    fn playback_runs_backwards_and_ping_pongs_when_chosen() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameNew);
        for frame in app.doc.frames.iter_mut() {
            frame.duration = 100;
        }
        app.doc.animations[0].looping = false;
        app.run(Cmd::SetPlayMode(crate::doc::TagDirection::Reverse));
        app.frame = 0;
        app.run(Cmd::PlayToggle);
        assert_eq!(app.frame, 2, "backwards playback starts from the last frame");
        app.advance_playback(1000.0);
        assert!(!app.playing);
        assert_eq!(app.frame, 0, "and stops at the first");

        app.run(Cmd::SetPlayMode(crate::doc::TagDirection::PingPong));
        app.frame = 0;
        app.playing = false;
        app.run(Cmd::PlayToggle);
        app.advance_playback(250.0);
        assert_eq!(app.frame, 2);
        app.advance_playback(100.0);
        assert_eq!(app.frame, 1, "ping-pong turns back at the end");
        assert!(app.playing);
    }

    #[test]
    fn a_backwards_tag_plays_from_its_last_frame() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameNew);
        for frame in app.doc.frames.iter_mut() {
            frame.duration = 100;
        }
        app.doc.add_tag(0..3);
        app.run(Cmd::SetTagDirection(0, crate::doc::TagDirection::Reverse));
        app.run(Cmd::TagPlay(0));
        assert_eq!(app.frame, 2);
        app.advance_playback(150.0);
        assert_eq!(app.frame, 1, "the tag keeps playing backwards");
        assert!(app.playing);
    }

    #[test]
    fn frame_rate_sets_the_selected_frames_durations_and_undoes() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameNew);
        for frame in app.doc.frames.iter_mut() {
            frame.duration = 100;
        }
        app.frame_anchor = 1;
        app.frame = 2;
        app.run(Cmd::FrameRate);
        app.modal.as_mut().unwrap().fields[0] = "20".into();
        app.modal_accept(0);
        assert_eq!(app.doc.frames[0].duration, 100, "outside the selection, unchanged");
        assert_eq!(app.doc.frames[1].duration, 50);
        assert_eq!(app.doc.frames[2].duration, 50);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.frames[1].duration, 100, "one undo restores them");
        app.run(Cmd::FrameRate);
        assert_eq!(app.modal.as_ref().unwrap().fields[0], "10", "the dialog shows the current rate");
        app.modal = None;
    }

    #[test]
    fn playback_speed_scales_how_far_playback_advances() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameNew);
        for frame in app.doc.frames.iter_mut() {
            frame.duration = 100;
        }
        app.doc.animations[0].looping = false;
        app.frame = 0;
        app.run(Cmd::PlayToggle);
        app.run(Cmd::PlaySpeed);
        app.modal.as_mut().unwrap().fields[0] = "200".into();
        app.modal_accept(0);
        assert_eq!(app.play_speed, 200);
        app.advance_playback(100.0);
        assert_eq!(app.frame, 2, "at double speed, 100 ms moves two frames");
        app.run(Cmd::PlaySpeed);
        app.modal.as_mut().unwrap().fields[0] = "1000".into();
        app.modal_accept(0);
        assert_eq!(app.play_speed, 200, "a speed out of range is refused");
        app.modal = None;
    }

    #[test]
    fn the_onion_tint_is_set_from_a_colour_or_natural() {
        let mut app = App::new();
        app.run(Cmd::OnionColour);
        app.modal.as_mut().unwrap().fields[0] = "#FF0000".into();
        app.modal_accept(0);
        assert_eq!(app.onion_tint, Some([255, 0, 0, 255]));
        app.run(Cmd::OnionColour);
        app.modal.as_mut().unwrap().fields[0] = "natural".into();
        app.modal_accept(0);
        assert_eq!(app.onion_tint, None);
        app.run(Cmd::OnionColour);
        app.modal.as_mut().unwrap().fields[0] = "blue".into();
        app.modal_accept(0);
        assert_eq!(app.onion_tint, None, "a colour that doesn't parse changes nothing");
        assert!(app.modal.as_ref().unwrap().error.is_some());
        app.modal = None;
    }

    #[test]
    fn removing_unused_tiles_keeps_the_chosen_tile_and_undoes() {
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 2);
        app.doc.cel_mut(0, 0).set(0, 0, [1, 0, 0, 255]);
        app.doc.cel_mut(0, 0).set(2, 0, [2, 0, 0, 255]);
        app.doc.make_tilemap(0, 2, 2).unwrap();
        app.run(Cmd::RemoveUnusedTiles);
        assert_eq!(app.status, "Every tile is in use");
        app.doc.place_tile(0, 0, (0, 0), 0);
        app.tile_brush = 2;
        app.run(Cmd::RemoveUnusedTiles);
        assert_eq!(app.status, "Removed 1 unused tile");
        assert_eq!(app.tile_brush, 1, "the chosen tile is renumbered with the rest");
        assert_eq!(app.doc.tileset.as_ref().unwrap().tiles.len(), 2);
        app.run(Cmd::Undo);
        assert_eq!(app.doc.tileset.as_ref().unwrap().tiles.len(), 3, "one undo brings the tile back");
    }

    #[test]
    fn a_tag_direction_is_set_and_undone() {
        use crate::doc::TagDirection;
        let mut app = App::new();
        app.doc.insert_frame_after(0, app.doc.frames[0].clone());
        app.doc.add_tag(0..2);
        app.run(Cmd::SetTagDirection(0, TagDirection::PingPong));
        assert_eq!(app.doc.tags[0].direction, TagDirection::PingPong);
        assert_eq!(app.status, "“Tag 1” plays ping-pong");
        app.run(Cmd::Undo);
        assert_eq!(app.doc.tags[0].direction, TagDirection::Forward);
    }

    #[test]
    fn a_palette_from_an_empty_sprite_is_refused() {
        let mut app = App::new();
        let before = app.palette.clone();
        assert_eq!(app.palette_from_sprite(4), "The sprite has no pixels to take colours from");
        assert_eq!(app.palette, before);
    }

    #[test]
    fn reducing_colours_recolours_the_sprite_and_undoes_in_one_step() {
        let mut app = App::new();
        let before = app.palette.clone();
        let cel = app.doc.cel_mut(0, 0);
        cel.set(0, 0, [0, 0, 0, 255]);
        cel.set(1, 0, [5, 5, 5, 255]);
        cel.set(2, 0, [250, 250, 250, 255]);
        cel.set(3, 0, [255, 255, 255, 128]);
        assert_eq!(app.reduce_colours(10), "The sprite already has 4 colours or fewer");
        assert_eq!(app.palette, before, "nothing changes when there is nothing to reduce");
        app.reduce_colours(2);
        assert_eq!(app.palette.len(), 2);
        assert_eq!(app.cel().get(0, 0), app.cel().get(1, 0), "dark colours share one");
        assert_ne!(app.cel().get(2, 0), app.cel().get(0, 0));
        assert_eq!(app.cel().get(3, 0)[3], 128, "partial alpha is kept");
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(0, 0), [0, 0, 0, 255]);
        assert_eq!(app.cel().get(2, 0), [250, 250, 250, 255]);
        assert_eq!(app.palette, before);
    }

    #[test]
    fn replacing_a_swatch_changes_its_pixels_and_undo_and_redo_restore_both() {
        let mut app = App::new();
        let old = app.palette[0];
        let new = [250, 1, 250, 255];
        assert!(!app.palette.contains(&new), "the test colour must be new to the palette");
        app.doc.cel_mut(0, 0).set(0, 0, old);
        app.doc.cel_mut(0, 0).set(1, 0, [1, 2, 3, 255]);
        app.palette_sel = 0;
        app.primary = new;
        app.run(Cmd::PaletteReplace);
        assert_eq!((app.cel().get(0, 0), app.palette[0]), (new, new));
        assert_eq!(app.cel().get(1, 0), [1, 2, 3, 255], "other colours are kept");
        app.run(Cmd::Undo);
        assert_eq!((app.cel().get(0, 0), app.palette[0]), (old, old));
        app.run(Cmd::Redo);
        assert_eq!((app.cel().get(0, 0), app.palette[0]), (new, new));
    }

    #[test]
    fn a_palette_replacement_needs_a_new_colour_and_a_selected_swatch() {
        let mut app = App::new();
        let before = app.palette.clone();
        app.palette_sel = 0;
        app.primary = before[1];
        app.run(Cmd::PaletteReplace);
        assert_eq!(app.palette, before, "a colour already in the palette is refused");
        app.primary = [250, 1, 250, 255];
        app.palette_sel = usize::MAX;
        app.run(Cmd::PaletteReplace);
        assert_eq!(app.palette, before, "no swatch selected is refused");
    }

    fn step(app: &mut App, label: &'static str, x: i32, colour: Rgba) {
        app.step_label = label;
        app.push_undo();
        app.doc.cel_mut(0, 0).set(x, 0, colour);
    }

    #[test]
    fn undoing_then_editing_keeps_the_old_branch_to_go_back_to() {
        let (red, green, blue) = ([255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]);
        let mut app = App::new();
        step(&mut app, "A", 0, red);
        step(&mut app, "B", 1, green);
        app.undo();
        assert_eq!(app.cel().get(1, 0)[3], 0);
        step(&mut app, "C", 2, blue);
        let rows = app.history.entries(30);
        let b = rows.iter().find(|e| e.label == "B").expect("the left branch is kept");
        assert!(b.off_path, "B is on a branch that was left");
        assert!(rows.last().is_some_and(|e| e.label == "C" && e.current), "the newest step is the current row");
        app.go_to_state(b.node, "History");
        assert_eq!(app.cel().get(1, 0), green, "going to B brings its pixels back");
        assert_eq!(app.cel().get(2, 0)[3], 0, "and leaves C's out");
        assert_eq!(app.cel().get(0, 0), red, "A, which both branches share, stays");
        app.undo();
        app.redo();
        assert_eq!(app.cel().get(1, 0), green, "redo follows the branch most recently gone down");
        let c = app.history.entries(30).into_iter().find(|e| e.label == "C").unwrap();
        app.go_to_state(c.node, "History");
        assert_eq!((app.cel().get(1, 0)[3], app.cel().get(2, 0)), (0, blue), "and back to C");
    }

    #[test]
    fn a_transaction_is_one_step_however_many_edits_it_takes_in() {
        let mut app = App::new();
        step(&mut app, "A", 0, [1, 1, 1, 255]);
        app.step_label = "Group";
        app.begin_transaction();
        app.begin_transaction();
        step(&mut app, "inner 1", 1, [2, 2, 2, 255]);
        app.discard_undo_step();
        step(&mut app, "inner 2", 2, [3, 3, 3, 255]);
        app.end_transaction();
        let labels: Vec<&str> = app.history.entries(30).iter().map(|e| e.label).collect();
        assert_eq!(labels, ["Open", "A", "Group"], "the group is one named step");
        app.undo();
        assert_eq!((app.cel().get(1, 0)[3], app.cel().get(2, 0)[3]), (0, 0), "one undo takes back the whole group");
        assert_eq!(app.cel().get(0, 0), [1, 1, 1, 255]);
        step(&mut app, "B", 3, [4, 4, 4, 255]);
        assert_eq!(app.history.entries(30).last().map(|e| e.label), Some("B"), "after it, edits record steps again");
    }

    #[test]
    fn an_edit_that_changes_nothing_records_no_step() {
        let mut app = App::new();
        step(&mut app, "A", 0, [1, 2, 3, 255]);
        app.push_undo();
        app.push_undo();
        assert_eq!(app.history.entries(30).iter().filter(|e| e.label != "Open").count(), 2, "A, and the step begun");
        app.undo();
        assert_eq!(app.cel().get(0, 0)[3], 0, "one undo goes back past A, with no empty steps in the way");
    }

    #[test]
    fn steps_are_named_after_the_command_or_dialog() {
        use crate::app::{Modal, ModalKind};
        let mut app = App::new();
        app.doc.cel_mut(0, 0).set(1, 1, [255, 255, 255, 255]);
        app.run(Cmd::Blur);
        assert_eq!(app.history.entries(30).last().map(|e| e.label), Some("Blur"));
        app.modal = Some(Modal::new(ModalKind::Pixelate, vec!["2".into()]));
        app.modal_accept(0);
        assert_eq!(app.history.entries(30).last().map(|e| e.label), Some("Pixelate"));
    }

    #[test]
    fn freeing_memory_drops_the_end_of_a_branch_that_was_left_first() {
        let mut app = App::new();
        step(&mut app, "A", 0, [1, 1, 1, 255]);
        step(&mut app, "B", 1, [2, 2, 2, 255]);
        app.undo();
        step(&mut app, "C", 2, [3, 3, 3, 255]);
        app.commit_pending();
        assert!(app.history.drop_oldest_branch_end());
        let rows = app.history.entries(30);
        assert!(rows.iter().all(|e| e.label != "B"), "the left branch's end goes");
        assert!(rows.iter().any(|e| e.label == "C" && e.current), "the current state stays");
        assert!(!app.history.drop_oldest_branch_end(), "nothing off the current path is left");
    }

    #[test]
    fn an_undo_limit_of_zero_keeps_steps_until_the_memory_limit() {
        let mut app = App::new();
        app.undo_limit = 0;
        for i in 0..300 {
            app.push_undo();
            app.doc.cel_mut(0, 0).set(0, 0, [(i % 250) as u8 + 1, (i / 250) as u8, 0, 255]);
        }
        assert_eq!(app.undo_steps(), 300);
    }

    #[test]
    fn undo_limit_is_respected() {
        let mut app = App::new();
        app.undo_limit = 3;
        for _ in 0..5 {
            app.run(Cmd::LayerNew);
        }
        assert_eq!(app.undo_steps(), 3);
    }

    #[test]
    fn a_step_that_changes_one_cel_costs_about_one_cel_of_memory() {
        // A 256 by 256 sprite with 4 layers and 4 frames: one cel is 256 KB, a whole copy of it 4 MB.
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(256, 256);
        for _ in 0..3 {
            app.run(Cmd::LayerNew);
        }
        for _ in 0..3 {
            app.run(Cmd::FrameNew);
        }
        app.push_undo();
        let before = app.history.bytes();
        let one_cel = 256 * 256 * 4;
        for i in 0..50 {
            app.push_undo();
            app.doc.cel_mut(0, 0).set(i, i, [9, 9, 9, 255]);
        }
        app.push_undo();
        let grown = app.history.bytes() - before;
        assert!(app.undo_steps() >= 50, "every step is kept");
        assert!(grown <= 60 * one_cel, "50 steps that each change one cel cost about 50 cels, not 50 sprites: {grown}");
    }

    #[test]
    fn undo_restores_the_pixels_of_a_cel_shared_with_older_steps() {
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(4, 4);
        app.run(Cmd::LayerNew);
        for i in 0..3 {
            app.push_undo();
            app.doc.cel_mut(0, 0).set(i, 0, [i as u8 + 1, 0, 0, 255]);
        }
        app.push_undo();
        assert_eq!(app.doc.cel(0, 0).get(2, 0), [3, 0, 0, 255]);
        app.undo();
        assert_eq!(app.doc.cel(0, 0).get(2, 0), crate::core::CLEAR, "the last change is undone");
        assert_eq!(app.doc.cel(0, 0).get(1, 0), [2, 0, 0, 255], "the earlier change stays");
        app.undo();
        assert_eq!(app.doc.cel(0, 0).get(1, 0), crate::core::CLEAR);
        app.redo();
        assert_eq!(app.doc.cel(0, 0).get(1, 0), [2, 0, 0, 255], "redo brings it back");
    }

    #[test]
    fn hiding_a_layer_is_undoable() {
        let mut app = App::new();
        app.run(Cmd::LayerNew);
        app.run(Cmd::LayerToggle(1));
        assert!(!app.doc.layers[1].visible);
        app.run(Cmd::Undo);
        assert!(app.doc.layers[1].visible, "undo shows the layer again");
        app.run(Cmd::Redo);
        assert!(!app.doc.layers[1].visible, "redo hides it");
    }

    #[test]
    fn a_visibility_step_is_named_with_one_action() {
        let mut app = App::new();
        app.run(Cmd::FrameLayerToggle(0, 0));
        let labels: Vec<&str> = app.history.entries(usize::MAX).iter().map(|e| e.label).collect();
        assert!(labels.contains(&"Toggle Cel Visibility"), "{labels:?}");
        app.run(Cmd::LayerToggle(0));
        let labels: Vec<&str> = app.history.entries(usize::MAX).iter().map(|e| e.label).collect();
        assert!(labels.contains(&"Toggle Layer Visibility"), "{labels:?}");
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

    #[test]
    fn a_colour_ramp_adds_only_new_colours_and_selects_the_last() {
        let mut app = App::new();
        app.palette = vec![[9, 9, 9, 255]];
        app.primary = [0, 0, 0, 255];
        app.secondary = [255, 255, 255, 255];
        app.run(Cmd::PaletteRamp);
        assert!(app.modal.is_some(), "the ramp asks for its steps first");
        app.modal_accept(0);
        assert_eq!(app.palette.len(), 6, "the five new steps are added after the existing colour");
        assert_eq!(app.palette[1], [0, 0, 0, 255]);
        assert_eq!(app.palette_sel, app.palette.len() - 1);
        assert_eq!(app.palette[5], [255, 255, 255, 255]);

        app.run(Cmd::PaletteRamp);
        app.modal_accept(0);
        assert_eq!(app.palette.len(), 6, "a second ramp adds nothing that is already there");
    }
}
