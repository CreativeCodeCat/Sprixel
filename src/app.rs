//! Editor state and behaviour: commands, tools, undo history, selection,
//! clipboard, playback and the modal dialogs' logic.

use crate::doc::{self, Frame, IRect, Image, Layer, Rgba, Sprite, CLEAR};
use crate::gfx::Rect;
use crate::icons::Icon;
use crate::io;
use crate::ui::Input;
use minifb::Key;
use std::path::{Path, PathBuf};

/// Zoom factors (screen pixels per sprite pixel). Levels below 1 halve, so
/// every sprite pixel still starts on an exact screen pixel.
pub const ZOOM_LEVELS: [f32; 18] =
    [0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0, 32.0, 40.0, 48.0, 64.0];
const MIN_ZOOM: f32 = ZOOM_LEVELS[0];
const MAX_ZOOM: f32 = ZOOM_LEVELS[ZOOM_LEVELS.len() - 1];

/// "8x", "0.5x", "0.25x".
pub fn zoom_label(z: f32) -> String {
    if z >= 1.0 {
        format!("{}x", z as i32)
    } else {
        format!("{z}x")
    }
}
pub const DURATIONS: [u32; 8] = [40, 50, 80, 100, 150, 200, 300, 500];
const MAX_UNDO: usize = 200;
const MAX_UNDO_BYTES: usize = 512 << 20;
pub const MAX_SIDE: usize = 2048;

pub const DEFAULT_PALETTE: [Rgba; 14] = [
    [0x2d, 0x1b, 0x69, 255],
    [0x5b, 0x3f, 0xa8, 255],
    [0x9b, 0x6b, 0xdf, 255],
    [0x3a, 0x4f, 0xd8, 255],
    [0x4f, 0xb3, 0xf0, 255],
    [0xf2, 0xc1, 0x4e, 255],
    [0xec, 0x6b, 0x3c, 255],
    [0x4a, 0x2a, 0x20, 255],
    [0xf4, 0xc9, 0xa8, 255],
    [0xe8, 0x6a, 0x92, 255],
    [0x4c, 0xaf, 0x50, 255],
    [0x1f, 0x51, 0x30, 255],
    [0x6b, 0x72, 0x80, 255],
    [0xe5, 0xe7, 0xeb, 255],
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Pencil,
    Eraser,
    Fill,
    Picker,
    Rectangle,
    Ellipse,
    Move,
    Hand,
}

