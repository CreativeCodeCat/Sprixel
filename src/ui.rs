//! Immediate-mode UI: lays out and draws every frame, and turns mouse input
//! into commands (queued in `Ctx::cmds`) or direct state changes.

use crate::app::{
    hex, zoom_label, App, Cmd, ModalKind, Picker, Popup, PopupKind, Reorder, Tool, DURATIONS, ZOOM_LEVELS,
};
use crate::doc::{Rgba, Sprite};
use crate::gfx::{mix, rgba_to_u32, Canvas, Rect};
use crate::icons::Icon;
use minifb::{CursorStyle, Key};

// ------------------------------------------------------------------ theme

pub const BG: u32 = 0x1b1e25;
const PANEL: u32 = 0x232833;
const POPUP: u32 = 0x2a303b;
const BTN: u32 = 0x2c323e;
const BTN_HOVER: u32 = 0x38404e;
const BORDER: u32 = 0x343b48;
const ACCENT: u32 = 0x3b7be0;
const ACCENT_HOVER: u32 = 0x4c8bf0;
const TEXT: u32 = 0xe6e9ef;
const DIM: u32 = 0x9aa3b2;
const FAINT: u32 = 0x5d6575;
const DANGER: u32 = 0xff7a7a;
const CANVAS_BG: u32 = 0x14171c;
const FIELD: u32 = 0x1a1e26;
const WHITE: u32 = 0xffffff;
const CHECK_A: u32 = 0xf4f5f7;
const CHECK_B: u32 = 0xdfe2e7;

const FS: u16 = 14;
const FS_SMALL: u16 = 12;
const FS_TITLE: u16 = 15;
const HEAD: i32 = 36;
const MENUS: [&str; 7] = ["File", "Edit", "Sprite", "Layer", "Frame", "View", "Help"];

// ------------------------------------------------------------------ input

#[derive(Default)]
pub struct Input {
    /// Pointer position in logical UI units.
    pub mx: i32,
    pub my: i32,
    /// Pointer position in physical pixels, corrected for the cursor hotspot.
    pub pmx: i32,
    pub pmy: i32,
    /// Pointer position as reported by the window.
    pub raw_mx: i32,
    pub raw_my: i32,
    /// Left, right, middle.
    pub down: [bool; 3],
    pub pressed: [bool; 3],
    pub double: bool,
    pub wheel: f32,
    pub keys: Vec<Key>,
    pub chars: Vec<char>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub space: bool,
    /// Set once a widget has claimed this frame's mouse press.
    pub used: bool,
}

impl Input {
    fn any_press(&self) -> bool {
        self.pressed.iter().any(|&p| p)
    }
}

pub struct Ctx {
    pub cv: Canvas,
    pub inp: Input,
    pub cursor: CursorStyle,
    pub hot: crate::cursor::Hotspots,
    pub cmds: Vec<Cmd>,
    pub time: f64,
    active: bool,
    tooltip: Option<(String, i32, i32)>,
    tip_rect: Rect,
    tip_start: f64,
    tip_hit: bool,
}

impl Ctx {
    pub fn new(cv: Canvas) -> Self {
        Self {
            cv,
            inp: Input::default(),
            cursor: CursorStyle::Arrow,
            hot: Default::default(),
            cmds: Vec::new(),
            time: 0.0,
            active: true,
            tooltip: None,
            tip_rect: Rect::default(),
            tip_start: 0.0,
            tip_hit: false,
        }
    }

    fn hover(&self, r: Rect) -> bool {
        self.active && r.contains(self.inp.mx, self.inp.my)
    }

    fn press(&mut self, r: Rect, button: usize) -> bool {
        if self.hover(r) && self.inp.pressed[button] && !self.inp.used {
            self.inp.used = true;
            true
        } else {
            false
        }
    }

    fn click(&mut self, r: Rect) -> bool {
        self.press(r, 0)
    }

    fn rclick(&mut self, r: Rect) -> bool {
        self.press(r, 1)
    }

    /// Shows `style` if its hotspot would be inside `r`. Deciding with the
    /// candidate cursor's own hotspot keeps the choice stable at edges.
    fn cursor_in(&mut self, r: Rect, style: CursorStyle, force: bool) {
        let (hx, hy) = self.hot.get(style);
        if force || (self.active && self.cv.sr(r).contains(self.inp.raw_mx + hx, self.inp.raw_my + hy)) {
            self.cursor = style;
        }
    }

    fn take_wheel(&mut self, r: Rect) -> f32 {
        if self.hover(r) && self.inp.wheel != 0.0 {
            std::mem::take(&mut self.inp.wheel)
        } else {
            0.0
        }
    }

    /// Shows `text` near the pointer after it rests on `r` for a moment.
    fn tip(&mut self, r: Rect, text: &str) {
        if !self.hover(r) {
            return;
        }
        self.tip_hit = true;
        if self.tip_rect != r || self.inp.any_press() {
            self.tip_rect = r;
            self.tip_start = self.time;
        } else if self.time - self.tip_start > 0.6 {
            self.tooltip = Some((text.to_string(), self.inp.mx, self.inp.my));
        }
    }
}

// ------------------------------------------------------------------ widgets

fn icon_button(c: &mut Ctx, r: Rect, icon: Icon, selected: bool, enabled: bool, tip: &str) -> bool {
    let hov = enabled && c.hover(r);
    let bg = match (selected, hov) {
        (true, true) => ACCENT_HOVER,
        (true, false) => ACCENT,
        (false, true) => BTN_HOVER,
        _ => BTN,
    };
    c.cv.fill_round(r, 5, bg);
    let fg = if !enabled {
        FAINT
    } else if selected {
        WHITE
    } else {
        TEXT
    };
    c.cv.icon_center(icon, r, 18, fg);
    if !tip.is_empty() {
        c.tip(r, tip);
    }
    enabled && c.click(r)
}

/// Borderless button used inside toolbar groups and panel headers.
fn flat_button(c: &mut Ctx, r: Rect, icon: Icon, size: u16, enabled: bool, tip: &str) -> bool {
    if enabled && c.hover(r) {
        c.cv.fill_round(r, 5, BTN_HOVER);
    }
    c.cv.icon_center(icon, r, size, if enabled { TEXT } else { FAINT });
    if !tip.is_empty() {
        c.tip(r, tip);
    }
    enabled && c.click(r)
}

/// Checkbox with a label; returns (clicked, total width).
fn checkbox(c: &mut Ctx, x: i32, row: Rect, label: &str, checked: bool) -> (bool, i32) {
    let b = Rect::new(x, row.y + (row.h - 18) / 2, 18, 18);
    let tw = c.cv.measure(label, FS);
    let hit = Rect::new(x - 2, row.y, 18 + 8 + tw + 4, row.h);
    let hov = c.hover(hit);
    if checked {
        c.cv.fill_round(b, 4, if hov { ACCENT_HOVER } else { ACCENT });
        c.cv.icon_center(Icon::Check, b, 14, WHITE);
    } else {
        c.cv.panel(b, 4, if hov { BTN_HOVER } else { BTN }, FAINT);
    }
    c.cv.text_mid(x + 26, row, label, FS, TEXT);
    (c.click(hit), 18 + 8 + tw)
}

fn dropdown(c: &mut Ctx, r: Rect, label: &str, tip: &str) -> bool {
    let hov = c.hover(r);
    c.cv.panel(r, 5, if hov { BTN_HOVER } else { BTN }, BORDER);
    c.cv.text_mid(r.x + 12, r, label, FS, TEXT);
    c.cv.icon(Icon::Chevron, r.right() - 24, r.y + (r.h - 16) / 2, 16, TEXT);
    if !tip.is_empty() {
        c.tip(r, tip);
    }
    c.click(r)
}

fn text_button(c: &mut Ctx, r: Rect, label: &str, primary: bool) -> bool {
    let hov = c.hover(r);
    let bg = match (primary, hov) {
        (true, true) => ACCENT_HOVER,
        (true, false) => ACCENT,
        (false, true) => BTN_HOVER,
        _ => BTN,
    };
    c.cv.fill_round(r, 5, bg);
    c.cv.text_center(r, label, FS, if primary { WHITE } else { TEXT });
    c.click(r)
}

fn checker(c: &mut Ctx, r: Rect, cell: i32) {
    c.cv.fill(r, CHECK_A);
    let mut y = 0;
    while y < r.h {
        let mut x = if (y / cell) % 2 == 0 { cell } else { 0 };
        while x < r.w {
            c.cv.fill(Rect::new(r.x + x, r.y + y, cell.min(r.w - x), cell.min(r.h - y)), CHECK_B);
            x += cell * 2;
        }
        y += cell;
    }
}

fn swatch(c: &mut Ctx, r: Rect, col: Rgba) {
    if col[3] < 255 {
        let old = c.cv.push_clip(r);
        checker(c, r, 4);
        c.cv.pop_clip(old);
        c.cv.blend_fill(r, rgba_to_u32(col), col[3] as u32);
    } else {
        c.cv.fill_round(r, 3, rgba_to_u32(col));
    }
}

