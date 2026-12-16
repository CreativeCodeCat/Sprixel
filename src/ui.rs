//! Immediate-mode UI: lays out and draws every frame, and turns mouse input
//! into commands (queued in `Ctx::cmds`) or direct state changes.

use crate::animation::DURATIONS;
use crate::app::{App, Cmd, ModalKind, Popup, PopupKind, Reorder};
use crate::canvas::{canvas_view, zoom_label, ZOOM_LEVELS};
use crate::core::{rgba_to_u32, Rect, Rgba};
use crate::doc::Sprite;
use crate::icons::Icon;
use crate::palette::{hex, Picker};
use crate::platform::{CursorStyle, Input, Key};
use crate::renderer::Canvas;
use crate::tools::Tool;

// ------------------------------------------------------------------ theme

/// Interface colours (0xRRGGBB). Custom themes override any of these by key
/// (see `Theme::set` and the README).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub background: u32,
    pub panel: u32,
    pub popup: u32,
    pub button: u32,
    pub button_hover: u32,
    pub border: u32,
    pub accent: u32,
    pub accent_hover: u32,
    /// Text and icons on accent-coloured backgrounds.
    pub on_accent: u32,
    pub text: u32,
    pub dim: u32,
    pub faint: u32,
    /// Strongest emphasis, such as the ring round the selected swatch.
    pub strong: u32,
    pub danger: u32,
    /// Area around the sprite.
    pub canvas: u32,
    pub field: u32,
    /// Highlight behind selected text in fields.
    pub selection: u32,
    /// Menu names in the top bar.
    pub menu_text: u32,
    /// The two squares of the transparency checkerboard.
    pub checker_light: u32,
    pub checker_dark: u32,
}

impl Theme {
    pub const DARK: Theme = Theme {
        background: 0x1b1e25,
        panel: 0x232833,
        popup: 0x2a303b,
        button: 0x2c323e,
        button_hover: 0x38404e,
        border: 0x343b48,
        accent: 0x3b7be0,
        accent_hover: 0x4c8bf0,
        on_accent: 0xffffff,
        text: 0xe6e9ef,
        dim: 0x9aa3b2,
        faint: 0x5d6575,
        strong: 0xffffff,
        danger: 0xff7a7a,
        canvas: 0x14171c,
        field: 0x1a1e26,
        selection: 0x2f5594,
        menu_text: 0x9aa6b5,
        checker_light: 0xf4f5f7,
        checker_dark: 0xdfe2e7,
    };

    pub const LIGHT: Theme = Theme {
        background: 0xe4e7ec,
        panel: 0xf6f7f9,
        popup: 0xffffff,
        button: 0xe3e6eb,
        button_hover: 0xd3d8e0,
        border: 0xc6ccd6,
        accent: 0x2f6fde,
        accent_hover: 0x4180ee,
        on_accent: 0xffffff,
        text: 0x1c212b,
        dim: 0x56606f,
        faint: 0xa1a8b4,
        strong: 0x10131a,
        danger: 0xc93434,
        canvas: 0xcfd4dc,
        field: 0xffffff,
        selection: 0xb8cff5,
        menu_text: 0x4b5463,
        checker_light: 0xf4f5f7,
        checker_dark: 0xdfe2e7,
    };

    /// Sets the colour named `key`; returns false for an unknown key.
    pub fn set(&mut self, key: &str, color: u32) -> bool {
        let slot = match key {
            "background" => &mut self.background,
            "panel" => &mut self.panel,
            "popup" => &mut self.popup,
            "button" => &mut self.button,
            "button_hover" => &mut self.button_hover,
            "border" => &mut self.border,
            "accent" => &mut self.accent,
            "accent_hover" => &mut self.accent_hover,
            "on_accent" => &mut self.on_accent,
            "text" => &mut self.text,
            "dim" => &mut self.dim,
            "faint" => &mut self.faint,
            "strong" => &mut self.strong,
            "danger" => &mut self.danger,
            "canvas" => &mut self.canvas,
            "field" => &mut self.field,
            "selection" => &mut self.selection,
            "menu_text" => &mut self.menu_text,
            "checker_light" => &mut self.checker_light,
            "checker_dark" => &mut self.checker_dark,
            _ => return false,
        };
        *slot = color;
        true
    }
}

/// Pure white, for marks drawn over artwork (selection ants, picker markers).
pub(crate) const WHITE: u32 = 0xffffff;

const FS: u16 = 14;
const FS_SMALL: u16 = 12;
const FS_TITLE: u16 = 15;
const HEAD: i32 = 36;
const MENUS: [&str; 8] = ["File", "Edit", "Sprite", "Layer", "Frame", "View", "Window", "Help"];

pub struct Ctx {
    pub cv: Canvas,
    pub inp: Input,
    pub cursor: CursorStyle,
    /// Colours for this frame (from the app's current theme).
    pub th: Theme,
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
            th: Theme::DARK,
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

