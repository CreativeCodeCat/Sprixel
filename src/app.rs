//! Editor state and behaviour: commands, tools, undo history, selection,
//! clipboard, playback and the modal dialogs' logic.

use crate::core::{IRect, Rect, Rgba, CLEAR};
use crate::doc::{Frame, Image, Layer, Sprite};
use crate::formats;
use crate::history::Snapshot;
use crate::palette::{hex, parse_hex, Picker, DEFAULT_PALETTE};
use crate::platform::{self, Input, Key};
use crate::selection::Floating;
use crate::tools::{Drag, Tool};
use crate::ui::{SplitDrag, Theme, WorkspaceLayout};
use std::path::{Path, PathBuf};

pub const MAX_SIDE: usize = 2048;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    New,
    Open,
    Save,
    SaveAs,
    ExportPng,
    ExportSheet,
    ExportGif,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    Deselect,
    CanvasSize,
    FlipH,
    FlipV,
    RotateCw,
    RotateCcw,
    LayerNew,
    LayerDuplicate,
    LayerDelete,
    LayerRename,
    LayerUp,
    LayerDown,
    LayerToggle(usize),
    LayerMergeDown,
    LayerSelect(usize),
    FrameNew,
    FrameDuplicate,
    FrameDelete,
    FramePrev,
    FrameNext,
    FrameFirst,
    FrameLast,
    FrameSelect(usize),
    PlayToggle,
    LoopToggle,
    FrameDuration,
    SetDuration(u32),
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ZoomActual,
    SetZoom(f32),
    SetUiScale(f32),
    SetTheme(usize),
    Preferences,
    ToggleRestoreSession,
    ResetLayout,
    SaveLayout,
    UseLayout(usize),
    DeleteLayout,
    ToggleGrid,
    ToggleTransparent,
    ToggleOnion,
    Shortcuts,
    About,
    SetTool(Tool),
    SwapColors,
    BrushSmaller,
    BrushBigger,
    ToggleMirrorX,
    ToggleMirrorY,
    ToggleFilled,
    TogglePixelPerfect,
    ToggleContiguous,
    PaletteAdd,
    PaletteRemove,
    PaletteEdit,
    PaletteReset,
    PaletteImport,
    PaletteExport,
    Nudge(i32, i32),
    OpenRecent(usize),
    ClearRecent,
    LayerMove(usize, usize),
    FrameMove(usize, usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pending {
    New,
    Open,
    OpenRecent(usize),
    Quit,
}

#[derive(Clone, PartialEq, Debug)]
pub enum ModalKind {
    NewSprite,
    CanvasSize,
    Rename,
    Duration,
    EditColor(usize),
    GifScale,
    Confirm(Pending),
    /// Offer to restore work found in the recovery files.
    Recover,
    Preferences,
    SaveLayout,
    Shortcuts,
    About,
}

pub struct Modal {
    pub kind: ModalKind,
    pub fields: Vec<String>,
    pub focus: usize,
    pub error: Option<String>,
    /// The focused field's text is selected: typing replaces it.
    pub fresh: bool,
    /// HSV picker state for the Edit Colour dialog.
    pub picker: Option<Picker>,
}

impl Modal {
    pub(crate) fn new(kind: ModalKind, fields: Vec<String>) -> Self {
        Self { kind, fields, focus: 0, error: None, fresh: true, picker: None }
    }
    pub fn numeric(&self) -> bool {
        matches!(
            self.kind,
            ModalKind::NewSprite
                | ModalKind::CanvasSize
                | ModalKind::Duration
                | ModalKind::GifScale
                | ModalKind::Preferences
        )
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PopupKind {
    Menu(usize),
    Zoom,
    Duration,
    Palette,
    LayerCtx,
    FrameCtx,
}

#[derive(Clone, Copy, Debug)]
pub struct Popup {
    pub kind: PopupKind,
    pub x: i32,
    pub y: i32,
}

/// A layer row or frame tile being dragged to a new position.
#[derive(Clone, Copy, Debug)]
pub struct Reorder {
    pub frames: bool,
    pub from: usize,
    pub target: usize,
    pub start: (i32, i32),
    /// Becomes true once the pointer has moved far enough to count as a drag.
    pub active: bool,
}

#[derive(Default)]
pub struct PanelState {
    pub layout: WorkspaceLayout,
    pub layer_scroll: i32,
    pub frame_scroll: i32,
    pub palette_scroll: i32,
    pub split: Option<SplitDrag>,
    pub opacity_drag: bool,
    pub reorder: Option<Reorder>,
}

pub struct App {
    pub doc: Sprite,
    pub layer: usize,
    pub frame: usize,
    pub tool: Tool,
    /// Brush diameter in pixels (1–8).
    pub brush: i32,
    pub pixel_perfect: bool,
    pub mirror_x: bool,
    pub mirror_y: bool,
    pub fill_shapes: bool,
    pub contiguous: bool,
    pub primary: Rgba,
    pub secondary: Rgba,
    pub palette: Vec<Rgba>,
    pub palette_sel: usize,
    pub zoom: f32,
    /// Size of the interface (not the sprite): 1.0 = 100%.
    pub ui_scale: f32,
    pub pan: (f32, f32),
    pub view: Rect,
    pub fit_pending: bool,
    pub show_grid: bool,
    pub show_transparent: bool,
    pub onion: bool,
    pub playing: bool,
    pub looping: bool,
    pub(crate) play_acc: f64,
    pub selection: Option<IRect>,
    pub(crate) floating: Option<Floating>,
    pub(crate) clipboard: Option<(Image, i32, i32)>,
    pub(crate) undo: Vec<Snapshot>,
    pub(crate) redo: Vec<Snapshot>,
    pub drag: Option<Drag>,
    pub(crate) last_paint: Option<(i32, i32)>,
    pub path: Option<PathBuf>,
    pub name: String,
    pub dirty: bool,
    pub status: String,
    pub status_age: f64,
    pub modal: Option<Modal>,
    pub popup: Option<Popup>,
    pub panels: PanelState,
    pub hover_px: Option<(i32, i32)>,
    pub recent: Vec<PathBuf>,
    /// Set when something stored in the settings file changed.
    pub settings_dirty: bool,
    /// Write recovery copies of unsaved work (off in tests).
    pub autosave: bool,
    pub(crate) autosave_age: f64,
    /// A recovery copy was found and neither restored nor discarded yet, so
    /// it must not be deleted behind the user's back.
    pub(crate) recovery_unresolved: bool,
    /// Available themes: the built-in Dark and Light, then custom theme files.
    pub themes: Vec<(String, Theme)>,
    /// Name of the theme in use.
    pub theme: String,
    /// Seconds between recovery autosaves; 0 turns the timer off.
    pub autosave_secs: f64,
    /// Most undo steps kept.
    pub undo_limit: usize,
    /// Reopen the last file at startup.
    pub restore_session: bool,
    /// File the current document was opened from or last saved to.
    pub file: Option<PathBuf>,
    /// Named panel layouts (Window menu).
    pub saved_layouts: Vec<(String, WorkspaceLayout)>,
    /// The saved layout last used or saved, if any.
    pub layout_name: Option<String>,
    pub quit: bool,
}

impl App {
    pub fn new() -> Self {
        Self {
            doc: Sprite::new(64, 64),
            layer: 0,
            frame: 0,
            tool: Tool::Pencil,
            brush: 1,
            pixel_perfect: false,
            mirror_x: false,
            mirror_y: false,
            fill_shapes: false,
            contiguous: true,
            primary: DEFAULT_PALETTE[2],
            secondary: CLEAR,
            palette: DEFAULT_PALETTE.to_vec(),
            palette_sel: 2,
            zoom: 8.0,
            ui_scale: 1.0,
            pan: (0.0, 0.0),
            view: Rect::default(),
            fit_pending: true,
            show_grid: true,
            show_transparent: true,
            onion: false,
            playing: false,
            looping: true,
            play_acc: 0.0,
            selection: None,
            floating: None,
            clipboard: None,
            undo: Vec::new(),
            redo: Vec::new(),
            drag: None,
            last_paint: None,
            path: None,
            name: "Untitled".into(),
            dirty: false,
            status: "Ready".into(),
            status_age: 0.0,
            modal: None,
            popup: None,
            panels: PanelState::default(),
            hover_px: None,
            recent: Vec::new(),
            settings_dirty: false,
            autosave: false,
            autosave_age: 0.0,
            recovery_unresolved: false,
            themes: vec![("Dark".into(), Theme::DARK), ("Light".into(), Theme::LIGHT)],
            theme: "Dark".into(),
            autosave_secs: 30.0,
            undo_limit: 200,
            restore_session: true,
            file: None,
            saved_layouts: Vec::new(),
            layout_name: None,
            quit: false,
        }
    }

    /// Colours of the current theme (Dark if its name isn't found).
    pub fn theme(&self) -> Theme {
        self.themes.iter().find(|(n, _)| *n == self.theme).map(|(_, t)| *t).unwrap_or(Theme::DARK)
    }

    pub fn title(&self) -> String {
        format!("{}{} — Sprixel", self.name, if self.dirty { " •" } else { "" })
    }

    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0.0;
    }

    pub fn cel(&self) -> &Image {
        self.doc.cel(self.frame, self.layer)
    }
    pub(crate) fn cel_mut(&mut self) -> &mut Image {
        self.doc.cel_mut(self.frame, self.layer)
    }

    // ------------------------------------------------------------ playback

    pub fn tick(&mut self, dt_ms: f64) {
        self.status_age += dt_ms / 1000.0;
        self.autosave_age += dt_ms / 1000.0;
        let due = self.autosave_secs > 0.0 && self.autosave_age >= self.autosave_secs;
        if self.autosave && self.dirty && self.drag.is_none() && due {
            self.autosave_age = 0.0;
            if let Err(e) = self.write_recovery() {
                self.set_status(format!("Autosave failed: {e}"));
            }
        }
        self.advance_playback(dt_ms);
    }

    // ------------------------------------------------------------ documents

    pub(crate) fn reset_document(&mut self, doc: Sprite, path: Option<PathBuf>, name: String) {
        self.doc = doc;
        self.layer = self.doc.layers.len() - 1;
        self.frame = 0;
        self.selection = None;
        self.floating = None;
        self.undo.clear();
        self.redo.clear();
        self.drag = None;
        self.last_paint = None;
        self.playing = false;
        self.file = path.clone();
        self.path = path;
        self.name = name;
        self.dirty = false;
        self.fit_pending = true;
        self.panels.layer_scroll = 0;
        self.panels.frame_scroll = 0;
    }

    pub(crate) fn stem(path: &Path) -> String {
        path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into())
    }

    fn open_dialog(&mut self) {
        let filters: &[(&str, &[&str])] =
            &[("Sprites", &["sprixel", "png"]), ("Sprixel project", &["sprixel"]), ("PNG image", &["png"])];
        let Some(path) = platform::open_file_dialog("Open", filters) else {
            return;
        };
        self.open_path(&path);
    }

    /// Opens a `.sprixel` project or imports a PNG as a new document.
    pub fn open_path(&mut self, path: &Path) {
        let path = path.to_path_buf();
        let is_png = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
        let result = if is_png {
            formats::load_png(&path).map(|img| (Sprite::from_image(img), None))
        } else {
            formats::load_project(&path)
        };
        match result {
            Ok((doc, palette)) => {
                let name = Self::stem(&path);
                self.reset_document(doc, if is_png { None } else { Some(path.clone()) }, name);
                if let Some(p) = palette {
                    self.palette = p;
                    self.palette_sel = 0;
                }
                self.add_recent(&path);
                self.file = Some(path.clone());
                self.set_status(format!("Opened {}", path.display()));
            }
            Err(e) => self.set_status(format!("Could not open {}: {e}", path.display())),
        }
    }

    /// Saves to the current project path, asking for one if needed.
    /// Returns true when the document was written.
    fn save(&mut self, ask: bool) -> bool {
        self.commit_floating();
        let path = match (&self.path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                let filters: &[(&str, &[&str])] = &[("Sprixel project", &["sprixel"])];
                let Some(mut p) = platform::save_file_dialog("Save As", filters, &format!("{}.sprixel", self.name))
                else {
                    return false;
                };
                if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("sprixel")) {
                    p.set_extension("sprixel");
                }
                p
            }
        };
        match formats::save_project(&path, &self.doc, &self.palette) {
            Ok(()) => {
                self.name = Self::stem(&path);
                self.set_status(format!("Saved {}", path.display()));
                self.add_recent(&path);
                self.file = Some(path.clone());
                self.path = Some(path);
                self.dirty = false;
                self.clear_recovery();
                true
            }
            Err(e) => {
                self.set_status(format!("Save failed: {e}"));
                false
            }
        }
    }

    fn export_dialog(&mut self, title: &str, suffix: &str, ext: &str) -> Option<PathBuf> {
        let upper = ext.to_uppercase();
        let filters: &[(&str, &[&str])] = &[(&upper, &[ext])];
        let mut p = platform::save_file_dialog(title, filters, &format!("{}{suffix}.{ext}", self.name))?;
        if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case(ext)) {
            p.set_extension(ext);
        }
        Some(p)
    }

    pub(crate) fn report(&mut self, what: &str, path: &Path, r: Result<(), String>) {
        match r {
            Ok(()) => self.set_status(format!("{what} {}", path.display())),
            Err(e) => self.set_status(format!("Export failed: {e}")),
        }
    }

    pub(crate) fn import_palette(&mut self) {
        let Some(path) = platform::open_file_dialog("Import Palette", &[("Palettes", &["gpl", "hex", "png"])]) else {
            return;
        };
        match crate::palette::load_palette(&path) {
            Ok(p) => {
                self.set_status(format!("Imported {} colours", p.len()));
                self.palette = p;
                self.palette_sel = 0;
                self.dirty = true;
            }
            Err(e) => self.set_status(format!("Could not import palette: {e}")),
        }
    }

    pub(crate) fn export_palette(&mut self) {
        let filters: &[(&str, &[&str])] = &[("GIMP palette", &["gpl"]), ("Hex list", &["hex"])];
        let Some(mut path) = platform::save_file_dialog("Export Palette", filters, &format!("{}.gpl", self.name))
        else {
            return;
        };
        if path.extension().is_none_or(|e| e != "gpl" && e != "hex") {
            path.set_extension("gpl");
        }
        let r = crate::palette::save_palette(&path, &self.palette);
        self.report("Exported palette", &path, r);
    }

    /// Runs `action` now, or asks first when there are unsaved changes.
    fn guard(&mut self, action: Pending) {
        if self.dirty {
            self.modal = Some(Modal::new(ModalKind::Confirm(action), vec![]));
        } else {
            self.proceed(action);
        }
    }

    fn proceed(&mut self, action: Pending) {
        match action {
            Pending::New => {
                let f = vec![self.doc.w.to_string(), self.doc.h.to_string()];
                self.modal = Some(Modal::new(ModalKind::NewSprite, f));
            }
            Pending::Open => self.open_dialog(),
            Pending::OpenRecent(i) => {
                if let Some(path) = self.recent.get(i).cloned() {
                    if path.exists() {
                        self.open_path(&path);
                    } else {
                        self.recent.remove(i);
                        self.settings_dirty = true;
                        self.set_status(format!("{} no longer exists", path.display()));
                    }
                }
            }
            Pending::Quit => self.quit = true,
        }
    }

    // ------------------------------------------------------------ commands

    pub fn run(&mut self, cmd: Cmd) {
        use Cmd::*;
        let keeps_floating = matches!(
            cmd,
            Nudge(..)
                | ZoomIn
                | ZoomOut
                | ZoomFit
                | ZoomActual
                | SetZoom(_)
                | SetUiScale(_)
                | ToggleGrid
                | ToggleTransparent
                | ToggleOnion
                | Undo
                | Redo
                | Copy
                | Cut
                | Delete
                | Shortcuts
                | About
                | SetTool(Tool::Move)
                | SwapColors
                | PaletteAdd
                | PaletteEdit
                | PaletteRemove
                | PaletteReset
                | BrushSmaller
                | BrushBigger
                | ToggleMirrorX
                | ToggleMirrorY
                | ToggleFilled
                | TogglePixelPerfect
                | ToggleContiguous
                | SetTheme(_)
                | ToggleRestoreSession
                | Preferences
                | ResetLayout
                | SaveLayout
                | UseLayout(_)
                | DeleteLayout
        );
        if !keeps_floating {
            self.commit_floating();
        }
        let last_layer = self.doc.layers.len() - 1;
        let last_frame = self.doc.frames.len() - 1;
        match cmd {
            New => self.guard(Pending::New),
            Open => self.guard(Pending::Open),
            OpenRecent(i) => self.guard(Pending::OpenRecent(i)),
            ClearRecent => {
                self.recent.clear();
                self.settings_dirty = true;
            }
            Save => {
                self.save(false);
            }
            SaveAs => {
                self.save(true);
            }
            ExportPng => {
                if let Some(p) = self.export_dialog("Export PNG", "", "png") {
                    let r = formats::save_png(&p, &self.doc.composite(self.frame));
                    self.report("Exported", &p, r);
                }
            }
            ExportSheet => {
                if let Some(p) = self.export_dialog("Export Sprite Sheet", "-sheet", "png") {
                    let r = formats::save_png(&p, &formats::sprite_sheet(&self.doc));
                    self.report("Exported sprite sheet", &p, r);
                }
            }
            ExportGif => self.modal = Some(Modal::new(ModalKind::GifScale, vec!["4".into()])),
            Quit => self.guard(Pending::Quit),

            Undo => self.undo(),
            Redo => self.redo(),
            Copy => self.copy(false),
            Cut => self.copy(true),
            Paste => self.paste(),
            Delete => self.delete_selection(),
            SelectAll => self.selection = Some(self.doc.bounds()),
            Deselect => self.selection = None,

            CanvasSize => {
                let f = vec![self.doc.w.to_string(), self.doc.h.to_string()];
                self.modal = Some(Modal::new(ModalKind::CanvasSize, f));
            }
            FlipH | FlipV | RotateCw | RotateCcw => {
                self.push_undo();
                let (w, h) = (self.doc.w, self.doc.h);
                match cmd {
                    FlipH => self.doc.map_cels(w, h, Image::flipped_h),
                    FlipV => self.doc.map_cels(w, h, Image::flipped_v),
                    RotateCw => self.doc.map_cels(h, w, Image::rotated_cw),
                    _ => self.doc.map_cels(h, w, Image::rotated_ccw),
                }
                self.selection = None;
            }

            LayerNew | LayerDuplicate => {
                self.push_undo();
                let (layer, cels) = if cmd == LayerNew {
                    (Layer::new(self.doc.unique_layer_name()), None)
                } else {
                    let src = &self.doc.layers[self.layer];
                    let cels = self.doc.frames.iter().map(|f| f.cels[self.layer].clone()).collect();
                    (Layer { name: format!("{} copy", src.name), ..src.clone() }, Some(cels))
                };
                self.doc.insert_layer(self.layer + 1, layer, cels);
                self.layer += 1;
            }
            LayerDelete => {
                if self.doc.layers.len() > 1 {
                    self.push_undo();
                    self.doc.remove_layer(self.layer);
                    self.layer = self.layer.saturating_sub(1).min(self.doc.layers.len() - 1);
                }
            }
            LayerRename => {
                let name = self.doc.layers[self.layer].name.clone();
                self.modal = Some(Modal::new(ModalKind::Rename, vec![name]));
            }
            LayerUp => {
                if self.layer < last_layer {
                    self.push_undo();
                    self.doc.swap_layers(self.layer, self.layer + 1);
                    self.layer += 1;
                }
            }
            LayerDown => {
                if self.layer > 0 {
                    self.push_undo();
                    self.doc.swap_layers(self.layer, self.layer - 1);
                    self.layer -= 1;
                }
            }
            LayerToggle(i) => {
                if let Some(l) = self.doc.layers.get_mut(i) {
                    l.visible = !l.visible;
                    self.dirty = true;
                }
            }
            LayerMergeDown => {
                if self.layer > 0 {
                    self.push_undo();
                    self.doc.merge_down(self.layer);
                    self.layer -= 1;
                }
            }
            LayerSelect(i) => self.layer = i.min(last_layer),
            LayerMove(from, to) => {
                if from != to && from <= last_layer && to <= last_layer {
                    self.push_undo();
                    self.doc.move_layer(from, to);
                    self.layer = to;
                }
            }
            FrameMove(from, to) => {
                if from != to && from <= last_frame && to <= last_frame {
                    self.push_undo();
                    self.doc.move_frame(from, to);
                    self.frame = to;
                }
            }

            FrameNew | FrameDuplicate => {
                self.push_undo();
                let cur = &self.doc.frames[self.frame];
                let frame = if cmd == FrameNew {
                    Frame {
                        duration: cur.duration,
                        cels: vec![Image::new(self.doc.w, self.doc.h); self.doc.layers.len()],
                    }
                } else {
                    cur.clone()
                };
                self.doc.frames.insert(self.frame + 1, frame);
                self.frame += 1;
            }
            FrameDelete => {
                if self.doc.frames.len() > 1 {
                    self.push_undo();
                    self.doc.frames.remove(self.frame);
                    self.frame = self.frame.min(self.doc.frames.len() - 1);
                }
            }
            FramePrev => self.frame = if self.frame == 0 { last_frame } else { self.frame - 1 },
            FrameNext => self.frame = if self.frame == last_frame { 0 } else { self.frame + 1 },
            FrameFirst => self.frame = 0,
            FrameLast => self.frame = last_frame,
            FrameSelect(i) => self.frame = i.min(last_frame),
            PlayToggle => {
                if !self.playing && !self.looping && self.frame == last_frame {
                    self.frame = 0;
                }
                self.playing = !self.playing && self.doc.frames.len() > 1;
                self.play_acc = 0.0;
            }
            LoopToggle => self.looping = !self.looping,
            FrameDuration => {
                let d = self.doc.frames[self.frame].duration.to_string();
                self.modal = Some(Modal::new(ModalKind::Duration, vec![d]));
            }
            SetDuration(ms) => {
                if self.doc.frames[self.frame].duration != ms {
                    self.push_undo();
                    self.doc.frames[self.frame].duration = ms.clamp(1, 60_000);
                }
            }

            ZoomIn => self.set_zoom(self.next_zoom(1)),
            ZoomOut => self.set_zoom(self.next_zoom(-1)),
            ZoomFit => self.zoom_fit(),
            ZoomActual => self.set_zoom(1.0),
            SetZoom(z) => self.set_zoom(z),
            SetUiScale(s) => {
                self.ui_scale = s.clamp(1.0, 3.0);
                self.settings_dirty = true;
            }
            SetTheme(i) => {
                if let Some((name, _)) = self.themes.get(i) {
                    self.theme = name.clone();
                    self.settings_dirty = true;
                }
            }
            ToggleRestoreSession => {
                self.restore_session = !self.restore_session;
                self.settings_dirty = true;
            }
            Preferences => {
                let f = vec![(self.autosave_secs as u32).to_string(), self.undo_limit.to_string()];
                self.modal = Some(Modal::new(ModalKind::Preferences, f));
            }
            ResetLayout => {
                self.panels.layout = WorkspaceLayout::default();
                self.layout_name = None;
                self.settings_dirty = true;
            }
            SaveLayout => {
                let name =
                    self.layout_name.clone().unwrap_or_else(|| format!("Layout {}", self.saved_layouts.len() + 1));
                self.modal = Some(Modal::new(ModalKind::SaveLayout, vec![name]));
            }
            UseLayout(i) => {
                if let Some((name, layout)) = self.saved_layouts.get(i).cloned() {
                    self.panels.layout = layout;
                    self.layout_name = Some(name);
                    self.settings_dirty = true;
                }
            }
            DeleteLayout => {
                if let Some(name) = self.layout_name.take() {
                    self.saved_layouts.retain(|(n, _)| *n != name);
                    self.set_status(format!("Deleted layout “{name}”"));
                    self.settings_dirty = true;
                }
            }
            ToggleGrid => self.show_grid = !self.show_grid,
            ToggleTransparent => self.show_transparent = !self.show_transparent,
            ToggleOnion => self.onion = !self.onion,
            Shortcuts => self.modal = Some(Modal::new(ModalKind::Shortcuts, vec![])),
            About => self.modal = Some(Modal::new(ModalKind::About, vec![])),

            SetTool(t) => {
                self.tool = t;
            }
            SwapColors => std::mem::swap(&mut self.primary, &mut self.secondary),
            BrushSmaller => self.brush = (self.brush - 1).max(1),
            BrushBigger => self.brush = (self.brush + 1).min(8),
            ToggleMirrorX => self.mirror_x = !self.mirror_x,
            ToggleMirrorY => self.mirror_y = !self.mirror_y,
            ToggleFilled => self.fill_shapes = !self.fill_shapes,
            TogglePixelPerfect => self.pixel_perfect = !self.pixel_perfect,
            ToggleContiguous => self.contiguous = !self.contiguous,
            PaletteAdd => {
                if !self.palette.contains(&self.primary) && self.palette.len() < 256 {
                    self.palette.push(self.primary);
                    self.palette_sel = self.palette.len() - 1;
                    self.dirty = true;
                }
            }
            PaletteRemove => {
                if self.palette.len() > 1 && self.palette_sel < self.palette.len() {
                    self.palette.remove(self.palette_sel);
                    self.palette_sel = self.palette_sel.min(self.palette.len() - 1);
                    self.dirty = true;
                }
            }
            PaletteEdit => {
                // Edits the selected swatch, or just the primary colour when
                // no swatch is selected.
                let i = self.palette_sel;
                let c = self.palette.get(i).copied().unwrap_or(self.primary);
                let mut m = Modal::new(ModalKind::EditColor(i), vec![hex(c)]);
                m.picker = Some(Picker::new(c));
                self.modal = Some(m);
            }
            PaletteImport => self.import_palette(),
            PaletteExport => self.export_palette(),
            PaletteReset => {
                self.palette = DEFAULT_PALETTE.to_vec();
                self.palette_sel = 0;
                self.dirty = true;
            }
            Nudge(dx, dy) => {
                if self.selection.is_some() || self.tool == Tool::Move {
                    self.move_floating(dx, dy);
                }
            }
        }
        if matches!(cmd, FrameNew | FrameDuplicate | FrameDelete) {
            self.playing = false;
        }
    }

    // ------------------------------------------------------------ modal logic

    pub fn modal_accept(&mut self, choice: usize) {
        let Some(mut m) = self.modal.take() else { return };
        let num = |s: &str| s.trim().parse::<usize>().ok();
        let result: Result<(), String> = match m.kind.clone() {
            ModalKind::NewSprite | ModalKind::CanvasSize => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(w @ 1..=MAX_SIDE), Some(h @ 1..=MAX_SIDE)) => {
                    if m.kind == ModalKind::NewSprite {
                        self.reset_document(Sprite::new(w, h), None, "Untitled".into());
                        self.set_status(format!("New {w} × {h} sprite"));
                    } else if (w, h) != (self.doc.w, self.doc.h) {
                        self.push_undo();
                        let ox = (w as i32 - self.doc.w as i32) / 2;
                        let oy = (h as i32 - self.doc.h as i32) / 2;
                        self.doc.map_cels(w, h, |c| c.recanvased(w, h, ox, oy));
                        self.selection = None;
                        self.fit_pending = true;
                    }
                    Ok(())
                }
                _ => Err(format!("Width and height must be 1–{MAX_SIDE}")),
            },
            ModalKind::Rename => {
                let name = m.fields[0].trim().to_string();
                if name.is_empty() {
                    Err("Name cannot be empty".into())
                } else {
                    if self.doc.layers[self.layer].name != name {
                        self.push_undo();
                        self.doc.layers[self.layer].name = name;
                    }
                    Ok(())
                }
            }
            ModalKind::Duration => match num(&m.fields[0]) {
                Some(ms @ 1..=60_000) => {
                    self.run(Cmd::SetDuration(ms as u32));
                    Ok(())
                }
                _ => Err("Duration must be 1–60000 ms".into()),
            },
            ModalKind::GifScale => match num(&m.fields[0]) {
                Some(s @ 1..=16) => {
                    if let Some(p) = self.export_dialog("Export GIF", "", "gif") {
                        let r = formats::save_gif(&p, &self.doc, s);
                        self.report("Exported GIF", &p, r);
                    }
                    Ok(())
                }
                _ => Err("Scale must be 1–16".into()),
            },
            ModalKind::EditColor(i) => match parse_hex(&m.fields[0]) {
                Some(c) => {
                    if i < self.palette.len() {
                        self.palette[i] = c;
                        self.palette_sel = i;
                        self.dirty = true;
                    }
                    self.primary = c;
                    Ok(())
                }
                None => Err("Use #RRGGBB or #RRGGBBAA".into()),
            },
            ModalKind::Confirm(action) => {
                // 0 = Save, 1 = Don't save
                if choice == 1 {
                    // Discarding on purpose: don't keep a recovery copy either.
                    self.dirty = false;
                }
                if choice == 1 || self.save(false) {
                    self.proceed(action);
                }
                Ok(())
            }
            ModalKind::Recover => {
                // 0 = Recover, 1 = Discard
                self.recovery_unresolved = false;
                if choice == 0 {
                    self.restore_recovery();
                } else {
                    self.clear_recovery();
                }
                Ok(())
            }
            ModalKind::Preferences => match (num(&m.fields[0]), num(&m.fields[1])) {
                (Some(secs @ 0..=3600), Some(steps @ 1..=1000)) => {
                    self.autosave_secs = secs as f64;
                    self.undo_limit = steps;
                    self.settings_dirty = true;
                    Ok(())
                }
                _ => Err("Autosave must be 0–3600 seconds and undo 1–1000 steps".into()),
            },
            ModalKind::SaveLayout => {
                let name = m.fields[0].trim().to_string();
                if name.is_empty() || name.contains('|') {
                    Err("Enter a name (without “|”)".into())
                } else {
                    let layout = self.panels.layout;
                    match self.saved_layouts.iter_mut().find(|(n, _)| *n == name) {
                        Some(entry) => entry.1 = layout,
                        None => self.saved_layouts.push((name.clone(), layout)),
                    }
                    self.set_status(format!("Saved layout “{name}”"));
                    self.layout_name = Some(name);
                    self.settings_dirty = true;
                    Ok(())
                }
            }
            ModalKind::Shortcuts | ModalKind::About => Ok(()),
        };
        if let Err(e) = result {
            m.error = Some(e);
            self.modal = Some(m);
        }
    }

    // ------------------------------------------------------------ keyboard

    pub fn handle_keys(&mut self, inp: &Input) {
        if let Some(m) = &mut self.modal {
            for &ch in &inp.chars {
                if m.fields.is_empty() || ch.is_control() {
                    continue;
                }
                if !m.numeric() || ch.is_ascii_digit() {
                    if std::mem::take(&mut m.fresh) {
                        m.fields[m.focus].clear();
                    }
                    let f = &mut m.fields[m.focus];
                    if f.chars().count() < 40 {
                        f.push(ch);
                    }
                }
            }
            for &k in &inp.keys {
                match k {
                    Key::Backspace => {
                        let fresh = std::mem::take(&mut m.fresh);
                        if let Some(f) = m.fields.get_mut(m.focus) {
                            if fresh {
                                f.clear();
                            } else {
                                f.pop();
                            }
                        }
                    }
                    Key::Tab if !m.fields.is_empty() => {
                        m.focus = (m.focus + 1) % m.fields.len();
                        m.fresh = true;
                    }
                    Key::Enter | Key::NumPadEnter => {
                        self.modal_accept(0);
                        return;
                    }
                    Key::Escape => {
                        self.modal = None;
                        return;
                    }
                    _ => {}
                }
            }
            return;
        }
        if self.popup.is_some() {
            if inp.keys.contains(&Key::Escape) {
                self.popup = None;
            }
            return;
        }
        let (c, s, a) = (inp.ctrl, inp.shift, inp.alt);
        for &k in &inp.keys {
            let cmd = match k {
                Key::N if c && s => Some(Cmd::LayerNew),
                Key::N if c => Some(Cmd::New),
                Key::N if a => Some(Cmd::FrameNew),
                Key::O if c => Some(Cmd::Open),
                Key::S if c && s => Some(Cmd::SaveAs),
                Key::S if c => Some(Cmd::Save),
                Key::E if c && s => Some(Cmd::ExportPng),
                Key::E if c => Some(Cmd::LayerMergeDown),
                Key::Q if c => Some(Cmd::Quit),
                Key::Z if c && s => Some(Cmd::Redo),
                Key::Z if c => Some(Cmd::Undo),
                Key::Y if c => Some(Cmd::Redo),
                Key::X if c => Some(Cmd::Cut),
                Key::C if c => Some(Cmd::Copy),
                Key::V if c => Some(Cmd::Paste),
                Key::A if c => Some(Cmd::SelectAll),
                Key::D if c => Some(Cmd::Deselect),
                Key::D if a => Some(Cmd::FrameDuplicate),
                Key::J if c => Some(Cmd::LayerDuplicate),
                Key::G if c => Some(Cmd::ToggleGrid),
                Key::RightBracket if c => Some(Cmd::LayerUp),
                Key::LeftBracket if c => Some(Cmd::LayerDown),
                Key::Key0 | Key::NumPad0 if c => Some(Cmd::ZoomFit),
                Key::Key1 | Key::NumPad1 if c => Some(Cmd::ZoomActual),
                Key::Delete if a => Some(Cmd::FrameDelete),
                Key::Delete | Key::Backspace => Some(Cmd::Delete),
                Key::F1 => Some(Cmd::Shortcuts),
                Key::F2 => Some(Cmd::LayerRename),
                Key::F3 => Some(Cmd::ToggleOnion),
                Key::Equal | Key::NumPadPlus => Some(Cmd::ZoomIn),
                Key::Minus | Key::NumPadMinus => Some(Cmd::ZoomOut),
                Key::Comma if c => Some(Cmd::Preferences),
                Key::Comma => Some(Cmd::FramePrev),
                Key::Period => Some(Cmd::FrameNext),
                Key::Home => Some(Cmd::FrameFirst),
                Key::End => Some(Cmd::FrameLast),
                Key::Enter | Key::NumPadEnter => {
                    if self.floating.is_some() {
                        self.commit_floating();
                        None
                    } else {
                        Some(Cmd::PlayToggle)
                    }
                }
                Key::Escape => {
                    if self.playing {
                        Some(Cmd::PlayToggle)
                    } else {
                        Some(Cmd::Deselect)
                    }
                }
                Key::Left => Some(Cmd::Nudge(-1, 0)),
                Key::Right => Some(Cmd::Nudge(1, 0)),
                Key::Up => Some(Cmd::Nudge(0, -1)),
                Key::Down => Some(Cmd::Nudge(0, 1)),
                _ if c || a => None,
                Key::M => Some(Cmd::SetTool(Tool::Select)),
                Key::B => Some(Cmd::SetTool(Tool::Pencil)),
                Key::E => Some(Cmd::SetTool(Tool::Eraser)),
                Key::G => Some(Cmd::SetTool(Tool::Fill)),
                Key::I => Some(Cmd::SetTool(Tool::Picker)),
                Key::L => Some(Cmd::SetTool(Tool::Line)),
                Key::LeftBracket => Some(Cmd::BrushSmaller),
                Key::RightBracket => Some(Cmd::BrushBigger),
                Key::U => Some(Cmd::SetTool(Tool::Rectangle)),
                Key::O => Some(Cmd::SetTool(Tool::Ellipse)),
                Key::V => Some(Cmd::SetTool(Tool::Move)),
                Key::H => Some(Cmd::SetTool(Tool::Hand)),
                Key::X => Some(Cmd::SwapColors),
                _ => None,
            };
            if let Some(cmd) = cmd {
                self.run(cmd);
            }
        }
    }
}