/// Scaled-down preview of a cel (`layer`) or the whole frame (`None`).
fn thumbnail(c: &mut Ctx, r: Rect, doc: &Sprite, frame: usize, layer: Option<usize>) {
    let s = (r.w as f32 / doc.w as f32).min(r.h as f32 / doc.h as f32);
    let tw = ((doc.w as f32 * s) as i32).max(1);
    let th = ((doc.h as f32 * s) as i32).max(1);
    let t = Rect::new(r.x + (r.w - tw) / 2, r.y + (r.h - th) / 2, tw, th);
    checker(c, t, 4);
    // Sample at physical resolution so thumbnails stay sharp when scaled.
    let pt = c.cv.sr(t);
    let (sx, sy) = (pt.w as f32 / doc.w as f32, pt.h as f32 / doc.h as f32);
    for y in 0..pt.h {
        for x in 0..pt.w {
            let dx = ((x as f32 + 0.5) / sx) as i32;
            let dy = ((y as f32 + 0.5) / sy) as i32;
            let p = match layer {
                Some(l) => doc.cel(frame, l).get(dx, dy),
                None => doc.sample(frame, dx, dy),
            };
            if p[3] > 0 {
                c.cv.blend_px(pt.x + x, pt.y + y, rgba_to_u32(p), p[3] as u32);
            }
        }
    }
}

// ------------------------------------------------------------------ layout

struct Layout {
    menubar: Rect,
    toolbar: Rect,
    options: Rect,
    tools: Rect,
    view: Rect,
    layers: Rect,
    frames: Rect,
    palette: Rect,
    status: Rect,
}

const PAL_COLS: i32 = 7;
const PAL_GAP: i32 = 5;
const RIGHT_W: i32 = 272;

fn swatch_size() -> i32 {
    (RIGHT_W - 20 - (PAL_COLS - 1) * PAL_GAP) / PAL_COLS
}

impl Layout {
    fn new(app: &App, w: i32, h: i32) -> Self {
        let menubar = Rect::new(0, 0, w, 48);
        let toolbar = Rect::new(8, menubar.bottom() + 8, w - 16, 44);
        let options = Rect::new(8, toolbar.bottom() + 6, w - 16, 34);
        let status = Rect::new(0, h - 28, w, 28);
        let top = options.bottom() + 8;
        let bottom = status.y - 8;
        let tools = Rect::new(8, top, 52, bottom - top);
        let right_x = w - 8 - RIGHT_W;
        let view = Rect::new(tools.right() + 8, top, right_x - 8 - (tools.right() + 8), bottom - top);

        let rows = (app.palette.len() as i32 + 1 + PAL_COLS - 1) / PAL_COLS;
        let pal_h = if app.panels.palette_collapsed { HEAD } else { HEAD + 10 + rows * (swatch_size() + PAL_GAP) + 6 };
        let fr_h = if app.panels.frames_collapsed { HEAD } else { HEAD + 8 + 30 + 10 + 74 + 8 };
        let lay_h =
            if app.panels.layers_collapsed { HEAD } else { (bottom - top - pal_h - fr_h - 16).max(HEAD + 70 + 40) };
        let layers = Rect::new(right_x, top, RIGHT_W, lay_h);
        let frames = Rect::new(right_x, layers.bottom() + 8, RIGHT_W, fr_h);
        let palette = Rect::new(right_x, frames.bottom() + 8, RIGHT_W, pal_h);
        Self { menubar, toolbar, options, tools, view, layers, frames, palette, status }
    }
}

// ------------------------------------------------------------------ frame

pub fn draw(app: &mut App, c: &mut Ctx) {
    c.cv.clear(BG);
    c.cursor = CursorStyle::Arrow;
    c.tooltip = None;
    c.tip_hit = false;
    c.cv.scale = app.ui_scale;
    let win = c.cv.bounds();
    let lay = Layout::new(app, win.w, win.h);
    let modal = app.modal.is_some();

    c.active = !modal && app.popup.is_none();
    toolbar(app, c, &lay);
    tool_options(app, c, lay.options);
    tool_column(app, c, &lay);
    layers_panel(app, c, lay.layers);
    frames_panel(app, c, lay.frames);
    palette_panel(app, c, lay.palette);
    canvas_view(app, c, lay.view);
    status_bar(app, c, lay.status);

    // The menu bar stays live while a menu is open so hovering switches menus.
    c.active = !modal;
    menubar(app, c, lay.menubar);
    if app.popup.is_some() {
        popup(app, c);
    }
    if !c.tip_hit {
        c.tip_rect = Rect::default();
    }
    if let Some((text, x, y)) = c.tooltip.take() {
        if app.popup.is_none() && !modal {
            tooltip(c, &text, x, y);
        }
    }
    if modal {
        modal_dialog(app, c);
    }
}

fn tooltip(c: &mut Ctx, text: &str, mx: i32, my: i32) {
    let tw = c.cv.measure(text, FS_SMALL);
    let mut r = Rect::new(mx + 14, my + 20, tw + 16, 24);
    let win = c.cv.bounds();
    r.x = r.x.min(win.w - r.w - 4);
    if r.bottom() > win.h - 4 {
        r.y = my - 30;
    }
    c.cv.blend_fill(Rect::new(r.x + 2, r.y + 3, r.w, r.h), 0, 90);
    c.cv.panel(r, 5, POPUP, BORDER);
    c.cv.text_mid(r.x + 8, r, text, FS_SMALL, TEXT);
}

// ------------------------------------------------------------------ menus

/// The app icon: a pixel-art cat head, one character per pixel.
const LOGO: [&str; 10] = [
    "D..........D",
    "DD........DD",
    "DLD......DLD",
    "DLLDDDDDDLLD",
    "DPPPPPPPPPPD",
    "DPPDPPPPDPPD",
    "DPPDPPPPDPPD",
    "DPPPPLLPPPPD",
    ".DPPPPPPPPD.",
    "..DDDDDDDD..",
];

/// Draws the logo with its top-left at (x, y), each pixel `scale` px wide.
fn draw_logo(c: &mut Ctx, x: i32, y: i32, scale: i32) {
    for (row, line) in LOGO.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let color = match ch {
                'D' => 0x3a2580,
                'P' => 0x7d55d0,
                'L' => 0xb48cf0,
                _ => continue,
            };
            c.cv.fill(Rect::new(x + col as i32 * scale, y + row as i32 * scale, scale, scale), color);
        }
    }
}

/// Top bar in the style of the original Sprixel starter: a panel strip with
/// the icon, "SPRIXEL" and upper-case menu names in the 5×7 pixel font.
fn menubar(app: &mut App, c: &mut Ctx, bar: Rect) {
    const MUTED: u32 = 0x9aa6b5;
    const TEXT_Y: i32 = 20; // centres the 7px-tall font in the 48px bar
    c.cv.fill(bar, PANEL);
    c.cv.fill(Rect::new(bar.x, bar.bottom(), bar.w, 1), BORDER);
    let logo_h = LOGO.len() as i32 * 2;
    draw_logo(c, 14, bar.y + (bar.h - logo_h) / 2, 2);
    let name_x = 14 + LOGO[0].len() as i32 * 2 + 10;
    c.cv.pixel_text(name_x, bar.y + TEXT_Y, "SPRIXEL", 1, TEXT);
    let mut x = name_x + c.cv.pixel_text_width("SPRIXEL", 1) + 40;
    let menu_open = matches!(app.popup, Some(Popup { kind: PopupKind::Menu(_), .. }));
    for (i, name) in MENUS.iter().enumerate() {
        let label = name.to_uppercase();
        let tw = c.cv.pixel_text_width(&label, 1);
        let r = Rect::new(x - 8, bar.y + 9, tw + 16, bar.h - 18);
        let open = matches!(app.popup, Some(Popup { kind: PopupKind::Menu(j), .. }) if j == i);
        let hov = c.hover(r);
        if open || hov {
            c.cv.fill_round(r, 4, if open { BTN_HOVER } else { BTN });
        }
        c.cv.pixel_text(x, bar.y + TEXT_Y, &label, 1, if open || hov { TEXT } else { MUTED });
        let anchor = Popup { kind: PopupKind::Menu(i), x: r.x, y: bar.bottom() + 2 };
        if c.click(r) {
            app.popup = if open { None } else { Some(anchor) };
        } else if hov && menu_open && !open {
            app.popup = Some(anchor);
        }
        x += tw + 18;
    }
}