    pub(crate) fn hover(&self, r: Rect) -> bool {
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
    pub(crate) fn cursor_in(&mut self, r: Rect, style: CursorStyle, force: bool) {
        let (hx, hy) = self.hot.get(style);
        if force || (self.active && self.cv.sr(r).contains(self.inp.raw_mx + hx, self.inp.raw_my + hy)) {
            self.cursor = style;
        }
    }

    pub(crate) fn take_wheel(&mut self, r: Rect) -> f32 {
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
    let th = c.th;
    let hov = enabled && c.hover(r);
    let bg = match (selected, hov) {
        (true, true) => th.accent_hover,
        (true, false) => th.accent,
        (false, true) => th.button_hover,
        _ => th.button,
    };
    c.cv.fill_round(r, 5, bg);
    let fg = if !enabled {
        th.faint
    } else if selected {
        th.on_accent
    } else {
        th.text
    };
    c.cv.icon_center(icon, r, 18, fg);
    if !tip.is_empty() {
        c.tip(r, tip);
    }
    enabled && c.click(r)
}

/// Borderless button used inside toolbar groups and panel headers.
fn flat_button(c: &mut Ctx, r: Rect, icon: Icon, size: u16, enabled: bool, tip: &str) -> bool {
    let th = c.th;
    if enabled && c.hover(r) {
        c.cv.fill_round(r, 5, th.button_hover);
    }
    c.cv.icon_center(icon, r, size, if enabled { th.text } else { th.faint });
    if !tip.is_empty() {
        c.tip(r, tip);
    }
    enabled && c.click(r)
}

/// Checkbox with a label; returns (clicked, total width).
fn checkbox(c: &mut Ctx, x: i32, row: Rect, label: &str, checked: bool) -> (bool, i32) {
    let th = c.th;
    let b = Rect::new(x, row.y + (row.h - 18) / 2, 18, 18);
    let tw = c.cv.measure(label, FS);
    let hit = Rect::new(x - 2, row.y, 18 + 8 + tw + 4, row.h);
    let hov = c.hover(hit);
    if checked {
        c.cv.fill_round(b, 4, if hov { th.accent_hover } else { th.accent });
        c.cv.icon_center(Icon::Check, b, 14, th.on_accent);
    } else {
        c.cv.panel(b, 4, if hov { th.button_hover } else { th.button }, th.faint);
    }
    c.cv.text_mid(x + 26, row, label, FS, th.text);
    (c.click(hit), 18 + 8 + tw)
}

fn dropdown(c: &mut Ctx, r: Rect, label: &str, tip: &str) -> bool {
    let th = c.th;
    let hov = c.hover(r);
    c.cv.panel(r, 5, if hov { th.button_hover } else { th.button }, th.border);
    c.cv.text_mid(r.x + 12, r, label, FS, th.text);
    c.cv.icon(Icon::Chevron, r.right() - 24, r.y + (r.h - 16) / 2, 16, th.text);
    if !tip.is_empty() {
        c.tip(r, tip);
    }
    c.click(r)
}

fn text_button(c: &mut Ctx, r: Rect, label: &str, primary: bool) -> bool {
    let th = c.th;
    let hov = c.hover(r);
    let bg = match (primary, hov) {
        (true, true) => th.accent_hover,
        (true, false) => th.accent,
        (false, true) => th.button_hover,
        _ => th.button,
    };
    c.cv.fill_round(r, 5, bg);
    c.cv.text_center(r, label, FS, if primary { th.on_accent } else { th.text });
    c.click(r)
}

fn checker(c: &mut Ctx, r: Rect, cell: i32) {
    let th = c.th;
    c.cv.fill(r, th.checker_light);
    let mut y = 0;
    while y < r.h {
        let mut x = if (y / cell) % 2 == 0 { cell } else { 0 };
        while x < r.w {
            c.cv.fill(Rect::new(r.x + x, r.y + y, cell.min(r.w - x), cell.min(r.h - y)), th.checker_dark);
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
    let fit_w = ((doc.w as f32 * s) as i32).max(1);
    let fit_h = ((doc.h as f32 * s) as i32).max(1);
    let t = Rect::new(r.x + (r.w - fit_w) / 2, r.y + (r.h - fit_h) / 2, fit_w, fit_h);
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

/// Panel sizes and collapsed states. The current one is remembered between
/// sessions; named copies can be saved and restored from the Window menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkspaceLayout {
    /// Width of the right-hand panel column.
    pub right_w: i32,
    /// Height of the Frames panel; its thumbnails scale with it.
    pub frames_h: i32,
    /// Height of the Palette panel; 0 fits all of its colours.
    pub palette_h: i32,
    pub layers_collapsed: bool,
    pub frames_collapsed: bool,
    pub palette_collapsed: bool,
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        Self {
            right_w: RIGHT_W,
            frames_h: FRAMES_H,
            palette_h: 0,
            layers_collapsed: false,
            frames_collapsed: false,
            palette_collapsed: false,
        }
    }
}

impl WorkspaceLayout {
    /// `272,166,0,010`: the three sizes, then one digit per collapsed panel
    /// (layers, frames, palette).
    pub fn to_text(self) -> String {
        let flag = |b: bool| if b { '1' } else { '0' };
        format!(
            "{},{},{},{}{}{}",
            self.right_w,
            self.frames_h,
            self.palette_h,
            flag(self.layers_collapsed),
            flag(self.frames_collapsed),
            flag(self.palette_collapsed)
        )
    }

    pub fn parse(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.trim().split(',').collect();
        let [w, f, p, flags] = parts[..] else { return None };
        let flags: Vec<bool> = flags.chars().map(|c| c == '1').collect();
        let [layers, frames, palette] = flags[..] else { return None };
        Some(Self {
            right_w: w.parse().ok()?,
            frames_h: f.parse().ok()?,
            palette_h: p.parse().ok()?,
            layers_collapsed: layers,
            frames_collapsed: frames,
            palette_collapsed: palette,
        })
    }
}

/// A panel divider being dragged: which one (0 canvas|panels, 1 layers|frames,
/// 2 frames|palette), the pointer coordinate it started at, and the sizes then.
#[derive(Clone, Copy, Debug)]
pub struct SplitDrag {
    pub which: u8,
    pub start: i32,
    pub right_w: i32,
    pub frames_h: i32,
    pub palette_h: i32,
}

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
    /// Document tabs, above the canvas.
    tabs: Rect,
    /// Dividers that can be dragged: canvas|panels, layers|frames, frames|palette.
    split_v: Rect,
    split_a: Option<Rect>,
    split_b: Option<Rect>,
}

const PAL_COLS: i32 = 7;
const PAL_GAP: i32 = 5;
const RIGHT_W: i32 = 272;
const RIGHT_MIN: i32 = 220;
const RIGHT_MAX: i32 = 560;
/// Frames panel chrome: header, padding, controls row and the frame labels.
const FRAMES_H: i32 = 166;
const FRAMES_MIN: i32 = 144;
const FRAMES_MAX: i32 = 256;
const LAYERS_MIN: i32 = HEAD + 70 + 40;
const TAB_H: i32 = 32;
/// Canvas space kept free when the panel column is widened.
const CANVAS_MIN: i32 = 240;

fn swatch_size(panel_w: i32) -> i32 {
    (panel_w - 20 - (PAL_COLS - 1) * PAL_GAP) / PAL_COLS
}

impl Layout {
    fn new(app: &App, w: i32, h: i32) -> Self {
        let lay = app.panels.layout;
        let menubar = Rect::new(0, 0, w, 48);
        let toolbar = Rect::new(8, menubar.bottom() + 8, w - 16, 44);
        let options = Rect::new(8, toolbar.bottom() + 6, w - 16, 34);
        let status = Rect::new(0, h - 28, w, 28);
        let top = options.bottom() + 8;
        let bottom = status.y - 8;
        let tools = Rect::new(8, top, 52, bottom - top);
        let max_right = (w - tools.right() - 24 - CANVAS_MIN).clamp(RIGHT_MIN, RIGHT_MAX);
        let right_w = lay.right_w.clamp(RIGHT_MIN, max_right);
        let right_x = w - 8 - right_w;
        let view = Rect::new(tools.right() + 8, top, right_x - 8 - (tools.right() + 8), bottom - top);

        // Palette: fits its colours unless the user set a height; frames: as set.
        let s = swatch_size(right_w);
        let rows = (app.palette.len() as i32 + 1 + PAL_COLS - 1) / PAL_COLS;
        let pal_fit = HEAD + 10 + rows * (s + PAL_GAP) + 6;
        let pal_min = (HEAD + 10 + s + PAL_GAP + 6).min(pal_fit);
        let mut pal_h = match (lay.palette_collapsed, lay.palette_h) {
            (true, _) => HEAD,
            (false, 0) => pal_fit,
            (false, set) => set.clamp(pal_min, pal_fit),
        };
        let mut fr_h = if lay.frames_collapsed { HEAD } else { lay.frames_h.clamp(FRAMES_MIN, FRAMES_MAX) };
        let lay_min = if lay.layers_collapsed { HEAD } else { LAYERS_MIN };
        // Not enough room: shrink the palette first, then the frames panel.
        let avail = bottom - top - 16;
        let mut over = lay_min + fr_h + pal_h - avail;
        if over > 0 && !lay.palette_collapsed {
            let cut = over.min(pal_h - pal_min);
            pal_h -= cut;
            over -= cut;
        }
        if over > 0 && !lay.frames_collapsed {
            fr_h -= over.min(fr_h - FRAMES_MIN);
        }
        let lay_h = if lay.layers_collapsed { HEAD } else { (avail - fr_h - pal_h).max(lay_min) };
        let layers = Rect::new(right_x, top, right_w, lay_h);
        let frames = Rect::new(right_x, layers.bottom() + 8, right_w, fr_h);
        let palette = Rect::new(right_x, frames.bottom() + 8, right_w, pal_h);
        let split_v = Rect::new(view.right(), top, 8, bottom - top);
        let tabs = Rect::new(view.x, top, view.w, TAB_H);
        let view = Rect::new(view.x, top + TAB_H + 4, view.w, view.h - TAB_H - 4);
        let split_a =
            (!lay.layers_collapsed && !lay.frames_collapsed).then(|| Rect::new(right_x, layers.bottom(), right_w, 8));
        let split_b =
            (!lay.frames_collapsed && !lay.palette_collapsed).then(|| Rect::new(right_x, frames.bottom(), right_w, 8));
        Self {
            menubar,
            toolbar,
            options,
            tools,
            view,
            layers,
            frames,
            palette,
            status,
            tabs,
            split_v,
            split_a,
            split_b,
        }
    }
}

/// One tab per open document: click to switch, × or middle-click to close.
fn tab_bar(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    let titles = app.tab_titles();
    let widths: Vec<i32> = titles.iter().map(|(n, _, _)| (c.cv.measure(n, FS) + 50).clamp(96, 240)).collect();
    let plus_w = 32;
    let total: i32 = widths.iter().map(|w| w + 4).sum::<i32>() + plus_w;
    let max_scroll = (total - r.w).max(0);
    let wheel = c.take_wheel(r);
    let mut scroll = app.panels.tab_scroll - (wheel * 60.0) as i32;
    if wheel == 0.0 {
        // Keep the active tab in view.
        let start: i32 = widths[..app.active_tab].iter().map(|w| w + 4).sum();
        let end = start + widths[app.active_tab];
        if start < scroll {
            scroll = start;
        } else if end > scroll + r.w - plus_w {
            scroll = end - r.w + plus_w;
        }
    }
    app.panels.tab_scroll = scroll.clamp(0, max_scroll);

    let old = c.cv.push_clip(r);
    let mut x = r.x - app.panels.tab_scroll;
    for (i, ((name, dirty, file), w)) in titles.iter().zip(&widths).enumerate() {
        let tr = Rect::new(x, r.y, *w, r.h);
        let vis = tr.intersect(&r);
        x += w + 4;
        if vis.is_empty() {
            continue;
        }
        let active = i == app.active_tab;
        let hov = c.hover(vis);
        let bg = if active {
            th.panel
        } else if hov {
            th.button_hover
        } else {
            th.button
        };
        // Rounded at the top only: the bottom corners fall outside the clip.
        let tab_clip = c.cv.push_clip(Rect::new(tr.x, tr.y, tr.w, tr.h).intersect(&r));
        c.cv.panel(Rect::new(tr.x, tr.y, tr.w, tr.h + 8), 6, bg, if active { th.border } else { bg });
        if active {
            c.cv.fill(Rect::new(tr.x + 6, tr.y, tr.w - 12, 2), th.accent);
        }
        let close = Rect::new(tr.right() - 28, tr.y + (tr.h - 20) / 2, 20, 20);
        let name_clip = c.cv.push_clip(Rect::new(tr.x, tr.y, close.x - 4 - tr.x, tr.h));
        c.cv.text_mid(tr.x + 12, tr, name, FS, if active { th.text } else { th.dim });
        c.cv.pop_clip(name_clip);
        let over_close = c.hover(close.intersect(&r));
        if *dirty && !hov {
            c.cv.fill_round(Rect::new(close.x + 6, close.y + 6, 8, 8), 4, if active { th.text } else { th.dim });
        } else if hov || active {
            if over_close {
                c.cv.fill_round(close, 4, th.button_hover);
            }
            c.cv.icon_center(Icon::Close, close, 12, if over_close { th.text } else { th.dim });
        }
        c.cv.pop_clip(tab_clip);

        let tip = file.as_ref().map(|f| f.display().to_string()).unwrap_or_else(|| "Not saved yet".into());
        c.tip(vis, &if *dirty { format!("{tip} — unsaved changes") } else { tip });
        if (hov || active) && c.click(close.intersect(&r)) || c.press(vis, 2) {
            c.cmds.push(Cmd::CloseTabAt(i));
        } else if c.click(vis) {
            c.cmds.push(Cmd::SwitchTab(i));
        }
    }
    let plus = Rect::new(x, r.y + 2, plus_w - 4, r.h - 4);
    if flat_button(c, plus.intersect(&r), Icon::Plus, 16, true, "New sprite (Ctrl+N)") {
        c.cmds.push(Cmd::New);
    }
    c.cv.pop_clip(old);
}

/// Dragging the gaps between the canvas and panels resizes them;
/// double-clicking a gap resets it.
fn splitters(app: &mut App, c: &mut Ctx, lay: &Layout) {
    let th = c.th;
    let style = |which: u8| if which == 0 { CursorStyle::ResizeLeftRight } else { CursorStyle::ResizeUpDown };
    if let Some(d) = app.panels.split {
        if c.inp.down[0] {
            let l = &mut app.panels.layout;
            match d.which {
                0 => l.right_w = (d.right_w - (c.inp.mx - d.start)).clamp(RIGHT_MIN, RIGHT_MAX),
                1 => l.frames_h = (d.frames_h - (c.inp.my - d.start)).clamp(FRAMES_MIN, FRAMES_MAX),
                _ => {
                    let dy = c.inp.my - d.start;
                    l.frames_h = (d.frames_h + dy).clamp(FRAMES_MIN, FRAMES_MAX);
                    l.palette_h = (d.palette_h - dy).max(1);
                }
            }
        } else {
            app.panels.split = None;
            app.settings_dirty = true;
        }
    }
    for (which, r) in [(0u8, Some(lay.split_v)), (1, lay.split_a), (2, lay.split_b)] {
        let Some(r) = r else { continue };
        let dragging = app.panels.split.is_some_and(|d| d.which == which);
        if c.hover(r) || dragging {
            c.cursor_in(r, style(which), dragging);
            let line = if which == 0 { Rect::new(r.x + 3, r.y, 2, r.h) } else { Rect::new(r.x, r.y + 3, r.w, 2) };
            c.cv.fill(line, if dragging { th.accent } else { th.border });
        }
        c.tip(r, "Drag to resize · double-click to reset");
        if c.click(r) {
            if c.inp.double {
                let l = &mut app.panels.layout;
                if which == 0 {
                    l.right_w = RIGHT_W;
                } else {
                    l.frames_h = FRAMES_H;
                    l.palette_h = 0;
                }
                app.settings_dirty = true;
            } else {
                app.panels.split = Some(SplitDrag {
                    which,
                    start: if which == 0 { c.inp.mx } else { c.inp.my },
                    right_w: lay.layers.w,
                    frames_h: lay.frames.h,
                    palette_h: lay.palette.h,
                });
            }
        }
    }
}

// ------------------------------------------------------------------ frame

pub fn draw(app: &mut App, c: &mut Ctx) {
    c.th = app.theme();
    let th = c.th;
    c.cv.clear(th.background);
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
    tab_bar(app, c, lay.tabs);
    canvas_view(app, c, lay.view);
    splitters(app, c, &lay);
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
    let th = c.th;
    let tw = c.cv.measure(text, FS_SMALL);
    let mut r = Rect::new(mx + 14, my + 20, tw + 16, 24);
    let win = c.cv.bounds();
    r.x = r.x.min(win.w - r.w - 4);
    if r.bottom() > win.h - 4 {
        r.y = my - 30;
    }
    c.cv.blend_fill(Rect::new(r.x + 2, r.y + 3, r.w, r.h), 0, 90);
    c.cv.panel(r, 5, th.popup, th.border);
    c.cv.text_mid(r.x + 8, r, text, FS_SMALL, th.text);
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
    let th = c.th;
    const TEXT_Y: i32 = 20; // centres the 7px-tall font in the 48px bar
    c.cv.fill(bar, th.panel);
    c.cv.fill(Rect::new(bar.x, bar.bottom(), bar.w, 1), th.border);
    let logo_h = LOGO.len() as i32 * 2;
    draw_logo(c, 14, bar.y + (bar.h - logo_h) / 2, 2);
    let name_x = 14 + LOGO[0].len() as i32 * 2 + 10;
    c.cv.pixel_text(name_x, bar.y + TEXT_Y, "SPRIXEL", 1, th.text);
    let mut x = name_x + c.cv.pixel_text_width("SPRIXEL", 1) + 40;
    let menu_open = matches!(app.popup, Some(Popup { kind: PopupKind::Menu(_), .. }));
    for (i, name) in MENUS.iter().enumerate() {
        let label = name.to_uppercase();
        let tw = c.cv.pixel_text_width(&label, 1);
        let r = Rect::new(x - 8, bar.y + 9, tw + 16, bar.h - 18);
        let open = matches!(app.popup, Some(Popup { kind: PopupKind::Menu(j), .. }) if j == i);
        let hov = c.hover(r);
        if open || hov {
            c.cv.fill_round(r, 4, if open { th.button_hover } else { th.button });
        }
        c.cv.pixel_text(x, bar.y + TEXT_Y, &label, 1, if open || hov { th.text } else { th.menu_text });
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
fn file_menu_rest(app: &App) -> Vec<Item> {
    vec![
        Item::Sep,
        act("Save", "Ctrl+S", Cmd::Save, true),
        act("Save As…", "Ctrl+Shift+S", Cmd::SaveAs, true),
        Item::Sep,
        act("Close", "Ctrl+W", Cmd::CloseTab, true),
        act("Reopen Closed", "Ctrl+Shift+T", Cmd::ReopenClosed, app.has_closed_tabs()),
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
            v.extend(file_menu_rest(app));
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
            Sep,
            act("Preferences…", "Ctrl+,", Cmd::Preferences, true),
        ],
        PopupKind::Menu(2) => vec![
            act("Duplicate Sprite", "", Cmd::DuplicateSprite, true),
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
        PopupKind::Menu(5) => {
            let mut v = vec![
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
                Sep,
            ];
            for (i, (name, _)) in app.themes.iter().enumerate() {
                v.push(chk(&format!("{name} Theme"), "", Cmd::SetTheme(i), *name == app.theme));
            }
            v
        }
        PopupKind::Menu(6) => {
            let mut v = Vec::new();
            for (i, (name, dirty, _)) in app.tab_titles().into_iter().enumerate() {
                let label = if dirty { format!("{name} •") } else { name };
                v.push(chk(&label, "", Cmd::SwitchTab(i), i == app.active_tab));
            }
            let many = app.tab_titles().len() > 1;
            v.extend([
                Sep,
                act("Next Tab", "Ctrl+Tab", Cmd::NextTab, many),
                act("Previous Tab", "Ctrl+Shift+Tab", Cmd::PrevTab, many),
                Sep,
                act("Save Layout As…", "", Cmd::SaveLayout, true),
                act("Reset Layout", "", Cmd::ResetLayout, true),
            ]);
            if !app.saved_layouts.is_empty() {
                v.push(Sep);
                for (i, (name, _)) in app.saved_layouts.iter().enumerate() {
                    v.push(chk(name, "", Cmd::UseLayout(i), app.layout_name.as_deref() == Some(name.as_str())));
                }
                if let Some(name) = &app.layout_name {
                    v.push(Sep);
                    v.push(act(&format!("Delete Layout “{name}”"), "", Cmd::DeleteLayout, true));
                }
            }
            v
        }
        PopupKind::Menu(_) => vec![
            act("Search Commands…", "Ctrl+K", Cmd::CommandSearch, true),
            act("Keyboard Shortcuts", "F1", Cmd::Shortcuts, true),
            act("About Sprixel", "", Cmd::About, true),
        ],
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
    let th = c.th;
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
    c.cv.panel(r, 6, th.popup, th.border);

    let mut yy = r.y + 4;
    for it in items {
        match it {
            Item::Sep => {
                c.cv.fill(Rect::new(r.x + 10, yy + 4, r.w - 20, 1), th.border);
                yy += 9;
            }
            Item::Act { label, key, cmd, enabled, checked } => {
                let row = Rect::new(r.x + 4, yy, r.w - 8, 28);
                let hov = enabled && c.hover(row);
                if hov {
                    c.cv.fill_round(row, 4, th.accent);
                }
                let fg = if !enabled {
                    th.faint
                } else if hov {
                    th.on_accent
                } else {
                    th.text
                };
                if checked == Some(true) {
                    c.cv.icon(Icon::Check, row.x + 8, row.y + 7, 14, fg);
                }
                c.cv.text_mid(row.x + 30, row, &label, FS, fg);
                if !key.is_empty() {
                    let kw = c.cv.measure(key, FS_SMALL);
                    c.cv.text_mid(row.right() - 12 - kw, row, key, FS_SMALL, if hov { th.on_accent } else { th.dim });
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
    let th = c.th;
    let bar = lay.toolbar;
    let group = |x: i32, n: i32| Rect::new(x, bar.y, 8 + n * 38, bar.h);

    let g1 = group(bar.x, 3);
    c.cv.panel(g1, 6, th.panel, th.border);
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
    c.cv.panel(g2, 6, th.panel, th.border);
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
    c.cv.panel(g3, 6, th.panel, th.border);
    let old = c.cv.push_clip(g3.inset(1));
    let mut x = g3.x + 14;
    x += c.cv.text_mid(x, g3, "Zoom:", FS, th.text) + 10;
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
    let th = c.th;
    let mut cx = x;
    cx += c.cv.text_mid(cx, row, label, FS, th.dim) + 10;
    let bh = 24;
    let by = row.y + (row.h - bh) / 2;
    let minus = Rect::new(cx, by, 26, bh);
    let value_r = Rect::new(minus.right() + 2, by, 34, bh);
    let plus = Rect::new(value_r.right() + 2, by, 26, bh);
    let mut delta = 0;
    if icon_button(c, minus, Icon::Minus, false, true, "") {
        delta = -1;
    }
    c.cv.panel(value_r, 4, th.field, th.border);
    c.cv.text_center(value_r, &value.to_string(), FS, th.text);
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
    let th = c.th;
    c.cv.panel(r, 6, th.panel, th.border);
    let old = c.cv.push_clip(r.inset(1));
    let tool = app.tool;
    let mut x = r.x + 12;
    c.cv.icon(tool.icon(), x, r.y + (r.h - 16) / 2, 16, th.dim);
    x += 26;
    let name = tool.label().split(" (").next().unwrap_or("");
    x += c.cv.text_mid(x, r, name, FS, th.text) + 16;
    c.cv.fill(Rect::new(x, r.y + 8, 1, r.h - 16), th.border);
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
        c.cv.text_mid(x, r, h, FS, th.dim);
    }
    c.cv.pop_clip(old);
}

fn tool_column(app: &mut App, c: &mut Ctx, lay: &Layout) {
    let th = c.th;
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
    c.cv.fill_round(sec.inset(-2), 4, th.border);
    swatch(c, sec, app.secondary);
    c.cv.fill_round(pri.inset(-2), 4, th.text);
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
    let th = c.th;
    c.cv.panel(r, 6, th.panel, th.border);
    let head = Rect::new(r.x, r.y, r.w, HEAD);
    c.cv.icon(icon, head.x + 12, head.y + (HEAD - 18) / 2, 18, th.text);
    c.cv.text_mid(head.x + 40, head, title, FS_TITLE, th.text);
    let btn = Rect::new(head.right() - 34, head.y + 6, 26, HEAD - 12);
    let b = flat_button(c, btn, button, 16, true, tip);
    let h = !b && c.click(head);
    if r.h > HEAD {
        c.cv.fill(Rect::new(r.x + 1, head.bottom() - 1, r.w - 2, 1), th.border);
    }
    (h, b, btn)
}

fn layers_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    let collapsed = app.panels.layout.layers_collapsed;
    let (h, b, _) = panel_header(
        c,
        r,
        Icon::Layers,
        "Layers",
        if collapsed { Icon::Plus } else { Icon::Minus },
        if collapsed { "Expand" } else { "Collapse" },
    );
    if h || b {
        app.panels.layout.layers_collapsed = !collapsed;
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
            c.cv.fill_round(rr, 5, th.accent);
        } else if hov {
            c.cv.fill_round(rr, 5, th.button);
        }
        let layer = &app.doc.layers[li];
        let eye = Rect::new(rr.x + 4, rr.y + 3, 28, rr.h - 6);
        if c.hover(eye.intersect(&list)) {
            c.cv.fill_round(eye, 4, if sel { th.accent_hover } else { th.button_hover });
        }
        let eye_col = match (sel, layer.visible) {
            (true, _) => th.on_accent,
            (false, true) => th.text,
            (false, false) => th.faint,
        };
        c.cv.icon_center(if layer.visible { Icon::Eye } else { Icon::EyeOff }, eye, 18, eye_col);
        let thumb = Rect::new(rr.x + 38, rr.y + 3, 26, 26);
        c.cv.fill(thumb.inset(-1), th.border);
        thumbnail(c, thumb, &app.doc, app.frame, Some(li));
        let mut name_right = rr.right() - 6;
        if layer.opacity < 255 {
            let pct = format!("{}%", (layer.opacity as u32 * 100 + 127) / 255);
            let pw = c.cv.measure(&pct, FS_SMALL);
            c.cv.text_mid(rr.right() - 10 - pw, rr, &pct, FS_SMALL, if sel { th.text } else { th.dim });
            name_right -= pw + 10;
        }
        let name_clip = c.cv.push_clip(Rect::new(rr.x, rr.y, name_right - rr.x, rr.h).intersect(&list));
        let name = layer.name.clone();
        c.cv.text_mid(rr.x + 74, rr, &name, FS, if sel || layer.visible { th.text } else { th.dim });
        c.cv.pop_clip(name_clip);
        if let Some(ro) = reorder.filter(|ro| ro.active && ro.target == li && ro.from != li) {
            // Insertion marker: above the target row when moving up, below when moving down.
            let y = if ro.target > ro.from { rr.y - 1 } else { rr.bottom() };
            c.cv.fill(Rect::new(rr.x + 2, y - 1, rr.w - 4, 3), th.accent_hover);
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
    let th = c.th;
    c.cv.text_mid(row.x, row, "Opacity", FS_SMALL, th.dim);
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
    c.cv.fill_round(track, 2, th.button_hover);
    c.cv.fill_round(Rect::new(track.x, track.y, kx - track.x, track.h), 2, th.accent);
    let knob = Rect::new(kx - 7, row.y + row.h / 2 - 7, 14, 14);
    c.cv.fill_round(knob, 7, if c.hover(hit) || app.panels.opacity_drag { th.strong } else { th.text });
    c.tip(hit, "Layer opacity");
    let pct = format!("{}%", (op * 100 + 127) / 255);
    let pw = c.cv.measure(&pct, FS_SMALL);
    c.cv.text_mid(row.right() - pw, row, &pct, FS_SMALL, th.text);
}

fn frames_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    let collapsed = app.panels.layout.frames_collapsed;
    let (h, b, _) = panel_header(
        c,
        r,
        Icon::Play,
        "Frames",
        if collapsed { Icon::Plus } else { Icon::Minus },
        if collapsed { "Expand" } else { "Collapse" },
    );
    if h || b {
        app.panels.layout.frames_collapsed = !collapsed;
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
    let strip = Rect::new(r.x + 8, ctl.bottom() + 10, r.w - 16, r.bottom() - 8 - (ctl.bottom() + 10));
    // Tiles grow with the panel height, leaving room for the frame numbers.
    let tile_size = (strip.h - 24).clamp(28, 140);
    let pitch = tile_size + 6;
    let max_scroll = ((n as i32 + 1) * pitch - 6 - strip.w).max(0);
    let wheel = c.take_wheel(strip);
    let mut scroll = app.panels.frame_scroll - (wheel * pitch as f32) as i32;
    if wheel == 0.0 {
        // Keep the current frame in view (e.g. during playback).
        let fx = app.frame as i32 * pitch;
        if fx < scroll {
            scroll = fx;
        } else if fx + tile_size > scroll + strip.w {
            scroll = fx + tile_size - strip.w;
        }
    }
    app.panels.frame_scroll = scroll.clamp(0, max_scroll);
    let reorder = track_reorder(app, c, true, |mx, _my, scroll| {
        ((mx - strip.x + scroll).div_euclid(pitch)).clamp(0, n as i32 - 1) as usize
    });
    let old = c.cv.push_clip(strip);
    for i in 0..=n {
        let tile = Rect::new(strip.x + i as i32 * pitch - app.panels.frame_scroll, strip.y + 2, tile_size, tile_size);
        let vis = tile.intersect(&strip);
        if vis.is_empty() {
            continue;
        }
        let hov = c.hover(vis);
        if i == n {
            c.cv.fill_round(tile, 5, if hov { th.button_hover } else { th.button });
            c.cv.icon_center(Icon::Plus, tile, 18, if hov { th.text } else { th.dim });
            c.tip(vis, "Add frame at end");
            if c.click(vis) {
                c.cmds.push(Cmd::FrameLast);
                c.cmds.push(Cmd::FrameNew);
            }
            continue;
        }
        let sel = i == app.frame;
        if sel {
            c.cv.fill_round(tile, 6, th.accent);
            c.cv.fill_round(tile.inset(2), 4, th.button);
        } else {
            c.cv.fill_round(tile, 5, if hov { th.button_hover } else { th.button });
        }
        thumbnail(c, tile.inset(5), &app.doc, i, None);
        if let Some(ro) = reorder.filter(|ro| ro.active && ro.target == i && ro.from != i) {
            let x = if ro.target > ro.from { tile.right() + 2 } else { tile.x - 4 };
            c.cv.fill(Rect::new(x, tile.y, 3, tile_size), th.accent_hover);
        }
        let label = Rect::new(tile.x, tile.bottom() + 2, tile_size, 18);
        if sel {
            c.cv.panel(label, 4, th.panel, th.accent);
        }
        c.cv.text_center(label, &(i + 1).to_string(), FS_SMALL, if sel { th.text } else { th.dim });
        let hit = Rect::new(tile.x, tile.y, tile_size, tile_size + 20).intersect(&strip);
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
    let th = c.th;
    let collapsed = app.panels.layout.palette_collapsed;
    let (h, b, btn) = panel_header(c, r, Icon::Palette, "Palette", Icon::Chevron, "Palette options");
    if b {
        app.popup = Some(Popup { kind: PopupKind::Palette, x: btn.right() - 200, y: btn.bottom() + 2 });
    }
    if h {
        app.panels.layout.palette_collapsed = !collapsed;
    }
    if collapsed {
        return;
    }
    let s = swatch_size(r.w);
    // The swatches scroll when the panel is shorter than they need.
    let area = Rect::new(r.x + 1, r.y + HEAD, r.w - 2, r.h - HEAD - 1);
    let rows = (app.palette.len() as i32 + 1 + PAL_COLS - 1) / PAL_COLS;
    let max_scroll = (10 + rows * (s + PAL_GAP) + 6 - area.h).max(0);
    let wheel = c.take_wheel(area);
    app.panels.palette_scroll =
        (app.panels.palette_scroll - (wheel * (s + PAL_GAP) as f32) as i32).clamp(0, max_scroll);
    let old = c.cv.push_clip(area);
    let (x0, y0) = (r.x + 10, area.y + 10 - app.panels.palette_scroll);
    for i in 0..=app.palette.len() {
        let col = i as i32 % PAL_COLS;
        let row = i as i32 / PAL_COLS;
        let full = Rect::new(x0 + col * (s + PAL_GAP), y0 + row * (s + PAL_GAP), s, s);
        let sr = full.intersect(&area);
        if sr.is_empty() {
            continue;
        }
        if i == app.palette.len() {
            let hov = c.hover(sr);
            c.cv.fill_round(full, 4, if hov { th.button_hover } else { th.button });
            c.cv.icon_center(Icon::Plus, full, 14, if hov { th.text } else { th.dim });
            c.tip(sr, "Add primary colour to palette");
            if c.click(sr) {
                c.cmds.push(Cmd::PaletteAdd);
            }
            continue;
        }
        let colr = app.palette[i];
        let is_primary = colr == app.primary && i == app.palette_sel;
        if is_primary {
            c.cv.fill_round(full.inset(-3), 5, th.strong);
            c.cv.fill_round(full.inset(-1), 4, th.panel);
        } else if colr == app.secondary {
            c.cv.fill_round(full.inset(-2), 4, th.faint);
        }
        swatch(c, full, colr);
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
    c.cv.pop_clip(old);
}

// ------------------------------------------------------------------ status

fn status_bar(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    c.cv.fill(r, th.background);
    c.cv.fill(Rect::new(r.x, r.y, r.w, 1), th.border);
    let sep = |c: &mut Ctx, x: i32| c.cv.fill(Rect::new(x, r.y + 8, 1, r.h - 14), th.faint);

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
        x += c.cv.text_mid(x, r, p, FS, th.text) + 12;
    }
    if app.status_age < 6.0 {
        sep(c, x);
        x += 13;
        let msg = app.status.clone();
        c.cv.text_mid(x, r, &msg, FS, th.dim);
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
        c.cv.text_mid(x, r, s, FS, th.text);
        x += widths[i] + 25;
    }
}

// ------------------------------------------------------------------ dialogs

const SHORTCUTS: [(&str, &str); 39] = [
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
    ("Preferences", "Ctrl+,"),
    ("Search commands", "Ctrl+K"),
    ("Close tab / Reopen closed", "Ctrl+W / Ctrl+Shift+T"),
    ("Next / Previous tab", "Ctrl+Tab / Ctrl+Shift+Tab"),
    ("Help", "F1"),
];

const PICK: i32 = 200;

/// Saturation/value square, hue and alpha bars, and new/original swatches.
/// Dragging updates `hex_field`; typing a valid hex updates the controls.
fn picker_widget(c: &mut Ctx, pk: &mut Picker, hex_field: &mut String, fresh: &mut bool, area: Rect) {
    let th = c.th;
    use crate::palette::hsv_to_rgb;
    let sv = Rect::new(area.x, area.y, PICK, PICK);
    let hue = Rect::new(sv.right() + 14, area.y, 18, PICK);
    let alpha = Rect::new(hue.right() + 12, area.y, 18, PICK);
    let frac = |v: i32, len: i32| (v as f32 / (len - 1) as f32).clamp(0.0, 1.0);

    if pk.drag == 0 {
        if let Some(col) = crate::palette::parse_hex(hex_field) {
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
        c.cv.stroke(r.inset(-1), th.border);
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
    c.cv.text(sx, area.y + 12, "New", FS_SMALL, th.dim);
    let new_r = Rect::new(sx, area.y + 20, sw, 60);
    c.cv.fill(new_r.inset(-1), th.border);
    swatch(c, new_r, pk.rgba());
    let old_r = Rect::new(sx, new_r.bottom(), sw, 60);
    c.cv.fill(Rect::new(old_r.x - 1, old_r.y, old_r.w + 2, old_r.h + 1), th.border);
    swatch(c, old_r, pk.original);
    c.cv.text(sx, old_r.bottom() + 16, "Original", FS_SMALL, th.dim);
    c.tip(old_r, "Click to go back to the original colour");
    if c.click(old_r) {
        *hex_field = hex(pk.original);
        *fresh = true;
    }
}

/// What the Preferences dialog shows from the app.
struct Prefs {
    themes: Vec<String>,
    theme: String,
    ui_scale: f32,
    restore_session: bool,
}

/// Theme, interface size and startup choices at the top of Preferences.
/// They apply at once (as commands). With `draw` false only measures.
/// Returns the height used.
fn prefs_section(c: &mut Ctx, p: &Prefs, r: Rect, y0: i32, draw: bool) -> i32 {
    let th = c.th;
    let mut y = y0;
    let (left, right) = (r.x + 20, r.right() - 20);

    // Buttons laid out in rows; returns the clicked index.
    let button_rows = |c: &mut Ctx, y: &mut i32, labels: &[String], selected: Option<usize>| -> Option<usize> {
        let mut x = left;
        let mut clicked = None;
        for (i, label) in labels.iter().enumerate() {
            let w = (c.cv.measure(label, FS) + 32).max(84);
            if x + w > right && x > left {
                x = left;
                *y += 38;
            }
            if draw && text_button(c, Rect::new(x, *y, w, 30), label, selected == Some(i)) {
                clicked = Some(i);
            }
            x += w + 8;
        }
        *y += 38 + 6;
        clicked
    };

    if draw {
        c.cv.text(left, y + 12, "Theme", FS_SMALL, th.dim);
    }
    y += 20;
    let current = p.themes.iter().position(|n| *n == p.theme);
    if let Some(i) = button_rows(c, &mut y, &p.themes, current) {
        c.cmds.push(Cmd::SetTheme(i));
    }

    if draw {
        c.cv.text(left, y + 12, "Interface size", FS_SMALL, th.dim);
    }
    y += 20;
    let scales = [1.0, 1.25, 1.5, 2.0];
    let labels: Vec<String> = scales.iter().map(|s| format!("{}%", (s * 100.0) as i32)).collect();
    if let Some(i) = button_rows(c, &mut y, &labels, scales.iter().position(|&s| s == p.ui_scale)) {
        c.cmds.push(Cmd::SetUiScale(scales[i]));
    }

    if draw {
        let row = Rect::new(left, y, right - left, 30);
        let (hit, _) = checkbox(c, left, row, "Reopen the last file when Sprixel starts", p.restore_session);
        if hit {
            c.cmds.push(Cmd::ToggleRestoreSession);
        }
    }
    y += 38;

    if draw {
        let home = std::env::var("HOME").unwrap_or_default();
        let dir = crate::settings::config_dir()
            .map(|d| d.join("themes").display().to_string())
            .map(|d| if !home.is_empty() && d.starts_with(&home) { d.replacen(&home, "~", 1) } else { d })
            .unwrap_or_else(|| "the themes folder".into());
        c.cv.text(left, y + 12, &format!("Custom themes: .theme files in {dir}"), FS_SMALL, th.dim);
    }
    y += 28;
    y - y0
}

/// One runnable command for command search.
struct Entry {
    /// "Menu › Command".
    label: String,
    key: &'static str,
    cmd: Cmd,
    enabled: bool,
}

/// Every menu command (as currently enabled) plus the tools.
fn command_list(app: &App) -> Vec<Entry> {
    let mut v = Vec::new();
    for (i, menu) in MENUS.iter().enumerate() {
        for item in menu_items(app, PopupKind::Menu(i)) {
            if let Item::Act { label, key, cmd, enabled, .. } = item {
                v.push(Entry { label: format!("{menu} › {label}"), key, cmd, enabled });
            }
        }
    }
    for item in menu_items(app, PopupKind::Palette) {
        if let Item::Act { label, key, cmd, enabled, .. } = item {
            v.push(Entry { label: format!("Palette › {label}"), key, cmd, enabled });
        }
    }
    for t in Tool::ALL {
        let name = t.label().split(" (").next().unwrap_or("");
        let key = TOOL_KEYS[Tool::ALL.iter().position(|&x| x == t).unwrap_or(0)];
        v.push(Entry { label: format!("Tool › {name}"), key, cmd: Cmd::SetTool(t), enabled: true });
    }
    v
}

const TOOL_KEYS: [&str; 10] = ["M", "B", "E", "G", "I", "L", "U", "O", "V", "H"];

/// Entries matching every word of `query` (case-insensitive), best first:
/// matches in the command name beat matches in the menu name, and earlier
/// matches beat later ones. Enabled commands come before disabled ones.
fn search_commands(entries: Vec<Entry>, query: &str) -> Vec<Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut scored: Vec<(bool, usize, usize, Entry)> = entries
        .into_iter()
        .enumerate()
        .filter_map(|(order, e)| {
            let lower = e.label.to_lowercase();
            let (menu, name) = lower.split_once(" › ").unwrap_or(("", &lower));
            let mut score = 0;
            for w in &words {
                score += match_score(name, menu, w)?;
            }
            Some((!e.enabled, score, order, e))
        })
        .collect();
    scored.sort_by_key(|(disabled, score, order, _)| (*disabled, *score, *order));
    scored.into_iter().map(|(.., e)| e).collect()
}

/// How well `word` matches a command (lower is better): the start of a word
/// in its name (by word position), then inside a word of its name, then only
/// in its menu's name. `None` if it doesn't match at all.
fn match_score(name: &str, menu: &str, word: &str) -> Option<usize> {
    if let Some(i) = name.split(|c: char| !c.is_alphanumeric()).position(|w| w.starts_with(word)) {
        return Some(i);
    }
    if let Some(at) = name.find(word) {
        return Some(100 + at);
    }
    menu.find(word).map(|at| 1000 + at)
}

const SEARCH_ROWS: usize = 12;

/// The command search box (Ctrl+K): type to filter, arrows to move, Enter
/// or click to run.
fn command_search(app: &mut App, c: &mut Ctx) {
    let th = c.th;
    let full = c.cv.bounds();
    c.cv.blend_fill(full, 0x000000, 110);
    let query = app.modal.as_ref().map(|m| m.fields[0].clone()).unwrap_or_default();
    let results = search_commands(command_list(app), &query);
    let Some(m) = app.modal.as_mut() else { return };
    if !results.is_empty() {
        for &k in &c.inp.keys {
            match k {
                Key::Down => m.choice = (m.choice + 1) % results.len(),
                Key::Up => m.choice = (m.choice + results.len() - 1) % results.len(),
                _ => {}
            }
        }
    }
    m.choice = m.choice.min(results.len().saturating_sub(1));

    let w = 600.min(full.w - 40);
    let rows = results.len().clamp(1, SEARCH_ROWS) as i32;
    let r = Rect::new((full.w - w) / 2, 70, w, 16 + 38 + 10 + rows * 30 + 10);
    c.cv.blend_fill(Rect::new(r.x + 4, r.y + 6, r.w, r.h), 0, 100);
    c.cv.panel(r, 8, th.popup, th.border);
    let field = Rect::new(r.x + 12, r.y + 12, r.w - 24, 38);
    c.cv.panel(field, 6, th.field, th.accent);
    let tw = if query.is_empty() {
        c.cv.text_mid(field.x + 12, field, "Search commands…", FS, th.faint);
        0
    } else {
        c.cv.text_mid(field.x + 12, field, &query, FS, th.text)
    };
    if (c.time * 2.0) as i64 % 2 == 0 {
        c.cv.fill(Rect::new(field.x + 13 + tw, field.y + 10, 1, field.h - 20), th.text);
    }

    let list = Rect::new(r.x + 6, field.bottom() + 10, r.w - 12, rows * 30);
    if results.is_empty() {
        c.cv.text_mid(list.x + 12, list, "No matching commands", FS, th.dim);
    }
    let first = m.choice.saturating_sub(SEARCH_ROWS - 1);
    let mut run = None;
    for (row, e) in results.iter().enumerate().skip(first).take(SEARCH_ROWS) {
        let rr = Rect::new(list.x, list.y + (row - first) as i32 * 30, list.w, 30);
        let sel = row == m.choice;
        if sel {
            c.cv.fill_round(rr, 5, th.accent);
        }
        let (fg, dim) = match (sel, e.enabled) {
            (true, _) => (th.on_accent, th.on_accent),
            (false, true) => (th.text, th.dim),
            (false, false) => (th.faint, th.faint),
        };
        let (menu, name) = e.label.split_once(" › ").unwrap_or(("", &e.label));
        let x = rr.x + 12;
        let mw = c.cv.text_mid(x, rr, menu, FS_SMALL, dim);
        let x = x + mw + 8;
        c.cv.text_mid(x, rr, name, FS, fg);
        if !e.key.is_empty() {
            let kw = c.cv.measure(e.key, FS_SMALL);
            c.cv.text_mid(rr.right() - 12 - kw, rr, e.key, FS_SMALL, dim);
        }
        if c.click(rr) && e.enabled {
            run = Some(e.cmd);
        }
    }
    if c.inp.keys.iter().any(|k| matches!(k, Key::Enter | Key::NumPadEnter)) {
        run = results.get(m.choice).filter(|e| e.enabled).map(|e| e.cmd);
    }
    if let Some(cmd) = run {
        app.modal = None;
        c.cmds.push(cmd);
    }
    // Clicking outside closes the search.
    if c.inp.any_press() && !c.inp.used && !r.contains(c.inp.mx, c.inp.my) {
        app.modal = None;
    }
    c.inp.used = true;
}

fn modal_dialog(app: &mut App, c: &mut Ctx) {
    if matches!(app.modal, Some(ref m) if m.kind == ModalKind::CommandSearch) {
        c.active = true;
        command_search(app, c);
        return;
    }
    let th = c.th;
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
    let prefs = Prefs {
        themes: app.themes.iter().map(|(n, _)| n.clone()).collect(),
        theme: app.theme.clone(),
        ui_scale: app.ui_scale,
        restore_session: app.restore_session,
    };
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
        ModalKind::Preferences => {
            ("Preferences", vec!["Autosave every (seconds, 0 = off)", "Undo steps kept"], vec!["Done"])
        }
        ModalKind::SaveLayout => ("Save Layout", vec!["Layout name"], vec!["Save", "Cancel"]),
        // Drawn by `command_search` instead.
        ModalKind::CommandSearch => ("Search Commands", vec![], vec!["Close"]),
        ModalKind::Shortcuts => ("Keyboard Shortcuts", vec![], vec!["Close"]),
        ModalKind::About => ("About Sprixel", vec![], vec!["Close"]),
    };
    let body_lines: Vec<String> = match &m.kind {
        ModalKind::Confirm(_) => vec![format!("Save changes to “{name}” before continuing?")],
        ModalKind::Recover => vec![
            format!("Sprixel closed with unsaved changes to {recovery_name}."),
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
        ModalKind::Preferences => 520,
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
    if m.kind == ModalKind::Preferences {
        height += prefs_section(c, &prefs, Rect::new(0, 0, width, 0), 0, false);
    }
    let r = Rect::new((full.w - width) / 2, ((full.h - height) / 2).max(8), width, height);
    c.cv.blend_fill(Rect::new(r.x + 4, r.y + 6, r.w, r.h), 0, 100);
    c.cv.panel(r, 8, th.panel, th.border);
    c.cv.text(r.x + 20, r.y + 34, title, 16, th.text);
    let mut y = r.y + 52;

    for line in &body_lines {
        c.cv.text(r.x + 20, y + 14, line, FS, th.dim);
        y += 22;
    }
    if !body_lines.is_empty() {
        y += 8;
    }

    if m.kind == ModalKind::Preferences {
        y += prefs_section(c, &prefs, r, y, true);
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
            c.cv.text(x, yy, what, FS_SMALL + 1, th.dim);
            c.cv.text(x + 190, yy, keys, FS_SMALL + 1, th.text);
        }
        y += half as i32 * 22 + 8;
    }

    for (i, label) in labels.iter().enumerate() {
        c.cv.text(r.x + 20, y + 12, label, FS_SMALL, th.dim);
        let field_w = if preview { r.w - 40 - 44 } else { r.w - 40 };
        let fr = Rect::new(r.x + 20, y + 20, field_w, 34);
        let focused = m.focus == i;
        c.cv.panel(fr, 5, th.field, if focused { th.accent } else { th.border });
        let text = m.fields[i].clone();
        let old = c.cv.push_clip(fr.inset(2));
        if focused && m.fresh && !text.is_empty() {
            let sw = c.cv.measure(&text, FS);
            c.cv.fill_round(Rect::new(fr.x + 8, fr.y + 7, sw + 4, fr.h - 14), 3, th.selection);
        }
        let tw = c.cv.text_mid(fr.x + 10, fr, &text, FS, th.text);
        if focused && !m.fresh && (c.time * 2.0) as i64 % 2 == 0 {
            c.cv.fill(Rect::new(fr.x + 11 + tw, fr.y + 8, 1, fr.h - 16), th.text);
        }
        c.cv.pop_clip(old);
        c.cursor_in(fr, CursorStyle::Ibeam, false);
        if c.click(fr) {
            m.focus = i;
            m.fresh = false;
        }
        if preview {
            let sw = Rect::new(fr.right() + 10, fr.y, 34, 34);
            let col = crate::palette::parse_hex(&m.fields[0]).unwrap_or(primary);
            c.cv.fill_round(sw.inset(-1), 5, th.border);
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
        c.cv.text(r.x + 20, y + 14, e, FS_SMALL + 1, th.danger);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_layout_text_round_trip() {
        let l = WorkspaceLayout {
            right_w: 400,
            frames_h: 200,
            palette_h: 90,
            frames_collapsed: true,
            ..Default::default()
        };
        assert_eq!(WorkspaceLayout::parse(&l.to_text()), Some(l));
        assert_eq!(WorkspaceLayout::parse("1,2"), None);
        assert_eq!(WorkspaceLayout::parse("a,2,3,000"), None);
    }

    #[test]
    fn layout_uses_custom_sizes() {
        let mut app = App::new();
        app.panels.layout.right_w = 400;
        app.panels.layout.frames_h = 220;
        let lay = Layout::new(&app, 1600, 1000);
        assert_eq!((lay.layers.w, lay.frames.h), (400, 220));
        assert_eq!(lay.layers.right(), 1600 - 8);
        assert!(lay.split_a.is_some() && lay.split_b.is_some());
    }

    #[test]
    fn layout_fits_a_small_window() {
        let mut app = App::new();
        app.panels.layout.right_w = 560;
        app.panels.layout.frames_h = FRAMES_MAX;
        let lay = Layout::new(&app, 700, 600);
        assert!(lay.view.w >= CANVAS_MIN, "the canvas keeps its minimum width");
        assert!(lay.layers.h >= LAYERS_MIN);
        assert!(lay.frames.h < FRAMES_MAX, "frames shrink when space runs out");
        assert!(lay.palette.bottom() <= 600 - 36);
    }

    #[test]
    fn collapsed_panels_hide_their_dividers() {
        let mut app = App::new();
        app.panels.layout.frames_collapsed = true;
        let lay = Layout::new(&app, 1280, 820);
        assert_eq!(lay.frames.h, HEAD);
        assert!(lay.split_a.is_none() && lay.split_b.is_none());
    }

    #[test]
    fn command_search_ranking() {
        let app = App::new();
        let labels =
            |q: &str| -> Vec<String> { search_commands(command_list(&app), q).into_iter().map(|e| e.label).collect() };
        assert_eq!(labels("sav")[..2], ["File › Save".to_string(), "File › Save As…".to_string()]);
        assert_eq!(labels("layer new")[0], "Layer › New Layer");
        assert_eq!(labels("lay")[0], "Layer › New Layer", "word starts in the name beat the menu name");
        let lay = labels("lay");
        let play = lay.iter().position(|l| l.ends_with("Play")).unwrap();
        let layout = lay.iter().position(|l| l.ends_with("Save Layout As…")).unwrap();
        assert!(layout < play, "a match inside a word ranks below word starts");
        assert_eq!(labels("pencil")[0], "Tool › Pencil");
        assert!(labels("zzzz").is_empty());
        // Undo is disabled in a fresh document, so it sorts after enabled matches.
        let undo = search_commands(command_list(&app), "undo");
        assert!(undo.iter().any(|e| e.label == "Edit › Undo" && !e.enabled));
        assert!(undo.first().is_some_and(|e| e.enabled || undo.iter().all(|x| !x.enabled)));
    }

    #[test]
    fn saved_layouts() {
        let mut app = App::new();
        app.panels.layout.right_w = 333;
        app.run(Cmd::SaveLayout);
        app.modal.as_mut().unwrap().fields[0] = "Wide".into();
        app.modal_accept(0);
        app.run(Cmd::ResetLayout);
        assert_eq!(app.panels.layout.right_w, RIGHT_W);
        app.run(Cmd::UseLayout(0));
        assert_eq!((app.panels.layout.right_w, app.layout_name.as_deref()), (333, Some("Wide")));
        app.run(Cmd::DeleteLayout);
        assert!(app.saved_layouts.is_empty());
    }
}