impl Tool {
    pub const ALL: [Tool; 9] = [
        Tool::Select,
        Tool::Pencil,
        Tool::Eraser,
        Tool::Fill,
        Tool::Picker,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Move,
        Tool::Hand,
    ];
    pub fn icon(self) -> Icon {
        match self {
            Tool::Select => Icon::Select,
            Tool::Pencil => Icon::Pencil,
            Tool::Eraser => Icon::Eraser,
            Tool::Fill => Icon::Fill,
            Tool::Picker => Icon::Picker,
            Tool::Rectangle => Icon::Rectangle,
            Tool::Ellipse => Icon::Ellipse,
            Tool::Move => Icon::Move,
            Tool::Hand => Icon::Hand,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Rectangle Select (M)",
            Tool::Pencil => "Pencil (B)",
            Tool::Eraser => "Eraser (E)",
            Tool::Fill => "Fill (G)",
            Tool::Picker => "Eyedropper (I)",
            Tool::Rectangle => "Rectangle (U)",
            Tool::Ellipse => "Ellipse (O)",
            Tool::Move => "Move (V)",
            Tool::Hand => "Hand (H)",
        }
    }
}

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
    ToggleGrid,
    ToggleTransparent,
    ToggleOnion,
    Shortcuts,
    About,
    SetTool(Tool),
    SwapColors,
    PaletteAdd,
    PaletteRemove,
    PaletteEdit,
    PaletteReset,
    Nudge(i32, i32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pending {
    New,
    Open,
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
}

impl Modal {
    fn new(kind: ModalKind, fields: Vec<String>) -> Self {
        Self { kind, fields, focus: 0, error: None, fresh: true }
    }
    pub fn numeric(&self) -> bool {
        matches!(self.kind, ModalKind::NewSprite | ModalKind::CanvasSize | ModalKind::Duration | ModalKind::GifScale)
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

/// A pixel block lifted off the current cel by the Move tool or a paste.
/// `base` is the cel without the block; the cel always shows base + block.
pub struct Floating {
    base: Image,
    pixels: Image,
    x: i32,
    y: i32,
}

pub enum Drag {
    Paint { color: Rgba, last: (i32, i32), button: usize },
    Shape { ellipse: bool, start: (i32, i32), base: Image, color: Rgba, button: usize },
    Select { start: (i32, i32), button: usize },
    Move { start: (i32, i32), orig: (i32, i32), button: usize },
    Pan { start: (i32, i32), pan0: (f32, f32), button: usize },
    Pick { secondary: bool, button: usize },
}

impl Drag {
    pub fn button(&self) -> usize {
        match self {
            Drag::Paint { button, .. }
            | Drag::Shape { button, .. }
            | Drag::Select { button, .. }
            | Drag::Move { button, .. }
            | Drag::Pan { button, .. }
            | Drag::Pick { button, .. } => *button,
        }
    }
}

#[derive(Clone)]
struct Snapshot {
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

#[derive(Default)]
pub struct PanelState {
    pub layers_collapsed: bool,
    pub frames_collapsed: bool,
    pub palette_collapsed: bool,
    pub layer_scroll: i32,
    pub frame_scroll: i32,
}

pub struct App {
    pub doc: Sprite,
    pub layer: usize,
    pub frame: usize,
    pub tool: Tool,
    pub primary: Rgba,
    pub secondary: Rgba,
    pub palette: Vec<Rgba>,
    pub palette_sel: usize,
    pub zoom: f32,
    pub pan: (f32, f32),
    pub view: Rect,
    pub fit_pending: bool,
    pub show_grid: bool,
    pub show_transparent: bool,
    pub onion: bool,
    pub playing: bool,
    pub looping: bool,
    play_acc: f64,
    pub selection: Option<IRect>,
    floating: Option<Floating>,
    clipboard: Option<(Image, i32, i32)>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    pub drag: Option<Drag>,
    last_paint: Option<(i32, i32)>,
    pub path: Option<PathBuf>,
    pub name: String,
    pub dirty: bool,
    pub status: String,
    pub status_age: f64,
    pub modal: Option<Modal>,
    pub popup: Option<Popup>,
    pub panels: PanelState,
    pub hover_px: Option<(i32, i32)>,
    pub quit: bool,
}

impl App {
    pub fn new() -> Self {
        Self {
            doc: Sprite::new(64, 64),
            layer: 0,
            frame: 0,
            tool: Tool::Pencil,
            primary: DEFAULT_PALETTE[2],
            secondary: CLEAR,
            palette: DEFAULT_PALETTE.to_vec(),
            palette_sel: 2,
            zoom: 8.0,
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
            quit: false,
        }
    }

    pub fn title(&self) -> String {
        format!("{}{} — Sprixel", self.name, if self.dirty { " •" } else { "" })
    }

    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0.0;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn has_clipboard(&self) -> bool {
        self.clipboard.is_some()
    }
    pub fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    pub fn cel(&self) -> &Image {
        self.doc.cel(self.frame, self.layer)
    }
    fn cel_mut(&mut self) -> &mut Image {
        self.doc.cel_mut(self.frame, self.layer)
    }

    // ------------------------------------------------------------ history

    fn snapshot(&self) -> Snapshot {
        Snapshot { doc: self.doc.clone(), layer: self.layer, frame: self.frame, selection: self.selection }
    }

    fn restore(&mut self, s: Snapshot) {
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
        while self.undo.len() > MAX_UNDO || (total > MAX_UNDO_BYTES && self.undo.len() > 1) {
            total -= self.undo.remove(0).bytes();
        }
        self.dirty = true;
    }

    fn undo(&mut self) {
        self.floating = None;
        if let Some(s) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.restore(s);
            self.dirty = true;
            self.set_status("Undo");
        }
    }

    fn redo(&mut self) {
        self.floating = None;
        if let Some(s) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.restore(s);
            self.dirty = true;
            self.set_status("Redo");
        }
    }

    // ------------------------------------------------------------ floating

    fn commit_floating(&mut self) {
        self.floating = None;
    }

    fn apply_floating(&mut self) {
        if let Some(f) = &self.floating {
            let mut cel = f.base.clone();
            cel.stamp(&f.pixels, f.x, f.y);
            let sel = IRect::new(f.x, f.y, f.pixels.w as i32, f.pixels.h as i32);
            *self.cel_mut() = cel;
            self.selection = Some(sel);
        }
    }

    /// Lifts the selection (or whole cel) into a floating block.
    fn lift(&mut self) -> bool {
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

    fn move_floating(&mut self, dx: i32, dy: i32) {
        if self.floating.is_none() && !self.lift() {
            return;
        }
        if let Some(f) = &mut self.floating {
            f.x += dx;
            f.y += dy;
        }
        self.apply_floating();
    }

    // ------------------------------------------------------------ view

    pub fn set_zoom(&mut self, z: f32) {
        let z = z.clamp(MIN_ZOOM, MAX_ZOOM);
        let k = z / self.zoom;
        self.pan = (self.pan.0 * k, self.pan.1 * k);
        self.zoom = z;
    }

    /// Zooms so that the screen point (mx, my) keeps the same document point.
    pub fn zoom_at(&mut self, z: f32, mx: i32, my: i32) {
        let z = z.clamp(MIN_ZOOM, MAX_ZOOM);
        let (vcx, vcy) = (self.view.x as f32 + self.view.w as f32 / 2.0, self.view.y as f32 + self.view.h as f32 / 2.0);
        let (sx, sy) = (vcx + self.pan.0, vcy + self.pan.1);
        let k = z / self.zoom;
        let (nx, ny) = (mx as f32 - (mx as f32 - sx) * k, my as f32 - (my as f32 - sy) * k);
        self.pan = (nx - vcx, ny - vcy);
        self.zoom = z;
    }

    pub fn next_zoom(&self, dir: i32) -> f32 {
        const EPS: f32 = 1e-4;
        if dir > 0 {
            *ZOOM_LEVELS.iter().find(|&&z| z > self.zoom + EPS).unwrap_or(&MAX_ZOOM)
        } else {
            *ZOOM_LEVELS.iter().rev().find(|&&z| z < self.zoom - EPS).unwrap_or(&MIN_ZOOM)
        }
    }

    pub fn zoom_fit(&mut self) {
        let (aw, ah) = ((self.view.w - 48).max(1), (self.view.h - 48).max(1));
        let fit = ZOOM_LEVELS
            .iter()
            .rev()
            .find(|&&z| self.doc.w as f32 * z <= aw as f32 && self.doc.h as f32 * z <= ah as f32)
            .copied()
            .unwrap_or(MIN_ZOOM);
        self.zoom = fit;
        self.pan = (0.0, 0.0);
    }

    /// Screen position of the sprite's top-left corner.
    pub fn origin(&self) -> (i32, i32) {
        let half = |n: usize| (n as f32 * self.zoom / 2.0).floor() as i32;
        (
            self.view.x + self.view.w / 2 - half(self.doc.w) + self.pan.0.round() as i32,
            self.view.y + self.view.h / 2 - half(self.doc.h) + self.pan.1.round() as i32,
        )
    }

    pub fn screen_to_doc(&self, mx: i32, my: i32) -> (i32, i32) {
        let (ox, oy) = self.origin();
        let to_doc = |d: i32| (d as f32 / self.zoom).floor() as i32;
        (to_doc(mx - ox), to_doc(my - oy))
    }

    // ------------------------------------------------------------ playback

    pub fn tick(&mut self, dt_ms: f64) {
        self.status_age += dt_ms / 1000.0;
        if !self.playing {
            return;
        }
        if self.doc.frames.len() < 2 {
            self.playing = false;
            return;
        }
        self.play_acc += dt_ms;
        loop {
            let dur = self.doc.frames[self.frame].duration as f64;
            if self.play_acc < dur {
                break;
            }
            self.play_acc -= dur;
            if self.frame + 1 < self.doc.frames.len() {
                self.frame += 1;
            } else if self.looping {
                self.frame = 0;
            } else {
                self.playing = false;
                self.play_acc = 0.0;
                break;
            }
        }
    }

    // ------------------------------------------------------------ canvas tools

    fn plot(&mut self, x: i32, y: i32, c: Rgba) {
        if self.selection.is_none_or(|s| s.contains(x, y)) {
            self.cel_mut().set(x, y, c);
        }
    }

    fn pick(&mut self, p: (i32, i32), secondary: bool) {
        if !self.doc.bounds().contains(p.0, p.1) {
            return;
        }
        let c = self.doc.sample(self.frame, p.0, p.1);
        if secondary {
            self.secondary = c;
        } else {
            self.primary = c;
            if let Some(i) = self.palette.iter().position(|&q| q == c) {
                self.palette_sel = i;
            }
        }
    }

    fn shape_rect(start: (i32, i32), p: (i32, i32), square: bool) -> IRect {
        let mut end = p;
        if square {
            let (dx, dy) = (p.0 - start.0, p.1 - start.1);
            let m = dx.abs().max(dy.abs());
            let sx = if dx < 0 { -1 } else { 1 };
            let sy = if dy < 0 { -1 } else { 1 };
            end = (start.0 + m * sx, start.1 + m * sy);
        }
        IRect::from_points(start, end)
    }

    /// Mouse button pressed over the canvas. `button`: 0 left, 1 right, 2 middle.
    pub fn canvas_press(&mut self, button: usize, p: (i32, i32), mouse: (i32, i32), inp: &Input) {
        if button == 2 || self.tool == Tool::Hand || inp.space {
            self.drag = Some(Drag::Pan { start: mouse, pan0: self.pan, button });
            return;
        }
        if self.tool != Tool::Move {
            self.commit_floating();
        }
        let color = if button == 0 { self.primary } else { self.secondary };
        let tool = if inp.alt && matches!(self.tool, Tool::Pencil | Tool::Fill | Tool::Rectangle | Tool::Ellipse) {
            Tool::Picker
        } else {
            self.tool
        };
        match tool {
            Tool::Pencil | Tool::Eraser => {
                if !self.doc.layers[self.layer].visible {
                    self.set_status("The current layer is hidden");
                    return;
                }
                self.push_undo();
                let c = if tool == Tool::Eraser { CLEAR } else { color };
                match self.last_paint {
                    Some(last) if inp.shift => doc::line(last, p, |x, y| self.plot(x, y, c)),
                    _ => self.plot(p.0, p.1, c),
                }
                self.drag = Some(Drag::Paint { color: c, last: p, button });
            }
            Tool::Fill => {
                if !self.doc.layers[self.layer].visible {
                    self.set_status("The current layer is hidden");
                    return;
                }
                self.push_undo();
                let limit = self.selection;
                let (f, l) = (self.frame, self.layer);
                doc::flood_fill(self.doc.cel_mut(f, l), p.0, p.1, color, limit);
            }
            Tool::Picker => {
                self.pick(p, button == 1);
                self.drag = Some(Drag::Pick { secondary: button == 1, button });
            }
            Tool::Rectangle | Tool::Ellipse => {
                if !self.doc.layers[self.layer].visible {
                    self.set_status("The current layer is hidden");
                    return;
                }
                self.push_undo();
                let base = self.cel().clone();
                self.drag = Some(Drag::Shape { ellipse: tool == Tool::Ellipse, start: p, base, color, button });
                self.canvas_drag(p, mouse, inp.shift);
            }
            Tool::Select => {
                self.selection = None;
                self.drag = Some(Drag::Select { start: p, button });
            }
            Tool::Move => {
                if self.floating.is_none() && !self.lift() {
                    return;
                }
                let f = self.floating.as_ref().unwrap();
                self.drag = Some(Drag::Move { start: p, orig: (f.x, f.y), button });
            }
            Tool::Hand => {}
        }
    }

    pub fn canvas_drag(&mut self, p: (i32, i32), mouse: (i32, i32), shift: bool) {
        let Some(mut drag) = self.drag.take() else { return };
        match &mut drag {
            Drag::Paint { color, last, .. } => {
                if *last != p {
                    let c = *color;
                    doc::line(*last, p, |x, y| self.plot(x, y, c));
                    *last = p;
                }
            }
            Drag::Shape { ellipse, start, base, color, .. } => {
                *self.cel_mut() = base.clone();
                let r = Self::shape_rect(*start, p, shift);
                let c = *color;
                if *ellipse {
                    doc::ellipse_outline(r, |x, y| self.plot(x, y, c));
                } else {
                    doc::rect_outline(r, |x, y| self.plot(x, y, c));
                }
            }
            Drag::Select { start, .. } => {
                let r = IRect::from_points(*start, p).intersect(&self.doc.bounds());
                self.selection = if p == *start || r.is_empty() { None } else { Some(r) };
            }
            Drag::Move { start, orig, .. } => {
                if let Some(f) = &mut self.floating {
                    f.x = orig.0 + p.0 - start.0;
                    f.y = orig.1 + p.1 - start.1;
                }
                self.apply_floating();
            }
            Drag::Pan { start, pan0, .. } => {
                self.pan = (pan0.0 + (mouse.0 - start.0) as f32, pan0.1 + (mouse.1 - start.1) as f32);
            }
            Drag::Pick { secondary, .. } => {
                let s = *secondary;
                self.pick(p, s);
            }
        }
        self.drag = Some(drag);
    }

    pub fn canvas_release(&mut self) {
        if let Some(Drag::Paint { last, .. }) = self.drag {
            self.last_paint = Some(last);
        }
        if let Some(Drag::Pick { .. }) = self.drag {
            if self.tool == Tool::Picker {
                self.set_status("Colour picked");
            }
        }
        self.drag = None;
    }

    // ------------------------------------------------------------ documents

    fn reset_document(&mut self, doc: Sprite, path: Option<PathBuf>, name: String) {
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
        self.path = path;
        self.name = name;
        self.dirty = false;
        self.fit_pending = true;
        self.panels.layer_scroll = 0;
        self.panels.frame_scroll = 0;
    }

    fn stem(path: &Path) -> String {
        path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into())
    }

    fn open_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Open")
            .add_filter("Sprites", &["sprixel", "png"])
            .add_filter("Sprixel project", &["sprixel"])
            .add_filter("PNG image", &["png"])
            .pick_file()
        else {
            return;
        };
        self.open_path(&path);
    }

    /// Opens a `.sprixel` project or imports a PNG as a new document.
    pub fn open_path(&mut self, path: &Path) {
        let path = path.to_path_buf();
        let is_png = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
        let result = if is_png {
            io::load_png(&path).map(|img| (Sprite::from_image(img), None))
        } else {
            io::load_project(&path)
        };
        match result {
            Ok((doc, palette)) => {
                let name = Self::stem(&path);
                self.reset_document(doc, if is_png { None } else { Some(path.clone()) }, name);
                if let Some(p) = palette {
                    self.palette = p;
                    self.palette_sel = 0;
                }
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
                let Some(mut p) = rfd::FileDialog::new()
                    .set_title("Save As")
                    .add_filter("Sprixel project", &["sprixel"])
                    .set_file_name(format!("{}.sprixel", self.name))
                    .save_file()
                else {
                    return false;
                };
                if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("sprixel")) {
                    p.set_extension("sprixel");
                }
                p
            }
        };
        match io::save_project(&path, &self.doc, &self.palette) {
            Ok(()) => {
                self.name = Self::stem(&path);
                self.set_status(format!("Saved {}", path.display()));
                self.path = Some(path);
                self.dirty = false;
                true
            }
            Err(e) => {
                self.set_status(format!("Save failed: {e}"));
                false
            }
        }
    }

    fn export_dialog(&mut self, title: &str, suffix: &str, ext: &str) -> Option<PathBuf> {
        let mut p = rfd::FileDialog::new()
            .set_title(title)
            .add_filter(ext.to_uppercase(), &[ext])
            .set_file_name(format!("{}{suffix}.{ext}", self.name))
            .save_file()?;
        if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case(ext)) {
            p.set_extension(ext);
        }
        Some(p)
    }

    fn report(&mut self, what: &str, path: &Path, r: Result<(), String>) {
        match r {
            Ok(()) => self.set_status(format!("{what} {}", path.display())),
            Err(e) => self.set_status(format!("Export failed: {e}")),
        }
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
            Pending::Quit => self.quit = true,
        }
    }

    // ------------------------------------------------------------ commands

    pub fn run(&mut self, cmd: Cmd) {
        use Cmd::*;
        let keeps_floating = matches!(
            cmd,
            Nudge(..) | ZoomIn | ZoomOut | ZoomFit | ZoomActual | SetZoom(_) | ToggleGrid | ToggleTransparent
                | ToggleOnion | Undo | Redo | Copy | Cut | Delete | Shortcuts | About | SetTool(Tool::Move)
                | SwapColors | PaletteAdd | PaletteEdit | PaletteRemove | PaletteReset
        );
        if !keeps_floating {
            self.commit_floating();
        }
        let last_layer = self.doc.layers.len() - 1;
        let last_frame = self.doc.frames.len() - 1;
        match cmd {
            New => self.guard(Pending::New),
            Open => self.guard(Pending::Open),
            Save => {
                self.save(false);
            }
            SaveAs => {
                self.save(true);
            }
            ExportPng => {
                if let Some(p) = self.export_dialog("Export PNG", "", "png") {
                    let r = io::save_png(&p, &self.doc.composite(self.frame));
                    self.report("Exported", &p, r);
                }
            }
            ExportSheet => {
                if let Some(p) = self.export_dialog("Export Sprite Sheet", "-sheet", "png") {
                    let r = io::save_png(&p, &io::sprite_sheet(&self.doc));
                    self.report("Exported sprite sheet", &p, r);
                }
            }
            ExportGif => self.modal = Some(Modal::new(ModalKind::GifScale, vec!["4".into()])),
            Quit => self.guard(Pending::Quit),

            Undo => self.undo(),
            Redo => self.redo(),
            Copy | Cut => {
                let clip = match &self.floating {
                    Some(f) => Some((f.pixels.clone(), f.x, f.y)),
                    None => {
                        let r = self.selection.unwrap_or(self.doc.bounds()).intersect(&self.doc.bounds());
                        (!r.is_empty()).then(|| (self.cel().crop(r), r.x, r.y))
                    }
                };
                if clip.is_some() {
                    self.clipboard = clip;
                    if cmd == Cut {
                        if self.floating.is_none() && self.selection.is_none() {
                            self.push_undo();
                            let b = self.doc.bounds();
                            self.cel_mut().clear_rect(b);
                        } else {
                            self.run(Delete);
                        }
                        self.set_status("Cut");
                    } else {
                        self.set_status("Copied");
                    }
                }
            }
            Paste => {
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
            Delete => {
                if let Some(f) = self.floating.take() {
                    *self.cel_mut() = f.base;
                    self.selection = None;
                } else if let Some(r) = self.selection {
                    self.push_undo();
                    self.cel_mut().clear_rect(r);
                }
            }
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
                    (Layer { name: self.doc.unique_layer_name(), visible: true }, None)
                } else {
                    let src = &self.doc.layers[self.layer];
                    let cels = self.doc.frames.iter().map(|f| f.cels[self.layer].clone()).collect();
                    (Layer { name: format!("{} copy", src.name), visible: src.visible }, Some(cels))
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

            FrameNew | FrameDuplicate => {
                self.push_undo();
                let cur = &self.doc.frames[self.frame];
                let frame = if cmd == FrameNew {
                    Frame { duration: cur.duration, cels: vec![Image::new(self.doc.w, self.doc.h); self.doc.layers.len()] }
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
            ToggleGrid => self.show_grid = !self.show_grid,
            ToggleTransparent => self.show_transparent = !self.show_transparent,
            ToggleOnion => self.onion = !self.onion,
            Shortcuts => self.modal = Some(Modal::new(ModalKind::Shortcuts, vec![])),
            About => self.modal = Some(Modal::new(ModalKind::About, vec![])),

            SetTool(t) => {
                self.tool = t;
            }
            SwapColors => std::mem::swap(&mut self.primary, &mut self.secondary),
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
                self.modal = Some(Modal::new(ModalKind::EditColor(i), vec![hex(c)]));
            }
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
                        let r = io::save_gif(&p, &self.doc, s);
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
                if choice == 1 || self.save(false) {
                    self.proceed(action);
                }
                Ok(())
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

pub fn hex(c: Rgba) -> String {
    if c[3] == 255 {
        format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", c[0], c[1], c[2], c[3])
    }
}

pub fn parse_hex(s: &str) -> Option<Rgba> {
    let s = s.trim().trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(s.get(i..i + 2)?, 16).ok();
    match s.len() {
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        for c in [[1, 2, 3, 255], [255, 0, 128, 64]] {
            assert_eq!(parse_hex(&hex(c)), Some(c));
        }
        assert_eq!(parse_hex("#12345"), None);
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

    fn input() -> Input {
        Input::default()
    }

    #[test]
    fn pencil_stroke_is_continuous_and_undoable() {
        let mut app = App::new();
        app.canvas_press(0, (0, 0), (0, 0), &input());
        app.canvas_drag((5, 0), (0, 0), false);
        app.canvas_release();
        for x in 0..=5 {
            assert_eq!(app.cel().get(x, 0), app.primary);
        }
        app.run(Cmd::Undo);
        assert_eq!(app.cel().get(3, 0), CLEAR);
    }

    #[test]
    fn rectangle_preview_replaces_previous_drag() {
        let mut app = App::new();
        app.tool = Tool::Rectangle;
        app.canvas_press(0, (2, 2), (0, 0), &input());
        app.canvas_drag((10, 10), (0, 0), false);
        app.canvas_drag((5, 5), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.cel().get(5, 5), app.primary);
        assert_eq!(app.cel().get(10, 10), CLEAR);
        assert_eq!(app.cel().get(3, 3), CLEAR);
    }

    #[test]
    fn drawing_is_clipped_to_selection() {
        let mut app = App::new();
        app.selection = Some(IRect::new(0, 0, 3, 3));
        app.tool = Tool::Fill;
        app.canvas_press(0, (1, 1), (0, 0), &input());
        assert_eq!(app.cel().get(2, 2), app.primary);
        assert_eq!(app.cel().get(3, 3), CLEAR);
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

    #[test]
    fn zoom_steps_below_one() {
        let mut app = App::new();
        app.view = Rect::new(0, 0, 400, 400);
        app.set_zoom(1.0);
        app.run(Cmd::ZoomOut);
        assert_eq!(app.zoom, 0.5);
        app.run(Cmd::ZoomOut);
        app.run(Cmd::ZoomOut);
        assert_eq!(app.zoom, 0.25);
        // 64 px sprite at 0.25x is 16 screen px, centred in the view.
        let (ox, oy) = app.origin();
        assert_eq!((ox, oy), (192, 192));
        assert_eq!(app.screen_to_doc(ox + 3, oy + 4), (12, 16));
        assert_eq!(zoom_label(app.zoom), "0.25x");
        app.run(Cmd::ZoomIn);
        assert_eq!(app.zoom, 0.5);
    }

    #[test]
    fn playback_advances_and_stops() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameFirst);
        app.looping = false;
        app.run(Cmd::PlayToggle);
        app.tick(150.0);
        assert_eq!(app.frame, 1);
        app.tick(150.0);
        assert!(!app.playing);
    }
}