enum Item {
    Sep,
    Act { label: String, key: &'static str, cmd: Cmd, enabled: bool, checked: Option<bool> },
}

fn act(label: &str, key: &'static str, cmd: Cmd, enabled: bool) -> Item {
    Item::Act { label: label.into(), key, cmd, enabled, checked: None }
}

fn chk(label: &str, key: &'static str, cmd: Cmd, checked: bool) -> Item {
    Item::Act { label: label.into(), key, cmd, enabled: true, checked: Some(checked) }
}

/// File menu items after New, Open and the recent files.
fn file_menu_rest() -> Vec<Item> {
    vec![
        Item::Sep,
        act("Save", "Ctrl+S", Cmd::Save, true),
        act("Save As…", "Ctrl+Shift+S", Cmd::SaveAs, true),
        Item::Sep,
        act("Export PNG…", "Ctrl+Shift+E", Cmd::ExportPng, true),
        act("Export Sprite Sheet…", "", Cmd::ExportSheet, true),
        act("Export Animated GIF…", "", Cmd::ExportGif, true),
        Item::Sep,
        act("Quit", "Ctrl+Q", Cmd::Quit, true),
    ]
}

fn menu_items(app: &App, kind: PopupKind) -> Vec<Item> {
    use Item::Sep;
    let nl = app.doc.layers.len();
    let nf = app.doc.frames.len();
    match kind {
        PopupKind::Menu(0) => {
            let mut v = vec![act("New Sprite…", "Ctrl+N", Cmd::New, true), act("Open…", "Ctrl+O", Cmd::Open, true)];
            if !app.recent.is_empty() {
                v.push(Sep);
                for (i, p) in app.recent.iter().enumerate() {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    v.push(act(&format!("{}   {name}", i + 1), "", Cmd::OpenRecent(i), true));
                }
                v.push(act("Clear Recent Files", "", Cmd::ClearRecent, true));
            }
            v.extend(file_menu_rest());
            v
        }
        PopupKind::Menu(1) => vec![
            act("Undo", "Ctrl+Z", Cmd::Undo, app.can_undo()),
            act("Redo", "Ctrl+Y", Cmd::Redo, app.can_redo()),
            Sep,
            act("Cut", "Ctrl+X", Cmd::Cut, true),
            act("Copy", "Ctrl+C", Cmd::Copy, true),
            act("Paste", "Ctrl+V", Cmd::Paste, app.has_clipboard()),
            act("Delete", "Del", Cmd::Delete, app.has_selection()),
            Sep,
            act("Select All", "Ctrl+A", Cmd::SelectAll, true),
            act("Deselect", "Ctrl+D", Cmd::Deselect, app.has_selection()),
        ],
        PopupKind::Menu(2) => vec![
            act("Canvas Size…", "", Cmd::CanvasSize, true),
            Sep,
            act("Flip Horizontal", "", Cmd::FlipH, true),
            act("Flip Vertical", "", Cmd::FlipV, true),
            act("Rotate 90° Clockwise", "", Cmd::RotateCw, true),
            act("Rotate 90° Anticlockwise", "", Cmd::RotateCcw, true),
        ],
        PopupKind::Menu(3) | PopupKind::LayerCtx => vec![
            act("New Layer", "Ctrl+Shift+N", Cmd::LayerNew, true),
            act("Duplicate Layer", "Ctrl+J", Cmd::LayerDuplicate, true),
            act("Delete Layer", "", Cmd::LayerDelete, nl > 1),
            Sep,
            act("Rename…", "F2", Cmd::LayerRename, true),
            chk("Visible", "", Cmd::LayerToggle(app.layer), app.doc.layers[app.layer].visible),
            Sep,
            act("Move Up", "Ctrl+]", Cmd::LayerUp, app.layer + 1 < nl),
            act("Move Down", "Ctrl+[", Cmd::LayerDown, app.layer > 0),
            act("Merge Down", "Ctrl+E", Cmd::LayerMergeDown, app.layer > 0),
        ],
        PopupKind::Menu(4) | PopupKind::FrameCtx => vec![
            act("New Frame", "Alt+N", Cmd::FrameNew, true),
            act("Duplicate Frame", "Alt+D", Cmd::FrameDuplicate, true),
            act("Delete Frame", "Alt+Del", Cmd::FrameDelete, nf > 1),
            Sep,
            act(if app.playing { "Pause" } else { "Play" }, "Enter", Cmd::PlayToggle, nf > 1),
            chk("Loop", "", Cmd::LoopToggle, app.looping),
            act("Frame Duration…", "", Cmd::FrameDuration, true),
            Sep,
            act("First Frame", "Home", Cmd::FrameFirst, true),
            act("Previous Frame", ",", Cmd::FramePrev, true),
            act("Next Frame", ".", Cmd::FrameNext, true),
            act("Last Frame", "End", Cmd::FrameLast, true),
        ],
        PopupKind::Menu(5) => vec![
            act("Zoom In", "+", Cmd::ZoomIn, true),
            act("Zoom Out", "−", Cmd::ZoomOut, true),
            act("Fit to Window", "Ctrl+0", Cmd::ZoomFit, true),
            act("Actual Size", "Ctrl+1", Cmd::ZoomActual, true),
            Sep,
            chk("Grid", "Ctrl+G", Cmd::ToggleGrid, app.show_grid),
            chk("Show Transparent", "", Cmd::ToggleTransparent, app.show_transparent),
            chk("Onion Skin", "F3", Cmd::ToggleOnion, app.onion),
            Sep,
            chk("Interface 100%", "", Cmd::SetUiScale(1.0), app.ui_scale == 1.0),
            chk("Interface 125%", "", Cmd::SetUiScale(1.25), app.ui_scale == 1.25),
            chk("Interface 150%", "", Cmd::SetUiScale(1.5), app.ui_scale == 1.5),
            chk("Interface 200%", "", Cmd::SetUiScale(2.0), app.ui_scale == 2.0),
        ],
        PopupKind::Menu(_) => {
            vec![act("Keyboard Shortcuts", "F1", Cmd::Shortcuts, true), act("About Sprixel", "", Cmd::About, true)]
        }
        PopupKind::Zoom => {
            let mut v: Vec<Item> =
                ZOOM_LEVELS.iter().map(|&z| chk(&zoom_label(z), "", Cmd::SetZoom(z), app.zoom == z)).collect();
            v.push(Sep);
            v.push(act("Fit to Window", "Ctrl+0", Cmd::ZoomFit, true));
            v
        }
        PopupKind::Duration => {
            let cur = app.doc.frames[app.frame].duration;
            let mut v: Vec<Item> =
                DURATIONS.iter().map(|&d| chk(&format!("{d} ms"), "", Cmd::SetDuration(d), cur == d)).collect();
            v.push(Sep);
            v.push(act("Custom…", "", Cmd::FrameDuration, true));
            v
        }
        PopupKind::Palette => vec![
            act("Add Primary Colour", "", Cmd::PaletteAdd, true),
            act("Edit Colour…", "", Cmd::PaletteEdit, true),
            act("Remove Colour", "", Cmd::PaletteRemove, app.palette.len() > 1),
            Sep,
            act("Import Palette…", "", Cmd::PaletteImport, true),
            act("Export Palette…", "", Cmd::PaletteExport, true),
            act("Reset Palette", "", Cmd::PaletteReset, true),
        ],
    }
}

fn popup(app: &mut App, c: &mut Ctx) {
    let Some(p) = app.popup else { return };
    let items = menu_items(app, p.kind);
    let mut w = 180;
    let mut h = 8;
    for it in &items {
        match it {
            Item::Sep => h += 9,
            Item::Act { label, key, .. } => {
                let kw = if key.is_empty() { 0 } else { c.cv.measure(key, FS_SMALL) + 28 };
                w = w.max(c.cv.measure(label, FS) + kw + 52);
                h += 28;
            }
        }
    }
    let win = c.cv.bounds();
    let x = p.x.min(win.w - w - 4).max(0);
    let y = if p.y + h > win.h - 4 { (win.h - h - 4).max(0) } else { p.y };
    let r = Rect::new(x, y, w, h);
    c.cv.blend_fill(Rect::new(r.x + 3, r.y + 4, r.w, r.h), 0, 80);
    c.cv.panel(r, 6, POPUP, BORDER);

    let mut yy = r.y + 4;
    for it in items {
        match it {
            Item::Sep => {
                c.cv.fill(Rect::new(r.x + 10, yy + 4, r.w - 20, 1), BORDER);
                yy += 9;
            }
            Item::Act { label, key, cmd, enabled, checked } => {
                let row = Rect::new(r.x + 4, yy, r.w - 8, 28);
                let hov = enabled && c.hover(row);
                if hov {
                    c.cv.fill_round(row, 4, ACCENT);
                }
                let fg = if !enabled {
                    FAINT
                } else if hov {
                    WHITE
                } else {
                    TEXT
                };
                if checked == Some(true) {
                    c.cv.icon(Icon::Check, row.x + 8, row.y + 7, 14, fg);
                }
                c.cv.text_mid(row.x + 30, row, &label, FS, fg);
                if !key.is_empty() {
                    let kw = c.cv.measure(key, FS_SMALL);
                    c.cv.text_mid(row.right() - 12 - kw, row, key, FS_SMALL, if hov { WHITE } else { DIM });
                }
                if enabled && c.click(row) {
                    app.popup = None;
                    c.cmds.push(cmd);
                }
                yy += 28;
            }
        }
    }
    // A press anywhere else closes the popup and is swallowed.
    if app.popup.is_some() && c.inp.any_press() && !c.inp.used && !r.contains(c.inp.mx, c.inp.my) {
        app.popup = None;
        c.inp.used = true;
    }
}

// ------------------------------------------------------------------ toolbar

fn toolbar(app: &mut App, c: &mut Ctx, lay: &Layout) {
    let bar = lay.toolbar;
    let group = |x: i32, n: i32| Rect::new(x, bar.y, 8 + n * 38, bar.h);

    let g1 = group(bar.x, 3);
    c.cv.panel(g1, 6, PANEL, BORDER);
    let file = [
        (Icon::New, Cmd::New, "New Sprite (Ctrl+N)"),
        (Icon::Open, Cmd::Open, "Open (Ctrl+O)"),
        (Icon::Save, Cmd::Save, "Save (Ctrl+S)"),
    ];
    for (i, (icon, cmd, tip)) in file.into_iter().enumerate() {
        let r = Rect::new(g1.x + 4 + i as i32 * 38, bar.y + 4, 36, bar.h - 8);
        if flat_button(c, r, icon, 20, true, tip) {
            c.cmds.push(cmd);
        }
    }

    let g2 = group(g1.right() + 8, 2);
    c.cv.panel(g2, 6, PANEL, BORDER);
    let hist = [
        (Icon::Undo, Cmd::Undo, "Undo (Ctrl+Z)", app.can_undo()),
        (Icon::Redo, Cmd::Redo, "Redo (Ctrl+Y)", app.can_redo()),
    ];
    for (i, (icon, cmd, tip, on)) in hist.into_iter().enumerate() {
        let r = Rect::new(g2.x + 4 + i as i32 * 38, bar.y + 4, 36, bar.h - 8);
        if flat_button(c, r, icon, 20, on, tip) {
            c.cmds.push(cmd);
        }
    }

    let g3 = Rect::new(g2.right() + 8, bar.y, bar.right() - g2.right() - 8, bar.h);
    c.cv.panel(g3, 6, PANEL, BORDER);
    let old = c.cv.push_clip(g3.inset(1));
    let mut x = g3.x + 14;
    x += c.cv.text_mid(x, g3, "Zoom:", FS, TEXT) + 10;
    let dd = Rect::new(x, bar.y + 7, 84, bar.h - 14);
    if dropdown(c, dd, &zoom_label(app.zoom), "Zoom level") {
        app.popup = Some(Popup { kind: PopupKind::Zoom, x: dd.x, y: dd.bottom() + 2 });
    }
    x = dd.right() + 20;
    let toggles = [
        ("Grid", app.show_grid, Cmd::ToggleGrid),
        ("Show Transparent", app.show_transparent, Cmd::ToggleTransparent),
        ("Onion Skin", app.onion, Cmd::ToggleOnion),
    ];
    for (label, on, cmd) in toggles {
        let (hit, w) = checkbox(c, x, g3, label, on);
        if hit {
            c.cmds.push(cmd);
        }
        x += w + 22;
    }
    c.cv.pop_clip(old);
}

/// "Size  [−] 3 [+]"; returns (change, width).
fn stepper(c: &mut Ctx, x: i32, row: Rect, label: &str, value: i32, tip: &str) -> (i32, i32) {
    let mut cx = x;
    cx += c.cv.text_mid(cx, row, label, FS, DIM) + 10;
    let bh = 24;
    let by = row.y + (row.h - bh) / 2;
    let minus = Rect::new(cx, by, 26, bh);
    let value_r = Rect::new(minus.right() + 2, by, 34, bh);
    let plus = Rect::new(value_r.right() + 2, by, 26, bh);
    let mut delta = 0;
    if icon_button(c, minus, Icon::Minus, false, true, "") {
        delta = -1;
    }
    c.cv.panel(value_r, 4, FIELD, BORDER);
    c.cv.text_center(value_r, &value.to_string(), FS, TEXT);
    if icon_button(c, plus, Icon::Plus, false, true, "") {
        delta = 1;
    }
    let whole = Rect::new(x, row.y, plus.right() - x, row.h);
    c.tip(whole, tip);
    let wheel = c.take_wheel(whole);
    if wheel != 0.0 {
        delta = if wheel > 0.0 { 1 } else { -1 };
    }
    (delta, plus.right() - x)
}

/// Context strip under the toolbar with the active tool's settings.
fn tool_options(app: &mut App, c: &mut Ctx, r: Rect) {
    c.cv.panel(r, 6, PANEL, BORDER);
    let old = c.cv.push_clip(r.inset(1));
    let tool = app.tool;
    let mut x = r.x + 12;
    c.cv.icon(tool.icon(), x, r.y + (r.h - 16) / 2, 16, DIM);
    x += 26;
    let name = tool.label().split(" (").next().unwrap_or("");
    x += c.cv.text_mid(x, r, name, FS, TEXT) + 16;
    c.cv.fill(Rect::new(x, r.y + 8, 1, r.h - 16), BORDER);
    x += 16;

    if matches!(tool, Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rectangle | Tool::Ellipse) {
        let (d, w) = stepper(c, x, r, "Size", app.brush, "Brush size ([ and ])");
        match d.signum() {
            -1 => c.cmds.push(Cmd::BrushSmaller),
            1 => c.cmds.push(Cmd::BrushBigger),
            _ => {}
        }
        x += w + 22;
    }
    let toggle = |c: &mut Ctx, x: &mut i32, label: &str, on: bool, cmd: Cmd, tip: &str| {
        let (hit, w) = checkbox(c, *x, r, label, on);
        c.tip(Rect::new(*x, r.y, w, r.h), tip);
        if hit {
            c.cmds.push(cmd);
        }
        *x += w + 22;
    };
    match tool {
        Tool::Pencil => toggle(
            c,
            &mut x,
            "Pixel-perfect",
            app.pixel_perfect,
            Cmd::TogglePixelPerfect,
            "Removes doubled corners from 1px strokes",
        ),
        Tool::Rectangle | Tool::Ellipse => {
            toggle(c, &mut x, "Filled", app.fill_shapes, Cmd::ToggleFilled, "Fill the shape's inside")
        }
        Tool::Fill => toggle(
            c,
            &mut x,
            "Contiguous",
            app.contiguous,
            Cmd::ToggleContiguous,
            "Off: replace the colour everywhere on the layer",
        ),
        _ => {}
    }
    let hint = match tool {
        Tool::Select => Some("Drag to select  ·  Ctrl+A select all  ·  Esc deselect"),
        Tool::Picker => Some("Left click: primary colour  ·  Right click: secondary"),
        Tool::Move => Some("Drag or use the arrow keys  ·  Enter drops the pixels"),
        Tool::Hand => Some("Drag to pan  ·  Mouse wheel zooms"),
        Tool::Line => Some("Shift snaps to 45°"),
        _ => None,
    };
    if matches!(tool, Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rectangle | Tool::Ellipse | Tool::Fill) {
        toggle(c, &mut x, "Mirror X", app.mirror_x, Cmd::ToggleMirrorX, "Mirror across the vertical centre line");
        toggle(c, &mut x, "Mirror Y", app.mirror_y, Cmd::ToggleMirrorY, "Mirror across the horizontal centre line");
    }
    if let Some(h) = hint {
        c.cv.text_mid(x, r, h, FS, DIM);
    }
    c.cv.pop_clip(old);
}

fn tool_column(app: &mut App, c: &mut Ctx, lay: &Layout) {
    let col = lay.tools;
    // Buttons shrink (down to 28 units) when the window is short, leaving
    // room for the colour chips below them.
    let n = Tool::ALL.len() as i32;
    let pitch = ((col.h - 56) / n).clamp(32, 46);
    for (i, &t) in Tool::ALL.iter().enumerate() {
        let r = Rect::new(col.x, col.y + i as i32 * pitch, col.w, pitch - 4);
        if icon_button(c, r, t.icon(), app.tool == t, true, t.label()) {
            c.cmds.push(Cmd::SetTool(t));
        }
    }
    // Primary / secondary colour chips.
    let y = col.y + n * pitch + 6;
    let sec = Rect::new(col.x + 20, y + 16, 28, 28);
    let pri = Rect::new(col.x + 4, y, 28, 28);
    c.cv.fill_round(sec.inset(-2), 4, BORDER);
    swatch(c, sec, app.secondary);
    c.cv.fill_round(pri.inset(-2), 4, TEXT);
    swatch(c, pri, app.primary);
    c.tip(pri, &format!("Primary {} — click to edit", hex(app.primary)));
    if c.click(pri) {
        c.cmds.push(Cmd::PaletteEdit);
        app.palette_sel = app.palette.iter().position(|&p| p == app.primary).unwrap_or(usize::MAX);
    } else if c.hover(sec) {
        c.tip(sec, &format!("Secondary {} — click or X to swap", hex(app.secondary)));
        if c.click(sec) {
            c.cmds.push(Cmd::SwapColors);
        }
    }
}

// ------------------------------------------------------------------ panels

/// Draws a panel and its header; returns (header clicked, button clicked, button rect).
fn panel_header(c: &mut Ctx, r: Rect, icon: Icon, title: &str, button: Icon, tip: &str) -> (bool, bool, Rect) {
    c.cv.panel(r, 6, PANEL, BORDER);
    let head = Rect::new(r.x, r.y, r.w, HEAD);
    c.cv.icon(icon, head.x + 12, head.y + (HEAD - 18) / 2, 18, TEXT);
    c.cv.text_mid(head.x + 40, head, title, FS_TITLE, TEXT);
    let btn = Rect::new(head.right() - 34, head.y + 6, 26, HEAD - 12);
    let b = flat_button(c, btn, button, 16, true, tip);
    let h = !b && c.click(head);
    if r.h > HEAD {
        c.cv.fill(Rect::new(r.x + 1, head.bottom() - 1, r.w - 2, 1), BORDER);
    }
    (h, b, btn)
}

fn layers_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let collapsed = app.panels.layers_collapsed;
    let (h, b, _) = panel_header(
        c,
        r,
        Icon::Layers,
        "Layers",
        if collapsed { Icon::Plus } else { Icon::Minus },
        if collapsed { "Expand" } else { "Collapse" },
    );
    if h || b {
        app.panels.layers_collapsed = !collapsed;
    }
    if collapsed {
        return;
    }
    let n = app.doc.layers.len();
    let bar = Rect::new(r.x + 8, r.y + HEAD + 6, r.w - 16, 30);
    let buttons = [
        (Icon::Plus, Cmd::LayerNew, true, "New layer"),
        (Icon::Minus, Cmd::LayerDelete, n > 1, "Delete layer"),
        (Icon::Up, Cmd::LayerUp, app.layer + 1 < n, "Move layer up"),
        (Icon::Down, Cmd::LayerDown, app.layer > 0, "Move layer down"),
    ];
    for (i, (icon, cmd, on, tip)) in buttons.into_iter().enumerate() {
        let br = Rect::new(bar.x + i as i32 * 42, bar.y, 38, bar.h);
        if icon_button(c, br, icon, false, on, tip) {
            c.cmds.push(cmd);
        }
    }

    opacity_slider(app, c, Rect::new(r.x + 10, bar.bottom() + 6, r.w - 20, 24));

    let list = Rect::new(r.x + 6, bar.bottom() + 36, r.w - 12, r.bottom() - bar.bottom() - 42);
    const ROW: i32 = 34;
    let max_scroll = (n as i32 * ROW - list.h).max(0);
    let wheel = c.take_wheel(list);
    app.panels.layer_scroll = (app.panels.layer_scroll - (wheel * ROW as f32) as i32).clamp(0, max_scroll);
    let row_at =
        |my: i32, scroll: i32| n - 1 - ((my - list.y + scroll).div_euclid(ROW)).clamp(0, n as i32 - 1) as usize;
    let reorder = track_reorder(app, c, false, |mx, my, scroll| {
        let _ = mx;
        row_at(my, scroll)
    });
    let old = c.cv.push_clip(list);
    for (row, li) in (0..n).rev().enumerate() {
        let rr = Rect::new(list.x, list.y + row as i32 * ROW - app.panels.layer_scroll, list.w, ROW - 2);
        let vis = rr.intersect(&list);
        if vis.is_empty() {
            continue;
        }
        let sel = li == app.layer;
        let hov = c.hover(vis);
        if sel {
            c.cv.fill_round(rr, 5, ACCENT);
        } else if hov {
            c.cv.fill_round(rr, 5, BTN);
        }
        let layer = &app.doc.layers[li];
        let eye = Rect::new(rr.x + 4, rr.y + 3, 28, rr.h - 6);
        if c.hover(eye.intersect(&list)) {
            c.cv.fill_round(eye, 4, if sel { ACCENT_HOVER } else { BTN_HOVER });
        }
        let eye_col = match (sel, layer.visible) {
            (true, _) => WHITE,
            (false, true) => TEXT,
            (false, false) => FAINT,
        };
        c.cv.icon_center(if layer.visible { Icon::Eye } else { Icon::EyeOff }, eye, 18, eye_col);
        let th = Rect::new(rr.x + 38, rr.y + 3, 26, 26);
        c.cv.fill(th.inset(-1), BORDER);
        thumbnail(c, th, &app.doc, app.frame, Some(li));
        let mut name_right = rr.right() - 6;
        if layer.opacity < 255 {
            let pct = format!("{}%", (layer.opacity as u32 * 100 + 127) / 255);
            let pw = c.cv.measure(&pct, FS_SMALL);
            c.cv.text_mid(rr.right() - 10 - pw, rr, &pct, FS_SMALL, if sel { TEXT } else { DIM });
            name_right -= pw + 10;
        }
        let name_clip = c.cv.push_clip(Rect::new(rr.x, rr.y, name_right - rr.x, rr.h).intersect(&list));
        let name = layer.name.clone();
        c.cv.text_mid(rr.x + 74, rr, &name, FS, if sel || layer.visible { TEXT } else { DIM });
        c.cv.pop_clip(name_clip);
        if let Some(ro) = reorder.filter(|ro| ro.active && ro.target == li && ro.from != li) {
            // Insertion marker: above the target row when moving up, below when moving down.
            let y = if ro.target > ro.from { rr.y - 1 } else { rr.bottom() };
            c.cv.fill(Rect::new(rr.x + 2, y - 1, rr.w - 4, 3), ACCENT_HOVER);
        }

        c.tip(eye.intersect(&list), if layer.visible { "Hide layer" } else { "Show layer" });
        if c.click(eye.intersect(&list)) {
            c.cmds.push(Cmd::LayerToggle(li));
        } else if c.click(vis) {
            c.cmds.push(Cmd::LayerSelect(li));
            if c.inp.double {
                c.cmds.push(Cmd::LayerRename);
            } else {
                app.panels.reorder =
                    Some(Reorder { frames: false, from: li, target: li, start: (c.inp.mx, c.inp.my), active: false });
            }
        } else if c.rclick(vis) {
            c.cmds.push(Cmd::LayerSelect(li));
            app.popup = Some(Popup { kind: PopupKind::LayerCtx, x: c.inp.mx, y: c.inp.my });
        }
    }
    c.cv.pop_clip(old);
}

/// Follows a layer/frame drag started by a click. `target_at(mx, my, scroll)`
/// maps the pointer to an index. On release the move is queued as a command.
/// Returns the drag state for drawing the insertion marker.
fn track_reorder(
    app: &mut App,
    c: &mut Ctx,
    frames: bool,
    target_at: impl Fn(i32, i32, i32) -> usize,
) -> Option<Reorder> {
    let mut ro = app.panels.reorder.filter(|r| r.frames == frames)?;
    let scroll = if frames { app.panels.frame_scroll } else { app.panels.layer_scroll };
    if c.inp.down[0] {
        let (dx, dy) = (c.inp.mx - ro.start.0, c.inp.my - ro.start.1);
        if dx.abs() + dy.abs() > 4 {
            ro.active = true;
        }
        if ro.active {
            ro.target = target_at(c.inp.mx, c.inp.my, scroll);
            c.cursor = if frames { CursorStyle::ResizeLeftRight } else { CursorStyle::ResizeUpDown };
        }
        app.panels.reorder = Some(ro);
        Some(ro)
    } else {
        if ro.active && ro.target != ro.from {
            c.cmds.push(if frames { Cmd::FrameMove(ro.from, ro.target) } else { Cmd::LayerMove(ro.from, ro.target) });
        }
        app.panels.reorder = None;
        None
    }
}

/// "Opacity ——●—— 100%" for the current layer.
fn opacity_slider(app: &mut App, c: &mut Ctx, row: Rect) {
    c.cv.text_mid(row.x, row, "Opacity", FS_SMALL, DIM);
    let value_w = 40;
    let track = Rect::new(row.x + 64, row.y + row.h / 2 - 2, row.w - 64 - value_w - 8, 4);
    let hit = Rect::new(track.x - 8, row.y, track.w + 16, row.h);
    let layer = app.layer;
    if c.click(hit) {
        app.push_undo();
        app.panels.opacity_drag = true;
    }
    if app.panels.opacity_drag {
        if c.inp.down[0] {
            let v = ((c.inp.mx - track.x) * 255 + track.w / 2) / track.w.max(1);
            app.doc.layers[layer].opacity = v.clamp(0, 255) as u8;
        } else {
            app.panels.opacity_drag = false;
        }
    }
    let op = app.doc.layers[layer].opacity as i32;
    let kx = track.x + op * track.w / 255;
    c.cv.fill_round(track, 2, BTN_HOVER);
    c.cv.fill_round(Rect::new(track.x, track.y, kx - track.x, track.h), 2, ACCENT);
    let knob = Rect::new(kx - 7, row.y + row.h / 2 - 7, 14, 14);
    c.cv.fill_round(knob, 7, if c.hover(hit) || app.panels.opacity_drag { WHITE } else { TEXT });
    c.tip(hit, "Layer opacity");
    let pct = format!("{}%", (op * 100 + 127) / 255);
    let pw = c.cv.measure(&pct, FS_SMALL);
    c.cv.text_mid(row.right() - pw, row, &pct, FS_SMALL, TEXT);
}

fn frames_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let collapsed = app.panels.frames_collapsed;
    let (h, b, _) = panel_header(
        c,
        r,
        Icon::Play,
        "Frames",
        if collapsed { Icon::Plus } else { Icon::Minus },
        if collapsed { "Expand" } else { "Collapse" },
    );
    if h || b {
        app.panels.frames_collapsed = !collapsed;
    }
    if collapsed {
        return;
    }
    let n = app.doc.frames.len();
    let ctl = Rect::new(r.x + 8, r.y + HEAD + 8, r.w - 16, 30);
    let buttons = [
        (Icon::First, Cmd::FrameFirst, false, "First frame (Home)"),
        (
            if app.playing { Icon::Pause } else { Icon::Play },
            Cmd::PlayToggle,
            app.playing,
            if app.playing { "Pause (Enter)" } else { "Play (Enter)" },
        ),
        (Icon::Forward, Cmd::FrameNext, false, "Next frame (.)"),
        (Icon::Loop, Cmd::LoopToggle, app.looping, "Loop playback"),
    ];
    for (i, (icon, cmd, sel, tip)) in buttons.into_iter().enumerate() {
        let br = Rect::new(ctl.x + i as i32 * 42, ctl.y, 38, ctl.h);
        let enabled = cmd != Cmd::PlayToggle || n > 1;
        if icon_button(c, br, icon, sel, enabled, tip) {
            c.cmds.push(cmd);
        }
    }
    let dd = Rect::new(ctl.x + 4 * 42, ctl.y, ctl.right() - (ctl.x + 4 * 42), ctl.h);
    if dropdown(c, dd, &format!("{} ms", app.doc.frames[app.frame].duration), "Duration of this frame") {
        app.popup = Some(Popup { kind: PopupKind::Duration, x: dd.x, y: dd.bottom() + 2 });
    }

    // Thumbnail strip (plus an "add frame" tile), scrolled horizontally.
    let strip = Rect::new(r.x + 8, ctl.bottom() + 10, r.w - 16, 74);
    const TILE: i32 = 50;
    const PITCH: i32 = 56;
    let max_scroll = ((n as i32 + 1) * PITCH - 6 - strip.w).max(0);
    let wheel = c.take_wheel(strip);
    let mut scroll = app.panels.frame_scroll - (wheel * PITCH as f32) as i32;
    if wheel == 0.0 {
        // Keep the current frame in view (e.g. during playback).
        let fx = app.frame as i32 * PITCH;
        if fx < scroll {
            scroll = fx;
        } else if fx + TILE > scroll + strip.w {
            scroll = fx + TILE - strip.w;
        }
    }
    app.panels.frame_scroll = scroll.clamp(0, max_scroll);
    let reorder = track_reorder(app, c, true, |mx, _my, scroll| {
        ((mx - strip.x + scroll).div_euclid(PITCH)).clamp(0, n as i32 - 1) as usize
    });
    let old = c.cv.push_clip(strip);
    for i in 0..=n {
        let tile = Rect::new(strip.x + i as i32 * PITCH - app.panels.frame_scroll, strip.y + 2, TILE, TILE);
        let vis = tile.intersect(&strip);
        if vis.is_empty() {
            continue;
        }
        let hov = c.hover(vis);
        if i == n {
            c.cv.fill_round(tile, 5, if hov { BTN_HOVER } else { BTN });
            c.cv.icon_center(Icon::Plus, tile, 18, if hov { TEXT } else { DIM });
            c.tip(vis, "Add frame at end");
            if c.click(vis) {
                c.cmds.push(Cmd::FrameLast);
                c.cmds.push(Cmd::FrameNew);
            }
            continue;
        }
        let sel = i == app.frame;
        if sel {
            c.cv.fill_round(tile, 6, ACCENT);
            c.cv.fill_round(tile.inset(2), 4, BTN);
        } else {
            c.cv.fill_round(tile, 5, if hov { BTN_HOVER } else { BTN });
        }
        thumbnail(c, tile.inset(5), &app.doc, i, None);
        if let Some(ro) = reorder.filter(|ro| ro.active && ro.target == i && ro.from != i) {
            let x = if ro.target > ro.from { tile.right() + 2 } else { tile.x - 4 };
            c.cv.fill(Rect::new(x, tile.y, 3, TILE), ACCENT_HOVER);
        }
        let label = Rect::new(tile.x, tile.bottom() + 2, TILE, 18);
        if sel {
            c.cv.panel(label, 4, PANEL, ACCENT);
        }
        c.cv.text_center(label, &(i + 1).to_string(), FS_SMALL, if sel { TEXT } else { DIM });
        let hit = Rect::new(tile.x, tile.y, TILE, TILE + 20).intersect(&strip);
        c.tip(hit, &format!("Frame {} — {} ms", i + 1, app.doc.frames[i].duration));
        if c.click(hit) {
            c.cmds.push(Cmd::FrameSelect(i));
            if c.inp.double {
                c.cmds.push(Cmd::FrameDuration);
            } else {
                app.panels.reorder =
                    Some(Reorder { frames: true, from: i, target: i, start: (c.inp.mx, c.inp.my), active: false });
            }
        } else if c.rclick(hit) {
            c.cmds.push(Cmd::FrameSelect(i));
            app.popup = Some(Popup { kind: PopupKind::FrameCtx, x: c.inp.mx, y: c.inp.my });
        }
    }
    c.cv.pop_clip(old);
}

fn palette_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let collapsed = app.panels.palette_collapsed;
    let (h, b, btn) = panel_header(c, r, Icon::Palette, "Palette", Icon::Chevron, "Palette options");
    if b {
        app.popup = Some(Popup { kind: PopupKind::Palette, x: btn.right() - 200, y: btn.bottom() + 2 });
    }
    if h {
        app.panels.palette_collapsed = !collapsed;
    }
    if collapsed {
        return;
    }
    let s = swatch_size();
    let (x0, y0) = (r.x + 10, r.y + HEAD + 10);
    for i in 0..=app.palette.len() {
        let col = i as i32 % PAL_COLS;
        let row = i as i32 / PAL_COLS;
        let sr = Rect::new(x0 + col * (s + PAL_GAP), y0 + row * (s + PAL_GAP), s, s);
        if i == app.palette.len() {
            let hov = c.hover(sr);
            c.cv.fill_round(sr, 4, if hov { BTN_HOVER } else { BTN });
            c.cv.icon_center(Icon::Plus, sr, 14, if hov { TEXT } else { DIM });
            c.tip(sr, "Add primary colour to palette");
            if c.click(sr) {
                c.cmds.push(Cmd::PaletteAdd);
            }
            continue;
        }
        let colr = app.palette[i];
        let is_primary = colr == app.primary && i == app.palette_sel;
        if is_primary {
            c.cv.fill_round(sr.inset(-3), 5, WHITE);
            c.cv.fill_round(sr.inset(-1), 4, PANEL);
        } else if colr == app.secondary {
            c.cv.fill_round(sr.inset(-2), 4, FAINT);
        }
        swatch(c, sr, colr);
        c.tip(sr, &format!("{} — click: primary, right-click: secondary, double-click: edit", hex(colr)));
        if c.click(sr) {
            app.primary = colr;
            app.palette_sel = i;
            if c.inp.double {
                c.cmds.push(Cmd::PaletteEdit);
            }
        } else if c.rclick(sr) {
            app.secondary = colr;
        }
    }
}

// ------------------------------------------------------------------ canvas

fn canvas_view(app: &mut App, c: &mut Ctx, r: Rect) {
    c.cv.panel(r, 6, CANVAS_BG, BORDER);
    let view = r.inset(1);
    // The sprite works in physical pixels so each sprite pixel covers whole
    // screen pixels at any UI scale.
    let view_p = c.cv.sr(view);
    app.view = view_p;
    if app.fit_pending && view.w > 0 && view.h > 0 {
        app.zoom_fit();
        app.fit_pending = false;
    }

    let old = c.cv.push_clip(view.inset(1));
    draw_sprite(app, c, view_p);
    c.cv.pop_clip(old);

    // Input.
    let (mx, my) = (c.inp.pmx, c.inp.pmy);
    let p = app.screen_to_doc(mx, my);
    let over = c.hover(view);
    app.hover_px = (over && app.doc.bounds().contains(p.0, p.1)).then_some(p);
    let wheel = c.take_wheel(view);
    if wheel != 0.0 && app.drag.is_none() {
        let z = app.next_zoom(if wheel > 0.0 { 1 } else { -1 });
        app.zoom_at(z, mx, my);
    }
    match &app.drag {
        None => {
            if over && !c.inp.used {
                if let Some(b) = (0..3).find(|&b| c.inp.pressed[b]) {
                    c.inp.used = true;
                    app.canvas_press(b, p, (mx, my), &c.inp);
                }
            }
        }
        Some(d) => {
            if c.inp.down[d.button()] {
                app.canvas_drag(p, (mx, my), c.inp.shift);
            } else {
                app.canvas_release();
            }
        }
    }

    use crate::app::Drag;
    let style = match (&app.drag, app.tool) {
        (Some(Drag::Pan { .. }), _) => CursorStyle::ClosedHand,
        (_, Tool::Hand) => CursorStyle::OpenHand,
        _ if c.inp.space => CursorStyle::OpenHand,
        (_, Tool::Move) => CursorStyle::ResizeAll,
        _ => CursorStyle::Crosshair,
    };
    c.cursor_in(view, style, app.drag.is_some());
}

/// Draws the sprite in physical pixels (`view` is physical too).
fn draw_sprite(app: &App, c: &mut Ctx, view: Rect) {
    let z = app.zoom;
    let (ox, oy) = app.origin();
    let (w, h) = (app.doc.w as i32, app.doc.h as i32);
    // Screen position of a sprite-pixel edge (exact for every zoom level).
    let sx = |d: i32| ox + (d as f32 * z).floor() as i32;
    let sy = |d: i32| oy + (d as f32 * z).floor() as i32;
    let sprite = Rect::new(ox, oy, sx(w) - ox, sy(h) - oy);
    let vis = sprite.intersect(&view);
    if vis.is_empty() {
        return;
    }

    // Drop shadow under the sprite.
    c.cv.blend_fill_p(Rect::new(ox + 4, oy + 5, sprite.w, sprite.h), 0, 70);

    let comp = app.doc.composite(app.frame);
    let nf = app.doc.frames.len();
    let onion = (app.onion && nf > 1)
        .then(|| match app.frame {
            0 if app.looping => Some(nf - 1),
            0 => None,
            f => Some(f - 1),
        })
        .flatten()
        .map(|f| app.doc.composite(f));
    // Checker squares stay about 16 screen pixels at every zoom.
    let cell = ((16.0 / z).round() as i32).max(1);
    let pixel = |x: i32, y: i32| {
        let mut col = if !app.show_transparent {
            WHITE
        } else if ((x / cell) + (y / cell)) % 2 == 0 {
            CHECK_A
        } else {
            CHECK_B
        };
        let i = (y * w + x) as usize;
        if let Some(o) = &onion {
            let p = o.px[i];
            if p[3] > 0 {
                col = mix(col, rgba_to_u32(p), p[3] as u32 * 30 / 100);
            }
        }
        let p = comp.px[i];
        if p[3] > 0 {
            col = mix(col, rgba_to_u32(p), p[3] as u32);
        }
        col
    };

    if z >= 1.0 {
        // One block of zi×zi screen pixels per visible sprite pixel.
        let zi = z as i32;
        let x0 = (vis.x - ox) / zi;
        let x1 = ((vis.right() - ox + zi - 1) / zi).min(w);
        let y0 = (vis.y - oy) / zi;
        let y1 = ((vis.bottom() - oy + zi - 1) / zi).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                c.cv.fill_p(Rect::new(ox + x * zi, oy + y * zi, zi, zi), pixel(x, y));
            }
        }

        // Grid: faint pixel grid when zoomed in, stronger line every 8 pixels.
        if app.show_grid {
            let (top, height) = (oy + y0 * zi, (y1 - y0) * zi);
            let (left, width) = (ox + x0 * zi, (x1 - x0) * zi);
            for x in x0..=x1 {
                let a = if x % 8 == 0 {
                    60
                } else if zi >= 6 {
                    22
                } else {
                    0
                };
                if a > 0 {
                    c.cv.blend_fill_p(Rect::new(ox + x * zi, top, 1, height), 0x202838, a);
                }
            }
            for y in y0..=y1 {
                let a = if y % 8 == 0 {
                    60
                } else if zi >= 6 {
                    22
                } else {
                    0
                };
                if a > 0 {
                    c.cv.blend_fill_p(Rect::new(left, oy + y * zi, width, 1), 0x202838, a);
                }
            }
        }
    } else {
        // Zoomed out: each screen pixel shows the sprite pixel at its top-left
        // (nearest neighbour keeps pixel art crisp). No grid at this size.
        let step = (1.0 / z).round() as i32;
        for py in vis.y..vis.bottom() {
            let dy = ((py - oy) * step).min(h - 1);
            for px in vis.x..vis.right() {
                let dx = ((px - ox) * step).min(w - 1);
                c.cv.fill_p(Rect::new(px, py, 1, 1), pixel(dx, dy));
            }
        }
    }

    // Mirror axes.
    let accent_a = 200;
    if app.mirror_x {
        let ax = ox + (w as f32 * z / 2.0) as i32;
        for y in (sprite.y..sprite.bottom()).step_by(6) {
            c.cv.blend_fill_p(Rect::new(ax, y, 1, 3), ACCENT, accent_a);
        }
    }
    if app.mirror_y {
        let ay = oy + (h as f32 * z / 2.0) as i32;
        for x in (sprite.x..sprite.right()).step_by(6) {
            c.cv.blend_fill_p(Rect::new(x, ay, 3, 1), ACCENT, accent_a);
        }
    }

    // Brush preview: every pixel the tool would touch (at least one screen
    // pixel each, even when zoomed out).
    if let (Some(p), None) = (app.hover_px, &app.drag) {
        if matches!(app.tool, Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rectangle | Tool::Ellipse | Tool::Fill) {
            let paint = app.tool != Tool::Eraser && app.primary[3] > 0;
            for (px, py) in app.footprint(p) {
                if !app.doc.bounds().contains(px, py) {
                    continue;
                }
                let pr = Rect::new(sx(px), sy(py), (sx(px + 1) - sx(px)).max(1), (sy(py + 1) - sy(py)).max(1));
                if paint {
                    c.cv.blend_fill_p(pr, rgba_to_u32(app.primary), 170);
                } else {
                    c.cv.blend_fill_p(pr, 0x101318, 70);
                }
                if z >= 4.0 && app.brush == 1 {
                    c.cv.stroke_p(pr, 0x101318, 1);
                }
            }
        }
    }

    // Marching-ants selection.
    if let Some(s) = app.selection {
        let r = Rect::new(sx(s.x), sy(s.y), (sx(s.x + s.w) - sx(s.x)).max(1), (sy(s.y + s.h) - sy(s.y)).max(1));
        let phase = (c.time * 16.0) as i32;
        let ant = |i: i32| if ((i + phase) / 4) % 2 == 0 { 0x000000 } else { WHITE };
        for i in 0..r.w {
            c.cv.fill_p(Rect::new(r.x + i, r.y, 1, 1), ant(i));
            c.cv.fill_p(Rect::new(r.right() - 1 - i, r.bottom() - 1, 1, 1), ant(i));
        }
        for j in 0..r.h {
            c.cv.fill_p(Rect::new(r.right() - 1, r.y + j, 1, 1), ant(j));
            c.cv.fill_p(Rect::new(r.x, r.bottom() - 1 - j, 1, 1), ant(j));
        }
    }
}

// ------------------------------------------------------------------ status

fn status_bar(app: &mut App, c: &mut Ctx, r: Rect) {
    c.cv.fill(r, BG);
    c.cv.fill(Rect::new(r.x, r.y, r.w, 1), BORDER);
    let sep = |c: &mut Ctx, x: i32| c.cv.fill(Rect::new(x, r.y + 8, 1, r.h - 14), FAINT);

    let mut parts = vec![format!("{} × {}", app.doc.w, app.doc.h), zoom_label(app.zoom)];
    if let Some((x, y)) = app.hover_px {
        parts.push(format!("{x}, {y}"));
    }
    if let Some(s) = app.selection {
        parts.push(format!("Selection {} × {}", s.w, s.h));
    }
    let mut x = r.x + 14;
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            sep(c, x);
            x += 13;
        }
        x += c.cv.text_mid(x, r, p, FS, TEXT) + 12;
    }
    if app.status_age < 6.0 {
        sep(c, x);
        x += 13;
        let msg = app.status.clone();
        c.cv.text_mid(x, r, &msg, FS, DIM);
    }

    let right = [
        format!("Frame: {} / {}", app.frame + 1, app.doc.frames.len()),
        format!("{} ms", app.doc.frames[app.frame].duration),
    ];
    let widths: Vec<i32> = right.iter().map(|s| c.cv.measure(s, FS)).collect();
    let mut x = r.right() - 14 - widths.iter().sum::<i32>() - 25 * (right.len() as i32 - 1);
    for (i, s) in right.iter().enumerate() {
        if i > 0 {
            sep(c, x - 13);
        }
        c.cv.text_mid(x, r, s, FS, TEXT);
        x += widths[i] + 25;
    }
}

// ------------------------------------------------------------------ dialogs

const SHORTCUTS: [(&str, &str); 35] = [
    ("New sprite", "Ctrl+N"),
    ("Open", "Ctrl+O"),
    ("Save / Save as", "Ctrl+S / Ctrl+Shift+S"),
    ("Export PNG", "Ctrl+Shift+E"),
    ("Undo / Redo", "Ctrl+Z / Ctrl+Y"),
    ("Cut / Copy / Paste", "Ctrl+X / C / V"),
    ("Select all / Deselect", "Ctrl+A / Ctrl+D"),
    ("Delete selection", "Del"),
    ("Nudge selection", "Arrow keys"),
    ("Drop floating pixels", "Enter"),
    ("Cancel / Deselect", "Esc"),
    ("Quit", "Ctrl+Q"),
    ("Select / Pencil / Eraser", "M / B / E"),
    ("Fill / Eyedropper", "G / I"),
    ("Line / Rectangle / Ellipse", "L / U / O"),
    ("Brush size", "[ / ]"),
    ("Move / Hand", "V / H"),
    ("Swap colours", "X"),
    ("Pick colour while drawing", "Alt+click"),
    ("Straight line", "Shift+click"),
    ("Square / circle", "Shift+drag"),
    ("Pan", "Space+drag, middle drag"),
    ("Zoom", "+ / −, mouse wheel"),
    ("Fit / Actual size", "Ctrl+0 / Ctrl+1"),
    ("Grid / Onion skin", "Ctrl+G / F3"),
    ("New layer", "Ctrl+Shift+N"),
    ("Duplicate / Merge down", "Ctrl+J / Ctrl+E"),
    ("Rename layer", "F2"),
    ("Layer up / down", "Ctrl+] / Ctrl+["),
    ("New / Duplicate frame", "Alt+N / Alt+D"),
    ("Delete frame", "Alt+Del"),
    ("Previous / Next frame", ", / ."),
    ("First / Last frame", "Home / End"),
    ("Play / Pause", "Enter"),
    ("Help", "F1"),
];

const PICK: i32 = 200;

/// Saturation/value square, hue and alpha bars, and new/original swatches.
/// Dragging updates `hex_field`; typing a valid hex updates the controls.
fn picker_widget(c: &mut Ctx, pk: &mut Picker, hex_field: &mut String, fresh: &mut bool, area: Rect) {
    use crate::color::hsv_to_rgb;
    let sv = Rect::new(area.x, area.y, PICK, PICK);
    let hue = Rect::new(sv.right() + 14, area.y, 18, PICK);
    let alpha = Rect::new(hue.right() + 12, area.y, 18, PICK);
    let frac = |v: i32, len: i32| (v as f32 / (len - 1) as f32).clamp(0.0, 1.0);

    if pk.drag == 0 {
        if let Some(col) = crate::app::parse_hex(hex_field) {
            pk.set(col);
        }
    }
    for (i, r) in [sv, hue, alpha].into_iter().enumerate() {
        if c.click(r.inset(-4)) {
            pk.drag = i as u8 + 1;
        }
    }
    if pk.drag > 0 {
        if c.inp.down[0] {
            let (mx, my) = (c.inp.mx, c.inp.my);
            match pk.drag {
                1 => {
                    pk.s = frac(mx - sv.x, PICK);
                    pk.v = 1.0 - frac(my - sv.y, PICK);
                }
                2 => pk.h = frac(my - hue.y, PICK) * 359.9,
                _ => pk.a = ((1.0 - frac(my - alpha.y, PICK)) * 255.0).round() as u8,
            }
            *hex_field = hex(pk.rgba());
            *fresh = true;
        } else {
            pk.drag = 0;
        }
    }

    for j in 0..PICK {
        let v = 1.0 - frac(j, PICK);
        for i in 0..PICK {
            let col = hsv_to_rgb(pk.h, frac(i, PICK), v, 255);
            c.cv.fill(Rect::new(sv.x + i, sv.y + j, 1, 1), rgba_to_u32(col));
        }
        let hc = hsv_to_rgb(frac(j, PICK) * 359.9, 1.0, 1.0, 255);
        c.cv.fill(Rect::new(hue.x, hue.y + j, hue.w, 1), rgba_to_u32(hc));
    }
    let old = c.cv.push_clip(alpha);
    checker(c, alpha, 5);
    c.cv.pop_clip(old);
    let rgb = rgba_to_u32(pk.rgba());
    for j in 0..PICK {
        let a = ((1.0 - frac(j, PICK)) * 255.0) as u32;
        c.cv.blend_fill(Rect::new(alpha.x, alpha.y + j, alpha.w, 1), rgb, a);
    }
    for r in [sv, hue, alpha] {
        c.cv.stroke(r.inset(-1), BORDER);
    }

    // Markers.
    let px = sv.x + (pk.s * (PICK - 1) as f32).round() as i32;
    let py = sv.y + ((1.0 - pk.v) * (PICK - 1) as f32).round() as i32;
    c.cv.stroke(Rect::new(px - 6, py - 6, 13, 13), 0x000000);
    c.cv.stroke(Rect::new(px - 5, py - 5, 11, 11), WHITE);
    let bar_marker = |c: &mut Ctx, bar: Rect, t: f32| {
        let y = bar.y + (t * (PICK - 1) as f32).round() as i32;
        c.cv.stroke(Rect::new(bar.x - 4, y - 3, bar.w + 8, 7), 0x000000);
        c.cv.stroke(Rect::new(bar.x - 3, y - 2, bar.w + 6, 5), WHITE);
    };
    bar_marker(c, hue, pk.h / 359.9);
    bar_marker(c, alpha, 1.0 - pk.a as f32 / 255.0);

    // New / original swatches.
    let sx = alpha.right() + 20;
    let sw = (area.right() - sx).max(40);
    c.cv.text(sx, area.y + 12, "New", FS_SMALL, DIM);
    let new_r = Rect::new(sx, area.y + 20, sw, 60);
    c.cv.fill(new_r.inset(-1), BORDER);
    swatch(c, new_r, pk.rgba());
    let old_r = Rect::new(sx, new_r.bottom(), sw, 60);
    c.cv.fill(Rect::new(old_r.x - 1, old_r.y, old_r.w + 2, old_r.h + 1), BORDER);
    swatch(c, old_r, pk.original);
    c.cv.text(sx, old_r.bottom() + 16, "Original", FS_SMALL, DIM);
    c.tip(old_r, "Click to go back to the original colour");
    if c.click(old_r) {
        *hex_field = hex(pk.original);
        *fresh = true;
    }
}

fn modal_dialog(app: &mut App, c: &mut Ctx) {
    c.active = true;
    let full = c.cv.bounds();
    c.cv.blend_fill(full, 0x000000, 130);
    let name = app.name.clone();
    let recovery_name = if matches!(app.modal, Some(ref m) if m.kind == ModalKind::Recover) {
        app.recovery_name()
    } else {
        String::new()
    };
    let primary = app.primary;
    let Some(m) = app.modal.as_mut() else { return };

    let (title, labels, buttons): (&str, Vec<&str>, Vec<&str>) = match &m.kind {
        ModalKind::NewSprite => ("New Sprite", vec!["Width (px)", "Height (px)"], vec!["Create", "Cancel"]),
        ModalKind::CanvasSize => ("Canvas Size", vec!["Width (px)", "Height (px)"], vec!["Resize", "Cancel"]),
        ModalKind::Rename => ("Rename Layer", vec!["Name"], vec!["Rename", "Cancel"]),
        ModalKind::Duration => ("Frame Duration", vec!["Duration (ms)"], vec!["Apply", "Cancel"]),
        ModalKind::EditColor(_) => ("Edit Colour", vec!["Hex (#RRGGBB or #RRGGBBAA)"], vec!["Apply", "Cancel"]),
        ModalKind::GifScale => ("Export Animated GIF", vec!["Scale (1–16×)"], vec!["Export…", "Cancel"]),
        ModalKind::Confirm(_) => ("Unsaved Changes", vec![], vec!["Save", "Don't Save", "Cancel"]),
        ModalKind::Recover => ("Recover Unsaved Work", vec![], vec!["Recover", "Discard"]),
        ModalKind::Shortcuts => ("Keyboard Shortcuts", vec![], vec!["Close"]),
        ModalKind::About => ("About Sprixel", vec![], vec!["Close"]),
    };
    let body_lines: Vec<String> = match &m.kind {
        ModalKind::Confirm(_) => vec![format!("Save changes to “{name}” before continuing?")],
        ModalKind::Recover => vec![
            format!("Sprixel closed with unsaved changes to “{recovery_name}”."),
            "Recover them now? Discarding deletes the recovery copy.".into(),
        ],
        ModalKind::CanvasSize => vec!["The artwork stays centred.".into()],
        ModalKind::About => vec![
            format!("Sprixel {}", env!("CARGO_PKG_VERSION")),
            "A pixel-art and animation editor written in Rust.".into(),
            "Saves .sprixel projects; exports PNG, sprite sheets and GIF.".into(),
        ],
        _ => vec![],
    };

    let width = match m.kind {
        ModalKind::Shortcuts => 780,
        ModalKind::EditColor(_) => 460,
        _ => 420,
    };
    let presets = m.kind == ModalKind::NewSprite;
    let preview = matches!(m.kind, ModalKind::EditColor(_)) && m.picker.is_none();
    let mut height = 56 + body_lines.len() as i32 * 22 + labels.len() as i32 * 62 + 64;
    if m.picker.is_some() {
        height += PICK + 16;
    }
    if !body_lines.is_empty() {
        height += 8;
    }
    if presets {
        height += 40;
    }
    if m.error.is_some() {
        height += 22;
    }
    if m.kind == ModalKind::Shortcuts {
        height += SHORTCUTS.len().div_ceil(2) as i32 * 22 + 8;
    }
    let r = Rect::new((full.w - width) / 2, ((full.h - height) / 2).max(8), width, height);
    c.cv.blend_fill(Rect::new(r.x + 4, r.y + 6, r.w, r.h), 0, 100);
    c.cv.panel(r, 8, PANEL, BORDER);
    c.cv.text(r.x + 20, r.y + 34, title, 16, TEXT);
    let mut y = r.y + 52;

    for line in &body_lines {
        c.cv.text(r.x + 20, y + 14, line, FS, DIM);
        y += 22;
    }
    if !body_lines.is_empty() {
        y += 8;
    }

    if let Some(pk) = m.picker.as_mut() {
        picker_widget(c, pk, &mut m.fields[0], &mut m.fresh, Rect::new(r.x + 20, y, r.w - 40, PICK));
        y += PICK + 16;
    }

    if m.kind == ModalKind::Shortcuts {
        let half = SHORTCUTS.len().div_ceil(2);
        for (i, (what, keys)) in SHORTCUTS.iter().enumerate() {
            let col = (i / half) as i32;
            let row = (i % half) as i32;
            let x = r.x + 24 + col * 380;
            let yy = y + row * 22 + 14;
            c.cv.text(x, yy, what, FS_SMALL + 1, DIM);
            c.cv.text(x + 190, yy, keys, FS_SMALL + 1, TEXT);
        }
        y += half as i32 * 22 + 8;
    }

    for (i, label) in labels.iter().enumerate() {
        c.cv.text(r.x + 20, y + 12, label, FS_SMALL, DIM);
        let field_w = if preview { r.w - 40 - 44 } else { r.w - 40 };
        let fr = Rect::new(r.x + 20, y + 20, field_w, 34);
        let focused = m.focus == i;
        c.cv.panel(fr, 5, FIELD, if focused { ACCENT } else { BORDER });
        let text = m.fields[i].clone();
        let old = c.cv.push_clip(fr.inset(2));
        if focused && m.fresh && !text.is_empty() {
            let sw = c.cv.measure(&text, FS);
            c.cv.fill_round(Rect::new(fr.x + 8, fr.y + 7, sw + 4, fr.h - 14), 3, 0x2f5594);
        }
        let tw = c.cv.text_mid(fr.x + 10, fr, &text, FS, TEXT);
        if focused && !m.fresh && (c.time * 2.0) as i64 % 2 == 0 {
            c.cv.fill(Rect::new(fr.x + 11 + tw, fr.y + 8, 1, fr.h - 16), TEXT);
        }
        c.cv.pop_clip(old);
        c.cursor_in(fr, CursorStyle::Ibeam, false);
        if c.click(fr) {
            m.focus = i;
            m.fresh = false;
        }
        if preview {
            let sw = Rect::new(fr.right() + 10, fr.y, 34, 34);
            let col = crate::app::parse_hex(&m.fields[0]).unwrap_or(primary);
            c.cv.fill_round(sw.inset(-1), 5, BORDER);
            swatch(c, sw, col);
        }
        y += 62;
    }

    let mut preset_pick = None;
    if presets {
        let mut x = r.x + 20;
        for s in [16, 32, 64, 128, 256] {
            let label = format!("{s}×{s}");
            let br = Rect::new(x, y, 66, 28);
            if text_button(c, br, &label, false) {
                preset_pick = Some(s);
            }
            x += 72;
        }
        y += 40;
    }
    if let Some(s) = preset_pick {
        m.fields = vec![s.to_string(), s.to_string()];
        m.fresh = true;
    }

    if let Some(e) = &m.error {
        c.cv.text(r.x + 20, y + 14, e, FS_SMALL + 1, DANGER);
    }

    // Buttons, right-aligned; the first one is the default action.
    let mut choice = None;
    let mut x = r.right() - 20;
    let by = r.bottom() - 50;
    for (i, label) in buttons.iter().enumerate().rev() {
        let bw = c.cv.measure(label, FS) + 32;
        x -= bw;
        if text_button(c, Rect::new(x, by, bw, 32), label, i == 0) {
            choice = Some(i);
        }
        x -= 8;
    }
    let cancel_index = buttons.len() - 1;
    let closes_only = matches!(m.kind, ModalKind::Shortcuts | ModalKind::About);
    if let Some(i) = choice {
        let cancels = i == cancel_index && buttons.len() > 1 && m.kind != ModalKind::Recover;
        if closes_only || cancels {
            app.modal = None;
        } else {
            app.modal_accept(i);
        }
    }
    // Swallow clicks outside the dialog.
    c.inp.used = true;
}
