//! Immediate-mode UI: lays out and draws every frame, and turns mouse input
//! into commands (queued in `Ctx::cmds`) or direct state changes.

use crate::app::{App, Cmd, ModalKind, PaletteDrag, Pending, Popup, PopupKind, PrefField, Reorder, TransformScope};
use crate::canvas::{canvas_view, zoom_label, ZOOM_LEVELS};
use crate::core::{rgba_to_u32, Rect, Rgba};
use crate::doc::{FrameMode, Image, Sprite, Tag, TagDirection};
use crate::icons::Icon;
use crate::palette::{hex, Picker};
use crate::platform::{CursorStyle, Edge, FileDialog, Input, Key, WindowRequest};
use crate::renderer::Canvas;
use crate::sheet::{Layout as SheetLayout, MAX_COLUMNS, MAX_GAP};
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
    /// Good news, such as a release that is up to date.
    pub success: u32,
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
        success: 0x6ddb8a,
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
        success: 0x1e8a3c,
        canvas: 0xcfd4dc,
        field: 0xffffff,
        selection: 0xb8cff5,
        menu_text: 0x4b5463,
        checker_light: 0xf4f5f7,
        checker_dark: 0xdfe2e7,
    };

    /// A pale blue theme with ice-blue panels and deep navy text.
    pub const ARCTIC: Theme = Theme {
        background: 0xd6ecf8,
        panel: 0xf0f8ff,
        popup: 0xffffff,
        button: 0xa8d6ed,
        button_hover: 0x74b3d6,
        border: 0x74b3d6,
        accent: 0x4586b0,
        accent_hover: 0x295880,
        on_accent: 0xffffff,
        text: 0x1a3654,
        dim: 0x295880,
        faint: 0xa8d6ed,
        strong: 0x0f1d2e,
        danger: 0xb33a3a,
        success: 0x2e8b6e,
        canvas: 0xa8d6ed,
        field: 0xffffff,
        selection: 0x74b3d6,
        menu_text: 0x1a3654,
        checker_light: 0xf0f8ff,
        checker_dark: 0xd6ecf8,
    };

    /// A dark theme in rust, orange and ochre tones.
    pub const AUTUMN: Theme = Theme {
        background: 0x3d1c0e,
        panel: 0x52250f,
        popup: 0x622b14,
        button: 0x7a3312,
        button_hover: 0xb34d19,
        border: 0x5e5a2b,
        accent: 0xd97b24,
        accent_hover: 0xe8b04b,
        on_accent: 0x3d1c0e,
        text: 0xf5e6cc,
        dim: 0xe8b04b,
        faint: 0xa38a2e,
        strong: 0xffffff,
        danger: 0xe0503a,
        success: 0x8fa33a,
        canvas: 0x2a1209,
        field: 0x2a1209,
        selection: 0x7a3312,
        menu_text: 0xf5e6cc,
        checker_light: 0xf5e6cc,
        checker_dark: 0x5e5a2b,
    };

    /// A soft pink theme with blossom tones and dark bark-brown text.
    pub const CHERRY_BLOSSOM: Theme = Theme {
        background: 0xffd6e0,
        panel: 0xfff5f7,
        popup: 0xffffff,
        button: 0xfaabc1,
        button_hover: 0xeb7698,
        border: 0xb84f6c,
        accent: 0xeb7698,
        accent_hover: 0xb84f6c,
        on_accent: 0xfff5f7,
        text: 0x402a2a,
        dim: 0x6e4a48,
        faint: 0xfaabc1,
        strong: 0xb84f6c,
        danger: 0xc0304f,
        success: 0x6e8b5a,
        canvas: 0xfaabc1,
        field: 0xffffff,
        selection: 0xfaabc1,
        menu_text: 0x402a2a,
        checker_light: 0xfff5f7,
        checker_dark: 0xffd6e0,
    };

    /// A warm cream theme with coffee browns.
    pub const COFFEE: Theme = Theme {
        background: 0xddc2a2,
        panel: 0xf5ebdc,
        popup: 0xfbf6ee,
        button: 0xb88b62,
        button_hover: 0x8a5c3a,
        border: 0x8a5c3a,
        accent: 0x8a5c3a,
        accent_hover: 0x543422,
        on_accent: 0xf5ebdc,
        text: 0x2b1911,
        dim: 0x543422,
        faint: 0xb88b62,
        strong: 0x2b1911,
        danger: 0xa63a2a,
        success: 0x5f7a3a,
        canvas: 0xb88b62,
        field: 0xffffff,
        selection: 0xddc2a2,
        menu_text: 0x2b1911,
        checker_light: 0xf5ebdc,
        checker_dark: 0xddc2a2,
    };

    /// The themes built into Sprixel, in the order they are listed: Dark, Light, then the rest.
    pub fn built_in() -> Vec<(String, Theme)> {
        [
            ("Dark", Theme::DARK),
            ("Light", Theme::LIGHT),
            ("Arctic", Theme::ARCTIC),
            ("Autumn", Theme::AUTUMN),
            ("Cherry Blossom", Theme::CHERRY_BLOSSOM),
            ("Coffee", Theme::COFFEE),
        ]
        .into_iter()
        .map(|(name, theme)| (name.to_string(), theme))
        .collect()
    }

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
            "success" => &mut self.success,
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
const MENUS: [&str; 9] = ["File", "Edit", "Sprite", "Layer", "Frame", "Select", "View", "Window", "Help"];

pub struct Ctx {
    pub cv: Canvas,
    pub inp: Input,
    pub cursor: CursorStyle,
    /// Colours for this frame (from the app's current theme).
    pub th: Theme,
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
        if force || (self.active && self.cv.sr(r).contains(self.inp.pmx, self.inp.pmy)) {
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

/// Blends one row of thumbnail pixels, starting at physical (`x`, `y`). `None` is a pixel that is not drawn. Runs of
/// one colour and alpha are a single blend, which gives the same pixels as one blend per pixel, with far fewer
/// draw operations for pixel art.
fn blend_row(c: &mut Ctx, x: i32, y: i32, row: &[Option<Rgba>]) {
    let mut start = 0;
    while start < row.len() {
        let Some(p) = row[start] else {
            start += 1;
            continue;
        };
        let end = start + row[start..].iter().take_while(|q| **q == Some(p)).count();
        c.cv.blend_fill_p(Rect::new(x + start as i32, y, (end - start) as i32, 1), rgba_to_u32(p), p[3] as u32);
        start = end;
    }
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
/// Draws `img` scaled to fit `r` over a checkerboard, with hard pixel edges.
fn image_thumb(c: &mut Ctx, r: Rect, img: &crate::doc::Image) {
    checker(c, r, 4);
    let pt = c.cv.sr(r);
    let mut row = Vec::with_capacity(pt.w.max(0) as usize);
    for y in 0..pt.h {
        row.clear();
        for x in 0..pt.w {
            let p = img.get(x * img.w as i32 / pt.w.max(1), y * img.h as i32 / pt.h.max(1));
            row.push((p[3] > 0).then_some(p));
        }
        blend_row(c, pt.x, pt.y + y, &row);
    }
}

/// While its key is held, the animation plays large over the canvas, at the largest whole-number scale that fits.
fn quick_preview(app: &App, c: &mut Ctx, view: Rect) {
    let Some(q) = &app.quick_preview else { return };
    let th = c.th;
    c.cv.blend_fill(view, 0x000000, 225);
    let img = app.doc.exported_animated(q.frame, &app.palette);
    // The frame sits on a checkerboard, so its clear pixels read as clear and not as the dimmed canvas.
    let area = Rect::new(view.x + 24, view.y + 24, view.w - 48, view.h - 72);
    let scale = (area.w / img.w.max(1) as i32).min(area.h / img.h.max(1) as i32).max(1);
    let (w, h) = ((img.w as i32 * scale).min(area.w), (img.h as i32 * scale).min(area.h));
    let fitted = Rect::new(area.x + (area.w - w) / 2, area.y + (area.h - h) / 2, w, h);
    checker(c, fitted, 8);
    draw_image_fit(c, fitted, &img);
    let label =
        format!("Quick preview  ·  frame {} of {}  ·  let go of the key to stop", q.frame + 1, app.doc.frames.len());
    let row = Rect::new(view.x + 16, view.bottom() - 36, view.w - 32, 24);
    c.cv.text_mid(row.x, row, &label, FS_SMALL, th.text);
}

/// Draws `img` in `r` at the largest whole-number scale that fits, centred and keeping its shape, so pixel
/// art stays sharp. What does not fit is cut off.
fn draw_image_fit(c: &mut Ctx, r: Rect, img: &crate::doc::Image) {
    if img.w == 0 || img.h == 0 {
        return;
    }
    let pt = c.cv.sr(r);
    let scale = (pt.w / img.w as i32).min(pt.h / img.h as i32).max(1);
    let (w, h) = (img.w as i32 * scale, img.h as i32 * scale);
    let (ox, oy) = (pt.x + (pt.w - w) / 2, pt.y + (pt.h - h) / 2);
    let mut row = Vec::with_capacity(w.max(0) as usize);
    for y in 0..h {
        let py = oy + y;
        if py < pt.y || py >= pt.y + pt.h {
            continue;
        }
        row.clear();
        for x in 0..w {
            let px = ox + x;
            let p = img.get(x / scale, y / scale);
            row.push((px >= pt.x && px < pt.x + pt.w && p[3] > 0).then_some(p));
        }
        blend_row(c, ox, py, &row);
    }
}

fn thumbnail(c: &mut Ctx, r: Rect, doc: &Sprite, aspect: u32, frame: usize, layer: Option<usize>) {
    thumbnail_mapped(c, r, doc, aspect, frame, layer, None);
}

/// Like `thumbnail`, with each colour in `map` shown as the colour it maps to (palette cycling).
fn thumbnail_mapped(
    c: &mut Ctx,
    r: Rect,
    doc: &Sprite,
    aspect: u32,
    frame: usize,
    layer: Option<usize>,
    map: Option<&std::collections::HashMap<Rgba, Rgba>>,
) {
    let dw = (doc.w as u32 * aspect) as f32;
    let s = (r.w as f32 / dw).min(r.h as f32 / doc.h as f32);
    let fit_w = ((dw * s) as i32).max(1);
    let fit_h = ((doc.h as f32 * s) as i32).max(1);
    let t = Rect::new(r.x + (r.w - fit_w) / 2, r.y + (r.h - fit_h) / 2, fit_w, fit_h);
    checker(c, t, 4);
    // Sample at physical resolution so thumbnails stay sharp when scaled.
    let pt = c.cv.sr(t);
    let (sx, sy) = (pt.w as f32 / doc.w as f32, pt.h as f32 / doc.h as f32);
    let mut row = Vec::with_capacity(pt.w.max(0) as usize);
    for y in 0..pt.h {
        row.clear();
        for x in 0..pt.w {
            let dx = ((x as f32 + 0.5) / sx) as i32;
            let dy = ((y as f32 + 0.5) / sy) as i32;
            let mut p = match layer {
                Some(l) => doc.cel(frame, l).get(dx, dy),
                None => doc.sample_artwork(frame, dx, dy),
            };
            if let Some(&q) = map.and_then(|m| m.get(&p)) {
                p = q;
            }
            row.push((p[3] > 0).then_some(p));
        }
        blend_row(c, pt.x, pt.y + y, &row);
    }
}

// ------------------------------------------------------------------ layout

/// The panels that can be docked or floated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelKind {
    Layers,
    Frames,
    Palette,
    Preview,
    Tiles,
    History,
}

impl PanelKind {
    pub const ALL: [PanelKind; 6] = [
        PanelKind::Layers,
        PanelKind::Frames,
        PanelKind::Palette,
        PanelKind::Preview,
        PanelKind::Tiles,
        PanelKind::History,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PanelKind::Layers => "Layers",
            PanelKind::Frames => "Frames",
            PanelKind::Palette => "Palette",
            PanelKind::Preview => "Preview",
            PanelKind::Tiles => "Tiles",
            PanelKind::History => "History",
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    /// The letter this panel has in the saved layout order. Palette and Preview
    /// both start with P, so Preview uses V.
    fn letter(self) -> char {
        match self {
            PanelKind::Preview => 'V',
            _ => self.name().chars().next().unwrap_or('?'),
        }
    }

    fn from_letter(c: char) -> Option<Self> {
        PanelKind::ALL.into_iter().find(|k| k.letter() == c)
    }

    /// Size a panel gets when it's first floated.
    pub fn float_size(self) -> (i32, i32) {
        match self {
            PanelKind::Layers => (RIGHT_W, 280),
            PanelKind::Frames => (360, FRAMES_H),
            PanelKind::Palette => (RIGHT_W, 200),
            PanelKind::Preview => (240, 220),
            PanelKind::Tiles => (RIGHT_W, TILES_H),
            PanelKind::History => (RIGHT_W, HISTORY_H),
        }
    }
}

/// Where a panel lives: docked in the left or right column, or floating
/// over the canvas at a position and size (logical units).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dock {
    Left,
    Right,
    /// A row under the canvas, between the two columns.
    Bottom,
    Floating(Rect),
}

/// Panel placement, sizes and collapsed states. The current one is
/// remembered between sessions; named copies can be saved and restored from
/// the Window menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkspaceLayout {
    /// Width of the right-hand panel column.
    pub right_w: i32,
    /// Width of the left-hand panel column (shown when a panel is docked there).
    pub left_w: i32,
    /// Height of the Frames panel when docked; its thumbnails scale with it.
    pub frames_h: i32,
    /// Height of the docked Palette panel; 0 fits all of its colours.
    pub palette_h: i32,
    pub layers_collapsed: bool,
    pub frames_collapsed: bool,
    pub palette_collapsed: bool,
    pub preview_collapsed: bool,
    pub tiles_collapsed: bool,
    /// Height of the Tiles panel when docked.
    pub tiles_h: i32,
    pub history_collapsed: bool,
    /// Height of the History panel when docked.
    pub history_h: i32,
    /// Height of the row of panels docked at the bottom.
    pub bottom_h: i32,
    /// Panels that are hidden, indexed by `PanelKind`. A hidden panel keeps its dock.
    pub hidden: [bool; 6],
    /// Height of the Preview panel when docked.
    pub preview_h: i32,
    /// Where each panel is, indexed by `PanelKind`.
    pub dock: [Dock; 6],
    /// Top-to-bottom order of panels within their columns.
    pub order: [PanelKind; 6],
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        Self {
            right_w: RIGHT_W,
            left_w: RIGHT_W,
            frames_h: FRAMES_H,
            palette_h: 0,
            layers_collapsed: false,
            frames_collapsed: false,
            palette_collapsed: false,
            preview_collapsed: false,
            tiles_collapsed: false,
            tiles_h: TILES_H,
            history_collapsed: false,
            history_h: HISTORY_H,
            bottom_h: BOTTOM_H,
            // History starts hidden; View › Panels shows it.
            hidden: [false, false, false, false, false, true],
            preview_h: PREVIEW_H,
            // Preview floats in the canvas's top-left corner by default, clear of the row under the canvas.
            dock: [
                Dock::Right,
                Dock::Bottom,
                Dock::Right,
                Dock::Floating(Rect::new(72, 200, 210, 220)),
                Dock::Right,
                Dock::Right,
            ],
            order: PanelKind::ALL,
        }
    }
}

impl WorkspaceLayout {
    pub fn collapsed(&self, k: PanelKind) -> bool {
        match k {
            PanelKind::Layers => self.layers_collapsed,
            PanelKind::Frames => self.frames_collapsed,
            PanelKind::Palette => self.palette_collapsed,
            PanelKind::Preview => self.preview_collapsed,
            PanelKind::Tiles => self.tiles_collapsed,
            PanelKind::History => self.history_collapsed,
        }
    }

    pub fn toggle_collapsed(&mut self, k: PanelKind) {
        let c = match k {
            PanelKind::Layers => &mut self.layers_collapsed,
            PanelKind::Frames => &mut self.frames_collapsed,
            PanelKind::Palette => &mut self.palette_collapsed,
            PanelKind::Preview => &mut self.preview_collapsed,
            PanelKind::Tiles => &mut self.tiles_collapsed,
            PanelKind::History => &mut self.history_collapsed,
        };
        *c = !*c;
    }

    pub fn dock_of(&self, k: PanelKind) -> Dock {
        self.dock[k.index()]
    }

    pub fn is_hidden(&self, k: PanelKind) -> bool {
        self.hidden[k.index()]
    }

    pub fn toggle_hidden(&mut self, k: PanelKind) {
        let h = &mut self.hidden[k.index()];
        *h = !*h;
    }

    /// Docks `k` on `side`, before the `index`-th panel already there.
    pub fn dock_panel(&mut self, k: PanelKind, side: Dock, index: usize) {
        let side = frames_stay_off_the_sides(k, side);
        self.dock[k.index()] = side;
        let mut order: Vec<PanelKind> = self.order.iter().copied().filter(|&o| o != k).collect();
        let there: Vec<usize> = (0..order.len()).filter(|&i| self.dock[order[i].index()] == side).collect();
        let at = match there.get(index) {
            Some(&i) => i,
            None => there.last().map(|&i| i + 1).unwrap_or(order.len()),
        };
        order.insert(at, k);
        if let Ok(order) = order.try_into() {
            self.order = order;
        }
    }

    /// `272,166,0,01000,272,R;R;F:400:160:272:280,LFPV,200,200,11111,240`: right width, frames
    /// height, palette height, a digit per collapsed panel (layers, frames, palette, preview, tiles, history),
    /// left width, where each panel is (`R`, `L`, `B` or `F:x:y:w:h`), the panel order, the bottom row height,
    /// the Preview height, a digit per hidden panel, the Tiles height and the History height. Older settings have
    /// fewer parts.
    pub fn to_text(self) -> String {
        let flag = |b: bool| if b { '1' } else { '0' };
        let dock = |d: Dock| match d {
            Dock::Left => "L".to_string(),
            Dock::Right => "R".to_string(),
            Dock::Bottom => "B".to_string(),
            Dock::Floating(r) => format!("F:{}:{}:{}:{}", r.x, r.y, r.w, r.h),
        };
        format!(
            "{},{},{},{}{}{}{}{}{},{},{},{},{},{},{},{},{}",
            self.right_w,
            self.frames_h,
            self.palette_h,
            flag(self.layers_collapsed),
            flag(self.frames_collapsed),
            flag(self.palette_collapsed),
            flag(self.preview_collapsed),
            flag(self.tiles_collapsed),
            flag(self.history_collapsed),
            self.left_w,
            self.dock.map(dock).join(";"),
            self.order.iter().map(|k| k.letter()).collect::<String>(),
            self.bottom_h,
            self.preview_h,
            self.hidden.map(flag).iter().collect::<String>(),
            self.tiles_h,
            self.history_h,
        )
    }

    pub fn parse(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.trim().split(',').collect();
        // Four parts, or seven to twelve: each newer part is added at the end.
        let (w, f, p, flags) = match parts[..] {
            [w, f, p, flags, ..] if matches!(parts.len(), 4 | 7..=12) => (w, f, p, flags),
            _ => return None,
        };
        // Three flags in layouts saved before Preview existed, four before Tiles, five before History, six after.
        let flags: Vec<bool> = flags.chars().map(|c| c == '1').collect();
        let (layers, frames, palette, preview, tiles, history) = match flags[..] {
            [a, b, c] => (a, b, c, false, false, false),
            [a, b, c, d] => (a, b, c, d, false, false),
            [a, b, c, d, e] => (a, b, c, d, e, false),
            [a, b, c, d, e, f] => (a, b, c, d, e, f),
            _ => return None,
        };
        let mut l = Self {
            right_w: w.parse().ok()?,
            frames_h: f.parse().ok()?,
            palette_h: p.parse().ok()?,
            layers_collapsed: layers,
            frames_collapsed: frames,
            palette_collapsed: palette,
            preview_collapsed: preview,
            tiles_collapsed: tiles,
            history_collapsed: history,
            ..Self::default()
        };
        if let Some(b) = parts.get(7) {
            l.bottom_h = b.parse().ok()?;
        }
        if let Some(h) = parts.get(8) {
            l.preview_h = h.parse().ok()?;
        }
        if let Some(h) = parts.get(9) {
            let mut flags: Vec<bool> = h.chars().map(|c| c == '1').collect();
            // Layouts saved before Tiles or History existed have fewer flags; the missing panels take their
            // defaults, so History stays hidden until it is turned on.
            if flags.len() > PanelKind::ALL.len() {
                return None;
            }
            let defaults = Self::default().hidden;
            while flags.len() < PanelKind::ALL.len() {
                flags.push(defaults[flags.len()]);
            }
            l.hidden = flags.try_into().ok()?;
        }
        if let Some(t) = parts.get(10) {
            l.tiles_h = t.parse().ok()?;
        }
        if let Some(t) = parts.get(11) {
            l.history_h = t.parse().ok()?;
        }
        if let [_, _, _, _, left, docks, order, ..] = parts[..] {
            l.left_w = left.parse().ok()?;
            let mut docks: Vec<Dock> = docks
                .split(';')
                .map(|d| match d {
                    "L" => Some(Dock::Left),
                    "R" => Some(Dock::Right),
                    "B" => Some(Dock::Bottom),
                    _ => {
                        let n: Vec<i32> =
                            d.strip_prefix("F:")?.split(':').map(|v| v.parse().ok()).collect::<Option<_>>()?;
                        let [x, y, w, h] = n[..] else { return None };
                        Some(Dock::Floating(Rect::new(x, y, w, h)))
                    }
                })
                .collect::<Option<_>>()?;
            // Layouts saved before Preview or Tiles existed have fewer docks; the missing panels take their defaults.
            let defaults = Self::default().dock;
            while docks.len() < PanelKind::ALL.len() {
                docks.push(defaults[docks.len()]);
            }
            l.dock = docks.try_into().ok()?;
            // A saved layout may have Frames at a side from before this rule.
            let frames = l.dock[PanelKind::Frames.index()];
            l.dock[PanelKind::Frames.index()] = frames_stay_off_the_sides(PanelKind::Frames, frames);
            let mut order: Vec<PanelKind> = order.chars().map(PanelKind::from_letter).collect::<Option<_>>()?;
            // Panels added since the layout was saved go at the end of the order.
            for k in PanelKind::ALL {
                if !order.contains(&k) {
                    order.push(k);
                }
            }
            l.order = order.try_into().ok()?;
        }
        Some(l)
    }
}

/// A divider: the width of a panel column, or the boundary between two
/// stacked panels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SplitKind {
    LeftColumn,
    RightColumn,
    /// The edge between the canvas and the bottom row.
    BottomRow,
    Between(PanelKind, PanelKind),
}

/// A divider being dragged: which one, the pointer coordinate it started at,
/// and the sizes then.
#[derive(Clone, Copy, Debug)]
pub struct SplitDrag {
    pub kind: SplitKind,
    pub start: i32,
    pub left_w: i32,
    pub right_w: i32,
    pub frames_h: i32,
    pub palette_h: i32,
    pub bottom_h: i32,
    pub preview_h: i32,
    pub tiles_h: i32,
    pub history_h: i32,
}

/// A panel header being dragged (to dock or float the panel) or a floating
/// panel's corner being dragged (to resize it).
#[derive(Clone, Copy, Debug)]
pub struct PanelDrag {
    pub kind: PanelKind,
    pub start: (i32, i32),
    /// Pointer position relative to the panel's top-left corner.
    pub grab: (i32, i32),
    pub size: (i32, i32),
    /// Moved far enough to be a drag rather than a click.
    pub moving: bool,
    pub resizing: bool,
}

struct Split {
    rect: Rect,
    kind: SplitKind,
}

struct Layout {
    menubar: Rect,
    toolbar: Rect,
    options: Rect,
    tools: Rect,
    view: Rect,
    status: Rect,
    /// Document tabs, above the canvas.
    tabs: Rect,
    /// Every panel and where it's drawn, docked ones first, then floating.
    panels: Vec<(PanelKind, Rect)>,
    /// The panel columns, when they hold panels.
    left: Option<Rect>,
    right: Option<Rect>,
    /// The row of panels docked at the bottom, between the columns.
    bottom: Option<Rect>,
    splits: Vec<Split>,
}

const PAL_COLS: i32 = 8;
const PAL_GAP: i32 = 5;
/// Swatch size when the palette is docked in the bottom row.
const BOTTOM_SWATCH: i32 = 12;
const RIGHT_W: i32 = 272;
const RIGHT_MIN: i32 = 220;
const RIGHT_MAX: i32 = 560;
/// Frames panel chrome: header, padding, controls row and the frame labels.
const FRAMES_H: i32 = 166;
const FRAMES_MIN: i32 = 144;
const FRAMES_MAX: i32 = 256;
/// Shortest the Frames panel gets in Advanced view, so a couple of rows of the grid show.
const FRAMES_ADV_MIN: i32 = 240;
const LAYERS_MIN: i32 = HEAD + 70 + 40;
/// Tiles panel: its height when docked, and the least and most it gets. The smallest shows one row of tiles.
const TILES_H: i32 = 240;
const TILES_MIN: i32 = HEAD + 80;
const TILES_MAX: i32 = 720;
/// Height of the History panel when docked, and its limits.
const HISTORY_H: i32 = 220;
const HISTORY_MIN: i32 = HEAD + 60;
const HISTORY_MAX: i32 = 720;
const TAB_H: i32 = 32;
/// The bottom row of panels: default and smallest height.
const BOTTOM_H: i32 = 200;
const BOTTOM_MIN: i32 = HEAD + 60;
/// Tallest the bottom row can be; the canvas keeps its minimum height.
const BOTTOM_MAX_ROW: i32 = 2000;
/// Canvas height kept free when the bottom row is made taller.
const CANVAS_H_MIN: i32 = 160;
/// How far above the bottom edge of the canvas a panel must be dropped to dock there when no bottom row exists.
const BOTTOM_ZONE: i32 = 56;
/// Canvas space kept free when the panel columns are widened.
const CANVAS_MIN: i32 = 240;

/// Swatch size and columns for the palette: in a column the swatches fill the width,
/// in the bottom row they are small and pack in more columns.
fn palette_grid(bottom: bool, panel_w: i32) -> (i32, i32) {
    if bottom {
        let cols = ((panel_w - 20 + PAL_GAP) / (BOTTOM_SWATCH + PAL_GAP)).max(1);
        (BOTTOM_SWATCH, cols)
    } else {
        // As many columns as fit at the largest swatch size, but at least PAL_COLS;
        // then the swatches grow to fill the width, up to SWATCH_MAX.
        let cols = ((panel_w - 20 + PAL_GAP) / (SWATCH_MAX + PAL_GAP)).max(PAL_COLS);
        let s = ((panel_w - 20 - (cols - 1) * PAL_GAP) / cols).min(SWATCH_MAX);
        (s, cols)
    }
}

/// Where each swatch sits in the palette grid, with headings. A section starts a new row, and a named
/// section takes a row of its own for its heading. Returns the cell (row, column) of every swatch and then
/// of the add button after the last one, the headings as (row, name), and the rows the grid needs.
/// The grid of a palette: each swatch's cell, the headings, and the rows needed (see `palette_slots`).
type PaletteLayout = (Vec<(i32, i32)>, Vec<(i32, String)>, i32);

fn palette_slots(len: usize, cols: i32, sections: &[crate::doc::PaletteSection]) -> PaletteLayout {
    let cols = cols.max(1);
    let (mut row, mut col) = (0, 0);
    let mut slots = Vec::with_capacity(len + 1);
    let mut heads = Vec::new();
    for i in 0..=len {
        if let Some(sec) = sections.iter().find(|s| s.start == i) {
            if col != 0 {
                row += 1;
                col = 0;
            }
            if !sec.name.is_empty() {
                heads.push((row, sec.name.clone()));
                row += 1;
            }
        }
        slots.push((row, col));
        col += 1;
        if col == cols {
            col = 0;
            row += 1;
        }
    }
    let rows = if col == 0 { row } else { row + 1 };
    (slots, heads, rows)
}

/// Largest a palette swatch gets, however wide its panel is.
const SWATCH_MAX: i32 = 20;
/// Fewest swatch rows the palette can be dragged to show, however few colours it holds.
const PAL_ROWS_MIN: i32 = 6;

impl Layout {
    fn new(app: &App, w: i32, h: i32) -> Self {
        let lay = &app.panels.layout;
        // With no sprite open (the start page), the tools, panels, tab bar and status bar are hidden.
        let home = app.start_page;
        let menubar = Rect::new(0, 0, w, 48);
        let toolbar = Rect::new(8, menubar.bottom() + 8, w - 16, 44);
        let options = Rect::new(8, toolbar.bottom() + 6, w - 16, 34);
        let status = Rect::new(0, h - 28, w, 28);
        let top = if home { menubar.bottom() + 8 } else { options.bottom() + 8 };
        let bottom = if home { h - 8 } else { status.y - 8 };
        let tools = Rect::new(8, top, 52, bottom - top);

        let column = |side: Dock| -> Vec<PanelKind> {
            if home {
                return Vec::new();
            }
            lay.order.iter().copied().filter(|&k| lay.dock_of(k) == side && !lay.is_hidden(k)).collect()
        };
        let (left_ps, right_ps) = (column(Dock::Left), column(Dock::Right));
        let (mut x0, mut x1) = if home { (8, w - 8) } else { (tools.right() + 8, w - 8) };
        // Column widths, narrowed if the canvas would get too small.
        let mut right_w = if right_ps.is_empty() { 0 } else { lay.right_w.clamp(RIGHT_MIN, RIGHT_MAX) };
        let mut left_w = if left_ps.is_empty() { 0 } else { lay.left_w.clamp(RIGHT_MIN, RIGHT_MAX) };
        let gaps = 8 * (!left_ps.is_empty() as i32 + !right_ps.is_empty() as i32);
        let mut over = right_w + left_w + gaps + CANVAS_MIN - (x1 - x0);
        for width in [&mut right_w, &mut left_w] {
            if over > 0 && *width > 0 {
                let cut = over.min(*width - RIGHT_MIN);
                *width -= cut;
                over -= cut;
            }
        }
        let mut panels = Vec::new();
        let mut splits = Vec::new();
        let left = (!left_ps.is_empty()).then(|| Rect::new(x0, top, left_w, bottom - top));
        let right = (!right_ps.is_empty()).then(|| Rect::new(x1 - right_w, top, right_w, bottom - top));
        if let Some(l) = left {
            splits.push(Split { rect: Rect::new(l.right(), top, 8, bottom - top), kind: SplitKind::LeftColumn });
            stack_panels(app, l, &left_ps, &mut panels, &mut splits);
            x0 = l.right() + 8;
        }
        if let Some(r) = right {
            splits.push(Split { rect: Rect::new(r.x - 8, top, 8, bottom - top), kind: SplitKind::RightColumn });
            stack_panels(app, r, &right_ps, &mut panels, &mut splits);
            x1 = r.x - 8;
        }
        // The bottom row sits under the canvas, between the columns.
        let bottom_ps = column(Dock::Bottom);
        // With every bottom panel minimised the row shrinks to their headers, and the canvas takes the rest.
        let all_collapsed = bottom_ps.iter().all(|&k| lay.collapsed(k));
        let band_h = if bottom_ps.is_empty() {
            0
        } else if all_collapsed {
            HEAD
        } else {
            lay.bottom_h.clamp(BOTTOM_MIN, (bottom - top - TAB_H - 4 - CANVAS_H_MIN).max(BOTTOM_MIN))
        };
        let band = (band_h > 0).then(|| Rect::new(x0, bottom - band_h, x1 - x0, band_h));
        let tabs = Rect::new(x0, top, x1 - x0, TAB_H);
        let view_bottom = band.map(|b| b.y - 8).unwrap_or(bottom);
        let view = if home {
            Rect::new(x0, top, x1 - x0, view_bottom - top)
        } else {
            Rect::new(x0, top + TAB_H + 4, x1 - x0, view_bottom - top - TAB_H - 4)
        };
        if let Some(b) = band {
            let n = bottom_ps.len() as i32;
            let pw = ((b.w - 8 * (n - 1)) / n).max(40);
            for (i, &k) in bottom_ps.iter().enumerate() {
                // A minimised panel sinks to the bottom edge of the row.
                let (h, y) = if lay.collapsed(k) { (HEAD, b.bottom() - HEAD) } else { (b.h, b.y) };
                panels.push((k, Rect::new(b.x + i as i32 * (pw + 8), y, pw, h)));
            }
            if !all_collapsed {
                splits.push(Split { rect: Rect::new(b.x, b.y - 8, b.w, 8), kind: SplitKind::BottomRow });
            }
        }

        // Floating panels stay inside the window.
        for k in lay.order {
            if lay.is_hidden(k) || home {
                continue;
            }
            if let Dock::Floating(r) = lay.dock_of(k) {
                let fw = r.w.clamp(RIGHT_MIN, (w - 16).max(RIGHT_MIN));
                let fh = if lay.collapsed(k) { HEAD } else { r.h.clamp(HEAD + 60, (h - 80).max(HEAD + 60)) };
                let fx = r.x.clamp(0, (w - 80).max(0));
                let fy = r.y.clamp(menubar.bottom(), (h - HEAD - 4).max(menubar.bottom()));
                panels.push((k, Rect::new(fx, fy, fw, fh)));
            }
        }
        Self { menubar, toolbar, options, tools, view, status, tabs, panels, left, right, bottom: band, splits }
    }

    fn rect_of(&self, k: PanelKind) -> Option<Rect> {
        self.panels.iter().find(|(p, _)| *p == k).map(|(_, r)| *r)
    }
}

/// Stacks docked panels in a column. Layers takes the leftover height,
/// Frames uses its set height, and the palette fits its colours; when space
/// runs short the palette shrinks first, then the frames.
fn stack_panels(
    app: &App,
    col: Rect,
    order: &[PanelKind],
    panels: &mut Vec<(PanelKind, Rect)>,
    splits: &mut Vec<Split>,
) {
    let lay = &app.panels.layout;
    // Minimised panels sink to the bottom of the column; the open ones keep their order above them.
    let ps: Vec<PanelKind> = order
        .iter()
        .copied()
        .filter(|&k| !lay.collapsed(k))
        .chain(order.iter().copied().filter(|&k| lay.collapsed(k)))
        .collect();
    let ps = &ps[..];
    let (s, cols) = palette_grid(false, col.w);
    let rows = palette_slots(app.palette.len(), cols, &app.doc.palette_sections).2;
    let pal_fit = HEAD + 10 + rows * (s + PAL_GAP) + 6;
    let pal_min = (HEAD + 10 + s + PAL_GAP + 6).min(pal_fit);
    // The palette can be dragged taller than its colours need, so there is room to add more.
    let pal_max = pal_fit.max(HEAD + 10 + PAL_ROWS_MIN * (s + PAL_GAP) + 6);
    let mut heights: Vec<i32> = ps
        .iter()
        .map(|&k| match (k, lay.collapsed(k)) {
            (_, true) => HEAD,
            (PanelKind::Layers, false) => LAYERS_MIN,
            (PanelKind::Frames, false) => {
                let min = if app.frames_advanced { FRAMES_ADV_MIN } else { FRAMES_MIN };
                lay.frames_h.clamp(min, FRAMES_MAX.max(min))
            }
            (PanelKind::Palette, false) if lay.palette_h == 0 => pal_fit,
            (PanelKind::Palette, false) => lay.palette_h.clamp(pal_min, pal_max),
            (PanelKind::Preview, false) => lay.preview_h.clamp(HEAD + 60, PREVIEW_MAX),
            (PanelKind::Tiles, false) => lay.tiles_h.clamp(TILES_MIN, TILES_MAX),
            (PanelKind::History, false) => lay.history_h.clamp(HISTORY_MIN, HISTORY_MAX),
        })
        .collect();
    let avail = col.h - 8 * (ps.len() as i32 - 1).max(0);
    let mut over = heights.iter().sum::<i32>() - avail;
    for (kind, min) in [
        (PanelKind::Palette, pal_min),
        (PanelKind::Frames, FRAMES_MIN),
        (PanelKind::Preview, HEAD + 60),
        (PanelKind::Tiles, TILES_MIN),
        (PanelKind::History, HISTORY_MIN),
    ] {
        if let Some(i) = ps.iter().position(|&k| k == kind && !lay.collapsed(k)) {
            if over > 0 {
                let cut = over.min(heights[i] - min).max(0);
                heights[i] -= cut;
                over -= cut;
            }
        }
    }
    if let Some(i) = ps.iter().position(|&k| k == PanelKind::Layers && !lay.collapsed(k)) {
        if over < 0 {
            heights[i] -= over;
        }
    }
    let mut y = col.y;
    for (i, &k) in ps.iter().enumerate() {
        let r = Rect::new(col.x, y, col.w, heights[i]);
        panels.push((k, r));
        if let Some(&next) = ps.get(i + 1) {
            if !lay.collapsed(k) && !lay.collapsed(next) {
                splits.push(Split { rect: Rect::new(col.x, r.bottom(), col.w, 8), kind: SplitKind::Between(k, next) });
            }
        }
        y = r.bottom() + 8;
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
    let horizontal = |k: SplitKind| matches!(k, SplitKind::LeftColumn | SplitKind::RightColumn);
    if let Some(d) = app.panels.split {
        if c.inp.down[0] {
            let l = &mut app.panels.layout;
            let (dx, dy) = (c.inp.mx - d.start, c.inp.my - d.start);
            match d.kind {
                SplitKind::RightColumn => l.right_w = (d.right_w - dx).clamp(RIGHT_MIN, RIGHT_MAX),
                SplitKind::LeftColumn => l.left_w = (d.left_w + dx).clamp(RIGHT_MIN, RIGHT_MAX),
                SplitKind::BottomRow => l.bottom_h = (d.bottom_h - dy).clamp(BOTTOM_MIN, BOTTOM_MAX_ROW),
                SplitKind::Between(above, below) => {
                    // The panels with a set height change; Layers takes up the rest.
                    for (k, delta) in [(above, dy), (below, -dy)] {
                        match k {
                            PanelKind::Frames => l.frames_h = (d.frames_h + delta).clamp(FRAMES_MIN, FRAMES_MAX),
                            PanelKind::Palette => l.palette_h = (d.palette_h + delta).max(1),
                            PanelKind::Preview => l.preview_h = (d.preview_h + delta).clamp(HEAD + 60, PREVIEW_MAX),
                            PanelKind::Tiles => l.tiles_h = (d.tiles_h + delta).clamp(TILES_MIN, TILES_MAX),
                            PanelKind::History => l.history_h = (d.history_h + delta).clamp(HISTORY_MIN, HISTORY_MAX),
                            PanelKind::Layers => {}
                        }
                    }
                }
            }
        } else {
            app.panels.split = None;
            app.settings_dirty = true;
        }
    }
    for sp in &lay.splits {
        let r = sp.rect;
        let dragging = app.panels.split.is_some_and(|d| d.kind == sp.kind);
        let style = if horizontal(sp.kind) { CursorStyle::ResizeLeftRight } else { CursorStyle::ResizeUpDown };
        if c.hover(r) || dragging {
            c.cursor_in(r, style, dragging);
            let line =
                if horizontal(sp.kind) { Rect::new(r.x + 3, r.y, 2, r.h) } else { Rect::new(r.x, r.y + 3, r.w, 2) };
            c.cv.fill(line, if dragging { th.accent } else { th.border });
        }
        c.tip(r, "Drag to resize · double-click to reset");
        if c.click(r) {
            let l = &mut app.panels.layout;
            if c.inp.double {
                match sp.kind {
                    SplitKind::RightColumn => l.right_w = RIGHT_W,
                    SplitKind::LeftColumn => l.left_w = RIGHT_W,
                    SplitKind::BottomRow => l.bottom_h = BOTTOM_H,
                    SplitKind::Between(..) => {
                        l.frames_h = FRAMES_H;
                        l.palette_h = 0;
                        l.preview_h = PREVIEW_H;
                        l.tiles_h = TILES_H;
                        l.history_h = HISTORY_H;
                    }
                }
                app.settings_dirty = true;
            } else {
                let height = |k| lay.rect_of(k).map(|r| r.h).unwrap_or(0);
                app.panels.split = Some(SplitDrag {
                    kind: sp.kind,
                    start: if horizontal(sp.kind) { c.inp.mx } else { c.inp.my },
                    left_w: lay.left.map(|r| r.w).unwrap_or(l.left_w),
                    right_w: lay.right.map(|r| r.w).unwrap_or(l.right_w),
                    frames_h: height(PanelKind::Frames),
                    palette_h: height(PanelKind::Palette),
                    bottom_h: lay.bottom.map(|r| r.h).unwrap_or(l.bottom_h),
                    preview_h: height(PanelKind::Preview),
                    tiles_h: height(PanelKind::Tiles),
                    history_h: height(PanelKind::History),
                });
            }
        }
    }
}

/// Where a dragged panel would land: a column and the position in it, or
/// `None` to float.
/// Frames docks only under the canvas or floats, so a side column never takes it.
fn frames_stay_off_the_sides(k: PanelKind, side: Dock) -> Dock {
    match side {
        Dock::Left | Dock::Right if k == PanelKind::Frames => Dock::Bottom,
        _ => side,
    }
}

fn drop_target(app: &App, lay: &Layout, k: PanelKind, mx: i32, my: i32) -> Option<(Dock, usize)> {
    // A column that's empty still accepts panels near its window edge.
    let left = lay.left.map(|r| r.inset(-12)).unwrap_or(Rect::new(lay.tools.right(), lay.view.y, 64, lay.view.h));
    let right = lay.right.map(|r| r.inset(-12)).unwrap_or(Rect::new(lay.view.right() - 56, lay.view.y, 64, lay.view.h));
    // The bottom row, or the bottom edge of the canvas when there's no row yet.
    let bottom = lay.bottom.map(|r| r.inset(-12)).unwrap_or(Rect::new(
        lay.view.x,
        lay.view.bottom() - BOTTOM_ZONE,
        lay.view.w,
        BOTTOM_ZONE,
    ));
    let side = if left.contains(mx, my) {
        Dock::Left
    } else if right.contains(mx, my) {
        Dock::Right
    } else if bottom.contains(mx, my) {
        Dock::Bottom
    } else {
        return None;
    };
    if frames_stay_off_the_sides(k, side) != side {
        return None;
    }
    // Along a column the index counts panels above the pointer; along the bottom row, panels left of it.
    let lay_ws = &app.panels.layout;
    let index = lay_ws
        .order
        .iter()
        .filter(|&&p| p != k && lay_ws.dock_of(p) == side)
        .filter(|&&p| {
            lay.rect_of(p).is_some_and(|r| if side == Dock::Bottom { r.x + r.w / 2 < mx } else { r.y + r.h / 2 < my })
        })
        .count();
    Some((side, index))
}

/// Follows a panel header drag (dock, reorder or float the panel), a
/// floating panel's resize, or a plain click on a header (collapse it).
fn track_panel_drag(app: &mut App, c: &mut Ctx, lay: &Layout) {
    let th = c.th;
    let Some(mut d) = app.panels.panel_drag else { return };
    let (mx, my) = (c.inp.mx, c.inp.my);
    let floating = matches!(app.panels.layout.dock_of(d.kind), Dock::Floating(_));
    if c.inp.down[0] {
        if !d.moving && (mx - d.start.0).abs() + (my - d.start.1).abs() > 6 {
            d.moving = true;
        }
        if d.resizing {
            if let Dock::Floating(r) = app.panels.layout.dock_of(d.kind) {
                let size = (d.size.0 + mx - d.start.0, d.size.1 + my - d.start.1);
                app.panels.layout.dock[d.kind.index()] = Dock::Floating(Rect::new(r.x, r.y, size.0, size.1));
            }
            c.cursor = CursorStyle::ResizeNwSe;
        } else if d.moving {
            c.cursor = CursorStyle::ResizeAll;
            match drop_target(app, lay, d.kind, mx, my) {
                Some((side, index)) => {
                    // Show where the panel would dock.
                    let col = match side {
                        Dock::Left => lay.left,
                        Dock::Bottom => lay.bottom,
                        _ => lay.right,
                    };
                    let others: Vec<Rect> = app
                        .panels
                        .layout
                        .order
                        .iter()
                        .filter(|&&p| p != d.kind && app.panels.layout.dock_of(p) == side)
                        .filter_map(|&p| lay.rect_of(p))
                        .collect();
                    match col {
                        Some(col) if side == Dock::Bottom => {
                            let x = match others.get(index) {
                                Some(r) => r.x - 4,
                                None => others.last().map(|r| r.right() + 4).unwrap_or(col.x + 2),
                            };
                            c.cv.fill_round(Rect::new(x - 2, col.y, 4, col.h), 2, th.accent);
                        }
                        Some(col) => {
                            let y = match others.get(index) {
                                Some(r) => r.y - 4,
                                None => others.last().map(|r| r.bottom() + 4).unwrap_or(col.y + 2),
                            };
                            c.cv.fill_round(Rect::new(col.x, y - 2, col.w, 4), 2, th.accent);
                        }
                        None => {
                            let zone = match side {
                                Dock::Left => Rect::new(lay.view.x, lay.view.y, RIGHT_W, lay.view.h),
                                Dock::Bottom => {
                                    Rect::new(lay.view.x, lay.view.bottom() - BOTTOM_ZONE, lay.view.w, BOTTOM_ZONE)
                                }
                                _ => Rect::new(lay.view.right() - RIGHT_W, lay.view.y, RIGHT_W, lay.view.h),
                            };
                            c.cv.blend_fill(zone, th.accent, 60);
                            c.cv.stroke(zone, th.accent);
                        }
                    }
                }
                None if floating => {
                    let r = Rect::new(mx - d.grab.0, my - d.grab.1, d.size.0, d.size.1);
                    app.panels.layout.dock[d.kind.index()] = Dock::Floating(r);
                }
                None => {
                    let ghost = Rect::new(mx - d.grab.0, my - d.grab.1, d.size.0, d.size.1);
                    c.cv.blend_fill(ghost, th.accent, 40);
                    c.cv.stroke(ghost, th.accent);
                }
            }
        }
        app.panels.panel_drag = Some(d);
        return;
    }
    app.panels.panel_drag = None;
    let l = &mut app.panels.layout;
    if d.resizing {
        app.settings_dirty = true;
    } else if !d.moving {
        l.toggle_collapsed(d.kind);
        app.settings_dirty = true;
    } else {
        match drop_target(app, lay, d.kind, mx, my) {
            Some((side, index)) => app.panels.layout.dock_panel(d.kind, side, index),
            None if !floating => {
                let r = Rect::new(mx - d.grab.0, my - d.grab.1, d.size.0, d.size.1);
                app.panels.layout.dock[d.kind.index()] = Dock::Floating(r);
            }
            None => {}
        }
        app.settings_dirty = true;
    }
}

/// A press on a panel's header: a click collapses it, a drag moves it.
fn begin_panel_drag(app: &mut App, c: &Ctx, kind: PanelKind, r: Rect) {
    let size = if app.panels.layout.collapsed(kind) { (r.w, kind.float_size().1) } else { (r.w, r.h) };
    app.panels.panel_drag = Some(PanelDrag {
        kind,
        start: (c.inp.mx, c.inp.my),
        grab: (c.inp.mx - r.x, c.inp.my - r.y),
        size,
        moving: false,
        resizing: false,
    });
}

/// The Tiles panel: the tiles of the tilemap layer, with the controls that turn the chosen one.
fn tiles_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    let collapsed = app.panels.layout.tiles_collapsed;
    let (h, b, _, _) = panel_header_extras(
        c,
        r,
        Icon::Tile,
        "Tiles",
        if collapsed { Icon::Plus } else { Icon::Minus },
        if collapsed { "Expand" } else { "Collapse" },
        &[],
    );
    if b {
        app.panels.layout.toggle_collapsed(PanelKind::Tiles);
    } else if h {
        begin_panel_drag(app, c, PanelKind::Tiles, r);
    }
    if collapsed {
        return;
    }
    let body = Rect::new(r.x + 8, r.y + HEAD + 8, r.w - 16, (r.h - HEAD - 16).max(0));
    let (tiles, props) = match app.doc.tileset.as_ref() {
        None => {
            let first = Rect::new(body.x, body.y, body.w, 18);
            let second = Rect::new(body.x, body.y + 20, body.w, 18);
            c.cv.text_mid(body.x, first, "Make a tilemap layer first:", FS_SMALL, th.dim);
            c.cv.text_mid(body.x, second, "Layer › Convert to Tilemap…", FS_SMALL, th.dim);
            return;
        }
        Some(ts) => (ts.tiles.clone(), ts.props.clone()),
    };
    // The turn buttons sit under the grid.
    const TURN_H: i32 = 30;
    const GAP: i32 = 6;
    let grid = Rect::new(body.x, body.y, body.w, (body.h - TURN_H - GAP).max(0));
    let turns_row = Rect::new(body.x, grid.bottom() + GAP, body.w, TURN_H);

    // Tiles fill rows of square cells: as many columns as fit at the smallest size, the cells growing to the width.
    const CELL_MIN: i32 = 24;
    const CELL_MAX: i32 = 48;
    const CELL_GAP: i32 = 6;
    let cols = ((grid.w + CELL_GAP) / (CELL_MIN + CELL_GAP)).max(1);
    let cell = ((grid.w - (cols - 1) * CELL_GAP) / cols).clamp(1, CELL_MAX);
    let step = cell + CELL_GAP;
    let rows = (tiles.len() as i32 + cols - 1) / cols;
    let visible = ((grid.h + CELL_GAP) / step).max(1);
    let last_row = (rows - visible).max(0);
    let wheel = c.take_wheel(grid);
    if wheel != 0.0 {
        let by = if wheel > 0.0 { -1 } else { 1 };
        app.panels.tiles_scroll = (app.panels.tiles_scroll as i32 + by).clamp(0, last_row) as usize;
    }
    app.panels.tiles_scroll = app.panels.tiles_scroll.min(last_row as usize);
    if last_row > 0 {
        c.tip(grid, "Scroll with the mouse wheel for more tiles");
    }

    // The chosen tile is outlined and shows the turn it will be placed with.
    let chosen = crate::tilemap::tile_index(app.tile_brush) as usize;
    let first = app.panels.tiles_scroll * cols as usize;
    let on_screen = (visible * cols) as usize;
    for (n, (i, tile)) in tiles.iter().enumerate().skip(first).take(on_screen).enumerate() {
        let (col, row) = (n as i32 % cols, n as i32 / cols);
        let cell_r = Rect::new(grid.x + col * step, grid.y + row * step, cell, cell);
        let is_chosen = chosen == i;
        if is_chosen {
            c.cv.fill_round(cell_r.inset(-2), 4, th.accent);
        }
        let turned = is_chosen.then(|| crate::tilemap::orient(tile, app.tile_brush));
        image_thumb(c, cell_r, turned.as_ref().unwrap_or(tile));
        let tip = match (i, props.get(&(i as u32))) {
            (0, _) => "Empty tile".to_string(),
            (_, Some(p)) => format!("Tile {i}: {}{}", p.name, if p.solid { " (solid)" } else { "" }),
            _ => format!("Tile {i}"),
        };
        c.tip(cell_r, &format!("{tip}  ·  Right-click to name it"));
        if c.rclick(cell_r) && i != 0 {
            let p = props.get(&(i as u32)).cloned().unwrap_or_default();
            let solid = if p.solid { "yes" } else { "no" };
            app.modal =
                Some(crate::app::Modal::new(ModalKind::TileProperties(i as u32), vec![p.name, solid.to_string()]));
        }
        if c.click(cell_r) {
            app.tile_brush = i as u32 | (app.tile_brush & !crate::tilemap::TILE_MASK);
            app.tool = Tool::Tile;
        }
    }

    let turns = [
        ("Flip H", Cmd::TileFlipX, "Flip the tile left to right"),
        ("Flip V", Cmd::TileFlipY, "Flip the tile top to bottom"),
        ("Rotate", Cmd::TileRotate, "Turn the tile a quarter clockwise"),
        ("Fill", Cmd::TileFill, "Fill every cell of this frame's tilemap with the chosen tile"),
    ];
    let bw = ((turns_row.w - 3 * GAP) / 4).max(1);
    for (n, (label, cmd, tip)) in turns.into_iter().enumerate() {
        let b = Rect::new(turns_row.x + n as i32 * (bw + GAP), turns_row.y, bw, turns_row.h);
        c.tip(b, tip);
        if text_button(c, b, label, false) {
            c.cmds.push(cmd);
        }
    }
}

/// The History panel: the undo history, newest first. The current state is highlighted, steps on a branch
/// that was left are marked ↳ and dimmed, and clicking a step goes to it.
fn history_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    let collapsed = app.panels.layout.history_collapsed;
    let (h, b, _, _) = panel_header_extras(
        c,
        r,
        Icon::Undo,
        "History",
        if collapsed { Icon::Plus } else { Icon::Minus },
        if collapsed { "Expand" } else { "Collapse" },
        &[],
    );
    if b {
        app.panels.layout.toggle_collapsed(PanelKind::History);
    } else if h {
        begin_panel_drag(app, c, PanelKind::History, r);
    }
    if collapsed {
        return;
    }
    let body = Rect::new(r.x + 6, r.y + HEAD + 6, r.w - 12, (r.h - HEAD - 12).max(0));
    let rows: Vec<crate::history::HistoryEntry> = app.history.entries(usize::MAX).into_iter().rev().collect();
    if rows.is_empty() {
        let line = Rect::new(body.x + 2, body.y, body.w, 18);
        c.cv.text_mid(line.x, line, "No steps yet", FS_SMALL, th.dim);
        return;
    }
    const ROW: i32 = 20;
    let visible = (body.h / ROW).max(1) as usize;
    let last = rows.len().saturating_sub(visible);
    let wheel = c.take_wheel(body);
    if wheel != 0.0 {
        let by: i32 = if wheel > 0.0 { -1 } else { 1 };
        app.panels.history_scroll = (app.panels.history_scroll as i32 + by).clamp(0, last as i32) as usize;
    }
    app.panels.history_scroll = app.panels.history_scroll.min(last);
    for (n, e) in rows.iter().skip(app.panels.history_scroll).take(visible).enumerate() {
        let row = Rect::new(body.x, body.y + n as i32 * ROW, body.w, ROW - 2);
        let can_go = !e.current && e.node != usize::MAX;
        if e.current {
            c.cv.fill_round(row, 4, th.accent);
        } else if can_go && c.hover(row) {
            c.cv.fill_round(row, 4, th.button_hover);
        }
        let colour = if e.current {
            th.on_accent
        } else if e.off_path {
            th.dim
        } else {
            th.text
        };
        let indent = e.depth.min(10) as i32 * 4;
        let text = if e.off_path { format!("↳ {}", e.label) } else { e.label.to_string() };
        c.cv.text_mid(row.x + 6 + indent, row, &text, FS_SMALL, colour);
        if can_go {
            c.tip(row, "Go to this step");
            if c.click(row) {
                c.cmds.push(Cmd::HistoryGoto(e.node));
            }
        }
    }
}

fn draw_panel(app: &mut App, c: &mut Ctx, kind: PanelKind, r: Rect) {
    match kind {
        PanelKind::Layers => layers_panel(app, c, r),
        PanelKind::Frames => frames_panel(app, c, r),
        PanelKind::Palette => palette_panel(app, c, r),
        PanelKind::Preview => preview_panel(app, c, r),
        PanelKind::Tiles => tiles_panel(app, c, r),
        PanelKind::History => history_panel(app, c, r),
    }
}

/// Height of the Preview panel when docked.
const PREVIEW_H: i32 = 200;
/// Tallest the docked Preview panel can be made.
const PREVIEW_MAX: i32 = 720;

/// The Preview zoom range, relative to fitting the frame (1.0 = fit): 25% to 1500%.
const PREVIEW_ZOOM_MIN: f32 = 0.25;
const PREVIEW_ZOOM_MAX: f32 = 50.0;

/// The Preview panel: a frame, scaled to fit, with play and collapse buttons. It shows the selected frame,
/// and its own play button plays from there without moving the Frames.
fn preview_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    let collapsed = app.panels.layout.preview_collapsed;
    c.cv.panel(r, 6, th.panel, th.border);
    let head = Rect::new(r.x, r.y, r.w, HEAD);
    c.cv.icon(Icon::Play, head.x + 12, head.y + (HEAD - 18) / 2, 18, th.text);
    c.cv.text_mid(head.x + 40, head, "Preview", FS_TITLE, th.text);
    let collapse = Rect::new(head.right() - 34, head.y + 6, 26, HEAD - 12);
    let play = Rect::new(collapse.x - 30, head.y + 6, 26, HEAD - 12);
    let play_tip = if app.preview_playing { "Pause preview" } else { "Play preview" };
    let play_icon = if app.preview_playing { Icon::Pause } else { Icon::Play };
    let play_hit = flat_button(c, play, play_icon, 16, true, play_tip);
    if play_hit {
        app.run(Cmd::PreviewPlayToggle);
    }
    let collapse_hit = flat_button(
        c,
        collapse,
        if collapsed { Icon::Plus } else { Icon::Minus },
        16,
        true,
        if collapsed { "Expand" } else { "Collapse" },
    );
    if collapse_hit {
        app.panels.layout.toggle_collapsed(PanelKind::Preview);
    }
    let h = !play_hit && !collapse_hit && c.click(head);
    if h {
        begin_panel_drag(app, c, PanelKind::Preview, r);
    }
    if r.h > HEAD {
        c.cv.fill(Rect::new(r.x + 1, head.bottom() - 1, r.w - 2, 1), th.border);
    }
    if collapsed {
        return;
    }
    let well = Rect::new(r.x + 8, head.bottom() + 8, r.w - 16, r.bottom() - head.bottom() - 16);
    if well.w > 8 && well.h > 8 {
        c.cv.panel(well, 4, th.canvas, th.border);
        let inner = well.inset(6);
        // The wheel zooms; the label in the corner shows the zoom and resets it to fit.
        let wheel = c.take_wheel(well);
        if wheel != 0.0 {
            let k = if wheel > 0.0 { 1.25 } else { 0.8 };
            app.preview_zoom = (app.preview_zoom * k).clamp(PREVIEW_ZOOM_MIN, PREVIEW_ZOOM_MAX);
        }
        let (dw, dh) = ((app.doc.w as u32 * app.pixel_aspect) as f32, app.doc.h as f32);
        let fit = (inner.w as f32 / dw).min(inner.h as f32 / dh);
        let scale = fit * app.preview_zoom;
        let (w, h) = (((dw * scale) as i32).max(1), ((dh * scale) as i32).max(1));
        // Panning: the frame can move only as far as it overhangs the well.
        let (max_x, max_y) = (((w - inner.w) / 2).max(0), ((h - inner.h) / 2).max(0));
        let big = max_x > 0 || max_y > 0;
        let tip_text = if (app.preview_zoom - 1.0).abs() < 1e-3 {
            "FIT".to_string()
        } else {
            format!("{:.0}%", app.preview_zoom * 100.0)
        };
        let lw = c.cv.pixel_text_width(&tip_text, 1) + 8;
        let tag = Rect::new(well.right() - lw - 6, well.bottom() - 16, lw, 12);
        let tag_hit = c.click(tag);
        if tag_hit {
            app.preview_zoom = 1.0;
            app.preview_pan = (0, 0);
        }
        if big && !tag_hit && c.click(well) {
            app.preview_drag = Some((c.inp.mx, c.inp.my));
        }
        if let Some((lx, ly)) = app.preview_drag {
            if c.inp.down[0] {
                let (px, py) = app.preview_pan;
                let (nx, ny) = (px + c.inp.mx - lx, py + c.inp.my - ly);
                app.preview_pan = (nx.clamp(-max_x, max_x), ny.clamp(-max_y, max_y));
                app.preview_drag = Some((c.inp.mx, c.inp.my));
                c.cursor = CursorStyle::ClosedHand;
            } else {
                app.preview_drag = None;
            }
        } else if big && c.hover(well) {
            c.cursor = CursorStyle::OpenHand;
        }
        app.preview_pan = (app.preview_pan.0.clamp(-max_x, max_x), app.preview_pan.1.clamp(-max_y, max_y));
        let (ox, oy) = app.preview_pan;
        let dest = Rect::new(inner.x + (inner.w - w) / 2 + ox, inner.y + (inner.h - h) / 2 + oy, w, h);
        let old = c.cv.push_clip(inner);
        let shown = if app.preview_playing { app.preview_frame.min(app.doc.frames.len() - 1) } else { app.frame };
        // The frame's own recolours come first, then the colour cycles.
        let mut map = crate::palette::recolour_map(&app.palette, &app.doc.frames[shown].recolours);
        if app.cycles_playing {
            for (from, to) in crate::palette::cycle_map(&app.palette, &app.doc.palette_cycles, app.cycle_clock) {
                map.entry(from).or_insert(to);
            }
        }
        let map = (!map.is_empty()).then_some(map);
        thumbnail_mapped(c, dest, &app.doc, app.pixel_aspect, shown, None, map.as_ref());
        c.cv.pop_clip(old);
        c.cv.fill(tag, th.panel);
        c.cv.pixel_text(tag.x + 4, tag.y + 2, &tip_text, 1, th.dim);
        c.tip(tag, "Zoom: scroll over the preview. Drag to pan. Click to fit.");
    }
}

/// A Preview in its own window (Window › Preview in New Window): the sprite of the window it came from,
/// fitted to this window and played by `own`. Play and pause sit in the header.
pub fn draw_preview_window(own: &mut App, src: &App, c: &mut Ctx) {
    c.th = src.theme();
    let th = c.th;
    c.cv.clear(th.background);
    c.cursor = CursorStyle::Arrow;
    c.tooltip = None;
    let full = c.cv.bounds().inset(6);
    c.cv.panel(full, 6, th.panel, th.border);
    let head = Rect::new(full.x, full.y, full.w, HEAD);
    c.cv.icon(Icon::Play, head.x + 12, head.y + (HEAD - 18) / 2, 18, th.text);
    c.cv.text_mid(head.x + 40, head, "Preview", FS_TITLE, th.text);
    let play = Rect::new(head.right() - 34, head.y + 6, 26, HEAD - 12);
    let (tip, icon) = if own.preview_playing { ("Pause preview", Icon::Pause) } else { ("Play preview", Icon::Play) };
    if flat_button(c, play, icon, 16, true, tip) {
        own.toggle_preview_window(src);
    }
    let well = Rect::new(full.x + 8, head.bottom() + 8, full.w - 16, full.bottom() - head.bottom() - 16);
    if well.w > 8 && well.h > 8 {
        c.cv.panel(well, 4, th.canvas, th.border);
        let inner = well.inset(6);
        let (dw, dh) = ((src.doc.w as u32 * src.pixel_aspect) as f32, src.doc.h as f32);
        let fit = (inner.w as f32 / dw).min(inner.h as f32 / dh);
        let (w, h) = (((dw * fit) as i32).max(1), ((dh * fit) as i32).max(1));
        let dest = Rect::new(inner.x + (inner.w - w) / 2, inner.y + (inner.h - h) / 2, w, h);
        let last = src.doc.frames.len() - 1;
        let shown = if own.preview_playing { own.preview_frame.min(last) } else { src.frame.min(last) };
        // The frame's own recolours come first, then the colour cycles, as in the Preview panel.
        let mut map = crate::palette::recolour_map(&src.palette, &src.doc.frames[shown].recolours);
        if src.cycles_playing {
            for (from, to) in crate::palette::cycle_map(&src.palette, &src.doc.palette_cycles, src.cycle_clock) {
                map.entry(from).or_insert(to);
            }
        }
        let map = (!map.is_empty()).then_some(map);
        let old = c.cv.push_clip(inner);
        thumbnail_mapped(c, dest, &src.doc, src.pixel_aspect, shown, None, map.as_ref());
        c.cv.pop_clip(old);
    }
    if let Some((text, x, y)) = c.tooltip.take() {
        tooltip(c, &text, x, y);
    }
}

/// Floating panels: drawn over everything else, with a resize grip.
fn floating_panels(app: &mut App, c: &mut Ctx, lay: &Layout) {
    let th = c.th;
    for &(k, r) in &lay.panels {
        if !matches!(app.panels.layout.dock_of(k), Dock::Floating(_)) {
            continue;
        }
        c.cv.blend_fill(Rect::new(r.x + 4, r.y + 6, r.w, r.h), 0, 90);
        draw_panel(app, c, k, r);
        if app.panels.layout.collapsed(k) {
            continue;
        }
        let grip = Rect::new(r.right() - 14, r.bottom() - 14, 12, 12);
        for i in 0..3 {
            let o = 3 + i * 3;
            c.cv.fill(Rect::new(grip.right() - o, grip.bottom() - 3, 2, 2), th.faint);
            c.cv.fill(Rect::new(grip.right() - 3, grip.bottom() - o, 2, 2), th.faint);
        }
        if c.hover(grip) {
            c.cursor = CursorStyle::ResizeNwSe;
        }
        if c.click(grip) {
            app.panels.panel_drag = Some(PanelDrag {
                kind: k,
                start: (c.inp.mx, c.inp.my),
                grab: (0, 0),
                size: (r.w, r.h),
                moving: false,
                resizing: true,
            });
        }
    }
}

// ------------------------------------------------------------------ frame

pub fn draw(app: &mut App, c: &mut Ctx) {
    // A press from the back or forward button shows those rows in Preferences from now on, and is remembered.
    if (c.inp.pressed[3] || c.inp.pressed[4]) && app.side_buttons.is_none() {
        app.side_buttons = Some(true);
        app.settings_dirty = true;
    }
    c.th = app.theme();
    let th = c.th;
    c.cv.clear(th.background);
    c.cursor = CursorStyle::Arrow;
    c.tooltip = None;
    c.tip_hit = false;
    c.cv.scale = app.ui_scale;
    let win = c.cv.bounds();
    let lay = Layout::new(app, win.w, win.h);
    // A dialog that asked a question over it (the shortcut dialog, for one) comes back once the question is answered.
    if app.modal.is_none() {
        app.modal = app.modal_behind.take();
    }
    let modal = app.modal.is_some();

    // Floating panels sit on top, so nothing underneath reacts to the pointer there.
    let home = app.start_page;
    // With everything hidden (Tab), the canvas fills the window.
    let bare = app.canvas_only && !home;
    let over_floating = !bare
        && lay
            .panels
            .iter()
            .any(|&(k, r)| matches!(app.panels.layout.dock_of(k), Dock::Floating(_)) && r.contains(c.inp.mx, c.inp.my));
    let base_active = !modal && app.popup.is_none();
    c.active = base_active && !over_floating;
    window_edges(app, c);
    let chrome = !home && !bare;
    if chrome {
        toolbar(app, c, &lay);
        tool_options(app, c, lay.options);
        tool_column(app, c, &lay);
    }
    if !bare {
        for &(k, r) in &lay.panels {
            if !matches!(app.panels.layout.dock_of(k), Dock::Floating(_)) {
                draw_panel(app, c, k, r);
            }
        }
    }
    if chrome {
        tab_bar(app, c, lay.tabs);
    }
    let view = if bare { win } else { lay.view };
    canvas_view(app, c, view);
    quick_preview(app, c, view);
    if chrome {
        splitters(app, c, &lay);
        status_bar(app, c, lay.status);
    } else if bare && app.status_age < 3.0 {
        // The status bar is hidden, so its latest message shows briefly over the canvas.
        let w = c.cv.measure(&app.status, FS_SMALL) + 24;
        let pill = Rect::new(view.x + 12, view.bottom() - 36, w, 24);
        c.cv.blend_fill(pill, 0x000000, 160);
        c.cv.text_mid(pill.x + 12, pill, &app.status, FS_SMALL, th.text);
    }
    c.active = base_active;
    if chrome {
        floating_panels(app, c, &lay);
        track_panel_drag(app, c, &lay);
    }

    // The menu bar stays live while a menu is open so hovering switches menus.
    c.active = !modal;
    if !bare {
        menubar(app, c, lay.menubar);
    }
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
    // Files dropped anywhere but the Layers panel open in tabs of their own.
    for path in std::mem::take(&mut c.inp.dropped) {
        app.open_path(&path);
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

/// The logo as a 48×48 RGBA window icon.
pub fn logo_icon() -> (Vec<u8>, u32, u32) {
    const SIZE: usize = 48;
    const SCALE: usize = 4;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let top = (SIZE - LOGO.len() * SCALE) / 2;
    for (row, line) in LOGO.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let color: u32 = match ch {
                'D' => 0x3a2580,
                'P' => 0x7d55d0,
                'L' => 0xb48cf0,
                _ => continue,
            };
            for dy in 0..SCALE {
                for dx in 0..SCALE {
                    let i = ((top + row * SCALE + dy) * SIZE + col * SCALE + dx) * 4;
                    rgba[i..i + 4].copy_from_slice(&[(color >> 16) as u8, (color >> 8) as u8, color as u8, 255]);
                }
            }
        }
    }
    (rgba, SIZE as u32, SIZE as u32)
}

/// Draws the logo with its top-left at (x, y), each pixel `scale` px wide.
/// The start page, shown in place of the canvas while no sprite is open: New, Open, and the
/// recent files. Clicking a recent file opens it.
pub(crate) fn start_page(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    // Messages (such as a recent file that has gone missing) show at the foot of the page for a while.
    // The idle "Ready" is left out.
    if app.status_age < 6.0 && !app.status.is_empty() && app.status != "Ready" {
        let msg = app.status.clone();
        c.cv.text_mid(r.x + 16, Rect::new(r.x, r.bottom() - 32, r.w, 24), &msg, FS, th.dim);
    }
    let w = 420.min(r.w - 48).max(200);
    let x = r.x + (r.w - w) / 2;
    let mut y = r.y + 56;
    draw_logo(c, x, y, 3);
    c.cv.text_mid(x + 64, Rect::new(x + 64, y, w - 64, 48), "SPRIXEL", FS_TITLE, th.text);
    y += 80;
    let bw = (w - 8) / 2;
    if text_button(c, Rect::new(x, y, bw, 34), "New Sprite…", true) {
        c.cmds.push(Cmd::New);
    }
    if text_button(c, Rect::new(x + bw + 8, y, w - bw - 8, 34), "Open…", false) {
        c.cmds.push(Cmd::Open);
    }
    y += 34 + 28;
    c.cv.text_mid(x, Rect::new(x, y, w, 18), "RECENT FILES", FS_SMALL, th.dim);
    y += 26;
    if app.recent.is_empty() {
        c.cv.text_mid(x, Rect::new(x, y, w, 20), "Sprites you save or open appear here.", FS, th.dim);
        return;
    }
    for (i, path) in app.recent.iter().enumerate() {
        let row = Rect::new(x, y, w, 44);
        if row.bottom() > r.bottom() - 8 {
            break;
        }
        let hov = c.hover(row);
        c.cv.panel(row, 4, if hov { th.button_hover } else { th.button }, th.border);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
        c.cv.text_mid(row.x + 12, Rect::new(row.x, row.y + 4, row.w, 18), &name, FS, th.text);
        c.cv.text_mid(row.x + 12, Rect::new(row.x, row.y + 22, row.w, 16), &shorten(&folder, 60), FS_SMALL, th.dim);
        if c.click(row) {
            c.cmds.push(Cmd::OpenRecent(i));
        }
        y += 52;
    }
}

/// `s` with its start cut to `n` characters: the end of a long folder path is what matters.
fn shorten(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        s.to_string()
    } else {
        format!("…{}", s.chars().skip(count - n + 1).collect::<String>())
    }
}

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

    if !app.custom_title_bar {
        return;
    }
    // Window buttons, then the rest of the bar moves the window.
    let buttons = [
        (Icon::WinMinimize, Cmd::Minimize, "Minimise"),
        (
            if app.maximized { Icon::WinRestore } else { Icon::WinMaximize },
            Cmd::ToggleMaximize,
            if app.maximized { "Restore" } else { "Maximise" },
        ),
        (Icon::Close, Cmd::Quit, "Close"),
    ];
    let bw = 46;
    let mut bx = bar.right() - bw * buttons.len() as i32;
    let controls_x = bx;
    for (icon, cmd, tip) in buttons {
        let br = Rect::new(bx, bar.y, bw, bar.h);
        let hov = c.hover(br);
        let close = cmd == Cmd::Quit;
        if hov {
            c.cv.fill(br, if close { 0xc42b1c } else { th.button_hover });
        }
        c.cv.icon_center(icon, br, 16, if hov && close { 0xffffff } else { th.text });
        c.tip(br, tip);
        if c.click(br) {
            c.cmds.push(cmd);
        }
        bx += bw;
    }
    let drag = [Rect::new(0, bar.y, name_x + 70, bar.h), Rect::new(x, bar.y, controls_x - x, bar.h)];
    for zone in drag {
        if c.click(zone) {
            if c.inp.double {
                c.cmds.push(Cmd::ToggleMaximize);
            } else {
                app.window_requests.push(WindowRequest::DragMove);
            }
        }
    }
}

/// With Sprixel's own title bar, the window's edges and corners resize it.
fn window_edges(app: &mut App, c: &mut Ctx) {
    if !app.custom_title_bar || app.maximized || app.fullscreen || !c.active {
        return;
    }
    const GRIP: i32 = 6;
    let (x, y, w, h) = (c.inp.pmx, c.inp.pmy, c.cv.w, c.cv.h);
    if x < 0 || y < 0 {
        return;
    }
    let (left, right, top, bottom) = (x < GRIP, x >= w - GRIP, y < GRIP, y >= h - GRIP);
    let edge = match (left, right, top, bottom) {
        (true, _, true, _) => Edge::NorthWest,
        (_, true, true, _) => Edge::NorthEast,
        (true, _, _, true) => Edge::SouthWest,
        (_, true, _, true) => Edge::SouthEast,
        (true, ..) => Edge::West,
        (_, true, ..) => Edge::East,
        (_, _, true, _) => Edge::North,
        (.., true) => Edge::South,
        _ => return,
    };
    c.cursor = match edge {
        Edge::West | Edge::East => CursorStyle::ResizeLeftRight,
        Edge::North | Edge::South => CursorStyle::ResizeUpDown,
        Edge::NorthWest | Edge::SouthEast => CursorStyle::ResizeNwSe,
        Edge::NorthEast | Edge::SouthWest => CursorStyle::ResizeNeSw,
    };
    if c.inp.pressed[0] && !c.inp.used {
        c.inp.used = true;
        app.window_requests.push(WindowRequest::DragResize(edge));
    }
}

enum Item {
    Sep,
    /// A row that opens another menu to its right.
    Submenu {
        label: &'static str,
        kind: PopupKind,
    },
    Act {
        label: String,
        key: &'static str,
        cmd: Cmd,
        enabled: bool,
        checked: Option<bool>,
    },
}

/// The names of the tag colours, in the order of `doc::TAG_COLOURS`.
const TAG_COLOUR_NAMES: [&str; 8] = ["Red", "Orange", "Yellow", "Green", "Teal", "Blue", "Purple", "Pink"];

/// The menu rows that add each filter with its default settings. `add` makes the command for a filter.
fn add_filter_items(app: &App, add: fn(crate::effects::Filter) -> Cmd) -> Vec<Item> {
    use crate::effects::Filter;
    vec![
        act("Add Sharpen", "", add(Filter::Sharpen), true),
        act("Add Blur", "", add(Filter::Blur), true),
        act("Add Outline", "", add(Filter::Outline(app.primary)), true),
        act("Add Drop Shadow", "", add(Filter::DropShadow), true),
        act("Add Glow", "", add(Filter::Glow(app.primary)), true),
        act("Add Gradient Map", "", add(Filter::GradientMap(app.primary, app.secondary)), true),
        act("Add Noise (20)", "", add(Filter::Noise(20)), true),
        act("Add Dither (4 levels)", "", add(Filter::Dither(4)), true),
        act("Add Pixelate (8 pixels)", "", add(Filter::Pixelate(8)), true),
    ]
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
        act("Recovery Manager…", "", Cmd::RecoveryManager, true),
        act("Reopen Closed", "Ctrl+Shift+T", Cmd::ReopenClosed, app.has_closed_tabs()),
        Item::Sep,
        Item::Submenu { label: "Export", kind: PopupKind::FileExport },
        Item::Submenu { label: "Import", kind: PopupKind::FileImport },
        Item::Sep,
        Item::Submenu { label: "Extensions", kind: PopupKind::FileExtensions },
        Item::Sep,
        act("Quit", "Ctrl+Q", Cmd::Quit, true),
    ]
}

fn menu_items(app: &App, kind: PopupKind) -> Vec<Item> {
    use Item::Sep;
    let nl = app.doc.layers.len();
    let nf = app.doc.frames.len();
    match kind {
        PopupKind::ToolSet(i) => Tool::GROUPS
            .get(i)
            .copied()
            .unwrap_or(&[])
            .iter()
            .map(|&t| chk(t.label().split(" (").next().unwrap_or(""), t.key(), Cmd::SetTool(t), app.tool == t))
            .collect(),
        PopupKind::Menu(0) => {
            let mut v = vec![act("New Sprite…", "Ctrl+N", Cmd::New, true), act("Open…", "Ctrl+O", Cmd::Open, true)];
            if !app.recent.is_empty() {
                v.push(Item::Submenu { label: "Open Recent", kind: PopupKind::Recent });
            }
            v.extend(file_menu_rest(app));
            v
        }
        PopupKind::Recent => {
            let mut v: Vec<Item> = app
                .recent
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    act(&format!("{}   {name}", i + 1), "", Cmd::OpenRecent(i), true)
                })
                .collect();
            v.extend([Sep, act("Clear Recent Files", "", Cmd::ClearRecent, true)]);
            v
        }
        PopupKind::Menu(1) => vec![
            act("Undo", "Ctrl+Z", Cmd::Undo, app.can_undo()),
            act("Redo", "Ctrl+Y", Cmd::Redo, app.can_redo()),
            Item::Submenu { label: "History", kind: PopupKind::EditHistory },
            Sep,
            act("Cut", "Ctrl+X", Cmd::Cut, true),
            act("Copy", "Ctrl+C", Cmd::Copy, true),
            act("Paste", "Ctrl+V", Cmd::Paste, app.has_clipboard()),
            act("Delete", "Del", Cmd::Delete, app.has_selection()),
            Sep,
            Item::Submenu { label: "Transform", kind: PopupKind::EditTransform },
            Item::Submenu { label: "Colours", kind: PopupKind::EditColours },
            Item::Submenu { label: "Filters", kind: PopupKind::EditFilters },
            Sep,
            Item::Submenu { label: "Keyboard Shortcuts", kind: PopupKind::EditShortcuts },
            act("Preferences…", "Ctrl+,", Cmd::Preferences, true),
        ],
        PopupKind::FileImport => vec![
            act("Import Slices…", "", Cmd::ImportSlices, true),
            act("Import Image Sequence…", "", Cmd::ImportSequence, true),
        ],
        PopupKind::FileExtensions => vec![
            Item::Submenu { label: "Scripts", kind: PopupKind::FileScripts },
            Item::Submenu { label: "Manage Plugins", kind: PopupKind::FilePlugins },
            Item::Submenu { label: "Plugin Commands", kind: PopupKind::EditPlugins },
        ],
        PopupKind::EditSelect => vec![
            act("Select All", "Ctrl+A", Cmd::SelectAll, true),
            act("Deselect", "Ctrl+D", Cmd::Deselect, app.has_selection()),
            act("Select Contour", "", Cmd::SelectContour, true),
            act("Align Selection to Grid", "", Cmd::AlignSelectionToGrid, app.has_selection()),
            Sep,
            act("Invert Selection", "", Cmd::InvertSelection, app.has_selection()),
            act("Expand Selection…", "", Cmd::ExpandSelection, app.has_selection()),
            act("Contract Selection…", "", Cmd::ContractSelection, app.has_selection()),
            act("Feather Selection…", "", Cmd::FeatherSelection, app.has_selection()),
            Sep,
            act("Fill Selection", "", Cmd::FillSelection, app.has_selection()),
            act("Stroke Selection", "", Cmd::StrokeSelection, app.has_selection()),
            act("Selection to New Layer", "", Cmd::SelectionToNewLayer, app.has_selection()),
        ],
        PopupKind::FileExport => vec![
            act("Export Image…", "Ctrl+Shift+E", Cmd::ExportPng, true),
            act("Export Frames as Images…", "", Cmd::ExportSequence(false), true),
            act("Export Selected Frames as Images…", "", Cmd::ExportSequence(true), true),
            act("Export Sprite Sheet…", "", Cmd::ExportSheet, true),
            act("Export Animated GIF…", "", Cmd::ExportGif, true),
            act("Export Slices…", "", Cmd::ExportSlices, true),
            act("Export Texture Atlas…", "", Cmd::ExportAtlas, true),
        ],
        PopupKind::EditTransform => vec![
            act("Flip Selection Horizontally", "", Cmd::FlipSelectionH, app.has_selection()),
            act("Flip Selection Vertically", "", Cmd::FlipSelectionV, app.has_selection()),
            Sep,
            act("Rotate Selection 90° Clockwise", "", Cmd::RotateSelectionCw, app.has_selection()),
            act("Rotate Selection 180°", "", Cmd::RotateSelectionHalf, app.has_selection()),
            act("Rotate Selection 90° Anticlockwise", "", Cmd::RotateSelectionCcw, app.has_selection()),
            act("Rotate Selection by Angle…", "", Cmd::RotateSelectionByAngle, app.has_selection()),
            Sep,
            act("Scale Selection…", "", Cmd::ScaleSelection, app.has_selection()),
            act("Smooth Scale Selection…", "", Cmd::SmoothScaleSelection, app.has_selection()),
            Sep,
            act("Free Transform…", "", Cmd::FreeTransform, app.has_selection()),
            act("Free Transform by Values…", "", Cmd::FreeTransformValues, app.has_selection()),
            act("Perspective…", "", Cmd::PerspectiveSelection, app.has_selection()),
            act("Perspective by Corners…", "", Cmd::PerspectiveValues, app.has_selection()),
        ],
        PopupKind::EditColours => vec![
            act("Invert Colours", "", Cmd::InvertColours, true),
            act("Desaturate", "", Cmd::Desaturate, true),
            act("Replace Colour…", "", Cmd::ReplaceColour, true),
            Sep,
            act("Brightness…", "", Cmd::AdjustColours(crate::adjust::Kind::Brightness), true),
            act("Contrast…", "", Cmd::AdjustColours(crate::adjust::Kind::Contrast), true),
            act("Hue…", "", Cmd::AdjustColours(crate::adjust::Kind::Hue), true),
            act("Saturation…", "", Cmd::AdjustColours(crate::adjust::Kind::Saturation), true),
            act("Gamma…", "", Cmd::AdjustColours(crate::adjust::Kind::Gamma), true),
            act("Posterize…", "", Cmd::AdjustColours(crate::adjust::Kind::Posterize), true),
            act("Colour Balance…", "", Cmd::ColourBalance, true),
        ],
        PopupKind::EditPipeline => {
            let empty = app.pipeline.is_empty();
            let mut items = add_filter_items(app, Cmd::PipelineAdd);
            items.extend([
                Sep,
                act("Show Pipeline…", "", Cmd::PipelineShow, true),
                act("Run Pipeline", "", Cmd::PipelineRun, !empty),
                act("Remove Last Step", "", Cmd::PipelineRemoveLast, !empty),
                act("Clear Pipeline", "", Cmd::PipelineClear, !empty),
            ]);
            items
        }
        PopupKind::FileScripts => {
            let dir = crate::scripting::scripts_dir();
            let scripts = dir.as_deref().map(crate::scripting::list_scripts).unwrap_or_default();
            let mut v: Vec<Item> = scripts
                .iter()
                .enumerate()
                .map(|(i, p)| act(&crate::scripting::script_label(p), "", Cmd::RunScript(i), true))
                .collect();
            if v.is_empty() {
                v.push(act("No scripts in the scripts folder", "", Cmd::RunLastScript, false));
            }
            v.extend([
                Sep,
                act("Run Script…", "", Cmd::RunScriptFile, true),
                act("Run Last Script", "", Cmd::RunLastScript, app.last_script.is_some()),
                act("New Script", "", Cmd::NewScript, true),
                act("Edit Last Script", "", Cmd::EditLastScript, app.last_script.is_some()),
                act("Open Scripts Folder", "", Cmd::OpenScriptsFolder, true),
            ]);
            v
        }
        PopupKind::FilePlugins => {
            let mut v = Vec::new();
            for (i, p) in app.plugins.iter().enumerate() {
                let label = match &p.error {
                    Some(_) => format!("{} (broken)", p.name),
                    None => {
                        let perms = p.perms.names();
                        let may = if perms.is_empty() { "reads only".to_string() } else { perms.join(", ") };
                        format!("{} {} · {may}", p.name, p.version)
                    }
                };
                v.push(chk(&label, "", Cmd::PluginToggle(i), app.plugin_enabled(i)));
            }
            if v.is_empty() {
                v.push(act("No plugins in the plugins folder", "", Cmd::PluginReload, false));
            }
            let with_settings: Vec<usize> = (0..app.plugins.len())
                .filter(|&i| app.plugin_enabled(i) && !app.plugins[i].settings.is_empty())
                .collect();
            if !with_settings.is_empty() {
                v.push(Sep);
                for i in with_settings {
                    v.push(act(&format!("{} Settings…", app.plugins[i].name), "", Cmd::PluginSettings(i), true));
                }
            }
            let documented: Vec<usize> = (0..app.plugins.len()).filter(|&i| app.plugin_readme(i).is_some()).collect();
            if !documented.is_empty() {
                v.push(Sep);
                for i in documented {
                    v.push(act(&format!("{} Help", app.plugins[i].name), "", Cmd::PluginDocs(i), true));
                }
            }
            v.extend([
                Sep,
                act("Reload Plugins", "", Cmd::PluginReload, true),
                act("Open Plugins Folder", "", Cmd::OpenPluginsFolder, true),
            ]);
            v
        }
        PopupKind::EditPlugins => {
            let mut v = Vec::new();
            for (i, p) in app.plugins.iter().enumerate().filter(|(i, _)| app.plugin_enabled(*i)) {
                for (c, name) in p.commands.iter().enumerate() {
                    v.push(act(name, "", Cmd::PluginCommand(i, c), true));
                }
            }
            let mut tools = Vec::new();
            for (i, p) in app.plugins.iter().enumerate().filter(|(i, _)| app.plugin_enabled(*i)) {
                for (t, name) in p.tools.iter().enumerate() {
                    let on = app.tool == Tool::Plugin && app.plugin_tool == Some((i, t));
                    tools.push(chk(&format!("Tool: {name}"), "", Cmd::PluginTool(i, t), on));
                }
            }
            if !v.is_empty() && !tools.is_empty() {
                v.push(Sep);
            }
            v.extend(tools);
            if v.is_empty() {
                v.push(act(
                    "No commands or tools: enable plugins in File › Extensions › Manage Plugins",
                    "",
                    Cmd::PluginReload,
                    false,
                ));
            }
            v
        }
        PopupKind::PluginEffects => {
            let mut v = Vec::new();
            for (i, p) in app.plugins.iter().enumerate().filter(|(i, _)| app.plugin_enabled(*i)) {
                for (e, name) in p.effects.iter().enumerate() {
                    v.push(act(name, "", Cmd::PluginEffect(i, e), true));
                }
            }
            if v.is_empty() {
                v.push(act(
                    "No effects: enable plugins in File › Extensions › Manage Plugins",
                    "",
                    Cmd::PluginReload,
                    false,
                ));
            }
            v
        }
        PopupKind::ViewRecentTools => {
            let mut v: Vec<Item> = app
                .recent_tools
                .iter()
                .filter(|&&t| t != Tool::Plugin || app.plugin_tool.is_some())
                .enumerate()
                .map(|(n, &t)| act(t.label(), if n == 0 { "Shift+Tab" } else { "" }, Cmd::SetTool(t), true))
                .collect();
            if v.is_empty() {
                v.push(act("No other tool used yet", "", Cmd::PreviousTool, false));
            }
            v
        }
        PopupKind::EditShortcuts => vec![
            act("Change a Shortcut…", "", Cmd::ChangeShortcuts, true),
            Item::Submenu { label: "Profiles", kind: PopupKind::ShortcutProfiles },
            Sep,
            act("Reset All Shortcuts", "", Cmd::ResetShortcuts, !app.shortcut_overrides.is_empty()),
        ],
        PopupKind::ShortcutProfiles => {
            let mut v =
                vec![act("Save Current as Profile…", "", Cmd::SaveShortcutProfile, app.shortcut_profile_dir.is_some())];
            if !app.shortcut_profiles.is_empty() {
                v.push(Sep);
                for (i, name) in app.shortcut_profiles.iter().enumerate() {
                    v.push(act(name, "", Cmd::UseShortcutProfile(i), true));
                }
                v.push(Sep);
                v.push(Item::Submenu { label: "Delete a Profile", kind: PopupKind::ShortcutProfileDelete });
            } else {
                v.push(act("No saved profiles", "", Cmd::ResetShortcuts, false));
            }
            v
        }
        PopupKind::ShortcutProfileDelete => app
            .shortcut_profiles
            .iter()
            .enumerate()
            .map(|(i, name)| act(name, "", Cmd::DeleteShortcutProfile(i), true))
            .collect(),
        PopupKind::EditHistory => {
            const SHOWN: usize = 30;
            // Newest first, as the list grows downwards from the step just made.
            let mut items = Vec::new();
            for e in app.history.entries(SHOWN).into_iter().rev() {
                // The current state is marked, and states on a branch that was left are set in further.
                let mark = if e.current {
                    "● "
                } else if e.off_path {
                    "  ↳ "
                } else {
                    "  "
                };
                let indent = " ".repeat(e.depth.min(12));
                items.push(act(&format!("{mark}{indent}{}", e.label), "", Cmd::HistoryGoto(e.node), !e.current));
            }
            let hidden = app.history.hidden_entries(SHOWN);
            if hidden > 0 {
                items.push(act(&format!("({hidden} older steps)"), "", Cmd::HistoryGoto(usize::MAX), false));
            }
            if items.is_empty() {
                items.push(act("No steps yet", "", Cmd::HistoryGoto(usize::MAX), false));
            }
            items
        }
        PopupKind::LayerEffects => {
            let has = !app.doc.layers[app.layer].effects.is_empty();
            let mut items = add_filter_items(app, Cmd::LayerEffectAdd);
            items.extend([
                Sep,
                act("Remove Last Effect", "", Cmd::LayerEffectRemoveLast, has),
                act("Clear Layer Effects", "", Cmd::LayerEffectClear, has),
                act("Apply Layer Effects to Pixels", "", Cmd::LayerEffectApply, has),
            ]);
            items
        }
        PopupKind::EditFilters => vec![
            act("Sharpen", "", Cmd::Sharpen, true),
            act("Blur", "", Cmd::Blur, true),
            Sep,
            act("Noise…", "", Cmd::Noise, true),
            act("Outline", "", Cmd::Outline, true),
            act("Drop Shadow", "", Cmd::DropShadow, true),
            act("Glow", "", Cmd::Glow, true),
            Sep,
            act("Gradient Map", "", Cmd::GradientMap, true),
            act("Dither…", "", Cmd::Dither, true),
            act("Custom Kernel…", "", Cmd::Convolve, true),
            Sep,
            act("Pixelate…", "", Cmd::Pixelate, true),
            Sep,
            Item::Submenu { label: "Pipeline", kind: PopupKind::EditPipeline },
            Item::Submenu { label: "Plugin Effects", kind: PopupKind::PluginEffects },
        ],
        PopupKind::Menu(2) => vec![
            act("Duplicate Sprite", "", Cmd::DuplicateSprite, true),
            act("Sprite Properties…", "", Cmd::SpriteProperties, true),
            act("Background Colour…", "", Cmd::BackgroundColour, true),
            Sep,
            Item::Submenu { label: "Colour Mode", kind: PopupKind::SpriteColourMode },
            Item::Submenu { label: "Canvas", kind: PopupKind::SpriteCanvas },
            Item::Submenu { label: "Flips and Turns", kind: PopupKind::SpriteFlips },
            Item::Submenu { label: "Skew and Shear", kind: PopupKind::SpriteSkew },
        ],
        PopupKind::SpriteColourMode => vec![
            act("Convert to Grayscale", "", Cmd::GrayscaleSprite, true),
            act("Reduce Colours…", "", Cmd::ReduceColours, true),
            Sep,
            chk("Grayscale Mode", "", Cmd::ToggleGrayscaleMode, app.doc.grayscale),
            chk("Indexed Mode", "", Cmd::ToggleIndexed, app.doc.indexed),
        ],
        PopupKind::SpriteCanvas => vec![
            act("Canvas Size…", "", Cmd::CanvasSize, true),
            act("Resize Sprite…", "", Cmd::ResizeSprite, true),
            act("Crop to Selection", "", Cmd::CropSprite, app.has_selection()),
            act("Trim Transparent Pixels", "", Cmd::TrimSprite, true),
            act("Clear Canvas", "", Cmd::ClearCanvas, true),
        ],
        PopupKind::SpriteFlips => vec![
            act("Flip Horizontal", "", Cmd::FlipH, true),
            act("Flip Vertical", "", Cmd::FlipV, true),
            act("Rotate 90° Clockwise", "", Cmd::RotateCw, true),
            act("Rotate 90° Anticlockwise", "", Cmd::RotateCcw, true),
            act("Rotate 180°", "", Cmd::Rotate180, true),
            act("Rotate by Angle…", "", Cmd::RotateAngle, true),
            Sep,
            chk(
                "Flips and Turns: Whole Sprite",
                "",
                Cmd::SetTransformScope(TransformScope::Sprite),
                app.transform_scope == TransformScope::Sprite,
            ),
            chk(
                "Flips and Turns: Current Layer",
                "",
                Cmd::SetTransformScope(TransformScope::Layer),
                app.transform_scope == TransformScope::Layer,
            ),
            chk(
                "Flips and Turns: Current Frame",
                "",
                Cmd::SetTransformScope(TransformScope::Frame),
                app.transform_scope == TransformScope::Frame,
            ),
            chk(
                "Flips and Turns: Selected Frames",
                "",
                Cmd::SetTransformScope(TransformScope::Frames),
                app.transform_scope == TransformScope::Frames,
            ),
            chk(
                "Flips and Turns: Current Cel",
                "",
                Cmd::SetTransformScope(TransformScope::Cel),
                app.transform_scope == TransformScope::Cel,
            ),
        ],
        PopupKind::SpriteSkew => vec![
            act("Skew Horizontally…", "", Cmd::SlantDialog { vertical: false, centred: false }, true),
            act("Skew Vertically…", "", Cmd::SlantDialog { vertical: true, centred: false }, true),
            act("Shear Horizontally…", "", Cmd::SlantDialog { vertical: false, centred: true }, true),
            act("Shear Vertically…", "", Cmd::SlantDialog { vertical: true, centred: true }, true),
        ],
        PopupKind::PresetCtx(i) => {
            let own = app.palette_presets.get(i).is_some_and(App::is_user_preset);
            vec![act("Rename…", "", Cmd::PresetRename(i), own), act("Delete…", "", Cmd::PresetDelete(i), own)]
        }
        PopupKind::TagCtx(i) => vec![
            act("Play Tag", "", Cmd::TagPlay(i), true),
            act("Select Tag Frames", "", Cmd::TagSelect(i), true),
            Sep,
            Item::Submenu { label: "Direction", kind: PopupKind::TagDirections(i) },
            act("Tag Properties…", "", Cmd::TagRename(i), true),
            Item::Submenu { label: "Colour", kind: PopupKind::TagColours(i) },
            act("Delete Tag", "", Cmd::TagDelete(i), true),
        ],
        PopupKind::TagColours(i) => {
            let current = app.doc.tags.get(i).and_then(|t| t.colour);
            let mut items = vec![chk("Default", "", Cmd::TagColour(i, None), current.is_none()), Sep];
            items.extend(
                TAG_COLOUR_NAMES
                    .iter()
                    .enumerate()
                    .map(|(k, &name)| chk(name, "", Cmd::TagColour(i, Some(k as u8)), current == Some(k as u8))),
            );
            items
        }
        PopupKind::CelMenu => {
            let frames = app.frame_range().len();
            vec![
                act("Link Cels", "", Cmd::CelLink, frames > 1),
                act("Unlink Cels", "", Cmd::CelUnlink, true),
                Sep,
                act("Copy Cels", "", Cmd::CelCopy, true),
                act("Paste Cels", "", Cmd::CelPaste, app.cel_clip.is_some()),
                act("Duplicate Cels", "", Cmd::CelDuplicate, true),
                Sep,
                act("Move Cels Later", "", Cmd::CelMoveLater, true),
                act("Move Cels Earlier", "", Cmd::CelMoveEarlier, true),
                Sep,
                act("Delete Cels", "", Cmd::CelDelete, true),
                act("Cel Properties…", "", Cmd::CelProperties, true),
            ]
        }
        PopupKind::Sections => vec![
            act("Start Section at This Frame", "", Cmd::AnimationSplit, true),
            act("Join with Previous Section", "", Cmd::AnimationJoin, app.doc.anim_of(app.frame) > 0),
        ],
        PopupKind::TagDirections(i) => {
            let current = app.doc.tags.get(i).map(|t| t.direction);
            crate::doc::TagDirection::ALL
                .iter()
                .map(|&d| chk(d.name(), "", Cmd::SetTagDirection(i, d), current == Some(d)))
                .collect()
        }
        PopupKind::NewLayer => vec![
            act("New Layer Inside Folder", "", Cmd::LayerNew, true),
            act("New Layer Outside Folder", "", Cmd::LayerNewOutside, true),
        ],
        PopupKind::Menu(3) | PopupKind::LayerCtx => vec![
            act("New Layer", "Ctrl+Shift+N", Cmd::LayerNew, true),
            act("New Layer Outside Folder", "", Cmd::LayerNewOutside, true),
            act("New Folder", "", Cmd::LayerNewFolder, true),
            act("Duplicate Layer", "Ctrl+J", Cmd::LayerDuplicate, true),
            act("Copy Layer", "", Cmd::LayerCopy, true),
            act("Paste Layer", "", Cmd::LayerPaste, app.layer_clip.is_some()),
            act("Delete Layer", "", Cmd::LayerDelete, nl > 1),
            Sep,
            act("Rename…", "F2", Cmd::LayerRename, true),
            act("Layer Properties…", "", Cmd::LayerProperties, true),
            chk("Visible", "", Cmd::LayerToggle(app.layer), app.doc.layers[app.layer].visible),
            chk("Onion Skin", "", Cmd::LayerOnionToggle(app.layer), app.doc.layers[app.layer].onion),
            Sep,
            Item::Submenu { label: "Layer Type", kind: PopupKind::LayerType },
            Item::Submenu { label: "Arrange", kind: PopupKind::LayerArrange },
            Item::Submenu { label: "Blend Mode", kind: PopupKind::LayerBlend },
            Item::Submenu { label: "Effects", kind: PopupKind::LayerEffects },
            Item::Submenu { label: "Align Layer", kind: PopupKind::LayerAlign },
            Item::Submenu { label: "Import & Export", kind: PopupKind::LayerFiles },
        ],
        PopupKind::LayerFiles => vec![
            act("Import Layers…", "", Cmd::LayerImport, true),
            act("Import as Reference…", "", Cmd::LayerImportReference, true),
            act("Import Tileset…", "", Cmd::LayerImportTileset, true),
            act("Export Tilemap…", "", Cmd::LayerExportTilemap, app.doc.tileset.is_some()),
            act("Export Layer as PNG…", "", Cmd::LayerExport, !app.doc.layers[app.layer].folder),
            act("Export Selected Layers as Images…", "", Cmd::LayerExportSelected, !app.doc.layers[app.layer].folder),
        ],
        PopupKind::LayerType => vec![
            Item::Act {
                label: "Background Layer".into(),
                key: "",
                cmd: Cmd::LayerBackgroundToggle,
                enabled: !app.doc.layers[app.layer].folder,
                checked: Some(app.doc.layers[app.layer].background),
            },
            Item::Act {
                label: "Reference Layer".into(),
                key: "",
                cmd: Cmd::LayerReferenceToggle,
                enabled: !app.doc.layers[app.layer].folder,
                checked: Some(app.doc.layers[app.layer].reference),
            },
            Sep,
            act(
                "Flip Tilemap Cells Horizontally",
                "",
                Cmd::TilemapFlipX,
                app.doc.layers[app.layer].tilemap && app.selection.is_some(),
            ),
            act(
                "Flip Tilemap Cells Vertically",
                "",
                Cmd::TilemapFlipY,
                app.doc.layers[app.layer].tilemap && app.selection.is_some(),
            ),
            act(
                "Turn Tilemap Cells",
                "",
                Cmd::TilemapTurn,
                app.doc.layers[app.layer].tilemap && app.selection.is_some(),
            ),
            Sep,
            act(
                "Convert to Tilemap…",
                "",
                Cmd::LayerToTilemap,
                !app.doc.layers[app.layer].folder && !app.doc.layers[app.layer].tilemap,
            ),
            act("Convert to Pixels", "", Cmd::LayerToPixels, app.doc.layers[app.layer].tilemap),
            act("Remove Unused Tiles", "", Cmd::RemoveUnusedTiles, app.doc.tileset.is_some()),
        ],
        PopupKind::LayerArrange => vec![
            act("Move Up", "Ctrl+]", Cmd::LayerUp, app.layer + 1 < nl),
            act("Move Down", "Ctrl+[", Cmd::LayerDown, app.layer > 0),
            Sep,
            act("Merge Down", "Ctrl+E", Cmd::LayerMergeDown, app.layer > 0),
            act("Flatten Image", "", Cmd::LayerFlatten, app.doc.layers.len() > 1),
        ],
        PopupKind::LayerBlend => {
            let layer = &app.doc.layers[app.layer];
            crate::core::BlendMode::ALL
                .iter()
                .map(|&m| Item::Act {
                    label: m.name().into(),
                    key: "",
                    cmd: Cmd::LayerBlend(m),
                    enabled: !layer.folder,
                    checked: Some(layer.blend == m),
                })
                .collect()
        }
        PopupKind::LayerAlign => vec![
            act("Align Layer Left", "", Cmd::AlignCel(crate::align::Edge::Left), true),
            act("Align Layer Horizontal Centres", "", Cmd::AlignCel(crate::align::Edge::CentreX), true),
            act("Align Layer Right", "", Cmd::AlignCel(crate::align::Edge::Right), true),
            act("Align Layer Top", "", Cmd::AlignCel(crate::align::Edge::Top), true),
            act("Align Layer Vertical Centres", "", Cmd::AlignCel(crate::align::Edge::CentreY), true),
            act("Align Layer Bottom", "", Cmd::AlignCel(crate::align::Edge::Bottom), true),
        ],
        PopupKind::LayerMode(li) => {
            let m = app.doc.layers[li].mode;
            vec![
                chk(
                    "Independent: each frame its own",
                    "",
                    Cmd::LayerModeSet(li, FrameMode::Independent),
                    m == FrameMode::Independent,
                ),
                chk(
                    "Copied: one copy, then separate",
                    "",
                    Cmd::LayerModeSet(li, FrameMode::Copied),
                    m == FrameMode::Copied,
                ),
                chk(
                    "Linked: edits change every frame",
                    "",
                    Cmd::LayerModeSet(li, FrameMode::Linked),
                    m == FrameMode::Linked,
                ),
            ]
        }
        PopupKind::Menu(4) | PopupKind::FrameCtx => vec![
            act("New Frame", "Alt+N", Cmd::FrameNew, true),
            act("Duplicate Frame", "Alt+D", Cmd::FrameDuplicate, true),
            act("Copy Frame", "", Cmd::FrameCopy, true),
            act("Paste Frame", "", Cmd::FramePaste, app.frame_clip.is_some()),
            act("Delete Frame", "Alt+Del", Cmd::FrameDelete, nf > 1),
            Sep,
            act(if app.playing { "Pause" } else { "Play" }, "Enter", Cmd::PlayToggle, nf > 1),
            act("Stop", "", Cmd::PlayStop, app.playing),
            chk("Play Forwards", "", Cmd::SetPlayMode(TagDirection::Forward), app.play_mode == TagDirection::Forward),
            chk("Play Backwards", "", Cmd::SetPlayMode(TagDirection::Reverse), app.play_mode == TagDirection::Reverse),
            chk("Ping-Pong", "", Cmd::SetPlayMode(TagDirection::PingPong), app.play_mode == TagDirection::PingPong),
            act("Playback Speed…", "", Cmd::PlaySpeed, true),
            chk("Loop", "", Cmd::LoopToggle, app.doc.loops_at(app.frame)),
            act("Frame Duration…", "", Cmd::FrameDuration, true),
            act("Frame Rate…", "", Cmd::FrameRate, true),
            act("Continue Frames", "", Cmd::ContinueFrames, app.frame_range().len() > 1),
            act("Reverse Frames", "", Cmd::FrameReverse, app.frame_range().len() > 1),
            act("Add Tag from Selection", "", Cmd::TagAdd, true),
            Sep,
            Item::Submenu { label: "Cels", kind: PopupKind::CelMenu },
            Item::Submenu { label: "Animation Section", kind: PopupKind::Sections },
            Item::Submenu { label: "Navigate", kind: PopupKind::FrameNavigate },
        ],
        PopupKind::FrameNavigate => vec![
            act("First Frame", "Home", Cmd::FrameFirst, true),
            act("Previous Frame", ",", Cmd::FramePrev, true),
            act("Next Frame", ".", Cmd::FrameNext, true),
            act("Last Frame", "End", Cmd::FrameLast, true),
        ],
        PopupKind::Menu(5) => menu_items(app, PopupKind::EditSelect),
        PopupKind::Menu(6) => vec![
            Item::Submenu { label: "Zoom", kind: PopupKind::ViewZoom },
            Item::Submenu { label: "Grid and Rulers", kind: PopupKind::ViewGrid },
            Item::Submenu { label: "Pixel Aspect", kind: PopupKind::ViewAspect },
            Item::Submenu { label: "Show", kind: PopupKind::ViewShow },
            Sep,
            Item::Submenu { label: "Panels", kind: PopupKind::Panels },
            Sep,
            chk("Fullscreen", "F11", Cmd::ToggleFullscreen, app.fullscreen),
            chk("Hide Panels and Bars", "Tab", Cmd::ToggleCanvasOnly, app.canvas_only),
            Item::Submenu { label: "Recent Tools", kind: PopupKind::ViewRecentTools },
            Item::Submenu { label: "Interface", kind: PopupKind::ViewInterface },
            Item::Submenu { label: "Theme", kind: PopupKind::ViewThemes },
        ],
        PopupKind::ViewShow => vec![
            chk("Split View", "", Cmd::ToggleSplitView, app.split_view),
            chk("Show Transparent", "", Cmd::ToggleTransparent, app.show_transparent),
            chk("Onion Skin", "F3", Cmd::ToggleOnion, app.onion),
            chk("Onion Skin, Current Layer Only", "", Cmd::ToggleOnionCurrentOnly, app.onion_current_only),
        ],
        PopupKind::ViewZoom => vec![
            act("Zoom In", "+", Cmd::ZoomIn, true),
            act("Zoom Out", "−", Cmd::ZoomOut, true),
            act("Fit to Window", "Ctrl+0", Cmd::ZoomFit, true),
            act("Actual Size", "Ctrl+1", Cmd::ZoomActual, true),
        ],
        PopupKind::ViewGrid => vec![
            chk("Grid", "Ctrl+G", Cmd::ToggleGrid, app.show_grid),
            chk("Tile Grid", "", Cmd::ToggleTileGrid, app.show_tile_grid),
            chk("Snap to Grid", "Ctrl+Shift+G", Cmd::ToggleSnapGrid, app.snap_to_grid),
            chk("Rulers", "", Cmd::ToggleRulers, app.show_rulers),
            Sep,
            chk(
                "Tile Horizontally",
                "",
                Cmd::SetTiling(crate::app::Tiling::Horizontal),
                app.tiling == crate::app::Tiling::Horizontal,
            ),
            chk(
                "Tile Vertically",
                "",
                Cmd::SetTiling(crate::app::Tiling::Vertical),
                app.tiling == crate::app::Tiling::Vertical,
            ),
            chk("Tile Both Ways", "", Cmd::SetTiling(crate::app::Tiling::Both), app.tiling == crate::app::Tiling::Both),
            chk("Tile Preview (3 × 3)", "", Cmd::ToggleTilePreview, app.tile_preview),
            Sep,
            act("Grid Size…", "", Cmd::GridSize, true),
            act("Tile Size…", "", Cmd::TileSize, app.doc.tileset.is_some()),
            act("Repeat Cells…", "", Cmd::RepeatCells, true),
            act("Clear Guides", "", Cmd::ClearGuides, !app.doc.guides.is_empty()),
        ],
        PopupKind::ViewAspect => vec![
            chk("Pixel Aspect 1:1", "", Cmd::SetPixelAspect(1), app.pixel_aspect == 1),
            chk("Pixel Aspect 2:1 (wide)", "", Cmd::SetPixelAspect(2), app.pixel_aspect == 2),
            chk("Pixel Aspect 3:1 (wide)", "", Cmd::SetPixelAspect(3), app.pixel_aspect == 3),
        ],
        PopupKind::ViewInterface => vec![
            chk("Interface 100%", "", Cmd::SetUiScale(1.0), app.ui_scale == 1.0),
            chk("Interface 125%", "", Cmd::SetUiScale(1.25), app.ui_scale == 1.25),
            chk("Interface 150%", "", Cmd::SetUiScale(1.5), app.ui_scale == 1.5),
            chk("Interface 200%", "", Cmd::SetUiScale(2.0), app.ui_scale == 2.0),
        ],
        PopupKind::ViewThemes => app
            .themes
            .iter()
            .enumerate()
            .map(|(i, (name, _))| chk(&format!("{name} Theme"), "", Cmd::SetTheme(i), *name == app.theme))
            .collect(),
        PopupKind::Panels => PanelKind::ALL
            .into_iter()
            .map(|k| chk(k.name(), "", Cmd::TogglePanelVisible(k), !app.panels.layout.is_hidden(k)))
            .collect(),
        PopupKind::Menu(7) => vec![
            act("New Window", "", Cmd::NewWindow, true),
            act("Preview in New Window", "", Cmd::PreviewWindow, true),
            Sep,
            Item::Submenu { label: "Tabs", kind: PopupKind::WindowTabs },
            Item::Submenu { label: "Dock or Float Panel", kind: PopupKind::WindowPanels },
            Item::Submenu { label: "Layouts", kind: PopupKind::WindowLayouts },
        ],
        PopupKind::WindowTabs => {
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
            ]);
            v
        }
        PopupKind::WindowPanels => PanelKind::ALL
            .into_iter()
            .map(|k| {
                let floating = matches!(app.panels.layout.dock_of(k), Dock::Floating(_));
                let label =
                    if floating { format!("Dock {} Panel", k.name()) } else { format!("Float {} Panel", k.name()) };
                act(&label, "", Cmd::TogglePanelFloat(k), true)
            })
            .collect(),
        PopupKind::WindowLayouts => {
            let mut v = vec![
                act("Save Layout As…", "", Cmd::SaveLayout, true),
                act("Reset Layout", "", Cmd::ResetLayout, true),
            ];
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
            Sep,
            act("Documentation", "", Cmd::OpenDocs, true),
            act("Sprixel Website", "", Cmd::OpenWebsite, true),
            act("Report an Issue", "", Cmd::OpenIssues, true),
            Sep,
            act("About Sprixel", "", Cmd::About, true),
        ],
        PopupKind::Zoom => {
            let mut v: Vec<Item> =
                ZOOM_LEVELS.iter().map(|&z| chk(&zoom_label(z), "", Cmd::SetZoom(z), app.zoom == z)).collect();
            v.push(Sep);
            v.push(act("Fit to Window", "Ctrl+0", Cmd::ZoomFit, true));
            v
        }
        PopupKind::Palette => vec![
            Item::Submenu { label: "Add Colours", kind: PopupKind::PaletteAddColours },
            Item::Submenu { label: "Swatch", kind: PopupKind::PaletteSwatch },
            Item::Submenu { label: "Arrange", kind: PopupKind::PaletteArrange },
            Item::Submenu { label: "Animation", kind: PopupKind::PaletteAnimation },
            Item::Submenu { label: "History", kind: PopupKind::PaletteHistory },
            Sep,
            Item::Submenu { label: "Import & Export", kind: PopupKind::PaletteFiles },
            chk("Lock Palette", "", Cmd::TogglePaletteLock, app.palette_locked),
            Sep,
            Item::Submenu { label: "Defaults", kind: PopupKind::PaletteDefaults },
        ],
        PopupKind::PaletteAnimation => {
            let mut v = vec![
                act("Add Cycle…", "", Cmd::PaletteCycleAdd, app.palette.len() >= 2),
                chk("Play Cycles in Preview", "", Cmd::ToggleCyclesPlaying, app.cycles_playing),
            ];
            for (i, cy) in app.doc.palette_cycles.iter().enumerate() {
                let label = format!("Remove Cycle {}–{}", cy.from + 1, cy.to + 1);
                v.push(act(&label, "", Cmd::PaletteCycleRemove(i), true));
            }
            v.push(Sep);
            v.push(act("Recolour Swatch on This Frame…", "", Cmd::FrameRecolour, app.palette_sel < app.palette.len()));
            v.push(act(
                "Clear This Frame's Recolours",
                "",
                Cmd::FrameRecolourClear,
                !app.doc.frames[app.frame].recolours.is_empty(),
            ));
            v
        }
        PopupKind::PaletteHistory => {
            if app.palette_history.is_empty() {
                vec![act("Nothing replaced yet", "", Cmd::PaletteHistory(0), false)]
            } else {
                app.palette_history
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(i, p)| act(&format!("{} colours", p.len()), "", Cmd::PaletteHistory(i), true))
                    .collect::<Vec<_>>()
            }
        }
        PopupKind::PaletteAddColours => vec![
            act("Add Primary Colour", "", Cmd::PaletteAdd, true),
            act("Add Complementary Colour", "", Cmd::PaletteHarmony(crate::palette::Harmony::Complementary), true),
            act("Add Analogous Colours", "", Cmd::PaletteHarmony(crate::palette::Harmony::Analogous), true),
            act("Add Triadic Colours", "", Cmd::PaletteHarmony(crate::palette::Harmony::Triadic), true),
            act("Colour Ramp…", "", Cmd::PaletteRamp, true),
        ],
        PopupKind::PaletteSwatch => vec![
            act("Edit Colour…", "", Cmd::PaletteEdit, true),
            act("Copy Colour", "", Cmd::PaletteCopy, app.palette_sel < app.palette.len()),
            act("Paste Colour", "", Cmd::PalettePaste, app.palette_clip.is_some() && app.palette.len() < 256),
            act("Replace Swatch with Primary", "", Cmd::PaletteReplace, app.palette_sel < app.palette.len()),
            Sep,
            act("Remove Colour", "", Cmd::PaletteRemove, app.palette.len() > 1),
        ],
        PopupKind::PaletteArrange => {
            let here = app.section_at(app.palette_sel).is_some();
            vec![
                act("Sort by Hue", "", Cmd::PaletteSort(crate::palette::SortBy::Hue), app.palette.len() > 1),
                act(
                    "Sort by Lightness",
                    "",
                    Cmd::PaletteSort(crate::palette::SortBy::Lightness),
                    app.palette.len() > 1,
                ),
                act("Resize Palette…", "", Cmd::PaletteResize, true),
                Sep,
                act("New Section Here…", "", Cmd::PaletteSectionNew, app.palette_sel < app.palette.len()),
                act("Rename Section…", "", Cmd::PaletteSectionRename, here),
                act("Remove Section", "", Cmd::PaletteSectionRemove, here),
                act("Clear Sections", "", Cmd::PaletteSectionClear, !app.doc.palette_sections.is_empty()),
            ]
        }
        PopupKind::PaletteFiles => vec![
            act("Import Palette…", "", Cmd::PaletteImport, true),
            act("Palette from Sprite…", "", Cmd::PaletteFromSprite, true),
            Sep,
            act("Export Palette…", "", Cmd::PaletteExport, true),
            act("Save as Preset…", "", Cmd::PaletteSaveAsPreset, true),
        ],
        PopupKind::PaletteDefaults => vec![
            act("Reset Palette", "", Cmd::PaletteReset, true),
            Sep,
            act("Set as Default Palette", "", Cmd::SetDefaultPalette, true),
            act("Use Built-in Default", "", Cmd::ResetDefaultPalette, !app.default_palette.is_empty()),
        ],
        // Drawn as a list of colour strips by `draw_preset_list`, not as text items.
        PopupKind::PalettePresets => Vec::new(),
        PopupKind::BrushPresets => {
            let mut v = vec![act("Save current as preset", "", Cmd::SaveBrushPreset, true)];
            // The presets used lately, newest first, then all of them.
            let recent: Vec<usize> =
                app.recent_brushes.iter().filter_map(|n| app.brush_presets.iter().position(|p| p.name == *n)).collect();
            if !recent.is_empty() {
                v.push(Item::Sep);
                for i in recent {
                    v.push(act(&format!("Recent: {}", app.brush_presets[i].name), "", Cmd::ApplyBrushPreset(i), true));
                }
            }
            if !app.brush_presets.is_empty() {
                v.push(Item::Sep);
            }
            for (i, p) in app.brush_presets.iter().enumerate() {
                let label = if p.tip.is_some() { format!("{}  (custom tip)", p.name) } else { p.name.clone() };
                v.push(act(&label, "", Cmd::ApplyBrushPreset(i), true));
            }
            v.push(Item::Sep);
            v.push(act("Round nib", "", Cmd::ClearBrushTip, app.brush_tip.is_some()));
            v.push(act("Use a PNG as the tip…", "", Cmd::ImportBrushTip, true));
            v.push(act("Delete last preset", "", Cmd::DeleteBrushPreset, !app.brush_presets.is_empty()));
            v.push(Item::Sep);
            v.push(act("Import presets…", "", Cmd::ImportBrushPresets, true));
            v.push(act("Export presets…", "", Cmd::ExportBrushPresets, !app.brush_presets.is_empty()));
            v
        }
        PopupKind::TextFont => {
            // Import comes first, so it is in reach however many fonts are installed.
            let mut v = vec![
                chk("Pixel (built in)", "", Cmd::SetTextFont(0), app.text_font.is_none()),
                act("Import Font…", "", Cmd::ImportFont, true),
                Sep,
            ];
            for (i, f) in app.fonts.files.iter().enumerate() {
                let mut label = crate::fonts::label(f);
                if crate::fonts::is_bitmap(f) {
                    label.push_str(" (bitmap)");
                }
                v.push(chk(&label, "", Cmd::SetTextFont(i + 1), app.text_font.as_ref() == Some(f)));
            }
            v
        }
    }
}

/// For a menu whose rows are `heights` pixels tall, how many rows fit in `room` pixels
/// (an 8 pixel margin included) when the first row shown is `start`. Returns (rows shown, height used).
fn menu_window(heights: &[i32], start: usize, room: i32) -> (usize, i32) {
    let mut used = 8;
    let mut shown = 0;
    for &h in heights.iter().skip(start) {
        if used + h > room {
            break;
        }
        used += h;
        shown += 1;
    }
    (shown, used)
}

/// How long the pointer may rest on another row before an open submenu closes.
/// The Change a Shortcut dialog's list: its height, and the height of each command's row.
const CHANGE_BODY_H: i32 = 420;
const CHANGE_ROW_H: i32 = 30;

const SUBMENU_PAUSE: std::time::Duration = std::time::Duration::from_millis(300);

/// Whether `sub` is one of the submenus of the menu `menu`. A submenu left over from another menu, such
/// as Open Recent after moving along the menu bar to Layer, is not.
fn submenu_belongs(app: &App, menu: PopupKind, sub: PopupKind) -> bool {
    menu_items(app, menu).iter().any(|it| matches!(it, Item::Submenu { kind, .. } if *kind == sub))
}

/// The scroll position of menu `level`: 0 is the popup menu, and each submenu is one more.
fn menu_scroll(app: &App, level: usize) -> usize {
    if level == 0 {
        app.popup_scroll
    } else {
        app.submenus.get(level - 1).map_or(0, |s| s.scroll)
    }
}

fn popup(app: &mut App, c: &mut Ctx) {
    let Some(p) = app.popup else {
        app.submenus.clear();
        app.submenu_leave = None;
        app.popup_scroll = 0;
        return;
    };
    // Each submenu must belong to the menu before it. Any that don't (a menu left over from another
    // menu bar item, for one) and everything after them are dropped.
    let mut parent = p.kind;
    let mut keep = 0;
    for s in &app.submenus {
        if !submenu_belongs(app, parent, s.at.kind) {
            break;
        }
        parent = s.at.kind;
        keep += 1;
    }
    app.submenus.truncate(keep);
    if p.kind == PopupKind::PalettePresets {
        let r = draw_preset_list(app, c, p);
        if c.inp.any_press() && !c.inp.used && !r.contains(c.inp.mx, c.inp.my) {
            app.popup = None;
            app.submenus.clear();
            c.inp.used = true;
        }
        return;
    }
    // Each menu is drawn beside the one before it. A menu may open a submenu while it is drawn, and
    // that one is drawn in the same pass.
    let (r0, hovered0) = draw_menu(app, c, p, None, 0);
    let mut rects = vec![r0];
    let mut hovered = vec![hovered0];
    let mut level = 0;
    while level < app.submenus.len() {
        let at = app.submenus[level].at;
        let (r, hov) = draw_menu(app, c, at, Some(rects[level]), level + 1);
        rects.push(r);
        hovered.push(hov);
        level += 1;
    }
    // The wheel scrolls a menu that is taller than the space below its anchor.
    for (level, &r) in rects.iter().enumerate() {
        let wheel = c.take_wheel(r);
        if wheel != 0.0 {
            let now = menu_scroll(app, level) as i32 - wheel.signum() as i32;
            let now = now.max(0) as usize;
            if level == 0 {
                app.popup_scroll = now;
            } else if let Some(s) = app.submenus.get_mut(level - 1) {
                s.scroll = now;
            }
        }
    }
    // Moving from a menu onto a row that doesn't open a submenu closes the submenus beside it, but only
    // after a short pause: the pointer often crosses other rows on its way to a submenu.
    let pointer = rects.iter().rposition(|r| r.contains(c.inp.mx, c.inp.my));
    let close_from = pointer.filter(|&k| k < app.submenus.len() && !hovered[k]);
    match close_from {
        Some(k) => {
            let since = *app.submenu_leave.get_or_insert_with(std::time::Instant::now);
            if since.elapsed() >= SUBMENU_PAUSE {
                app.submenus.truncate(k);
                app.submenu_leave = None;
            }
        }
        None => app.submenu_leave = None,
    }
    // A press anywhere outside the menus closes them and is swallowed.
    let inside = pointer.is_some();
    if c.inp.any_press() && !c.inp.used && !inside {
        app.popup = None;
        app.submenus.clear();
        c.inp.used = true;
    }
}

/// Width of the palette presets list, and the height of each preset's row in it.
const PRESET_LIST_W: i32 = 280;
const PRESET_ROW_H: i32 = 40;
/// Most preset rows the list shows at once.
const PRESET_MAX_ROWS: i32 = 15;

/// Width of one colour in a preset's strip: as wide as the strip allows, from 2 to 14 pixels.
fn preset_swatch_width(colours: usize, strip_w: i32) -> i32 {
    (strip_w / colours.max(1) as i32).clamp(2, 14)
}

/// The palette presets list: each preset's name over a strip of its colours. A click
/// applies that preset. Returns the box.
fn draw_preset_list(app: &mut App, c: &mut Ctx, p: Popup) -> Rect {
    let th = c.th;
    let win = c.cv.bounds();
    let presets = app.palette_presets.clone();
    // At most 15 rows at a time, and fewer when the window is short; a longer list scrolls with the wheel.
    let fits = ((win.h - 8 - 8) / PRESET_ROW_H).clamp(1, PRESET_MAX_ROWS) as usize;
    let shown = presets.len().max(1).min(fits);
    let h = 8 + shown as i32 * PRESET_ROW_H;
    let x = p.x.min(win.w - PRESET_LIST_W - 4).max(0);
    let y = if p.y + h > win.h - 4 { (win.h - h - 4).max(0) } else { p.y };
    let r = Rect::new(x, y, PRESET_LIST_W, h);
    let top = app.popup_scroll.min(presets.len().saturating_sub(shown));
    let wheel = c.take_wheel(r);
    if wheel != 0.0 {
        app.popup_scroll = (top as i32 - wheel.signum() as i32).max(0) as usize;
    }
    c.cv.blend_fill(Rect::new(r.x + 3, r.y + 4, r.w, r.h), 0, 80);
    c.cv.panel(r, 6, th.popup, th.border);
    if presets.is_empty() {
        let row = Rect::new(r.x + 4, r.y + 4, r.w - 8, PRESET_ROW_H - 4);
        c.cv.text_mid(row.x + 10, row, "No palette files found", FS, th.dim);
    }
    // Presets used lately come first, newest first, marked as recent.
    let recent: Vec<usize> =
        app.recent_presets.iter().filter_map(|n| presets.iter().position(|p| p.name == *n)).collect();
    let order: Vec<usize> = recent.iter().copied().chain((0..presets.len()).filter(|i| !recent.contains(i))).collect();
    for (slot, &i) in order[top.min(order.len())..order.len().min(top + shown)].iter().enumerate() {
        let preset = &presets[i];
        let name = if recent.contains(&i) { format!("{}  ·  recent", preset.name) } else { preset.name.clone() };
        let row = Rect::new(r.x + 4, r.y + 4 + slot as i32 * PRESET_ROW_H, r.w - 8, PRESET_ROW_H - 4);
        let hov = c.hover(row);
        if hov {
            c.cv.fill_round(row, 4, th.accent);
        }
        let fg = if hov { th.on_accent } else { th.text };
        c.cv.text_mid(row.x + 10, Rect::new(row.x, row.y, row.w, 20), &name, FS, fg);
        let strip_w = row.w - 20;
        let s = preset_swatch_width(preset.colours.len(), strip_w);
        for (k, col) in preset.colours.iter().enumerate() {
            c.cv.fill(Rect::new(row.x + 10 + k as i32 * s, row.y + 22, s, 10), rgba_to_u32(*col));
        }
        if c.click(row) {
            app.popup = None;
            app.submenus.clear();
            c.cmds.push(Cmd::PalettePreset(i));
        } else if c.rclick(row) {
            app.popup = Some(Popup { kind: PopupKind::PresetCtx(i), x: c.inp.mx, y: c.inp.my });
        }
    }
    r
}

/// Draws one menu box and its items. Returns the box and whether its submenu
/// row is under the pointer. Hovering a submenu row opens that submenu beside it.
/// A submenu (given its parent's box) opens to the left of the parent when the
/// right side of the window has no room, so it never covers its parent.
fn draw_menu(app: &mut App, c: &mut Ctx, p: Popup, parent: Option<Rect>, level: usize) -> (Rect, bool) {
    let th = c.th;
    let items = menu_items(app, p.kind);
    let mut w = 180;
    let mut h = 8;
    for it in &items {
        match it {
            Item::Sep => h += 9,
            Item::Submenu { label, .. } => {
                w = w.max(c.cv.measure(label, FS) + 52 + 24);
                h += 28;
            }
            Item::Act { label, key, .. } => {
                let kw = if key.is_empty() { 0 } else { c.cv.measure(key, FS_SMALL) + 28 };
                w = w.max(c.cv.measure(label, FS) + kw + 52);
                h += 28;
            }
        }
    }
    let win = c.cv.bounds();
    // A top-level menu taller than the space below its anchor shows the rows that fit,
    // from the scroll position. Taking the rest of the window would cover the menu bar.
    // The Font menu shows at most ten rows at a time; the wheel scrolls to the rest.
    let room = match p.kind {
        PopupKind::TextFont | PopupKind::BrushPresets => (win.h - p.y - 16).clamp(60, 8 + 10 * 28),
        _ => (win.h - p.y - 16).max(60),
    };
    let (items, h) = if h > room {
        let heights: Vec<i32> = items.iter().map(|it| if matches!(it, Item::Sep) { 9 } else { 28 }).collect();
        let start = menu_scroll(app, level).min(items.len().saturating_sub(1));
        let (count, used) = menu_window(&heights, start, room);
        (items.into_iter().skip(start).take(count).collect(), used)
    } else {
        (items, h)
    };
    let mut x = p.x;
    if let Some(parent) = parent {
        let left = parent.x - w - 2;
        if x + w + 4 > win.w && left >= 0 {
            x = left;
        }
    }
    let x = x.min(win.w - w - 4).max(0);
    let y = if p.y + h > win.h - 4 { (win.h - h - 4).max(0) } else { p.y };
    let r = Rect::new(x, y, w, h);
    c.cv.blend_fill(Rect::new(r.x + 3, r.y + 4, r.w, r.h), 0, 80);
    c.cv.panel(r, 6, th.popup, th.border);

    let mut sub_row_hovered = false;
    let mut yy = r.y + 4;
    for it in items {
        match it {
            Item::Sep => {
                c.cv.fill(Rect::new(r.x + 10, yy + 4, r.w - 20, 1), th.border);
                yy += 9;
            }
            Item::Submenu { label, kind } => {
                let row = Rect::new(r.x + 4, yy, r.w - 8, 28);
                let hov = c.hover(row);
                let open = app.submenus.get(level).is_some_and(|s| s.at.kind == kind);
                // An open submenu stays lit only while the pointer is not on another row of this menu. The
                // submenu closes after a short pause, so for that moment it would otherwise light two rows.
                let on_other_row = r.contains(c.inp.mx, c.inp.my) && !hov;
                let lit = hov || (open && !on_other_row);
                if lit {
                    c.cv.fill_round(row, 4, th.accent);
                }
                let fg = if lit { th.on_accent } else { th.text };
                c.cv.text_mid(row.x + 30, row, label, FS, fg);
                c.cv.icon(Icon::ArrowRight, row.right() - 22, row.y + 7, 14, fg);
                if hov {
                    sub_row_hovered = true;
                    if !open {
                        app.submenus.truncate(level);
                        let at = Popup { kind, x: r.right() + 2, y: row.y - 4 };
                        app.submenus.push(crate::app::OpenSubmenu { at, scroll: 0 });
                    }
                }
                yy += 28;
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
                // The shortcut shown is the current one, so a changed shortcut shows here too.
                let shown = app.shortcut_text(cmd, key);
                if !shown.is_empty() {
                    let kw = c.cv.measure(&shown, FS_SMALL);
                    c.cv.text_mid(
                        row.right() - 12 - kw,
                        row,
                        &shown,
                        FS_SMALL,
                        if hov { th.on_accent } else { th.dim },
                    );
                }
                if enabled && c.click(row) {
                    app.popup = None;
                    app.submenus.clear();
                    c.cmds.push(cmd);
                }
                yy += 28;
            }
        }
    }
    (r, sub_row_hovered)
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
        ("Tile Grid", app.show_tile_grid, Cmd::ToggleTileGrid),
        ("Rulers", app.show_rulers, Cmd::ToggleRulers),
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
    stepper_text(c, x, row, label, &value.to_string(), tip)
}

/// A stepper whose value box shows `shown`, which may be a fraction such as "0.5".
fn stepper_text(c: &mut Ctx, x: i32, row: Rect, label: &str, shown: &str, tip: &str) -> (i32, i32) {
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
    c.cv.text_center(value_r, shown, FS, th.text);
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

    if matches!(
        tool,
        Tool::Pencil
            | Tool::Eraser
            | Tool::Line
            | Tool::Rectangle
            | Tool::Ellipse
            | Tool::FilledRectangle
            | Tool::FilledEllipse
            | Tool::Freehand
            | Tool::Polygon
            | Tool::Spray
            | Tool::Airbrush
            | Tool::Blur
            | Tool::Jumble
            | Tool::Smudge
            | Tool::Shading
            | Tool::ColourReplace
            | Tool::Brush
            | Tool::Dither
    ) {
        let (d, w) = stepper(c, x, r, "Size", app.brush, "Brush size ([ and ])");
        match d.signum() {
            -1 => c.cmds.push(Cmd::BrushSmaller),
            1 => c.cmds.push(Cmd::BrushBigger),
            _ => {}
        }
        x += w + 22;
    }
    if tool == Tool::Brush {
        let fields = [
            (crate::brushes::BrushField::Hardness, "Hardness", app.brush_hardness, "Hard edge at 100, soft at 0"),
            (crate::brushes::BrushField::Opacity, "Opacity", app.brush_opacity, "How much paint each dab lays down"),
            (
                crate::brushes::BrushField::Spacing,
                "Spacing",
                app.brush_spacing,
                "Distance between dabs, as a percent of the size",
            ),
            (crate::brushes::BrushField::Angle, "Angle", app.brush_angle, "Turns the flat nib, in degrees"),
            (
                crate::brushes::BrushField::Rotation,
                "Rotation",
                app.brush_rotation,
                "Random turn of each dab, up to 90 degrees at 100",
            ),
        ];
        for (field, label, value, tip) in fields {
            let (d, w) = stepper(c, x, r, label, value, tip);
            match d.signum() {
                -1 => c.cmds.push(Cmd::AdjustBrush(field, -1)),
                1 => c.cmds.push(Cmd::AdjustBrush(field, 1)),
                _ => {}
            }
            x += w + 22;
        }
        let dd = Rect::new(x, r.y + 7, 120, r.h - 14);
        if dropdown(c, dd, "Presets", "Brush presets, custom tips and preset files") {
            app.popup_scroll = 0;
            app.popup = Some(Popup { kind: PopupKind::BrushPresets, x: dd.x, y: dd.bottom() + 2 });
        }
        x = dd.right() + 22;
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
        Tool::Rectangle | Tool::Ellipse | Tool::Freehand | Tool::Polygon => {
            toggle(c, &mut x, "Filled", app.fill_shapes, Cmd::ToggleFilled, "Fill the shape's inside")
        }
        Tool::Fill => {
            toggle(
                c,
                &mut x,
                "Contiguous",
                app.contiguous,
                Cmd::ToggleContiguous,
                "Off: replace the colour everywhere on the layer",
            );
            if app.contiguous {
                toggle(
                    c,
                    &mut x,
                    "Diagonal",
                    app.fill_diagonal,
                    Cmd::ToggleFillDiagonal,
                    "Also spread through pixels that touch only at a corner",
                );
            }
        }
        Tool::Outline => toggle(
            c,
            &mut x,
            "Inner",
            app.outline_inner,
            Cmd::ToggleOutlineInner,
            "Draw inside the shapes' edges instead of outside",
        ),
        Tool::MagicWand => {
            let (d, w) = stepper(
                c,
                x,
                r,
                "Tolerance",
                app.wand_tolerance as i32,
                "How close a colour must be to match, 0 for exact",
            );
            match d.signum() {
                -1 => c.cmds.push(Cmd::AdjustWandTolerance(-1)),
                1 => c.cmds.push(Cmd::AdjustWandTolerance(1)),
                _ => {}
            }
            x += w + 22;
            toggle(
                c,
                &mut x,
                "Global",
                app.wand_global,
                Cmd::ToggleWandGlobal,
                "Select every matching pixel in the layer, not only the connected ones",
            );
        }
        Tool::Dither => {
            let (d, w) = stepper(c, x, r, "Density", app.dither, "Share of the primary colour in the pattern, percent");
            match d.signum() {
                -1 => c.cmds.push(Cmd::AdjustDither(-1)),
                1 => c.cmds.push(Cmd::AdjustDither(1)),
                _ => {}
            }
            x += w + 22;
            if text_button(c, Rect::new(x, r.y + 7, 110, r.h - 14), "Pattern…", false) {
                c.cmds.push(Cmd::ImportDitherPattern);
            }
            x += 110 + 8;
            if app.dither_pattern.is_some() && text_button(c, Rect::new(x, r.y + 7, 70, r.h - 14), "Bayer", false) {
                c.cmds.push(Cmd::ResetDitherPattern);
            }
            x += 70 + 22;
        }
        Tool::Shading => {
            let (on, w) = checkbox(c, x, r, "Ramp", app.shade_ink);
            if on {
                c.cmds.push(Cmd::ToggleShadeInk);
            }
            x += w + 22;
            let label = if app.shade_ramp.is_empty() { "Palette ramp…" } else { "Ramp…" };
            if text_button(c, Rect::new(x, r.y + 7, 130, r.h - 14), label, false) {
                c.cmds.push(Cmd::EditShadeRamp);
            }
            x += 130 + 22;
        }
        Tool::Slice => {
            let buttons = [
                ("Properties…", Cmd::SliceProperties, "Edit the selected slice's name, size, pivot and centre"),
                ("From Selection", Cmd::SliceFromSelection, "Make a slice of the pixel selection's bounds"),
                ("Delete", Cmd::SliceDelete, "Delete the selected slice"),
            ];
            for (label, cmd, tip) in buttons {
                let b = Rect::new(x, r.y + 7, 116, r.h - 14);
                c.tip(b, tip);
                if text_button(c, b, label, false) {
                    c.cmds.push(cmd);
                }
                x += 116 + 6;
            }
            x += 16;
        }
        Tool::Tile => {
            let note = match &app.doc.tileset {
                None => "Make a tilemap layer first: Layer › Convert to Tilemap…",
                Some(_) => "Pick and turn tiles in the Tiles panel",
            };
            x += c.cv.text_mid(x, r, note, FS_SMALL, th.dim) + 24;
        }
        Tool::Text => {
            let name = match &app.text_font {
                Some(path) => crate::fonts::label(path),
                None => "Pixel".to_string(),
            };
            let shown: String = name.chars().take(16).collect();
            let dd = Rect::new(x, r.y + 7, 150, r.h - 14);
            if dropdown(c, dd, &shown, "Font") {
                app.popup_scroll = 0;
                app.popup = Some(Popup { kind: PopupKind::TextFont, x: dd.x, y: dd.bottom() + 2 });
            }
            // A sample of the font at the chosen size, so a font can be judged before typing.
            let th = c.th;
            let pv = Rect::new(dd.right() + 6, r.y + 5, 96, r.h - 10);
            c.cv.fill_round(pv, 4, th.field);
            let ink = [(th.text >> 16) as u8, (th.text >> 8) as u8, th.text as u8, 255];
            let sample = app.text_preview("Abc 12", ink);
            draw_image_fit(c, pv.inset(3), &sample);
            c.tip(pv, "Preview of the font at this size");
            x = pv.right() + 22;
            let tip = if app.text_font_is_outline() {
                "Font size in pixels"
            } else {
                "Pixel or bitmap font size: 1 to 5 times normal"
            };
            let (d, w) = stepper(c, x, r, "Size", app.text_size, tip);
            match d.signum() {
                -1 => c.cmds.push(Cmd::TextSmaller),
                1 => c.cmds.push(Cmd::TextBigger),
                _ => {}
            }
            x += w + 22;
            // How the text sits on the point it was placed at.
            for align in crate::tools::TextAlign::ALL {
                let b = Rect::new(x, r.y + 7, 58, r.h - 14);
                c.tip(
                    b,
                    &format!(
                        "{} align: the text {}",
                        align.name(),
                        match align {
                            crate::tools::TextAlign::Left => "starts at the click",
                            crate::tools::TextAlign::Centre => "is centred on the click",
                            crate::tools::TextAlign::Right => "ends at the click",
                        }
                    ),
                );
                if text_button(c, b, align.name(), app.text_align == align) {
                    c.cmds.push(Cmd::SetTextAlign(align));
                }
                x = b.right() + 4;
            }
            x += 18;
            toggle(
                c,
                &mut x,
                "Background",
                app.text_background,
                Cmd::ToggleTextBackground,
                "Fill the text box with the secondary colour",
            );
        }
        _ => {}
    }
    let hint = match tool {
        Tool::Select => Some("Drag to select  ·  Ctrl+A select all  ·  Esc deselect"),
        Tool::EllipseSelect => Some("Drag to select an ellipse  ·  Esc deselect"),
        Tool::Lasso => Some("Drag around the pixels to select  ·  Esc deselect"),
        Tool::PolygonLasso => Some("Click to add points  ·  Enter closes the lasso  ·  Esc cancels"),
        Tool::MagicWand => Some("Click a colour to select its pixels  ·  Tolerance widens the match  ·  Global takes every match"),
        Tool::Picker => Some("Left click: primary colour  ·  Right click: secondary"),
        Tool::Move => Some("Drag or use the arrow keys  ·  Enter drops the pixels"),
        Tool::Hand => Some("Drag to pan  ·  Mouse wheel zooms"),
        Tool::Line => Some("Shift snaps to 45°"),
        Tool::Freehand => Some("Drag to draw  ·  releasing closes the shape"),
        Tool::Spray => Some("Hold and drag to spray  ·  Size sets the spray radius"),
        Tool::Airbrush => Some("Hold and drag for a soft spray that builds up  ·  Size sets the radius"),
        Tool::Gradient => Some("Drag from the primary to the secondary colour  ·  fills the selection or layer"),
        Tool::Outline => Some("Click to outline the shapes in this layer with the primary colour"),
        Tool::Zoom => Some("Click to zoom in  ·  right-click to zoom out"),
        Tool::Blur => Some("Drag over pixels to blur them  ·  Size sets the brush"),
        Tool::Jumble => Some("Drag to shuffle the pixels under the brush  ·  Size sets the brush"),
        Tool::Curve => Some("Drag a line, drag again to bend it  ·  Enter places it  ·  Esc cancels"),
        Tool::Bezier => Some("Drag the ends, click twice for the control points  ·  Enter places it  ·  Esc cancels"),
        Tool::Brush => {
            Some("Drag to paint with the flat nib  ·  Hardness, Opacity, Spacing, Angle and Rotation shape it")
        }
        Tool::Dither => Some("Drag to paint the brush area with a dither of the two colours  ·  Density sets the mix"),
        Tool::Smudge => Some("Drag to smear the colours under the brush  ·  Size sets the brush"),
        Tool::Shading => Some("Drag to lighten with the left button, darken with the right  ·  Size sets the brush  ·  Ramp steps along a colour ramp"),
        Tool::ColourReplace => {
            Some("Press on a colour to paint its matching pixels  ·  right button uses the secondary colour")
        }
        Tool::Text => Some("Click, type  ·  Alt+arrows move  ·  Enter places  ·  Esc cancels"),
        Tool::Plugin => Some("Press and drag to use the plugin tool chosen in File › Extensions › Plugin Commands"),
        Tool::Tile => Some("Click or drag to place the tile  ·  Right-click empties a cell  ·  Alt+click picks a cell's tile"),
        Tool::Slice => Some("Drag to draw a slice  ·  drag inside to move it  ·  drag its corner to resize  ·  double-click to edit"),
        Tool::Polygon => {
            Some("Click to add points  ·  click the first point, double-click or Enter to close  ·  Esc cancels")
        }
        _ => None,
    };
    if matches!(
        tool,
        Tool::Pencil
            | Tool::Eraser
            | Tool::Line
            | Tool::Rectangle
            | Tool::Ellipse
            | Tool::FilledRectangle
            | Tool::FilledEllipse
            | Tool::Freehand
            | Tool::Polygon
    ) {
        toggle(c, &mut x, "Mirror X", app.mirror_x, Cmd::ToggleMirrorX, "Mirror across the vertical centre line");
        toggle(c, &mut x, "Mirror Y", app.mirror_y, Cmd::ToggleMirrorY, "Mirror across the horizontal centre line");
        if app.mirror_x {
            let shown = format!("{:.1}", app.mirror_sum_x() as f32 / 2.0);
            let (d, w) = stepper_text(c, x, r, "Axis X", &shown, "Position of the vertical mirror line, in pixels");
            if d != 0 {
                c.cmds.push(Cmd::AdjustMirrorAxisX(d.signum()));
            }
            x += w + 22;
        }
        if app.mirror_y {
            let shown = format!("{:.1}", app.mirror_sum_y() as f32 / 2.0);
            let (d, w) = stepper_text(c, x, r, "Axis Y", &shown, "Position of the horizontal mirror line, in pixels");
            if d != 0 {
                c.cmds.push(Cmd::AdjustMirrorAxisY(d.signum()));
            }
            x += w + 22;
        }
        if app.mirror_axis_x.is_some() || app.mirror_axis_y.is_some() {
            if text_button(c, Rect::new(x, r.y + 7, 80, r.h - 14), "Centre", false) {
                c.cmds.push(Cmd::ResetMirrorAxes);
            }
            x += 80 + 22;
        }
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
    let sets = Tool::GROUPS.len() as i32;
    let pitch = ((col.h - 56) / sets).clamp(32, 46);
    // Each set's button shows the tool last used from that set.
    Tool::remember(&mut app.tool_set_shown, app.tool);
    let mut y = col.y;
    for (i, set) in Tool::GROUPS.iter().enumerate() {
        let r = Rect::new(col.x, y, col.w, pitch - 4);
        let shown = app.tool_set_shown[i];
        // A set with several tools opens its side menu from the corner mark or a right-click.
        let mut open_menu = false;
        if set.len() > 1 {
            open_menu = c.click(Rect::new(r.right() - 14, r.bottom() - 14, 14, 14));
            open_menu |= c.rclick(r);
        }
        if icon_button(c, r, shown.icon(), set.contains(&app.tool), true, shown.label()) {
            c.cmds.push(Cmd::SetTool(shown));
        }
        if set.len() > 1 {
            c.cv.icon(Icon::ArrowRight, r.right() - 13, r.bottom() - 13, 10, th.dim);
        }
        if open_menu {
            app.popup = Some(Popup { kind: PopupKind::ToolSet(i), x: r.right() + 6, y: r.y - 4 });
        }
        y += pitch;
    }
    // Primary / secondary colour chips.
    let y = y + 6;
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
    let (h, b, _, btn) = panel_header_ext(c, r, icon, title, button, tip, None);
    (h, b, btn)
}

/// A panel header. `extra` is an optional toggle (icon, selected, tip) left of the main button.
/// Returns (a drag started on the title, the main button clicked, the extra toggle clicked, the main button's rect).
/// A panel header: the title, a button at its right end, and extra toggles to its left, 30 px apart.
/// Returns the header drag, the button's click, each extra toggle's click, and the button's rectangle.
fn panel_header_extras(
    c: &mut Ctx,
    r: Rect,
    icon: Icon,
    title: &str,
    button: Icon,
    tip: &str,
    extras: &[(Icon, bool, &str)],
) -> (bool, bool, Vec<bool>, Rect) {
    let th = c.th;
    c.cv.panel(r, 6, th.panel, th.border);
    let head = Rect::new(r.x, r.y, r.w, HEAD);
    c.cv.icon(icon, head.x + 12, head.y + (HEAD - 18) / 2, 18, th.text);
    c.cv.text_mid(head.x + 40, head, title, FS_TITLE, th.text);
    let btn = Rect::new(head.right() - 34, head.y + 6, 26, HEAD - 12);
    let b = flat_button(c, btn, button, 16, true, tip);
    // The extra toggles are drawn before the title is checked, so a click on one is not a drag.
    let mut clicked = Vec::with_capacity(extras.len());
    let mut x = btn.x;
    for &(eicon, selected, etip) in extras {
        x -= 30;
        clicked.push(icon_button(c, Rect::new(x, btn.y, 26, btn.h), eicon, selected, true, etip));
    }
    let h = !b && !clicked.iter().any(|&e| e) && c.click(head);
    c.tip(Rect::new(head.x, head.y, x - head.x, head.h), "Click to collapse · drag to move the panel");
    if r.h > HEAD {
        c.cv.fill(Rect::new(r.x + 1, head.bottom() - 1, r.w - 2, 1), th.border);
    }
    (h, b, clicked, btn)
}

/// A panel header with at most one extra toggle. Returns the header drag, the button's click, the
/// extra toggle's click, and the button's rectangle.
fn panel_header_ext(
    c: &mut Ctx,
    r: Rect,
    icon: Icon,
    title: &str,
    button: Icon,
    tip: &str,
    extra: Option<(Icon, bool, &str)>,
) -> (bool, bool, bool, Rect) {
    let extras: Vec<(Icon, bool, &str)> = extra.into_iter().collect();
    let (h, b, e, btn) = panel_header_extras(c, r, icon, title, button, tip, &extras);
    (h, b, e.first().copied().unwrap_or(false), btn)
}

fn layers_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    // Image and sprite files dropped on the panel come in as layers.
    let at = match c.inp.drop_at {
        Some((x, y)) => ((x as f32 / c.cv.scale).floor() as i32, (y as f32 / c.cv.scale).floor() as i32),
        None => (c.inp.mx, c.inp.my),
    };
    if !c.inp.dropped.is_empty() && r.contains(at.0, at.1) {
        for path in std::mem::take(&mut c.inp.dropped) {
            app.import_layers(&path);
        }
    }
    let collapsed = app.panels.layout.layers_collapsed;
    let (h, b, _) = panel_header(
        c,
        r,
        Icon::Layers,
        "Layers",
        if collapsed { Icon::Plus } else { Icon::Minus },
        if collapsed { "Expand" } else { "Collapse" },
    );
    if b {
        app.panels.layout.layers_collapsed = !collapsed;
    } else if h {
        begin_panel_drag(app, c, PanelKind::Layers, r);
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
            // + on a selected folder asks whether the new layer goes inside it or outside.
            if cmd == Cmd::LayerNew && app.doc.layers[app.layer].folder {
                app.popup = Some(Popup { kind: PopupKind::NewLayer, x: br.x, y: br.bottom() + 2 });
            } else {
                c.cmds.push(cmd);
            }
        }
    }

    opacity_slider(app, c, Rect::new(r.x + 10, bar.bottom() + 6, r.w - 20, 24));

    let list = Rect::new(r.x + 6, bar.bottom() + 36, r.w - 12, r.bottom() - bar.bottom() - 42);
    const ROW: i32 = 34;
    // Rows follow the folders: the layers inside a collapsed folder are not listed.
    let rows = app.doc.visible_rows();
    let nr = rows.len() as i32;
    let max_scroll = (nr * ROW - list.h).max(0);
    let wheel = c.take_wheel(list);
    app.panels.layer_scroll = (app.panels.layer_scroll - (wheel * ROW as f32) as i32).clamp(0, max_scroll);
    let row_at = |my: i32, scroll: i32| rows[(my - list.y + scroll).div_euclid(ROW).clamp(0, nr - 1) as usize];
    // Each layer's depth and whether it is a folder, by index, for working out the depth a drop takes.
    let layer_depths: Vec<(u8, bool)> = app.doc.layers.iter().map(|l| (l.depth, l.folder)).collect();
    // Where a layer dragged over a row goes, from the pointer's place in the row. The top and bottom
    // quarters of a folder's row put the layer above or below the folder, outside it; the middle puts it
    // inside. Any other row takes the layer below it, at its own depth.
    // The lower quarter of the last row, or the empty space under it, is the bottom of the stack: a
    // layer dropped there goes at the root, below every folder (None).
    let side_at = |my: i32, scroll: i32, target: usize| -> Option<(bool, u8)> {
        if my >= list.y + (nr - 1).max(0) * ROW - scroll + ROW * 3 / 4 {
            return None;
        }
        let (d, folder) = layer_depths[target];
        let row_top = list.y + (my - list.y + scroll).div_euclid(ROW) * ROW - scroll;
        Some(drop_side(my - row_top, ROW, d, folder))
    };
    let reorder = track_reorder(app, c, false, |_, my, scroll| row_at(my, scroll), side_at);
    let old = c.cv.push_clip(list);
    for (row, &li) in rows.iter().enumerate() {
        let rr = Rect::new(list.x, list.y + row as i32 * ROW - app.panels.layer_scroll, list.w, ROW - 2);
        let vis = rr.intersect(&list);
        if vis.is_empty() {
            continue;
        }
        let sel = app.selected_layers().contains(&li);
        let hov = c.hover(vis);
        if sel {
            c.cv.fill_round(rr, 5, th.accent);
        } else if hov {
            c.cv.fill_round(rr, 5, th.button);
        }
        let layer = &app.doc.layers[li];
        let folder = layer.folder;
        // Each level of folder nesting indents the row.
        let indent = layer.depth as i32 * 14;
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
        let thumb = Rect::new(rr.x + 38 + indent, rr.y + 3, 26, 26);
        // The expander and the folder glyph take the place of a thumbnail.
        let expander = Rect::new(thumb.x - 2, rr.y + (rr.h - 16) / 2, 16, 16).intersect(&list);
        let name_x = if folder {
            let col = if sel {
                th.on_accent
            } else if layer.visible {
                th.dim
            } else {
                th.faint
            };
            if !expander.is_empty() {
                let icon = if layer.collapsed { Icon::Plus } else { Icon::Minus };
                c.cv.icon_center(icon, expander, 12, col);
                c.tip(expander, if layer.collapsed { "Expand folder" } else { "Collapse folder" });
            }
            let glyph = Rect::new(thumb.x + 18, thumb.y + 2, 26, 22);
            c.cv.fill_round(Rect::new(glyph.x, glyph.y, 11, 6), 2, col);
            c.cv.fill_round(Rect::new(glyph.x, glyph.y + 4, 26, 18), 3, col);
            thumb.x + 50
        } else {
            c.cv.fill(thumb.inset(-1), th.border);
            thumbnail(c, thumb, &app.doc, app.pixel_aspect, app.frame, Some(li));
            thumb.x + 36
        };
        // The padlock sits at the right of the row.
        let lock = Rect::new(rr.right() - 24, rr.y + (rr.h - 16) / 2, 18, 16).intersect(&list);
        let lock_col = if layer.locked { th.text } else { th.faint };
        c.cv.icon_center(if layer.locked { Icon::Lock } else { Icon::Unlock }, lock, 14, lock_col);
        c.tip(lock, if layer.locked { "Unlock layer" } else { "Lock layer" });
        let mut name_right = rr.right() - 30;
        if layer.opacity < 255 {
            let pct = format!("{}%", (layer.opacity as u32 * 100 + 127) / 255);
            let pw = c.cv.measure(&pct, FS_SMALL);
            c.cv.text_mid(rr.right() - 10 - pw, rr, &pct, FS_SMALL, if sel { th.text } else { th.dim });
            name_right -= pw + 10;
        }
        // Small tags before the padlock: a reference layer, and a blend mode other than Normal.
        let mut tags: Vec<&str> = Vec::new();
        if layer.background {
            tags.push("BG");
        }
        if layer.tilemap {
            tags.push("TILES");
        }
        if layer.reference {
            tags.push("REF");
        }
        if !folder && layer.blend != crate::core::BlendMode::Normal {
            tags.push(layer.blend.name());
        }
        for tag in tags {
            let tw = c.cv.measure(tag, FS_SMALL);
            c.cv.text_mid(name_right - tw, rr, tag, FS_SMALL, if sel { th.text } else { th.dim });
            name_right -= tw + 8;
        }
        let name_clip = c.cv.push_clip(Rect::new(rr.x, rr.y, name_right - rr.x, rr.h).intersect(&list));
        let name = layer.name.clone();
        c.cv.text_mid(name_x, rr, &name, FS, if sel || layer.visible { th.text } else { th.dim });
        c.cv.pop_clip(name_clip);

        if c.click(lock) {
            c.cmds.push(Cmd::LayerLockToggle(li));
        }
        c.tip(eye.intersect(&list), if layer.visible { "Hide layer" } else { "Show layer" });
        if c.click(eye.intersect(&list)) {
            c.cmds.push(Cmd::LayerToggle(li));
        } else if folder && c.click(expander) {
            c.cmds.push(Cmd::LayerCollapse(li));
        } else if c.inp.ctrl && c.click(vis) {
            c.cmds.push(Cmd::LayerPick(li));
        } else if c.click(vis) {
            c.cmds.push(Cmd::LayerSelect(li));
            if c.inp.double {
                c.cmds.push(Cmd::LayerRename);
            } else {
                app.panels.reorder = Some(Reorder {
                    frames: false,
                    from: li,
                    target: li,
                    start: (c.inp.mx, c.inp.my),
                    active: false,
                    slot: 0,
                    depth: 0,
                });
            }
        } else if c.rclick(vis) {
            c.cmds.push(Cmd::LayerSelect(li));
            app.popup = Some(Popup { kind: PopupKind::LayerCtx, x: c.inp.mx, y: c.inp.my });
        }
    }
    // The insertion line: between the rows where a dragged layer would go, indented to its depth.
    if let Some(ro) = reorder.filter(|ro| ro.active && app.doc.drop_allowed(app.doc.block(ro.from), ro.slot)) {
        let k = rows.iter().take_while(|&&li| li >= ro.slot).count() as i32;
        let y = list.y + k * ROW - app.panels.layer_scroll;
        let x = list.x + 38 + ro.depth as i32 * 14;
        c.cv.fill(Rect::new(x, y - 2, (list.right() - 6 - x).max(0), 3), th.accent_hover);
    }
    c.cv.pop_clip(old);
}

/// Breaks each of `lines` at spaces into lines no wider than `max_w` pixels, at the body font size.
fn wrap_lines(c: &Ctx, lines: Vec<String>, max_w: i32) -> Vec<String> {
    let mut out = Vec::new();
    for line in lines {
        let mut cur = String::new();
        for word in line.split(' ') {
            let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if !cur.is_empty() && c.cv.measure(&next, FS) > max_w {
                out.push(std::mem::take(&mut cur));
                cur = word.to_string();
            } else {
                cur = next;
            }
        }
        out.push(cur);
    }
    out
}

/// Where a layer dragged over a row of height `h` goes, from the pointer's height `y` in the row: above
/// the row, below it, or inside it for a folder's middle. `depth` is the row's own depth.
fn drop_side(y: i32, h: i32, depth: u8, folder: bool) -> (bool, u8) {
    if !folder {
        (false, depth)
    } else if y < h / 4 {
        (true, depth)
    } else if y >= h * 3 / 4 {
        (false, depth)
    } else {
        (false, depth.saturating_add(1))
    }
}

/// Follows a layer/frame drag started by a click. `target_at(mx, my, scroll)`
/// maps the pointer to an index. On release the move is queued as a command.
/// Returns the drag state for drawing the insertion marker.
fn track_reorder(
    app: &mut App,
    c: &mut Ctx,
    frames: bool,
    target_at: impl Fn(i32, i32, i32) -> usize,
    side_at: impl Fn(i32, i32, usize) -> Option<(bool, u8)>,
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
            if !frames {
                (ro.slot, ro.depth) = match side_at(c.inp.my, scroll, ro.target) {
                    Some((above, depth)) => app.doc.insertion(ro.target, above, depth),
                    // The bottom of the stack: index 0, at the root.
                    None => app.doc.insertion(0, false, 0),
                };
            }
            c.cursor = if frames { CursorStyle::ResizeLeftRight } else { CursorStyle::ResizeUpDown };
        }
        app.panels.reorder = Some(ro);
        Some(ro)
    } else {
        // A layer drop onto its own row is still a drop: it may take the layer out of its folder.
        if ro.active && (!frames || ro.target != ro.from) {
            c.cmds.push(if frames {
                Cmd::FrameMove(ro.from, ro.target)
            } else {
                Cmd::LayerDrop(ro.from, ro.slot, ro.depth)
            });
        }
        app.panels.reorder = None;
        None
    }
}

/// "Opacity ——●—— 100%" for the current layer.
fn opacity_slider(app: &mut App, c: &mut Ctx, row: Rect) {
    let th = c.th;
    c.cv.text_mid(row.x, row, "Opacity", FS_SMALL, th.dim);
    // Label and value are sized from the text so they never reach the track.
    let label_w = c.cv.measure("Opacity", FS_SMALL) + 12;
    let value_w = c.cv.measure("100%", FS_SMALL) + 4;
    let track = Rect::new(row.x + label_w, row.y + row.h / 2 - 2, row.w - label_w - value_w - 8, 4);
    let hit = Rect::new(track.x - 8, row.y, track.w + 16, row.h);
    let layer = app.layer;
    if app.doc.layers[layer].background {
        // The background layer is always opaque, so its slider doesn't move.
        c.tip(hit, "The background layer is always fully opaque");
    } else if c.click(hit) {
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

/// The onion skin dialog: the frames shown before and after the current one, and their opacity.
fn onion_dialog(app: &mut App, c: &mut Ctx) {
    let th = c.th;
    let full = c.cv.bounds();
    let width = 440;
    let height = 386;
    let r = Rect::new((full.w - width) / 2, ((full.h - height) / 2).max(8), width, height);
    c.cv.blend_fill(Rect::new(r.x + 4, r.y + 6, r.w, r.h), 0, 100);
    c.cv.panel(r, 8, th.panel, th.border);
    c.cv.text(r.x + 20, r.y + 34, "Onion Skin", 16, th.text);
    let left = r.x + 20;
    let row = |k: i32| Rect::new(left, r.y + 56 + k * 40, r.w - 40, 30);
    let (d, _) = stepper(c, left, row(0), "Frames before", app.onion_before, "Frames shown before the current one");
    if d != 0 {
        c.cmds.push(Cmd::AdjustOnionBefore(d.signum()));
    }
    let (d, _) = stepper(c, left, row(1), "Frames after", app.onion_after, "Frames shown after the current one");
    if d != 0 {
        c.cmds.push(Cmd::AdjustOnionAfter(d.signum()));
    }
    onion_opacity_slider(app, c, row(2));
    let (hit, _) = checkbox(c, left, row(3), "Current layer only", app.onion_current_only);
    if hit {
        c.cmds.push(Cmd::ToggleOnionCurrentOnly);
    }
    c.tip(row(3), "Show the onion skin of the current layer alone");
    let mode = format!("Mode: {}", app.onion_mode.label());
    if text_button(c, row(4), &mode, false) {
        c.cmds.push(Cmd::CycleOnionMode);
    }
    c.tip(row(4), "Normal, Red/blue (before red, after blue), or Merged (all the frames as one)");
    let (hit, _) = checkbox(c, left, row(5), "In front of sprite", app.onion_in_front);
    if hit {
        c.cmds.push(Cmd::ToggleOnionInFront);
    }
    c.tip(row(5), "Draw the onion skin over the frame's pixels instead of behind them");
    c.cv.text(
        left,
        r.y + 56 + 6 * 40 + 14,
        "Shown while the onion skin is on. Selected frames show instead.",
        FS_SMALL,
        th.dim,
    );
    let bw = c.cv.measure("Done", FS) + 32;
    let rw = c.cv.measure("Reset", FS) + 32;
    if text_button(c, Rect::new(left, r.bottom() - 50, rw, 32), "Reset", false) {
        c.cmds.push(Cmd::OnionReset);
    }
    let cw = c.cv.measure("Colour…", FS) + 32;
    if text_button(c, Rect::new(left + rw + 12, r.bottom() - 50, cw, 32), "Colour…", false) {
        c.cmds.push(Cmd::OnionColour);
    }
    if text_button(c, Rect::new(r.right() - 20 - bw, r.bottom() - 50, bw, 32), "Done", true) {
        app.modal = None;
    }
}

/// The sprite sheet export: the layout and its options on the left, a preview on the right.
fn sheet_dialog(app: &mut App, c: &mut Ctx) {
    let th = c.th;
    let full = c.cv.bounds();
    let (width, height) = (640, 530);
    let r = Rect::new((full.w - width) / 2, ((full.h - height) / 2).max(8), width, height);
    c.cv.blend_fill(Rect::new(r.x + 4, r.y + 6, r.w, r.h), 0, 100);
    c.cv.panel(r, 8, th.panel, th.border);
    c.cv.text(r.x + 20, r.y + 34, "Export Sprite Sheet", 16, th.text);
    let left = r.x + 20;
    let column_w = 320;
    let mut y = r.y + 56;

    c.cv.text(left, y + 12, "Layout", FS_SMALL, th.dim);
    y += 22;
    let names = ["Row", "Column", "Grid", "Packed"];
    let tips = [
        "One row of frames",
        "One column of frames",
        "Frames in rows of the chosen width",
        "Frames of their own sizes, packed tightly",
    ];
    for (i, layout) in SheetLayout::ALL.into_iter().enumerate() {
        let rect = Rect::new(left + i as i32 * 80, y, 74, 30);
        if text_button(c, rect, names[i], app.sheet.layout == layout) {
            app.sheet.layout = layout;
        }
        c.tip(rect, tips[i]);
    }
    y += 46;

    if app.sheet.layout == SheetLayout::Grid {
        let (d, _) = stepper(
            c,
            left,
            Rect::new(left, y, column_w, 30),
            "Columns",
            app.sheet.columns as i32,
            "Frames in each row",
        );
        app.sheet.columns = (app.sheet.columns as i32 + d).clamp(1, MAX_COLUMNS as i32) as usize;
        y += 36;
    }
    let (d, _) = stepper(
        c,
        left,
        Rect::new(left, y, column_w, 30),
        "Padding",
        app.sheet.padding as i32,
        "Empty margin around the whole sheet",
    );
    app.sheet.padding = (app.sheet.padding as i32 + d).clamp(0, MAX_GAP as i32) as usize;
    y += 36;
    let (d, _) =
        stepper(c, left, Rect::new(left, y, column_w, 30), "Spacing", app.sheet.spacing as i32, "Gap between frames");
    app.sheet.spacing = (app.sheet.spacing as i32 + d).clamp(0, MAX_GAP as i32) as usize;
    y += 42;

    let (on, _) = checkbox(c, left, Rect::new(left, y, column_w, 30), "Trim transparent pixels", app.sheet.trim);
    if on {
        app.sheet.trim = !app.sheet.trim;
    }
    y += 34;
    let (on, _) = checkbox(c, left, Rect::new(left, y, column_w, 30), "Extrude frame edges", app.sheet.extrude);
    if on {
        app.sheet.extrude = !app.sheet.extrude;
    }
    y += 34;
    let (on, _) =
        checkbox(c, left, Rect::new(left, y, column_w, 30), "Include hidden layers", app.sheet.include_hidden);
    if on {
        app.sheet.include_hidden = !app.sheet.include_hidden;
    }
    y += 34;
    let (on, _) = checkbox(c, left, Rect::new(left, y, column_w, 30), "Reverse frame order", app.sheet.reverse);
    if on {
        app.sheet.reverse = !app.sheet.reverse;
    }
    y += 40;

    // Frames: every frame, then each animation in turn.
    let frames_label = match app.sheet.animation.and_then(|a| app.doc.animations.get(a)) {
        Some(anim) => format!("Frames: {}", anim.name),
        None => "Frames: all".to_string(),
    };
    if text_button(c, Rect::new(left, y, 200, 30), &frames_label, false) {
        let n = app.doc.animations.len();
        app.sheet.animation = match app.sheet.animation {
            None if n > 0 => Some(0),
            Some(a) if a + 1 < n => Some(a + 1),
            _ => None,
        };
    }
    c.tip(Rect::new(left, y, 200, 30), "Which frames go in the sheet: all, or one animation");
    y += 40;
    let (on, _) = checkbox(c, left, Rect::new(left, y, column_w, 30), "Save JSON metadata", app.sheet.json);
    if on {
        app.sheet.json = !app.sheet.json;
    }
    y += 34;
    let (on, _) = checkbox(c, left, Rect::new(left, y, column_w, 30), "Open after export", app.sheet.open);
    if on {
        app.sheet.open = !app.sheet.open;
    }

    // Preview of the sheet as it will be saved.
    let well = Rect::new(r.x + 20 + column_w + 20, r.y + 56, width - column_w - 60, 260);
    c.cv.panel(well, 6, th.canvas, th.border);
    let mut info = String::new();
    if let Some(sheet) = app.sheet_preview() {
        draw_sheet_preview(c, well.inset(8), &sheet.image);
        info = format!(
            "{} × {} px, {} frame{}",
            sheet.image.w,
            sheet.image.h,
            sheet.frames.len(),
            if sheet.frames.len() == 1 { "" } else { "s" }
        );
    }
    c.cv.text(well.x, well.bottom() + 14, &info, FS_SMALL, th.dim);

    let by = r.bottom() - 50;
    let ebw = c.cv.measure("Export…", FS) + 32;
    if text_button(c, Rect::new(r.right() - 20 - ebw, by, ebw, 32), "Export…", true) {
        app.modal_accept(0);
    }
    let cbw = c.cv.measure("Cancel", FS) + 32;
    if text_button(c, Rect::new(r.right() - 20 - ebw - 12 - cbw, by, cbw, 32), "Cancel", false) {
        app.modal = None;
    }
}

/// Draws a sheet scaled to fit `r`, on a checkerboard so transparent pixels show.
fn draw_sheet_preview(c: &mut Ctx, r: Rect, img: &Image) {
    let s = (r.w as f32 / img.w as f32).min(r.h as f32 / img.h as f32);
    let fit_w = ((img.w as f32 * s) as i32).max(1);
    let fit_h = ((img.h as f32 * s) as i32).max(1);
    let t = Rect::new(r.x + (r.w - fit_w) / 2, r.y + (r.h - fit_h) / 2, fit_w, fit_h);
    checker(c, t, 4);
    let pt = c.cv.sr(t);
    let (sx, sy) = (pt.w as f32 / img.w as f32, pt.h as f32 / img.h as f32);
    let mut row = Vec::with_capacity(pt.w.max(0) as usize);
    for y in 0..pt.h {
        row.clear();
        for x in 0..pt.w {
            let dx = ((x as f32 + 0.5) / sx) as i32;
            let dy = ((y as f32 + 0.5) / sy) as i32;
            let p = img.get(dx, dy);
            row.push((p[3] > 0).then_some(p));
        }
        blend_row(c, pt.x, pt.y + y, &row);
    }
}

/// "Opacity ——●—— 50%" for the onion skin.
fn onion_opacity_slider(app: &mut App, c: &mut Ctx, row: Rect) {
    let th = c.th;
    c.cv.text_mid(row.x, row, "Opacity", FS, th.dim);
    // Label and value are sized from the text so they never reach the track.
    let label_w = c.cv.measure("Opacity", FS) + 12;
    let value_w = c.cv.measure("100%", FS_SMALL) + 4;
    // The value, then the − and + step buttons (26 px each), take the right end of the row.
    let track = Rect::new(row.x + label_w, row.y + row.h / 2 - 2, row.w - label_w - value_w - 70, 4);
    let hit = Rect::new(track.x - 8, row.y, track.w + 16, row.h);
    if c.click(hit) {
        app.onion_drag = true;
    }
    if app.onion_drag {
        if c.inp.down[0] {
            let v = (((c.inp.mx - track.x) * 100 + track.w / 2) / track.w.max(1)).clamp(0, 100);
            if v != app.onion_opacity {
                app.onion_opacity = v;
                app.settings_dirty = true;
            }
        } else {
            app.onion_drag = false;
        }
    }
    let kx = track.x + app.onion_opacity * track.w / 100;
    c.cv.fill_round(track, 2, th.button_hover);
    c.cv.fill_round(Rect::new(track.x, track.y, kx - track.x, track.h), 2, th.accent);
    let knob = Rect::new(kx - 7, row.y + row.h / 2 - 7, 14, 14);
    c.cv.fill_round(knob, 7, if c.hover(hit) || app.onion_drag { th.strong } else { th.text });
    c.tip(hit, "How strong the onion skin frames are");
    let pct = format!("{}%", app.onion_opacity);
    let pw = c.cv.measure(&pct, FS_SMALL);
    c.cv.text_mid(row.right() - pw, row, &pct, FS_SMALL, th.text);
    let by = row.y + (row.h - 24) / 2;
    let plus = Rect::new(row.right() - value_w - 8 - 26, by, 26, 24);
    let minus = Rect::new(plus.x - 2 - 26, by, 26, 24);
    if icon_button(c, minus, Icon::Minus, false, app.onion_opacity > 0, "") {
        c.cmds.push(Cmd::AdjustOnionOpacity(-1));
    }
    if icon_button(c, plus, Icon::Plus, false, app.onion_opacity < 100, "") {
        c.cmds.push(Cmd::AdjustOnionOpacity(1));
    }
    c.tip(minus, "Less opaque, by one step");
    c.tip(plus, "More opaque, by one step");
}

fn frames_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    let collapsed = app.panels.layout.frames_collapsed;
    let advanced = app.frames_advanced;
    let eye_tip = if advanced {
        "Advanced: animations as columns. Click for Basic"
    } else {
        "Basic: one strip. Click for Advanced, with animations as columns"
    };
    let onion_open = app.modal.as_ref().is_some_and(|m| m.kind == ModalKind::OnionSkin);
    let (h, b, extra, _) = panel_header_extras(
        c,
        r,
        Icon::Play,
        "Frames",
        if collapsed { Icon::Plus } else { Icon::Minus },
        if collapsed { "Expand" } else { "Collapse" },
        &[(Icon::Eye, advanced, eye_tip), (Icon::Sliders, onion_open, "Onion skin settings")],
    );
    let (eye, settings) = (extra[0], extra[1]);
    if settings {
        c.cmds.push(Cmd::OnionSkinSettings);
    }
    if eye {
        app.frames_advanced = !advanced;
        app.settings_dirty = true;
    }
    if b {
        app.panels.layout.frames_collapsed = !collapsed;
    } else if h {
        begin_panel_drag(app, c, PanelKind::Frames, r);
    }
    if collapsed {
        return;
    }
    // Playback and the frame strip work within the current animation.
    let range = app.doc.frames_of(app.frame);
    let ctl = Rect::new(r.x + 8, r.y + HEAD + 8, r.w - 16, 30);
    // First, previous, play, next, last. Loop is in the Frame menu.
    let buttons = [
        (Icon::First, Cmd::FrameFirst, false, "First frame (Home)"),
        (Icon::Back, Cmd::FramePrev, false, "Previous frame (,)"),
        (
            if app.playing { Icon::Pause } else { Icon::Play },
            Cmd::PlayToggle,
            app.playing,
            if app.playing { "Pause (Enter)" } else { "Play (Enter)" },
        ),
        (Icon::Stop, Cmd::PlayStop, false, "Stop (returns to the frame playback started from)"),
        (Icon::Forward, Cmd::FrameNext, false, "Next frame (.)"),
        (Icon::Last, Cmd::FrameLast, false, "Last frame (End)"),
    ];
    let pitch = 36;
    for (i, (icon, cmd, sel, tip)) in buttons.into_iter().enumerate() {
        let br = Rect::new(ctl.x + i as i32 * pitch, ctl.y, pitch - 4, ctl.h);
        let enabled = match cmd {
            Cmd::PlayToggle => app.play_range().len() > 1,
            Cmd::PlayStop => app.playing,
            _ => true,
        };
        if icon_button(c, br, icon, sel, enabled, tip) {
            c.cmds.push(cmd);
        }
    }

    // With the onion skin on, its frame counts sit to the right of the playback buttons.
    // Thumbnail strip (plus an "add frame" tile), scrolled horizontally.
    let strip = Rect::new(r.x + 8, ctl.bottom() + 10, r.w - 16, r.bottom() - 8 - (ctl.bottom() + 10));
    if app.frames_advanced {
        frames_timeline(app, c, strip);
        return;
    }
    let (start, n) = (range.start, range.len());
    let range_sel = app.selected_frames();
    // The tag bars take rows above the tiles.
    let lanes_h = tag_lanes_height(&app.doc.tags);
    let bars = Rect::new(strip.x, strip.y, strip.w, lanes_h);
    let strip = Rect::new(strip.x, strip.y + lanes_h, strip.w, strip.h - lanes_h);
    // Tiles grow with the panel height, leaving room for the frame numbers.
    let tile_size = (strip.h - 24).clamp(28, 140);
    let pitch = tile_size + 6;
    let max_scroll = ((n as i32 + 1) * pitch - 6 - strip.w).max(0);
    let wheel = c.take_wheel(strip);
    let mut scroll = app.panels.frame_scroll - (wheel * pitch as f32) as i32;
    if wheel == 0.0 {
        // Keep the current frame in view (e.g. during playback).
        let fx = (app.frame - start) as i32 * pitch;
        if fx < scroll {
            scroll = fx;
        } else if fx + tile_size > scroll + strip.w {
            scroll = fx + tile_size - strip.w;
        }
    }
    app.panels.frame_scroll = scroll.clamp(0, max_scroll);
    let shown_from = app.panels.frame_scroll;
    tag_bars(app, c, bars, |f| strip.x + (f - start as i32) * pitch - shown_from, tile_size);
    // Tiles are numbered within the animation, but reorder and select by frame index across the whole sprite.
    let reorder = track_reorder(
        app,
        c,
        true,
        |mx, _my, scroll| start + ((mx - strip.x + scroll).div_euclid(pitch)).clamp(0, n as i32 - 1) as usize,
        |_, _, _| Some((false, 0)),
    );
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
            c.tip(vis, "Add frame at end of this animation");
            if c.click(vis) {
                c.cmds.push(Cmd::FrameLast);
                c.cmds.push(Cmd::FrameNew);
            }
            continue;
        }
        let f = start + i;
        let sel = f == app.frame;
        if sel {
            c.cv.fill_round(tile, 6, th.accent);
            c.cv.fill_round(tile.inset(2), 4, th.button);
        } else {
            let in_range = range_sel.contains(&f);
            c.cv.fill_round(tile, 5, if hov || in_range { th.button_hover } else { th.button });
        }
        thumbnail(c, tile.inset(5), &app.doc, app.pixel_aspect, f, None);
        if let Some(ro) = reorder.filter(|ro| ro.active && ro.target == f && ro.from != f) {
            let x = if ro.target > ro.from { tile.right() + 2 } else { tile.x - 4 };
            c.cv.fill(Rect::new(x, tile.y, 3, tile_size), th.accent_hover);
        }
        let label = Rect::new(tile.x, tile.bottom() + 2, tile_size, 18);
        if sel {
            c.cv.panel(label, 4, th.panel, th.accent);
        }
        c.cv.text_center(label, &(i + 1).to_string(), FS_SMALL, if sel { th.text } else { th.dim });
        let hit = Rect::new(tile.x, tile.y, tile_size, tile_size + 20).intersect(&strip);
        c.tip(hit, &format!("Frame {} — {} ms", i + 1, app.doc.frames[f].duration));
        // A press is consumed by the first test, so it is taken once and each modifier picks its branch.
        let pressed = c.click(hit);
        if pressed && c.inp.shift {
            c.cmds.push(Cmd::FrameExtend(f));
        } else if pressed && c.inp.ctrl {
            c.cmds.push(Cmd::FramePick(f));
        } else if pressed {
            c.cmds.push(Cmd::FrameSelect(f));
            if c.inp.double {
                c.cmds.push(Cmd::FrameDuration);
            } else {
                app.panels.reorder = Some(Reorder {
                    frames: true,
                    from: f,
                    target: f,
                    start: (c.inp.mx, c.inp.my),
                    active: false,
                    slot: 0,
                    depth: 0,
                });
            }
        } else if c.rclick(hit) {
            c.cmds.push(Cmd::FrameSelect(f));
            app.popup = Some(Popup { kind: PopupKind::FrameCtx, x: c.inp.mx, y: c.inp.my });
        }
    }
    c.cv.pop_clip(old);
}

/// The height of one row of tag bars above the frames.
const TAG_LANE: i32 = 16;
/// How wide the handle at each end of a tag bar is, for dragging the tag's first or last frame.
const TAG_EDGE: i32 = 5;

/// The row each tag's bar sits in, and how many rows there are. A tag takes the first row where it doesn't
/// overlap a tag already there, so overlapping tags, such as a whole-walk tag and the tags inside it, stack.
fn tag_lanes(tags: &[Tag]) -> (Vec<usize>, usize) {
    let mut order: Vec<usize> = (0..tags.len()).collect();
    order.sort_by_key(|&i| (tags[i].from, std::cmp::Reverse(tags[i].to)));
    // The last frame of each row so far.
    let mut ends: Vec<usize> = Vec::new();
    let mut lane = vec![0; tags.len()];
    for i in order {
        let t = &tags[i];
        lane[i] = match ends.iter().position(|&e| e < t.from) {
            Some(l) => {
                ends[l] = t.to;
                l
            }
            None => {
                ends.push(t.to);
                ends.len() - 1
            }
        };
    }
    (lane, ends.len())
}

/// The height the tag bars take: none without tags.
fn tag_lanes_height(tags: &[Tag]) -> i32 {
    match tag_lanes(tags).1 {
        0 => 0,
        n => n as i32 * TAG_LANE + 2,
    }
}

/// Draws the tag bars in their rows at the top of `area`. `x_of(f)` is where frame `f` starts, and `cell` is
/// how wide a frame is drawn. Click a bar to select its frames and make it the one playback plays; double-click
/// to rename it; right-click for its menu.
fn tag_bars(app: &mut App, c: &mut Ctx, area: Rect, x_of: impl Fn(i32) -> i32, cell: i32) {
    if app.doc.tags.is_empty() {
        return;
    }
    let th = c.th;
    let (lanes, _) = tag_lanes(&app.doc.tags);
    // A tag edge drag follows the pointer, and ends when the button is let go.
    if app.panels.tag_drag.is_some() {
        if c.inp.down[0] {
            let step = (x_of(1) - x_of(0)).max(1);
            let f = (c.inp.mx - x_of(0)).div_euclid(step).max(0);
            app.drag_tag_edge(f as usize);
        } else {
            app.panels.tag_drag = None;
        }
    }
    let old = c.cv.push_clip(area);
    // Indexed, and cloned, because a click can begin an edge drag that changes the tag.
    for i in 0..app.doc.tags.len() {
        let t = app.doc.tags[i].clone();
        let x0 = x_of(t.from as i32);
        let x1 = x_of(t.to as i32) + cell;
        let r = Rect::new(x0, area.y + lanes[i] as i32 * TAG_LANE + 1, (x1 - x0).max(0), TAG_LANE - 2).intersect(&area);
        if r.is_empty() {
            continue;
        }
        let active = app.play_tag == Some(i);
        // The bar's two ends are handles: press one and drag it to move the tag's first or last frame.
        let edge = TAG_EDGE.min(r.w / 3);
        let left_h = Rect::new(r.x, r.y, edge, r.h);
        let right_h = Rect::new(r.right() - edge, r.y, edge, r.h);
        let hov_edge = c.hover(left_h) || c.hover(right_h);
        if hov_edge {
            c.cursor_in(r, CursorStyle::ResizeLeftRight, true);
        }
        let hov = c.hover(r);
        let base = t.colour.map_or(th.button, |k| rgba_to_u32(crate::doc::TAG_COLOURS[k as usize]));
        c.cv.fill_round(
            r,
            4,
            if active {
                th.accent
            } else if hov {
                th.button_hover
            } else {
                base
            },
        );
        let label = fit_label(c, &t.name, r.w - 8);
        c.cv.text_mid(r.x + 6, r, &label, FS_SMALL, if active { th.on_accent } else { th.text });
        c.tip(r, &format!("{}: frames {}–{}. Click to select, Play Tag to play it", t.name, t.from + 1, t.to + 1));
        let grab_left = c.click(left_h);
        let grab_right = !grab_left && c.click(right_h);
        if grab_left || grab_right {
            app.begin_tag_drag(i, grab_left);
        } else if c.click(r) {
            if c.inp.double {
                app.popup = None;
                c.cmds.push(Cmd::TagRename(i));
            } else {
                c.cmds.push(Cmd::TagSelect(i));
            }
        } else if c.rclick(r) {
            app.popup = Some(Popup { kind: PopupKind::TagCtx(i), x: c.inp.mx, y: c.inp.my });
        }
    }
    c.cv.pop_clip(old);
}

/// Advanced view: a timeline with the layers as rows and the frames as columns, grouped under their animations.
/// Each dot is a cel: filled where its layer shows in that frame, hollow where it is hidden there.
/// Click an animation's number to select it, a frame number to select that frame, a cell to select its frame and
/// layer, and a layer's name to select the layer. The eye on each row hides or shows that layer in the current frame.
fn frames_timeline(app: &mut App, c: &mut Ctx, area: Rect) {
    let th = c.th;
    // Ctrl and the wheel zoom the grid, so a frame and a row can grow to show each cel's picture.
    if c.inp.ctrl {
        let wheel = c.take_wheel(area);
        if wheel != 0.0 {
            let z = app.panels.timeline_scale() * 1.1f32.powf(wheel);
            app.panels.timeline_zoom = z.clamp(0.5, 3.0);
        }
    }
    let zoom = app.panels.timeline_scale();
    let name_w = 132;
    let fw = (26.0 * zoom).round() as i32;
    let num_h = 18;
    let row_h = (24.0 * zoom).round() as i32;
    // The tag bars sit above the frame numbers.
    let lanes_h = tag_lanes_height(&app.doc.tags);
    let top = Rect::new(area.x, area.y + lanes_h, area.w, num_h);
    let body = Rect::new(area.x, top.bottom(), area.w, (area.h - top.h - lanes_h).max(0));
    let view = Rect::new(area.x + name_w, top.y, (area.w - name_w).max(0), top.h);
    let view_body = Rect::new(view.x, body.y, view.w, body.h);
    let total = app.doc.frames.len() as i32;
    let range_sel = app.selected_frames();

    // The header scrolls sideways with the wheel, and keeps the selected frame in view.
    let max_x = (total * fw + 28 - view.w).max(0);
    let wheel_x = c.take_wheel(top);
    let mut sx = app.panels.grid_scroll - (wheel_x * (fw * 2) as f32) as i32;
    if wheel_x == 0.0 {
        let fx = app.frame as i32 * fw;
        if fx < sx {
            sx = fx;
        } else if fx + fw > sx + view.w {
            sx = fx + fw - view.w;
        }
    }
    app.panels.grid_scroll = sx.clamp(0, max_x);
    let sx = app.panels.grid_scroll;

    // The body scrolls up and down with the wheel.
    let rows = app.doc.visible_rows();
    let max_y = (rows.len() as i32 * row_h - body.h).max(0);
    let wheel_y = c.take_wheel(body);
    app.panels.layer_list_scroll = (app.panels.layer_list_scroll - (wheel_y * row_h as f32) as i32).clamp(0, max_y);
    let sy = app.panels.layer_list_scroll;

    let x_of = |f: i32| view.x + f * fw - sx;
    tag_bars(app, c, Rect::new(view.x, area.y, view.w, lanes_h), x_of, fw - 3);

    // A cel drag follows the pointer across the frames, and ends when the button is let go.
    if app.panels.cel_drag.is_some() {
        if c.inp.down[0] {
            let f = (c.inp.mx - x_of(0)).div_euclid(fw).clamp(0, (total - 1).max(0));
            app.drag_cel_to(f as usize);
        } else {
            app.panels.cel_drag = None;
        }
    }

    // Animation titles, the frame numbers, and the button that adds an animation.
    let old = c.cv.push_clip(top);
    // The + adds a frame to the end of the current animation (FrameLast goes there first).
    let plus = Rect::new(x_of(total), top.y, 22, num_h).intersect(&view);
    if !plus.is_empty() {
        let hov = c.hover(plus);
        c.cv.fill_round(plus, 4, if hov { th.button_hover } else { th.button });
        c.cv.icon_center(Icon::Plus, plus, 14, if hov { th.text } else { th.dim });
        c.tip(plus, "Add a frame");
        if c.click(plus) {
            c.cmds.push(Cmd::FrameLast);
            c.cmds.push(Cmd::FrameNew);
        }
    }
    for f in 0..total {
        let r = Rect::new(x_of(f), top.y, fw - 3, num_h).intersect(&view);
        if r.is_empty() {
            continue;
        }
        let sel = f as usize == app.frame;
        if sel {
            c.cv.fill_round(r, 3, th.accent);
        } else if range_sel.contains(&(f as usize)) {
            c.cv.fill_round(r, 3, th.button_hover);
        }
        c.cv.text_center(r, &(f + 1).to_string(), FS_SMALL, if sel { th.on_accent } else { th.dim });
        if c.click(r) {
            c.cmds.push(if c.inp.shift {
                Cmd::FrameExtend(f as usize)
            } else if c.inp.ctrl {
                Cmd::FramePick(f as usize)
            } else {
                Cmd::FrameSelect(f as usize)
            });
        } else if c.rclick(r) {
            c.cmds.push(Cmd::FrameSelect(f as usize));
            app.popup = Some(Popup { kind: PopupKind::FrameCtx, x: c.inp.mx, y: c.inp.my });
        }
    }
    c.cv.pop_clip(old);

    // One row per layer, top first: the name on the left, and an eye in each frame's cell. A folder
    // has no cels: its row has one eye, which hides everything inside it.
    let old = c.cv.push_clip(body);
    for (slot, &li) in rows.iter().enumerate() {
        let y = body.y + slot as i32 * row_h - sy;
        let row_cells = Rect::new(view.x, y, view.w, row_h - 2).intersect(&view_body);
        let name_r = Rect::new(area.x + 2, y, name_w - 6, row_h - 2).intersect(&body);
        if name_r.is_empty() && row_cells.is_empty() {
            continue;
        }
        let sel = app.selected_layers().contains(&li);
        let folder = app.doc.layers[li].folder;
        let indent = app.doc.layers[li].depth as i32 * 14;
        let shown_now = if folder { app.doc.layers[li].visible } else { app.doc.layer_shown(app.frame, li) };
        if !name_r.is_empty() {
            if sel {
                c.cv.fill_round(name_r, 5, th.button);
            }
            let fg = if shown_now { th.text } else { th.faint };
            let mut text_x = name_r.x + 8 + indent;
            if folder {
                // The folder's eye and expander sit before its name.
                let vis_r = Rect::new(text_x - 4, name_r.y + (name_r.h - 14) / 2, 14, 14).intersect(&body);
                let exp_r = Rect::new(text_x + 14, name_r.y + (name_r.h - 14) / 2, 14, 14).intersect(&body);
                let visible = app.doc.layers[li].visible;
                if !vis_r.is_empty() {
                    let col = if visible { th.text } else { th.faint };
                    c.cv.icon_center(if visible { Icon::Eye } else { Icon::EyeOff }, vis_r, 12, col);
                    c.tip(vis_r, if visible { "Hide folder and its layers" } else { "Show folder and its layers" });
                    if c.click(vis_r) {
                        c.cmds.push(Cmd::LayerToggle(li));
                    }
                }
                if !exp_r.is_empty() {
                    let collapsed = app.doc.layers[li].collapsed;
                    c.cv.icon_center(if collapsed { Icon::Plus } else { Icon::Minus }, exp_r, 12, th.dim);
                    c.tip(exp_r, if collapsed { "Expand folder" } else { "Collapse folder" });
                    if c.click(exp_r) {
                        c.cmds.push(Cmd::LayerCollapse(li));
                    }
                }
                text_x += 34;
            }
            // The padlock sits at the right of the name, and locks this layer everywhere.
            let lock = Rect::new(name_r.right() - 18, name_r.y + (name_r.h - 14) / 2, 14, 14).intersect(&body);
            if !lock.is_empty() {
                let locked = app.doc.layers[li].locked;
                let lock_col = if locked { th.text } else { th.faint };
                c.cv.icon_center(if locked { Icon::Lock } else { Icon::Unlock }, lock, 12, lock_col);
                c.tip(lock, if locked { "Unlock layer" } else { "Lock layer" });
                if c.click(lock) {
                    c.cmds.push(Cmd::LayerLockToggle(li));
                }
            }
            // The mode chip sits left of the padlock: free, copied or linked frames. Folders have no cels.
            let mode = app.doc.layers[li].mode;
            let (icon, tip) = match mode {
                FrameMode::Independent => (Icon::Free, "Frames are independent. Click to change"),
                FrameMode::Copied => (Icon::Copy, "Continued frames are copies. Click to change"),
                FrameMode::Linked => (Icon::Link, "Continued frames are linked. Click to change"),
            };
            let chip = Rect::new(name_r.right() - 46, name_r.y + (name_r.h - 18) / 2, 24, 18).intersect(&body);
            if !chip.is_empty() && !folder {
                let hov = c.hover(chip);
                c.cv.fill_round(chip, 3, if hov { th.button_hover } else { th.button });
                let col = if mode == FrameMode::Independent { th.dim } else { th.text };
                c.cv.icon_center(icon, chip, 14, col);
                c.tip(chip, tip);
                if c.click(chip) {
                    app.popup = Some(Popup { kind: PopupKind::LayerMode(li), x: chip.x, y: chip.bottom() + 2 });
                }
            }
            // Names stop short of the padlock, and of the mode chip where there is one.
            let text_right = name_r.right() - if folder { 22 } else { 52 };
            let text_r = Rect::new(text_x, name_r.y, (text_right - text_x).max(0), name_r.h);
            let name = fit_label(c, &app.doc.layers[li].name, text_r.w - 4);
            c.cv.text_mid(text_r.x, text_r.intersect(&body), &name, FS_SMALL, fg);
            if c.click(name_r) {
                c.cmds.push(Cmd::LayerSelect(li));
            } else if c.rclick(name_r) {
                c.cmds.push(Cmd::LayerSelect(li));
                app.popup = Some(Popup { kind: PopupKind::LayerCtx, x: c.inp.mx, y: c.inp.my });
            }
        }
        for f in 0..total {
            let cell_full = Rect::new(x_of(f), y, fw - 3, row_h - 2);
            let hit = cell_full.intersect(&view_body);
            if hit.is_empty() {
                continue;
            }
            let fi = f as usize;
            let hov = c.hover(hit);
            if fi == app.frame {
                c.cv.fill_round(hit, 3, th.button);
            } else if hov || range_sel.contains(&fi) {
                c.cv.fill_round(hit, 3, th.button_hover);
            }
            if app.cel_picks.contains(&(fi, li)) {
                c.cv.fill_round(hit, 3, th.accent);
            }
            // At a larger zoom each cell shows its cel's picture, with the eye still over its middle.
            if !folder && fw >= 40 && row_h >= 30 {
                thumbnail(c, hit.inset(3), &app.doc, app.pixel_aspect, fi, Some(li));
            }
            // The eye in the middle of the cell hides or shows this layer in this frame only.
            // A cell cut in half at the edge shows no eye, but stays clickable.
            let eye = Rect::new(cell_full.x + (fw - 3) / 2 - 8, cell_full.y + (row_h - 2) / 2 - 8, 16, 16);
            let eye_hit = eye.intersect(&view_body);
            // A linked cel shows a chain in its top corner: the linked cels share one picture.
            if !folder && app.doc.link_of(fi, li).is_some() {
                let badge = Rect::new(hit.x + 1, hit.y + 1, 11, 11).intersect(&view_body);
                if !badge.is_empty() {
                    c.cv.icon_center(Icon::Link, badge, 9, th.dim);
                    c.tip(badge, "Linked: shares its picture with the other linked cels of this layer");
                }
            }
            let shown = app.doc.layer_shown(fi, li);
            let eye_clicked = !folder && !eye_hit.is_empty() && {
                // An open eye says what the layer holds in this frame: red for an empty cel, green for pixels.
                let col = match (shown, app.doc.cel(fi, li).pixels().all(|p| p[3] == 0)) {
                    (true, true) => EYE_EMPTY,
                    (true, false) => EYE_FILLED,
                    (false, _) => th.faint,
                };
                c.cv.icon_center(if shown { Icon::Eye } else { Icon::EyeOff }, eye, 14, col);
                let tip = if !app.doc.layers[li].visible {
                    "Hidden in the Layers list"
                } else if shown {
                    "Hide in this frame only"
                } else {
                    "Show in this frame"
                };
                c.tip(eye_hit, tip);
                c.click(eye_hit)
            };
            if eye_clicked {
                c.cmds.push(Cmd::FrameLayerToggle(fi, li));
            } else if c.click(hit) {
                // Ctrl-click picks this cel; Shift-click and a plain click select frames as before.
                if c.inp.ctrl {
                    c.cmds.push(Cmd::CelPick(fi, li));
                } else {
                    c.cmds.push(if c.inp.shift { Cmd::FrameExtend(fi) } else { Cmd::FrameSelect(fi) });
                    c.cmds.push(Cmd::LayerSelect(li));
                }
                // Pressing a cell and moving it along the row drags its cel to another frame.
                if !c.inp.shift && !c.inp.ctrl {
                    app.begin_cel_drag(li, fi);
                }
            } else if c.rclick(hit) {
                c.cmds.push(Cmd::FrameSelect(fi));
                c.cmds.push(Cmd::LayerSelect(li));
                app.popup = Some(Popup { kind: PopupKind::FrameCtx, x: c.inp.mx, y: c.inp.my });
            }
        }
    }
    c.cv.pop_clip(old);
}

/// `s`, shortened with an ellipsis so it fits in `w` pixels.
fn fit_label(c: &Ctx, s: &str, w: i32) -> String {
    let mut t = s.to_string();
    if c.cv.measure(&t, FS_SMALL) <= w {
        return t;
    }
    while !t.is_empty() && c.cv.measure(&format!("{t}…"), FS_SMALL) > w {
        t.pop();
    }
    format!("{t}…")
}

/// One row of colour swatches, from the recent or history list. A click makes the swatch the primary
/// colour, and a right-click the secondary. `origin` is the top-left of the first swatch.
/// Timeline eyes for a layer that is shown in a frame whose cel is empty, and for one with pixels.
const EYE_EMPTY: u32 = 0xE5534B;
const EYE_FILLED: u32 = 0x3FB950;

/// Picking a palette colour goes back to the Pencil when the Tile tool was in use, so the colour can be drawn with.
fn leave_tile_tool(app: &mut App) {
    if app.tool == Tool::Tile {
        app.tool = Tool::Pencil;
    }
}

fn swatch_row(app: &mut App, c: &mut Ctx, colours: &[Rgba], what: &str, origin: (i32, i32), s: i32, area: Rect) {
    let th = c.th;
    for (j, &colr) in colours.iter().enumerate() {
        let full = Rect::new(origin.0 + j as i32 * (s + PAL_GAP), origin.1, s, s);
        let sr = full.intersect(&area);
        if sr.is_empty() {
            continue;
        }
        if colr == app.primary {
            c.cv.fill_round(full.inset(-3), 5, th.strong);
            c.cv.fill_round(full.inset(-1), 4, th.panel);
        }
        swatch(c, full, colr);
        c.tip(sr, &format!("{what} {} — click: primary, right-click: secondary", hex(colr)));
        if c.click(sr) {
            app.set_primary(colr);
            leave_tile_tool(app);
            if let Some(i) = app.palette.iter().position(|&q| q == colr) {
                app.palette_sel = i;
            }
        } else if c.rclick(sr) {
            app.set_secondary(colr);
        }
    }
}

fn palette_panel(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    let collapsed = app.panels.layout.palette_collapsed;
    let presets_open = matches!(app.popup, Some(Popup { kind: PopupKind::PalettePresets, .. }));
    let (h, b, e, btn) = panel_header_ext(
        c,
        r,
        Icon::Palette,
        "Palette",
        Icon::Chevron,
        "Palette options",
        Some((Icon::Presets, presets_open, "Palette presets")),
    );
    if b {
        app.popup = Some(Popup { kind: PopupKind::Palette, x: btn.right() - 200, y: btn.bottom() + 2 });
    }
    if e {
        // The presets list opens under the header, its right edge level with the button.
        app.popup = if presets_open {
            None
        } else {
            Some(Popup { kind: PopupKind::PalettePresets, x: btn.right() - PRESET_LIST_W, y: btn.bottom() + 2 })
        };
    }
    if h {
        begin_panel_drag(app, c, PanelKind::Palette, r);
    }
    if collapsed {
        return;
    }
    // In the bottom row the swatches are small and pack in more columns.
    let bottom = app.panels.layout.dock_of(PanelKind::Palette) == Dock::Bottom;
    let (s, cols) = palette_grid(bottom, r.w);
    // The swatches scroll when the panel is shorter than they need.
    let area = Rect::new(r.x + 1, r.y + HEAD, r.w - 2, r.h - HEAD - 1);
    let (slots, heads, rows) = palette_slots(app.palette.len(), cols, &app.doc.palette_sections);
    // The recent and history rows, when there are any, sit above the grid and take one row each.
    let recent = app.recent_colours.clone();
    let history = app.colour_history.clone();
    let recent_h = if recent.is_empty() { 0 } else { s + PAL_GAP };
    let history_h = if history.is_empty() { 0 } else { s + PAL_GAP };
    let max_scroll = (10 + recent_h + history_h + rows * (s + PAL_GAP) + 6 - area.h).max(0);
    let wheel = c.take_wheel(area);
    app.panels.palette_scroll =
        (app.panels.palette_scroll - (wheel * (s + PAL_GAP) as f32) as i32).clamp(0, max_scroll);
    let old = c.cv.push_clip(area);
    let (x0, y0) = (r.x + 10, area.y + 10 - app.panels.palette_scroll);
    swatch_row(app, c, &recent[..recent.len().min(cols as usize)], "Recent", (x0, y0), s, area);
    swatch_row(app, c, &history[..history.len().min(cols as usize)], "History", (x0, y0 + recent_h), s, area);
    let y0 = y0 + recent_h + history_h;
    track_palette_drag(app, c, (x0, y0), s, &slots, area);
    for (row, name) in &heads {
        c.cv.text_mid(x0, Rect::new(x0, y0 + row * (s + PAL_GAP), r.w, s), name, FS, th.dim);
    }
    for (i, &(row, col)) in slots.iter().enumerate() {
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
        // A swatch this frame recolours shows its frame colour in its lower-right corner.
        if let Some(&(_, fc)) = app.doc.frames[app.frame].recolours.iter().find(|e| e.0 == i) {
            let m = (s / 2).max(4);
            let corner = Rect::new(full.right() - m, full.bottom() - m, m, m);
            c.cv.fill(corner, th.panel);
            swatch(c, corner.inset(1), fc);
        }
        c.tip(
            sr,
            &format!(
                "{} — click: primary, right-click: secondary, double-click: edit, drag onto the canvas: recolour",
                hex(colr)
            ),
        );
        if c.click(sr) {
            app.set_primary(colr);
            leave_tile_tool(app);
            app.palette_sel = i;
            if c.inp.double {
                c.cmds.push(Cmd::PaletteEdit);
            } else {
                app.palette_drag = Some(PaletteDrag { from: i, target: i, start: (c.inp.mx, c.inp.my), active: false });
            }
        } else if c.rclick(sr) {
            app.set_secondary(colr);
        }
    }
    c.cv.pop_clip(old);
}

/// Follows a swatch held down in the palette. Once the pointer has moved, the swatch follows it:
/// releasing over another swatch moves the colour there. `origin` is the top-left of the grid.
fn track_palette_drag(app: &mut App, c: &mut Ctx, origin: (i32, i32), s: i32, slots: &[(i32, i32)], area: Rect) {
    let Some(mut d) = app.palette_drag else { return };
    if c.inp.down[0] {
        if (c.inp.mx - d.start.0).abs() + (c.inp.my - d.start.1).abs() > 4 {
            d.active = true;
        }
        if d.active {
            c.cursor = CursorStyle::ClosedHand;
            if area.contains(c.inp.mx, c.inp.my) {
                let col = (c.inp.mx - origin.0).div_euclid(s + PAL_GAP);
                let row = (c.inp.my - origin.1).div_euclid(s + PAL_GAP);
                if let Some(i) = slots[..app.palette.len()].iter().position(|&p| p == (row, col)) {
                    d.target = i;
                }
            }
        }
        app.palette_drag = Some(d);
    } else {
        // Released over the palette, the swatch moves; released over the canvas, it recolours the pixels
        // of the colour it lands on. `hover_px` is from the canvas, drawn after the panels, last frame.
        if d.active && area.contains(c.inp.mx, c.inp.my) {
            if d.target != d.from {
                c.cmds.push(Cmd::PaletteMove(d.from, d.target));
            }
        } else if let (true, Some((x, y))) = (d.active, app.hover_px) {
            c.cmds.push(Cmd::PaletteDropOnCanvas(d.from, x, y));
        }
        app.palette_drag = None;
    }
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

/// Fills the `{id}` placeholders of a shortcut-list entry with the keys in use for those rebindable commands.
/// A placeholder with no such command is left as it is.
fn expand_shortcuts(app: &App, template: &str) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('}') else {
            rest = &rest[open..];
            break;
        };
        let id = &rest[open + 1..open + close];
        if crate::app::REBINDABLE.iter().any(|(name, _, _, _)| *name == id) {
            out.push_str(&app.shortcut_label(id));
        } else {
            out.push_str(&rest[open..open + close + 1]);
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

/// The shortcut list: one row per key, grouped under a section. Each entry is (section, what it does, keys). Keys
/// written as `{id}` are filled in from the rebindable command `id`, so the list shows the keys in use.
const SHORTCUTS: &[(&str, &str, &str)] = &[
    ("Files", "New sprite", "{new}"),
    ("Files", "Open", "{open}"),
    ("Files", "Save", "{save}"),
    ("Files", "Save as", "{save_as}"),
    ("Files", "Export image", "{export_png}"),
    ("Files", "Preferences", "{preferences}"),
    ("Files", "Quit", "{quit}"),
    ("Edit", "Undo", "{undo}"),
    ("Edit", "Redo", "{redo}"),
    ("Edit", "Redo (also)", "Ctrl+Y"),
    ("Edit", "Cut", "{cut}"),
    ("Edit", "Copy", "{copy}"),
    ("Edit", "Paste", "{paste}"),
    ("Edit", "Select all", "{select_all}"),
    ("Edit", "Deselect", "{deselect}"),
    ("Edit", "Delete selection", "{delete}"),
    ("Edit", "Swap colours", "{swap_colours}"),
    ("Edit", "Search commands", "{command_search}"),
    ("Tools", "Select", "{tool_select}"),
    ("Tools", "Pencil", "{tool_pencil}"),
    ("Tools", "Eraser", "{tool_eraser}"),
    ("Tools", "Fill", "{tool_fill}"),
    ("Tools", "Eyedropper", "{tool_picker}"),
    ("Tools", "Line", "{tool_line}"),
    ("Tools", "Rectangle", "{tool_rectangle}"),
    ("Tools", "Ellipse", "{tool_ellipse}"),
    ("Tools", "Move", "{tool_move}"),
    ("Tools", "Hand", "{tool_hand}"),
    ("Tools", "Freehand", "{tool_freehand}"),
    ("Tools", "Polygon", "{tool_polygon}"),
    ("Tools", "Spray", "{tool_spray}"),
    ("Tools", "Airbrush", "{tool_airbrush}"),
    ("Tools", "Gradient", "{tool_gradient}"),
    ("Tools", "Outline", "{tool_outline}"),
    ("Tools", "Zoom tool", "{tool_zoom}"),
    ("Tools", "Blur", "{tool_blur}"),
    ("Tools", "Jumble", "{tool_jumble}"),
    ("Tools", "Curve", "{tool_curve}"),
    ("Tools", "Bezier", "{tool_bezier}"),
    ("Tools", "Smudge", "{tool_smudge}"),
    ("Tools", "Shading", "{tool_shading}"),
    ("Tools", "Colour replace", "{tool_colour_replace}"),
    ("Tools", "Text", "{tool_text}"),
    ("Tools", "Previous tool", "{previous_tool}"),
    ("Drawing", "Smaller brush", "["),
    ("Drawing", "Bigger brush", "]"),
    ("Drawing", "Pick colour while drawing", "Alt+click"),
    ("Drawing", "Straight line", "Shift+click"),
    ("Drawing", "Square or circle", "Shift+drag"),
    ("Drawing", "Pan", "Space+drag"),
    ("Drawing", "Pan with the middle button", "Middle drag"),
    ("View", "Zoom in", "{zoom_in}"),
    ("View", "Zoom out", "{zoom_out}"),
    ("View", "Zoom with the wheel", "Mouse wheel"),
    ("View", "Fit to window", "{zoom_fit}"),
    ("View", "Actual size", "{zoom_actual}"),
    ("View", "Show grid", "{toggle_grid}"),
    ("View", "Snap to grid", "{toggle_snap_grid}"),
    ("View", "Onion skin", "{toggle_onion}"),
    ("View", "Fullscreen", "{fullscreen}"),
    ("View", "Hide or show panels and bars", "{toggle_canvas_only}"),
    ("View", "Quick preview, while held", "`"),
    ("Selection", "Nudge selection", "Arrow keys"),
    ("Selection", "Drop floating pixels", "Enter"),
    ("Selection", "Cancel or deselect", "Esc"),
    ("Selection", "Finish polygon", "Enter"),
    ("Selection", "Finish polygon (or double-click)", "Double-click"),
    ("Selection", "Apply transform", "Enter"),
    ("Selection", "Cancel transform", "Esc"),
    ("Layers", "New layer", "{layer_new}"),
    ("Layers", "Duplicate layer", "{layer_duplicate}"),
    ("Layers", "Merge down", "{layer_merge_down}"),
    ("Layers", "Rename layer", "{layer_rename}"),
    ("Layers", "Move layer up", "{layer_up}"),
    ("Layers", "Move layer down", "{layer_down}"),
    ("Layers", "Pick several layers", "Ctrl+click"),
    ("Frames", "New frame", "{frame_new}"),
    ("Frames", "Duplicate frame", "{frame_duplicate}"),
    ("Frames", "Delete frame", "{frame_delete}"),
    ("Frames", "Previous frame", "{frame_prev}"),
    ("Frames", "Next frame", "{frame_next}"),
    ("Frames", "First frame", "{frame_first}"),
    ("Frames", "Last frame", "{frame_last}"),
    ("Frames", "Play or pause", "Enter"),
    ("Frames", "Pick several frames", "Ctrl+click"),
    ("Frames", "Pick several cels", "Ctrl+click"),
    ("Tabs", "Close tab", "{close_tab}"),
    ("Tabs", "Reopen closed tab", "{reopen_closed}"),
    ("Tabs", "Next tab", "{next_tab}"),
    ("Tabs", "Previous tab", "{prev_tab}"),
    ("Text", "Move text while typing", "Alt+Arrows"),
    ("Help", "Keyboard shortcuts", "{shortcuts}"),
];

/// The height of the shortcut list's area; longer lists say how many rows they leave out.
/// A fixed list height for the planner tests; the dialog itself sizes to its rows.
#[cfg(test)]
const SHORTCUT_BODY_H: i32 = 640;
/// One column of the F1 list, and the narrowest the F1 dialog gets.
const SHORTCUT_COL_W: i32 = 285;
const SHORTCUT_MIN_W: i32 = 640;
/// The shortest the F1 list's body gets, even when nothing matches.
const SHORTCUT_MIN_BODY_H: i32 = 120;
/// Room kept round the F1 dialog, and the title, footer and gaps above and below its list.
const SHORTCUT_MARGIN: i32 = 24;
const SHORTCUT_CHROME_H: i32 = 128;
/// Columns the shortcut list is set out in, and the height of its rows and section headings.
const SHORTCUT_COLS: usize = 4;
const SHORTCUT_ROW_H: i32 = 22;
const SHORTCUT_HEAD_H: i32 = 28;
const SHORTCUT_GAP_H: i32 = 12;

/// A shortcut list entry: what it does, and its keys as separate chips.
type ShortcutEntry = (&'static str, Vec<String>);
/// A section of the shortcut list, with its entries.
type ShortcutSection = (&'static str, Vec<ShortcutEntry>);

/// The shortcut rows that match `query` (every word of it, in the section, the description or the keys), grouped
/// by section in the order the table gives them. Each row is (what it does, the keys as separate chips).
fn shortcut_sections(app: &App, query: &str) -> Vec<ShortcutSection> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let matches = |text: &str| words.iter().all(|w| text.to_lowercase().contains(w.as_str()));
    let mut out: Vec<ShortcutSection> = Vec::new();
    for (section, what, keys) in SHORTCUTS.iter() {
        let shown = expand_shortcuts(app, keys);
        if !matches(&format!("{section} {what} {shown}")) {
            continue;
        }
        let chips: Vec<String> = shown.split('+').map(str::to_string).collect();
        match out.iter_mut().find(|(name, _)| name == section) {
            Some((_, rows)) => rows.push((what, chips)),
            None => out.push((section, vec![(what, chips)])),
        }
    }
    // Every other command with a shortcut, such as one the user set: the table above names only some of them.
    let named: std::collections::HashSet<&str> = SHORTCUTS
        .iter()
        .flat_map(|(_, _, keys)| keys.split('{').skip(1).filter_map(|rest| rest.split('}').next()))
        .collect();
    for (id, label, _, _) in crate::app::REBINDABLE {
        let shown = app.shortcut_label(id);
        if named.contains(id) || shown.is_empty() {
            continue;
        }
        let section = command_section(id);
        if !matches(&format!("{section} {label} {shown}")) {
            continue;
        }
        let chips: Vec<String> = shown.split('+').map(str::to_string).collect();
        match out.iter_mut().find(|(name, _)| *name == section) {
            Some((_, rows)) => rows.push((label, chips)),
            None => out.push((section, vec![(label, chips)])),
        }
    }
    // Alphabetical: sections by name, and the rows in each by what they do.
    out.sort_by(|a, b| a.0.cmp(b.0));
    for (_, rows) in out.iter_mut() {
        rows.sort_by_key(|(what, _)| what.to_lowercase());
    }
    out
}

/// The F1 section a rebindable command without a row of its own is listed under, from its name.
fn command_section(id: &str) -> &'static str {
    const GROUPS: &[(&str, &str)] = &[
        ("tool_", "Tools"),
        ("layer_", "Layers"),
        ("tilemap_", "Layers"),
        ("frame_", "Frames"),
        ("cel_", "Frames"),
        ("animation_", "Frames"),
        ("play_", "Frames"),
        ("palette_", "Palette"),
        ("pipeline_", "Filters"),
        ("export_", "Files"),
        ("import_", "Files"),
        ("select", "Selection"),
        ("deselect", "Selection"),
        ("rotate_selection", "Selection"),
        ("flip_selection", "Selection"),
        ("toggle_", "View"),
        ("zoom_", "View"),
    ];
    GROUPS.iter().find(|(prefix, _)| id.starts_with(prefix)).map_or("Commands", |(_, section)| section)
}

/// The size of the F1 list's body and the dialog's width, for the rows it has to show: the shortest body that
/// shows every row, and as many columns as the rows use. A list too long for the window is cut to the window.
fn shortcut_fit(sections: &[ShortcutSection], full: Rect) -> (i32, i32) {
    let rows: Vec<usize> = sections.iter().map(|(_, rows)| rows.len()).collect();
    let max_h = (full.h - SHORTCUT_CHROME_H - SHORTCUT_MARGIN * 2).max(SHORTCUT_MIN_BODY_H);
    let fits = |h: i32| plan_shortcut_columns(&rows, h).1 == 0;
    let body_h = if fits(max_h) {
        let (mut lo, mut hi) = (SHORTCUT_MIN_BODY_H, max_h);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if fits(mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    } else {
        max_h
    };
    let (cols, _) = plan_shortcut_columns(&rows, body_h);
    let used = cols.iter().rposition(|c| !c.is_empty()).map_or(1, |i| i + 1) as i32;
    let width = (used * SHORTCUT_COL_W + 40).clamp(SHORTCUT_MIN_W, (full.w - SHORTCUT_MARGIN * 2).max(SHORTCUT_MIN_W));
    (body_h, width)
}

/// Where each section goes, column by column in order. A section starts in the current column if a few of its rows
/// fit there; otherwise it starts in the next column straight away. A section too long for the rest of a column
/// goes on at the top of the next one. Returns the columns and how many rows did not fit.
fn plan_shortcut_columns(rows_per_section: &[usize], body_h: i32) -> (Vec<Vec<ShortcutPiece>>, usize) {
    const MIN_ROWS_TO_START: usize = 3;
    let mut heights = [0i32; SHORTCUT_COLS];
    let mut cols: Vec<Vec<ShortcutPiece>> = vec![Vec::new(); SHORTCUT_COLS];
    let mut hidden = 0;
    let mut cur = 0;
    for (si, &rows) in rows_per_section.iter().enumerate() {
        let mut start = 0;
        while start < rows {
            let room = body_h - heights[cur] - SHORTCUT_HEAD_H;
            let fit = (room / SHORTCUT_ROW_H).max(0) as usize;
            if fit < MIN_ROWS_TO_START.min(rows - start) {
                if cur + 1 < SHORTCUT_COLS {
                    cur += 1;
                    continue;
                }
                hidden += rows - start;
                break;
            }
            let count = fit.min(rows - start);
            heights[cur] += SHORTCUT_HEAD_H + count as i32 * SHORTCUT_ROW_H + SHORTCUT_GAP_H;
            cols[cur].push(ShortcutPiece { section: si, start, count });
            start += count;
        }
    }
    (cols, hidden)
}

/// The rows of one section shown in one column.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ShortcutPiece {
    section: usize,
    start: usize,
    count: usize,
}

/// `text` cut short with an ellipsis so it fits in `max_w` pixels.
fn fit_text(cv: &crate::renderer::Canvas, text: &str, max_w: i32, font: u16) -> String {
    let width = |t: &str| cv.measure(t, font);
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut out: String = text.to_string();
    while !out.is_empty() {
        out.pop();
        let candidate = format!("{out}…");
        if width(&candidate) <= max_w {
            return candidate;
        }
    }
    String::new()
}

const PICK: i32 = 200;
/// The three RGB sliders under the picker square: a gap, then a 26 px row each.
const SLIDERS_H: i32 = 8 + 7 * 26;

/// Saturation/value square, hue and alpha bars, and new/original swatches.
/// Dragging updates `hex_field`; typing a valid hex updates the controls.
/// The character boundary in `text` nearest to screen column `x`, for text that starts at `left`.
fn nearest_char(c: &mut Ctx, text: &str, left: i32, x: i32) -> usize {
    let mut best = (i32::MAX, 0);
    for n in 0..=text.chars().count() {
        let w = c.cv.measure(&text.chars().take(n).collect::<String>(), FS);
        let d = (left + w - x).abs();
        if d < best.0 {
            best = (d, n);
        }
    }
    best.1
}

fn picker_widget(c: &mut Ctx, pk: &mut Picker, hex_field: &mut String, fresh: &mut bool, area: Rect) {
    let th = c.th;
    use crate::palette::{hsl_to_rgb, hsv_to_rgb, Model};
    let sv = Rect::new(area.x, area.y, PICK, PICK);
    let hue = Rect::new(sv.right() + 14, area.y, 18, PICK);
    let alpha = Rect::new(hue.right() + 12, area.y, 18, PICK);
    let frac = |v: i32, len: i32| (v as f32 / (len - 1) as f32).clamp(0.0, 1.0);
    // The bar of RGB slider k, under the square.
    let slider = |k: usize| Rect::new(area.x + 26, area.y + PICK + 8 + k as i32 * 26 + 3, area.w - 26 - 56, 14);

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
    for k in 0..7 {
        if c.click(slider(k).inset(-4)) {
            pk.drag = 4 + k as u8;
        }
    }
    if pk.drag > 0 {
        if c.inp.down[0] {
            let (mx, my) = (c.inp.mx, c.inp.my);
            match pk.drag {
                1 => pk.set_square(frac(mx - sv.x, PICK), 1.0 - frac(my - sv.y, PICK)),
                2 => pk.h = frac(my - hue.y, PICK) * 359.9,
                4..=10 => {
                    let k = (pk.drag - 4) as usize;
                    let bar = slider(k);
                    pk.set_slider(k, frac(mx - bar.x, bar.w));
                }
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
            let px = match pk.model {
                Model::Hsv => rgba_to_u32(hsv_to_rgb(pk.h, frac(i, PICK), v, 255)),
                Model::Hsl => rgba_to_u32(hsl_to_rgb(pk.h, frac(i, PICK), v, 255)),
                Model::Wheel => {
                    // Across and up in -1..=1 from the centre; outside the disc is the panel.
                    let (x, y) = (2.0 * frac(i, PICK) - 1.0, 2.0 * v - 1.0);
                    let r = (x * x + y * y).sqrt();
                    if r > 1.0 {
                        th.panel
                    } else {
                        rgba_to_u32(hsv_to_rgb(y.atan2(x).to_degrees(), r, pk.v, 255))
                    }
                }
            };
            c.cv.fill(Rect::new(sv.x + i, sv.y + j, 1, 1), px);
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
    let (ax, ay) = pk.square_axes();
    let px = sv.x + (ax * (PICK - 1) as f32).round() as i32;
    let py = sv.y + ((1.0 - ay) * (PICK - 1) as f32).round() as i32;
    c.cv.stroke(Rect::new(px - 6, py - 6, 13, 13), 0x000000);
    c.cv.stroke(Rect::new(px - 5, py - 5, 11, 11), WHITE);
    let bar_marker = |c: &mut Ctx, bar: Rect, t: f32| {
        let y = bar.y + (t * (PICK - 1) as f32).round() as i32;
        c.cv.stroke(Rect::new(bar.x - 4, y - 3, bar.w + 8, 7), 0x000000);
        c.cv.stroke(Rect::new(bar.x - 3, y - 2, bar.w + 6, 5), WHITE);
    };
    bar_marker(c, hue, pk.h / 359.9);
    bar_marker(c, alpha, 1.0 - pk.a as f32 / 255.0);

    // The sliders: red, green, blue, hue, saturation, value and alpha. Each bar shows the colour at every
    // position, with the other values as they are now, and a marker and its value show the current one.
    let cur = pk.rgba();
    let rgb = rgba_to_u32([cur[0], cur[1], cur[2], 255]);
    for (k, name) in ["R", "G", "B", "H", "S", "V", "A"].into_iter().enumerate() {
        let bar = slider(k);
        c.cv.text_mid(area.x, Rect::new(area.x, bar.y - 3, 20, 20), name, FS_SMALL, th.dim);
        let old = c.cv.push_clip(bar);
        if k == 6 {
            checker(c, bar, 5);
        }
        for i in 0..bar.w {
            let t = frac(i, bar.w);
            let px = Rect::new(bar.x + i, bar.y, 1, bar.h);
            match k {
                0..=2 => {
                    let mut col = cur;
                    col[k] = (t * 255.0).round() as u8;
                    c.cv.fill(px, rgba_to_u32(col));
                }
                3 => c.cv.fill(px, rgba_to_u32(hsv_to_rgb(t * 359.9, 1.0, 1.0, 255))),
                4 => c.cv.fill(px, rgba_to_u32(hsv_to_rgb(pk.h, t, pk.v, 255))),
                5 => c.cv.fill(px, rgba_to_u32(hsv_to_rgb(pk.h, pk.s, t, 255))),
                _ => c.cv.blend_fill(px, rgb, (t * 255.0) as u32),
            }
        }
        c.cv.pop_clip(old);
        c.cv.stroke(bar.inset(-1), th.border);
        let t = match k {
            0..=2 => cur[k] as f32 / 255.0,
            3 => pk.h / 359.9,
            4 => pk.s,
            5 => pk.v,
            _ => pk.a as f32 / 255.0,
        };
        let x = bar.x + (t * (bar.w - 1) as f32).round() as i32;
        c.cv.stroke(Rect::new(x - 3, bar.y - 3, 7, bar.h + 6), 0x000000);
        c.cv.stroke(Rect::new(x - 2, bar.y - 2, 5, bar.h + 4), WHITE);
        let value_text = match k {
            0..=2 => cur[k].to_string(),
            3 => (pk.h.round() as i32).min(359).to_string(),
            4 | 5 => format!("{}%", (t * 100.0).round() as i32),
            _ => pk.a.to_string(),
        };
        let value = Rect::new(bar.right() + 10, bar.y - 3, 40, 20);
        c.cv.text_mid(value.x, value, &value_text, FS_SMALL, th.text);
    }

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
    // Which two axes the square shows; the colour itself is the same either way.
    let tog = Rect::new(sx, area.y + 166, sw, 24);
    let label = match pk.model {
        Model::Hsv => "HSV",
        Model::Hsl => "HSL",
        Model::Wheel => "Wheel",
    };
    c.tip(
        tog,
        "Switch the square between saturation and value (HSV), saturation and lightness (HSL) and a colour wheel",
    );
    if text_button(c, tog, label, false) {
        pk.model = match pk.model {
            Model::Hsv => Model::Hsl,
            Model::Hsl => Model::Wheel,
            Model::Wheel => Model::Hsv,
        };
    }
}

/// What the Preferences dialog shows from the app.
struct Prefs {
    themes: Vec<String>,
    theme: String,
    ui_scale: f32,
    restore_session: bool,
    check_updates: bool,
    vsync: bool,
    frame_rate: u32,
    custom_title_bar: bool,
    wheel_scrolls: bool,
    file_dialogs: bool,
    pressure_size: bool,
    pen_nib_angle: bool,
    pen_barrel: Option<crate::tools::ButtonAction>,
    pen_barrel2: Option<crate::tools::ButtonAction>,
    middle_button: crate::tools::ButtonAction,
    right_button: crate::tools::ButtonAction,
    back_button: crate::tools::ButtonAction,
    forward_button: crate::tools::ButtonAction,
    side_buttons: bool,
    pref_menu: Option<PrefField>,
}

/// Theme, interface size and startup choices at the top of Preferences.
/// They apply at once (as commands). With `draw` false only measures.
/// Returns the height used.
/// Whether the back and forward rows show: a mouse with those buttons has been used, or one is already set.
fn side_buttons_shown(app: &App) -> bool {
    match app.side_buttons {
        Some(on) => on,
        None => {
            app.back_button != crate::tools::ButtonAction::Nothing
                || app.forward_button != crate::tools::ButtonAction::Nothing
        }
    }
}

/// The width of the name column in the rows of Preferences, and of the dropdowns after it.
const PREF_LABEL_W: i32 = 150;
const PREF_CONTROL_W: i32 = 240;
/// The height of one choice in an open Preferences list.
const PREF_OPTION_H: i32 = 28;

/// One Preferences choice: a dropdown with the current choice, after its name.
struct PrefChoice<'a> {
    field: PrefField,
    name: &'a str,
    labels: &'a [String],
    /// The index of the current choice, or None when none is set.
    selected: Option<usize>,
}

/// An open Preferences list. It floats over the rows below its dropdown, so it takes no room in the layout.
struct PrefOverlay {
    x: i32,
    y: i32,
    labels: Vec<String>,
    selected: Option<usize>,
}

impl PrefOverlay {
    fn rect(&self) -> Rect {
        Rect::new(self.x, self.y, PREF_CONTROL_W, self.labels.len() as i32 * (PREF_OPTION_H + 2) + 6)
    }
}

/// The rectangle of choice `i` in an open list drawn at `list`.
fn pref_list_row(list: Rect, i: usize) -> Rect {
    Rect::new(list.x + 4, list.y + 3 + i as i32 * (PREF_OPTION_H + 2), PREF_CONTROL_W - 8, PREF_OPTION_H)
}

/// Draws an open Preferences list. Called after the rest of the dialog, so it lies on top of it.
fn draw_pref_list(c: &mut Ctx, o: &PrefOverlay) {
    let th = c.th;
    let list = o.rect();
    c.cv.panel(list, 6, th.popup, th.border);
    for (i, label) in o.labels.iter().enumerate() {
        let row = pref_list_row(list, i);
        if c.hover(row) {
            c.cv.fill_round(row, 5, th.button_hover);
        }
        c.cv.text_mid(row.x + 10, row, label, FS, th.text);
        if o.selected == Some(i) {
            c.cv.icon(Icon::Check, row.right() - 24, row.y + (row.h - 16) / 2, 16, th.text);
        }
    }
}

/// Draws one Preferences choice at `x`, moving `y` down past it. The dropdown shows the current choice. If its list
/// is open, the list is stored in `overlay` to be drawn later, and presses on it are taken here, before the rows
/// beneath it. Returns the index picked from the list.
fn pref_choice(
    c: &mut Ctx,
    x: i32,
    y: &mut i32,
    open: Option<PrefField>,
    draw: bool,
    choice: PrefChoice,
    overlay: &mut Option<PrefOverlay>,
) -> Option<usize> {
    if draw {
        c.cv.text_mid(x, Rect::new(x, *y, PREF_LABEL_W, 30), choice.name, FS_SMALL, c.th.dim);
    }
    let dd = Rect::new(x + PREF_LABEL_W, *y, PREF_CONTROL_W, 30);
    let is_open = open == Some(choice.field);
    let shown = choice.selected.and_then(|i| choice.labels.get(i)).map_or("Not set", |s| s.as_str());
    if draw && dropdown(c, dd, shown, "") {
        c.cmds.push(Cmd::OpenPrefMenu(if is_open { None } else { Some(choice.field) }));
    }
    *y += 38;
    let mut picked = None;
    if is_open && draw {
        let list =
            PrefOverlay { x: dd.x, y: dd.bottom() + 4, labels: choice.labels.to_vec(), selected: choice.selected };
        let rect = list.rect();
        for i in 0..list.labels.len() {
            if c.click(pref_list_row(rect, i)) {
                picked = Some(i);
                c.cmds.push(Cmd::OpenPrefMenu(None));
            }
        }
        // Presses on the list's padding are taken too, so they don't reach the rows under it.
        c.click(rect);
        *overlay = Some(list);
    }
    picked
}

fn prefs_section(c: &mut Ctx, p: &Prefs, r: Rect, y0: i32, draw: bool, overlay: &mut Option<PrefOverlay>) -> i32 {
    use crate::tools::ButtonAction;
    let th = c.th;
    let mut y = y0;
    let (left, right) = (r.x + 20, r.right() - 20);
    let open = p.pref_menu;

    let current = p.themes.iter().position(|n| *n == p.theme);
    let theme = PrefChoice { field: PrefField::Theme, name: "Theme", labels: &p.themes, selected: current };
    if let Some(i) = pref_choice(c, left, &mut y, open, draw, theme, overlay) {
        c.cmds.push(Cmd::SetTheme(i));
    }
    let dialogs = ["System".to_string(), "Sprixel".to_string()];
    let file_dialogs = PrefChoice {
        field: PrefField::FileDialogs,
        name: "File dialogs",
        labels: &dialogs,
        selected: Some(p.file_dialogs as usize),
    };
    if let Some(i) = pref_choice(c, left, &mut y, open, draw, file_dialogs, overlay) {
        c.cmds.push(Cmd::SetFileDialogs(i == 1));
    }

    let scales = [1.0, 1.25, 1.5, 2.0];
    let labels: Vec<String> = scales.iter().map(|s| format!("{}%", (s * 100.0) as i32)).collect();
    let scale = PrefChoice {
        field: PrefField::InterfaceSize,
        name: "Interface size",
        labels: &labels,
        selected: scales.iter().position(|&s| s == p.ui_scale),
    };
    if let Some(i) = pref_choice(c, left, &mut y, open, draw, scale, overlay) {
        c.cmds.push(Cmd::SetUiScale(scales[i]));
    }

    // 0 draws as often as the loop allows; the software path ignores VSync.
    let rates = [30u32, 60, 120, 0];
    let labels: Vec<String> =
        rates.iter().map(|&r| if r == 0 { "Unlimited".to_string() } else { format!("{r} fps") }).collect();
    let rate = PrefChoice {
        field: PrefField::FrameRate,
        name: "Frame rate",
        labels: &labels,
        selected: rates.iter().position(|&r| r == p.frame_rate),
    };
    if let Some(i) = pref_choice(c, left, &mut y, open, draw, rate, overlay) {
        c.cmds.push(Cmd::SetFrameRate(rates[i]));
    }

    if draw {
        let row = Rect::new(left, y, right - left, 30);
        if checkbox(c, left, row, "Wait for the display's refresh (VSync)", p.vsync).0 {
            c.cmds.push(Cmd::SetVsync(!p.vsync));
        }
    }
    y += 38;

    if draw {
        let row = Rect::new(left, y, right - left, 30);
        let (hit, _) = checkbox(c, left, row, "Reopen the last file when Sprixel starts", p.restore_session);
        if hit {
            c.cmds.push(Cmd::ToggleRestoreSession);
        }
    }
    y += 38;
    if draw {
        let row = Rect::new(left, y, right - left, 30);
        if checkbox(c, left, row, "Check for updates when Sprixel starts", p.check_updates).0 {
            c.cmds.push(Cmd::SetCheckUpdates(!p.check_updates));
        }
    }
    y += 38;
    if draw {
        let row = Rect::new(left, y, right - left, 30);
        let label = "Use Sprixel's title bar (window buttons in the top bar)";
        if checkbox(c, left, row, label, p.custom_title_bar).0 {
            c.cmds.push(Cmd::ToggleTitleBar);
        }
    }
    y += 38;

    // Shortcuts changed in settings.lua (or, later, the shortcut editor) can be put back here.
    if draw && text_button(c, Rect::new(left, y, 200, 30), "Reset shortcuts", false) {
        c.cmds.push(Cmd::ResetShortcuts);
    }
    if draw {
        let x = left + 220;
        let row = Rect::new(x, y, right - x, 30);
        let (hit, _) = checkbox(c, x, row, "Back and forward mouse buttons", p.side_buttons);
        if hit {
            c.cmds.push(Cmd::SetSideButtons(!p.side_buttons));
        }
    }
    y += 38;

    // The mouse on the canvas: one dropdown per control.
    let wheel = ["Zooms (Ctrl scrolls)".to_string(), "Scrolls (Ctrl zooms)".to_string()];
    let wheel_choice = PrefChoice {
        field: PrefField::MouseWheel,
        name: "Mouse wheel",
        labels: &wheel,
        selected: Some(p.wheel_scrolls as usize),
    };
    if let Some(i) = pref_choice(c, left, &mut y, open, draw, wheel_choice, overlay) {
        c.cmds.push(Cmd::SetWheelScrolls(i == 1));
    }
    let names: Vec<String> = ButtonAction::MIDDLE.iter().map(|a| a.name().to_string()).collect();
    let middle = PrefChoice {
        field: PrefField::MiddleButton,
        name: "Middle button",
        labels: &names,
        selected: ButtonAction::MIDDLE.iter().position(|&a| a == p.middle_button),
    };
    if let Some(i) = pref_choice(c, left, &mut y, open, draw, middle, overlay) {
        c.cmds.push(Cmd::SetMiddleButton(ButtonAction::MIDDLE[i]));
    }
    let names: Vec<String> = ButtonAction::RIGHT.iter().map(|a| a.name().to_string()).collect();
    let right_choice = PrefChoice {
        field: PrefField::RightButton,
        name: "Right, paint tools",
        labels: &names,
        selected: ButtonAction::RIGHT.iter().position(|&a| a == p.right_button),
    };
    if let Some(i) = pref_choice(c, left, &mut y, open, draw, right_choice, overlay) {
        c.cmds.push(Cmd::SetRightButton(ButtonAction::RIGHT[i]));
    }
    // The back and forward rows show only once a mouse with those buttons has been used.
    if p.side_buttons {
        let names: Vec<String> = ButtonAction::SIDE.iter().map(|a| a.name().to_string()).collect();
        let back = PrefChoice {
            field: PrefField::BackButton,
            name: "Back button",
            labels: &names,
            selected: ButtonAction::SIDE.iter().position(|&a| a == p.back_button),
        };
        if let Some(i) = pref_choice(c, left, &mut y, open, draw, back, overlay) {
            c.cmds.push(Cmd::SetBackButton(ButtonAction::SIDE[i]));
        }
        let forward = PrefChoice {
            field: PrefField::ForwardButton,
            name: "Forward button",
            labels: &names,
            selected: ButtonAction::SIDE.iter().position(|&a| a == p.forward_button),
        };
        if let Some(i) = pref_choice(c, left, &mut y, open, draw, forward, overlay) {
            c.cmds.push(Cmd::SetForwardButton(ButtonAction::SIDE[i]));
        }
    }
    if draw {
        let row = Rect::new(left, y, right - left, 30);
        let (hit, _) = checkbox(
            c,
            left,
            row,
            "Pen pressure sets the Brush's size and opacity, and the Spray and Airbrush size",
            p.pressure_size,
        );
        if hit {
            c.cmds.push(Cmd::SetPressureSize(!p.pressure_size));
        }
    }
    y += 38;
    if draw {
        let row = Rect::new(left, y, right - left, 30);
        let (hit, _) = checkbox(c, left, row, "Pen tilt and rotation set the nib angle", p.pen_nib_angle);
        if hit {
            c.cmds.push(Cmd::SetPenNibAngle(!p.pen_nib_angle));
        }
    }
    y += 38;
    // The pen's barrel button, with the same choices as the side buttons. Until one is picked, the tip paints as usual
    // and no choice is lit.
    let barrel_names: Vec<String> = ButtonAction::SIDE.iter().map(|a| a.name().to_string()).collect();
    let barrel = PrefChoice {
        field: PrefField::PenBarrel,
        name: "Pen barrel button",
        labels: &barrel_names,
        selected: p.pen_barrel.and_then(|b| ButtonAction::SIDE.iter().position(|a| *a == b)),
    };
    if let Some(i) = pref_choice(c, left, &mut y, open, draw, barrel, overlay) {
        c.cmds.push(Cmd::SetPenBarrel(ButtonAction::SIDE[i]));
    }
    let barrel2 = PrefChoice {
        field: PrefField::PenBarrel2,
        name: "Second pen barrel button",
        labels: &barrel_names,
        selected: p.pen_barrel2.and_then(|b| ButtonAction::SIDE.iter().position(|a| *a == b)),
    };
    if let Some(i) = pref_choice(c, left, &mut y, open, draw, barrel2, overlay) {
        c.cmds.push(Cmd::SetPenBarrel2(ButtonAction::SIDE[i]));
    }

    // A press that no control took closes an open list.
    if draw && open.is_some() && c.inp.any_press() && !c.inp.used {
        c.cmds.push(Cmd::OpenPrefMenu(None));
        c.inp.used = true;
    }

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
        push_menu_entries(app, PopupKind::Menu(i), menu, &mut v);
    }
    push_menu_entries(app, PopupKind::Palette, "Palette", &mut v);
    for t in Tool::ALL {
        let name = t.label().split(" (").next().unwrap_or("");
        let key = t.key();
        v.push(Entry { label: format!("Tool › {name}"), key, cmd: Cmd::SetTool(t), enabled: true });
    }
    v
}

/// Adds the commands of a menu, and of the submenus in it, to command search. `path` names the menu and
/// the submenus down to it, such as "Select".
fn push_menu_entries(app: &App, kind: PopupKind, path: &str, out: &mut Vec<Entry>) {
    for item in menu_items(app, kind) {
        match item {
            // Panel show/hide checkboxes stay in the View menu, and the shortcut editor's rows and profile
            // choices stay in Edit › Keyboard Shortcuts, all out of command search.
            Item::Act { label, key, cmd, enabled, .. }
                if !matches!(
                    cmd,
                    Cmd::TogglePanelVisible(_)
                        | Cmd::ShortcutChange(_)
                        | Cmd::UseShortcutProfile(_)
                        | Cmd::DeleteShortcutProfile(_)
                        | Cmd::SaveShortcutProfile
                ) =>
            {
                out.push(Entry { label: format!("{path} › {label}"), key, cmd, enabled });
            }
            Item::Submenu { label, kind } => push_menu_entries(app, kind, &format!("{path} › {label}"), out),
            _ => {}
        }
    }
}

/// Entries matching every word of `query` (case-insensitive), best first:
/// matches in the command name beat matches in the menu name, and earlier
/// matches beat later ones. Enabled commands come before disabled ones.
fn search_commands(entries: Vec<Entry>, query: &str) -> Vec<Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut scored: Vec<(bool, usize, usize, Entry)> = entries
        .into_iter()
        .enumerate()
        .filter_map(|(order, e)| {
            // The last part of the label is the command; the parts before it name its menu and submenus.
            let lower = e.label.to_lowercase();
            let (menu, name) = lower.rsplit_once(" › ").unwrap_or(("", &lower));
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

/// The title, amount label and description of a colour adjustment's dialog.
fn adjust_text(kind: crate::adjust::Kind) -> (&'static str, &'static str, &'static str) {
    use crate::adjust::Kind;
    match kind {
        Kind::Brightness => ("Brightness", "Amount, -100 to 100", "Adds lightness to each colour. Negative darkens."),
        Kind::Contrast => ("Contrast", "Amount, -100 to 100", "Pushes colours from mid grey, or back towards it."),
        Kind::Hue => ("Hue", "Degrees, -180 to 180", "Turns each colour around the colour wheel."),
        Kind::Saturation => ("Saturation", "Amount, -100 to 100", "Makes colours vivid, or greyer when negative."),
        Kind::Gamma => ("Gamma", "Percent, 10 to 300", "Lifts midtones above 100, darkens them below."),
        Kind::Posterize => ("Posterize", "Levels, 2 to 256", "Keeps fewer shades of each channel, for a flat look."),
    }
}

/// Rows of files the file selector shows at once.
const SELECTOR_ROWS: usize = 10;
const SELECTOR_ROW_H: i32 = 26;

/// Sprixel's own Open or Save dialog, drawn over the window in the theme. A click highlights a row and
/// a double-click opens its folder or file. Arrows move the highlight, Enter opens the highlighted
/// folder or file, Backspace goes up a folder, and Escape cancels. A save takes its name from the name field.
fn file_selector(app: &mut App, c: &mut Ctx) {
    let th = c.th;
    let full = c.cv.bounds();
    c.cv.blend_fill(full, 0x000000, 110);
    let Some(m) = app.modal.as_mut() else { return };
    let Some((_, FileDialog::Sprixel(sel))) = app.file_dialog.as_mut() else {
        app.modal = None;
        return;
    };
    let save = sel.save;
    let rows = SELECTOR_ROWS;
    let count = sel.entries.len();

    // Keys: the highlight moves, and Enter, Backspace (in an open dialog, which has no name field) act.
    let mut act_enter = false;
    for &k in &c.inp.keys {
        match k {
            Key::Down => sel.choice = (sel.choice + 1).min(count.saturating_sub(1)),
            Key::Up => sel.choice = sel.choice.saturating_sub(1),
            Key::Enter | Key::NumPadEnter => act_enter = true,
            Key::Backspace if !save => sel.up(),
            _ => {}
        }
        // Only a move of the highlight scrolls the list to it; the wheel scrolls the list by itself.
        if matches!(k, Key::Down | Key::Up) {
            sel.show_choice(rows);
        }
    }

    let w = 620.min(full.w - 40);
    let list_h = rows as i32 * SELECTOR_ROW_H;
    let footer_h = if save { 44 + 12 } else { 0 } + 40;
    let h = 52 + 36 + 12 + list_h + 12 + footer_h + 14;
    let r = Rect::new((full.w - w) / 2, 60.min(full.h - h - 10).max(10), w, h);
    c.cv.blend_fill(Rect::new(r.x + 4, r.y + 6, r.w, r.h), 0, 100);
    c.cv.panel(r, 8, th.popup, th.border);

    // The title and the folder row: a button up one folder, then the folder's path.
    c.cv.text(r.x + 16, r.y + 30, &sel.title, FS_TITLE, th.strong);
    let up = Rect::new(r.x + 12, r.y + 52, 52, 36);
    if text_button(c, up, "Up", false) {
        sel.up();
    }
    let path_box = Rect::new(up.right() + 8, up.y, r.w - 24 - 60, 36);
    c.cv.panel(path_box, 6, th.field, th.border);
    let mut shown = sel.dir.display().to_string();
    while c.cv.measure(&shown, FS_SMALL) > path_box.w - 16 && shown.chars().count() > 1 {
        shown = shown.chars().skip(1).collect();
    }
    c.cv.text_mid(path_box.x + 8, path_box, &shown, FS_SMALL, th.dim);

    // The list of folders and files.
    let list = Rect::new(r.x + 12, up.bottom() + 12, r.w - 24, list_h);
    c.cv.panel(list, 6, th.field, th.border);
    let wheel = c.take_wheel(list);
    if wheel != 0.0 {
        let step = if wheel > 0.0 { -3 } else { 3 };
        sel.first = (sel.first as i64 + step).clamp(0, count.saturating_sub(rows) as i64) as usize;
    }
    if let Some(err) = sel.error.clone() {
        c.cv.text_mid(list.x + 12, list, &err, FS, th.danger);
    } else if count == 0 {
        c.cv.text_mid(list.x + 12, list, "Nothing matches here", FS, th.dim);
    }
    // A click highlights its row; a double-click opens it.
    let mut clicked = None;
    for (i, e) in sel.entries.iter().enumerate().skip(sel.first).take(rows) {
        let row = i - sel.first;
        let rr = Rect::new(list.x + 4, list.y + 4 + row as i32 * SELECTOR_ROW_H, list.w - 8, SELECTOR_ROW_H - 2);
        let highlighted = i == sel.choice;
        if highlighted {
            c.cv.fill_round(rr, 5, th.accent);
        }
        let fg = if highlighted { th.on_accent } else { th.text };
        let mark = match (sel.many, e.is_dir) {
            (true, false) if sel.is_marked(&e.path) => "[x]  ",
            (true, false) => "[ ]  ",
            _ => "",
        };
        let label = if e.is_dir { format!("{mark}{}/", e.name) } else { format!("{mark}{}", e.name) };
        c.cv.text_mid(rr.x + 10, rr, &label, FS, fg);
        if c.click(rr) {
            clicked = Some((i, c.inp.double));
        }
    }
    let mut open_now = false;
    if let Some((i, double)) = clicked {
        let (dir, name) = (sel.entries[i].is_dir, sel.entries[i].name.clone());
        let path = sel.entries[i].path.clone();
        sel.choice = i;
        if dir {
            if double {
                sel.go_to(path);
            }
        } else {
            if save {
                m.fields[0] = name;
                m.caret = m.fields[0].chars().count();
                m.focus = 0;
            }
            if double {
                // A double-click opens this file alone, whatever was marked.
                sel.marked.clear();
                open_now = true;
            } else if sel.many {
                sel.toggle_mark(&path);
            }
        }
    }

    // The footer: in a save, the name field; then the filter button, and Cancel and the action.
    let mut y = list.bottom() + 12;
    if save {
        let label_w = 52;
        c.cv.text_mid(r.x + 16, Rect::new(r.x + 16, y, label_w, 36), "Name", FS_SMALL, th.dim);
        let field = Rect::new(r.x + 16 + label_w, y, r.w - 32 - label_w, 36);
        c.cv.panel(field, 6, th.field, th.accent);
        let old = c.cv.push_clip(field.inset(2));
        let text = m.fields.first().cloned().unwrap_or_default();
        let left = field.x + 10;
        c.cv.text_mid(left, field, &text, FS, th.text);
        if (c.time * 2.0) as i64 % 2 == 0 {
            let tw = c.cv.measure(&text.chars().take(m.caret_pos()).collect::<String>(), FS);
            c.cv.fill(Rect::new(left + tw, field.y + 8, 1, field.h - 16), th.text);
        }
        c.cv.pop_clip(old);
        c.cursor_in(field, CursorStyle::Ibeam, false);
        if c.click(field) {
            m.focus = 0;
        }
        y += 48;
    }
    let row = Rect::new(r.x + 12, y, r.w - 24, 40);
    let filter = Rect::new(row.x, row.y + 2, 200, 36);
    let label = format!("Type: {}", sel.filter_name());
    if text_button(c, filter, &label, false) {
        sel.cycle_filter();
    }
    let action = Rect::new(row.right() - 130, row.y + 2, 130, 36);
    let cancel = Rect::new(action.x - 110, row.y + 2, 100, 36);
    if let Some(e) = &m.error {
        c.cv.text_mid(filter.right() + 12, row, e, FS_SMALL, th.danger);
    }
    let verb = if save { "Save" } else { "Open" };
    if text_button(c, cancel, "Cancel", false) {
        sel.cancel();
    }
    if text_button(c, action, verb, true) {
        open_now = true;
        act_enter = false;
    }
    let mut close = false;
    if act_enter {
        let highlighted_dir = sel.entries.get(sel.choice).filter(|e| e.is_dir).map(|e| e.path.clone());
        if let Some(dir) = highlighted_dir {
            sel.go_to(dir);
        } else if save {
            let name = m.fields.first().cloned().unwrap_or_default();
            match sel.save(&name) {
                Some(message) => m.error = Some(message),
                None => close = true,
            }
        } else if sel.open() {
            close = true;
        }
    } else if open_now {
        if save {
            let name = m.fields.first().cloned().unwrap_or_default();
            match sel.save(&name) {
                Some(message) => m.error = Some(message),
                None => close = true,
            }
        } else if sel.open() {
            close = true;
        } else {
            m.error = Some("Choose a file first".into());
        }
    }
    if sel.done.is_some() {
        close = true;
    }
    if close {
        app.modal = None;
    }
    c.inp.used = true;
}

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
        let (menu, name) = e.label.rsplit_once(" › ").unwrap_or(("", &e.label));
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

/// Room for the About window's update buttons, below its text.
const ABOUT_BUTTONS_H: i32 = 44;
/// Room for the line of update news under the buttons.
const ABOUT_NOTE_H: i32 = 22;

/// How the About window colours the update news.
#[derive(Clone, Copy, PartialEq, Debug)]
enum UpdateTone {
    /// A check in progress, or a check that failed.
    Neutral,
    /// The running version is the latest.
    Current,
    /// A newer release is listed.
    Newer,
}

/// The line About shows under its buttons for the update check: a check in progress, or the result
/// of the last one, with the colour that says whether Sprixel is up to date.
fn about_update_line(app: &App) -> Option<(String, UpdateTone)> {
    if app.updates.is_checking() {
        return Some(("Checking for updates…".to_string(), UpdateTone::Neutral));
    }
    let outcome = app.updates.last.as_ref()?;
    let tone = match outcome {
        crate::update::Outcome::UpToDate => UpdateTone::Current,
        crate::update::Outcome::Newer(_) => UpdateTone::Newer,
        crate::update::Outcome::Failed(_) => UpdateTone::Neutral,
    };
    Some((crate::update::describe(outcome), tone))
}

fn modal_dialog(app: &mut App, c: &mut Ctx) {
    if matches!(app.modal, Some(ref m) if m.kind == ModalKind::CommandSearch) {
        c.active = true;
        command_search(app, c);
        return;
    }
    if matches!(app.modal, Some(ref m) if m.kind == ModalKind::FileSelector) {
        c.active = true;
        file_selector(app, c);
        return;
    }
    let th = c.th;
    c.active = true;
    let full = c.cv.bounds();
    c.cv.blend_fill(full, 0x000000, 130);
    if app.modal.as_ref().is_some_and(|m| m.kind == ModalKind::OnionSkin) {
        onion_dialog(app, c);
        c.inp.used = true;
        return;
    }
    if app.modal.as_ref().is_some_and(|m| m.kind == ModalKind::SheetExport) {
        sheet_dialog(app, c);
        c.inp.used = true;
        return;
    }
    let name = app.name.clone();
    let props = match app.modal.as_ref().map(|m| &m.kind) {
        Some(ModalKind::SpriteProperties) => app.sprite_properties(),
        Some(&ModalKind::LayerProperties(li)) => app.layer_properties(li),
        _ => Vec::new(),
    };
    let recovery_name = app.recovery_name().to_owned();
    let primary = app.primary;
    let prefs = Prefs {
        themes: app.themes.iter().map(|(n, _)| n.clone()).collect(),
        theme: app.theme.clone(),
        ui_scale: app.ui_scale,
        restore_session: app.restore_session,
        check_updates: app.check_updates,
        vsync: app.vsync,
        frame_rate: app.frame_rate,
        custom_title_bar: app.custom_title_bar,
        wheel_scrolls: app.wheel_scrolls,
        file_dialogs: app.file_dialogs,
        pressure_size: app.pressure_size,
        pen_nib_angle: app.pen_nib_angle,
        pen_barrel: app.pen_barrel,
        pen_barrel2: app.pen_barrel2,
        middle_button: app.middle_button,
        right_button: app.right_button,
        back_button: app.back_button,
        forward_button: app.forward_button,
        side_buttons: side_buttons_shown(app),
        pref_menu: app.pref_menu,
    };
    // A plugin's settings dialog is named after the plugin and lists its own settings.
    let (plugin_title, plugin_labels, plugin_notes) = match app.modal.as_ref().map(|m| &m.kind) {
        Some(ModalKind::PluginSettings(p)) => match app.plugins.get(*p) {
            Some(pl) => (
                format!("{} Settings", pl.name),
                pl.settings.iter().map(|s| s.field_label()).collect::<Vec<_>>(),
                vec![pl.description.clone()],
            ),
            None => (String::new(), Vec::new(), Vec::new()),
        },
        _ => (String::new(), Vec::new(), Vec::new()),
    };
    // The shortcut list shows the keys in use, so a changed shortcut shows here too.
    // The shortcut list's rows for the filter as typed, worked out before the dialog is borrowed.
    let shortcut_query = match app.modal.as_ref() {
        Some(m) if m.kind == ModalKind::Shortcuts => m.fields.first().cloned().unwrap_or_default(),
        _ => String::new(),
    };
    let shortcut_list = shortcut_sections(app, &shortcut_query);
    // The rebindable commands for the Change a Shortcut dialog, as the filter narrows them: the
    // index, the name, the key in use and whether its shortcut is being changed now.
    let change_query = match app.modal.as_ref() {
        Some(m) if m.kind == ModalKind::ChangeShortcuts => m.fields.first().cloned().unwrap_or_default(),
        _ => String::new(),
    };
    let change_rows: Vec<(usize, String, String, bool)> =
        if app.modal.as_ref().is_some_and(|m| m.kind == ModalKind::ChangeShortcuts) {
            let words: Vec<String> = change_query.to_lowercase().split_whitespace().map(String::from).collect();
            crate::app::REBINDABLE
                .iter()
                .enumerate()
                .filter_map(|(i, (id, label, _, _))| {
                    let keys = app.shortcut_of(id).map(|chord| chord.text()).unwrap_or_default();
                    let text = format!("{label} {keys}").to_lowercase();
                    words
                        .iter()
                        .all(|w| text.contains(w))
                        .then(|| (i, label.to_string(), keys, app.shortcut_change == Some(i)))
                })
                .collect()
        } else {
            Vec::new()
        };
    // Read before the modal borrows the app: the About window's update line and download button.
    let update_line = about_update_line(app);
    let download_ready = matches!(app.updates.last, Some(crate::update::Outcome::Newer(_)));
    let Some(m) = app.modal.as_mut() else { return };

    let (title, labels, buttons): (&str, Vec<&str>, Vec<&str>) = match &m.kind {
        ModalKind::SaveShortcutProfile => ("Save Shortcut Profile", vec!["Profile name"], vec!["Save", "Cancel"]),
        ModalKind::PluginSettings(_) => {
            (plugin_title.as_str(), plugin_labels.iter().map(String::as_str).collect(), vec!["Save", "Cancel"])
        }
        ModalKind::NewSprite => ("New Sprite", vec!["Width (px)", "Height (px)"], vec!["Create", "Cancel"]),
        ModalKind::CanvasSize => ("Canvas Size", vec!["Width (px)", "Height (px)"], vec!["Resize", "Cancel"]),
        ModalKind::ResizeSprite => ("Resize Sprite", vec!["Width (px)", "Height (px)"], vec!["Resize", "Cancel"]),
        ModalKind::GridSize => ("Grid Size", vec!["Spacing (pixels)"], vec!["Apply", "Cancel"]),
        ModalKind::RotateAngle => ("Rotate by Angle", vec!["Angle (0–359°, clockwise)"], vec!["Rotate", "Cancel"]),
        ModalKind::Pixelate => ("Pixelate", vec!["Block size (2–64 pixels)"], vec!["Pixelate", "Cancel"]),
        ModalKind::Noise => ("Noise", vec!["Amount (1–100)"], vec!["Apply", "Cancel"]),
        ModalKind::Pipeline => ("Effect Pipeline", vec![], vec!["Run", "Close"]),
        ModalKind::Dither => ("Dither", vec!["Levels per channel (2–16)"], vec!["Apply", "Cancel"]),
        ModalKind::Convolve => (
            "Custom Kernel",
            vec![
                "Top left",
                "Top",
                "Top right",
                "Left",
                "Centre",
                "Right",
                "Bottom left",
                "Bottom",
                "Bottom right",
                "Divisor",
            ],
            vec!["Apply", "Cancel"],
        ),
        ModalKind::ColourBalance => (
            "Colour Balance",
            vec!["Red (-100 to 100)", "Green (-100 to 100)", "Blue (-100 to 100)"],
            vec!["Apply", "Cancel"],
        ),
        ModalKind::FeatherSelection => ("Feather Selection", vec!["Pixels"], vec!["Apply", "Cancel"]),
        ModalKind::ScaleSelection { smooth } => (
            if *smooth { "Smooth Scale Selection" } else { "Scale Selection" },
            vec!["Width (px)", "Height (px)"],
            vec!["Scale", "Cancel"],
        ),
        ModalKind::RotateSelection => {
            ("Rotate Selection by Angle", vec!["Angle (0–359°, clockwise)"], vec!["Rotate", "Cancel"])
        }
        ModalKind::FreeTransform => {
            ("Free Transform", vec!["Width (px)", "Height (px)", "Angle (degrees, clockwise)"], vec!["Apply", "Cancel"])
        }
        ModalKind::Perspective => (
            "Perspective",
            vec!["Corners: x,y for top-left, top-right, bottom-right, bottom-left"],
            vec!["Apply", "Cancel"],
        ),
        ModalKind::AdjustColours(kind) => {
            let (title, label, _) = adjust_text(*kind);
            (title, vec![label], vec!["Apply", "Cancel"])
        }
        ModalKind::ReplaceColour => ("Replace Colour", vec!["From (#RRGGBB)", "To (#RRGGBB)"], vec!["Apply", "Cancel"]),
        ModalKind::GrowSelection { contract } => {
            (if *contract { "Contract Selection" } else { "Expand Selection" }, vec!["Pixels"], vec!["Apply", "Cancel"])
        }
        ModalKind::Slant { vertical, centred } => (
            match (*vertical, *centred) {
                (false, false) => "Skew Horizontally",
                (true, false) => "Skew Vertically",
                (false, true) => "Shear Horizontally",
                (true, true) => "Shear Vertically",
            },
            vec![
                "Pixels shifted (negative goes the other way)",
                if *vertical { "Every this many columns" } else { "Every this many rows" },
            ],
            vec!["Apply", "Cancel"],
        ),
        ModalKind::SpriteProperties => ("Sprite Properties", vec![], vec!["Done"]),
        ModalKind::TilemapSize(_) => {
            ("Convert to Tilemap", vec!["Tile width (1–256)", "Tile height (1–256)"], vec!["Convert", "Cancel"])
        }
        ModalKind::RepeatCells => {
            ("Repeat Cells", vec!["Cell width (px, 0 = off)", "Cell height (px, 0 = off)"], vec!["Set", "Cancel"])
        }
        ModalKind::TileSize => ("Tile Size", vec!["Tile width (1–256)", "Tile height (1–256)"], vec!["Set", "Cancel"]),
        ModalKind::LayerProperties(_) => {
            ("Layer Properties", vec!["Name", "Opacity (0–100%)"], vec!["Apply", "Cancel"])
        }
        ModalKind::Background => ("Background Colour", vec!["Colour (#RRGGBB, or none)"], vec!["Apply", "Cancel"]),
        ModalKind::Rename => ("Rename Layer", vec!["Name"], vec!["Rename", "Cancel"]),
        ModalKind::TagProperties(_) => {
            ("Tag Properties", vec!["Name", "From frame", "To frame"], vec!["Apply", "Cancel"])
        }
        ModalKind::CelProperties => {
            ("Cel Properties", vec!["Opacity (0–100%)", "Move X (pixels)", "Move Y (pixels)"], vec!["Apply", "Cancel"])
        }
        ModalKind::Duration => ("Frame Duration", vec!["Duration (ms)"], vec!["Apply", "Cancel"]),
        ModalKind::OnionColour => ("Onion Skin Colour", vec!["Colour (#RRGGBB), or natural"], vec!["Apply", "Cancel"]),
        ModalKind::PlaySpeed => ("Playback Speed", vec!["Speed (10–400%)"], vec!["Apply", "Cancel"]),
        ModalKind::FrameRate => ("Frame Rate", vec!["Frames per second (1–1000)"], vec!["Apply", "Cancel"]),
        ModalKind::ReduceColours => ("Reduce Colours", vec!["Colours (2–256)"], vec!["Reduce", "Cancel"]),
        ModalKind::PaletteFromSprite => {
            ("Palette from Sprite", vec!["Colours (2–256)"], vec!["Make Palette", "Cancel"])
        }
        ModalKind::SavePalette => ("Save Palette as Preset", vec!["Name"], vec!["Save", "Cancel"]),
        ModalKind::PaletteSectionNew => ("New Section", vec!["Name"], vec!["Add", "Cancel"]),
        ModalKind::FrameRecolour(_) => {
            ("Recolour on This Frame", vec!["Hex (#RRGGBB or #RRGGBBAA)"], vec!["Apply", "Cancel"])
        }
        ModalKind::PaletteCycle => (
            "Colour Cycle",
            vec!["First swatch", "Last swatch", "Milliseconds per step (10–10000)"],
            vec!["Add", "Cancel"],
        ),
        ModalKind::PaletteSectionRename(_) => ("Rename Section", vec!["Name"], vec!["Rename", "Cancel"]),
        ModalKind::RenamePreset(_) => ("Rename Palette", vec!["Name"], vec!["Rename", "Cancel"]),
        ModalKind::DeletePreset(_) => ("Delete Palette", vec![], vec!["Delete", "Cancel"]),
        ModalKind::DeleteFolder(_) => ("Delete Folder", vec![], vec!["Delete", "Cancel"]),
        ModalKind::PaletteResize => ("Resize Palette", vec!["Swatches (1–256)"], vec!["Resize", "Cancel"]),
        ModalKind::PaletteRamp => {
            ("Colour Ramp", vec!["Steps (2–32), from primary to secondary"], vec!["Add", "Cancel"])
        }
        ModalKind::EditColor(_) => ("Edit Colour", vec!["Hex (#RRGGBB or #RRGGBBAA)"], vec!["Apply", "Cancel"]),
        ModalKind::GifScale => ("Export Animated GIF", vec!["Scale (1–16×)"], vec!["Export…", "Cancel"]),
        ModalKind::TilesetSize => ("Import Tileset", vec!["Tile width", "Tile height"], vec!["Import", "Cancel"]),
        ModalKind::TileProperties(_) => ("Tile Properties", vec!["Name", "Solid (yes or no)"], vec!["Set", "Cancel"]),
        ModalKind::SliceProperties(_) => (
            "Slice Properties",
            vec!["Name", "X", "Y", "Width", "Height", "Pivot X", "Pivot Y", "Centre X", "Centre Y"],
            vec!["Set", "Cancel"],
        ),
        ModalKind::Confirm(Pending::ReassignShortcut { .. }) => ("Shortcut in Use", vec![], vec!["Accept", "Decline"]),
        ModalKind::Confirm(_) => ("Unsaved Changes", vec![], vec!["Save", "Don't Save", "Cancel"]),
        ModalKind::Recover => ("Recover Unsaved Work", vec![], vec!["Recover All", "Manage…", "Later"]),
        ModalKind::RecoveryManager(entries) if entries.is_empty() => ("Recovery Manager", vec![], vec!["Close"]),
        ModalKind::RecoveryManager(_) => ("Recovery Manager", vec![], vec!["Open Copy", "Delete…", "Close"]),
        ModalKind::DeleteRecovery(_) => ("Delete Recovery Copy", vec![], vec!["Delete", "Cancel"]),
        ModalKind::Preferences => {
            ("Preferences", vec!["Autosave every (seconds, 0 = off)", "Undo steps kept (0 = unlimited)"], vec!["Done"])
        }
        ModalKind::SaveLayout => ("Save Layout", vec!["Layout name"], vec!["Save", "Cancel"]),
        // Drawn by `command_search` instead.
        ModalKind::CommandSearch => ("Search Commands", vec![], vec!["Close"]),
        // Drawn by `file_selector` instead.
        ModalKind::FileSelector => ("File", vec![], vec![]),
        ModalKind::Shortcuts => ("Keyboard Shortcuts", vec![], vec!["Close"]),
        ModalKind::ChangeShortcuts => ("Change a Shortcut", vec![], vec!["Done"]),
        ModalKind::About => ("About Sprixel", vec![], vec!["Close"]),
        ModalKind::OnionSkin => ("Onion Skin", vec![], vec!["Done"]),
        ModalKind::SheetExport => ("Export Sprite Sheet", vec![], vec![]),
        ModalKind::ShadeRamp => ("Shading Ramp", vec!["Colours, lightest last (#RRGGBB, …)"], vec!["Apply", "Cancel"]),
    };
    let steps: Vec<String> = app.pipeline.iter().enumerate().map(|(i, f)| format!("{}. {}", i + 1, f.name())).collect();
    let body_lines: Vec<String> = match &m.kind {
        ModalKind::PluginSettings(_) => plugin_notes.clone(),
        ModalKind::Pipeline if steps.is_empty() => {
            vec!["No steps yet. Add filters from Edit › Filters › Pipeline.".into()]
        }
        ModalKind::Pipeline => steps.clone(),
        ModalKind::Confirm(Pending::ReassignShortcut { target, other, chord }) => {
            let name = |i: &usize| crate::app::REBINDABLE.get(*i).map_or("another command", |r| r.1);
            vec![format!(
                "{} is already the shortcut for {}. Accept to give it to {} and clear {}’s shortcut.",
                chord.text(),
                name(other),
                name(target),
                name(other)
            )]
        }
        ModalKind::Confirm(_) => vec![format!("Save changes to “{name}” before continuing?")],
        ModalKind::Recover => vec![
            format!("Sprixel closed with unsaved changes to {recovery_name}."),
            "Recover all documents or choose a copy in Recovery Manager.".into(),
        ],
        ModalKind::RecoveryManager(entries) if entries.is_empty() => vec!["No recovery copies are available.".into()],
        ModalKind::DeleteRecovery(entry) => vec![format!("Delete this recovery copy of “{}”? This cannot be undone.", shorten(&entry.name, 36))],
        ModalKind::DeleteFolder(i) => match app.doc.layers.get(*i) {
            Some(l) => {
                let n = app.doc.block(*i).len() - 1;
                let who = if n == 1 { "layer" } else { "layers" };
                vec![format!("Delete the folder “{}” and the {n} {who} in it? Undo brings them back.", l.name)]
            }
            None => vec!["Delete this folder?".into()],
        },
        ModalKind::DeletePreset(i) => {
            let name = app.palette_presets.get(*i).map_or("this palette", |p| p.name.as_str());
            vec![format!("Delete the file for “{name}”? This cannot be undone.")]
        }
        ModalKind::FrameRecolour(_) => vec![
            "On this frame, the Preview shows this swatch's pixels in the new colour.".into(),
            "Give it the swatch's own colour again to take the recolour away.".into(),
        ],
        ModalKind::PaletteCycle => {
            vec!["The colours of these swatches move along by one each step in the Preview panel.".into()]
        }
        ModalKind::RepeatCells => vec!["Each stroke is copied into every cell of this size across the sprite. 0 turns it off.".into()],
        ModalKind::TileSize => vec![
            "Every tilemap layer is cut again at this size; the pictures stay the same.".into(),
            "The tiles are new, so their names and solid flags are lost.".into(),
        ],
        ModalKind::TilemapSize(_) => vec![
            "The layer is cut into tiles, and identical tiles are kept once.".into(),
            "Painting on one copy of a tile then changes every copy.".into(),
        ],
        ModalKind::CanvasSize => vec!["The artwork stays centred.".into()],
        ModalKind::CelProperties => {
            vec!["Opacity applies to every selected cel. The move shifts the current cel only.".into()]
        }
        ModalKind::ResizeSprite => vec!["Every frame and layer is scaled. Pixels stay hard-edged.".into()],
        ModalKind::GridSize => vec!["Stronger lines every this many sprite pixels.".into()],
        ModalKind::RotateAngle => {
            vec!["Turns every frame and layer. Edges are smoothed; colours stay the same.".into()]
        }
        ModalKind::Noise => vec!["Adds random grain to the opaque pixels, in the selection or cel.".into()],
        ModalKind::SaveShortcutProfile => {
            vec!["Saves every shortcut, changed or not, so the set can be used again from Edit › Keyboard Shortcuts.".into()]
        }
        ModalKind::Dither => vec!["Reduces each channel to this many levels, with an ordered pattern that keeps the average colour.".into()],
        ModalKind::Convolve => vec!["Each pixel becomes the weighted sum of itself and its neighbours, divided by the divisor. Edges repeat the nearest pixel.".into()],
        ModalKind::ColourBalance => {
            vec!["Adds to each colour channel, in the selection or cel. Negative values take the colour away.".into()]
        }
        ModalKind::Pixelate => {
            vec!["Replaces each block of pixels in the selection, or the cel, with its average colour.".into()]
        }
        ModalKind::FeatherSelection => {
            vec!["Fades the edge of the selection over this many pixels: brush strokes near the edge are painted more weakly.".into()]
        }
        ModalKind::ScaleSelection { smooth } => {
            let edges = if *smooth { "Smooth blends the edges." } else { "Nearest neighbour keeps the edges hard." };
            vec![format!("Scales the selected pixels to this size, keeping the top-left corner. {edges}")]
        }
        ModalKind::RotateSelection => {
            vec!["Turns the selected pixels about their centre with RotSprite smoothing. Colours stay the same.".into()]
        }
        ModalKind::FreeTransform => {
            vec!["Scales the selected pixels, then turns them about their centre. The angle may be negative.".into()]
        }
        ModalKind::Perspective => {
            vec!["Warps the selected pixels so their corners land on the points you give, in canvas pixels. Edges stay hard.".into()]
        }
        ModalKind::AdjustColours(kind) => vec![adjust_text(*kind).2.into()],
        ModalKind::ReplaceColour => vec!["Exact matches of From become To, in the selection or cel.".into()],
        ModalKind::GrowSelection { .. } => {
            vec!["Grows the selection by this many pixels in every direction, or shrinks it. Pixels near the canvas edge count as unselected when shrinking.".into()]
        }
        ModalKind::Slant { .. } => {
            vec!["Whole pixels only, nothing blended. Skew holds the top or left edge; shear holds the middle. The canvas grows to fit.".into()]
        }
        ModalKind::SpriteProperties => props.clone(),
        ModalKind::LayerProperties(_) => props.clone(),
        ModalKind::Background => vec!["Shown behind the artwork in the editor and in exports.".into()],
        ModalKind::About => {
            let lines = vec![
                format!("Sprixel {}", env!("CARGO_PKG_VERSION")),
                "A pixel-art and animation editor written in Rust.".into(),
                "Saves .sprixel projects; exports PNG, sprite sheets and GIF.".into(),
            ];
            lines
        }
        _ => vec![],
    };

    let shortcut_size = shortcut_fit(&shortcut_list, full);
    let width = match m.kind {
        ModalKind::Shortcuts => shortcut_size.1,
        ModalKind::RecoveryManager(_) => 620.min(full.w - 24),
        ModalKind::ChangeShortcuts => 560,
        ModalKind::EditColor(_) => 460,
        ModalKind::Preferences => 580,
        _ => 420,
    };
    // Body lines wrap to the width of the box, so a long message breaks onto more lines.
    let body_lines = wrap_lines(c, body_lines, width - 40);
    let presets = m.kind == ModalKind::NewSprite;
    let preview = matches!(m.kind, ModalKind::EditColor(_)) && m.picker.is_none();
    let mut height = 56 + body_lines.len() as i32 * 22 + labels.len() as i32 * 62 + 64;
    let recovery_rows = ((full.h - 196) / 32).clamp(1, 9) as usize;
    if let ModalKind::RecoveryManager(entries) = &m.kind {
        if !entries.is_empty() {
            height += 56 + 32 * entries.len().min(recovery_rows) as i32;
        }
    }
    if m.picker.is_some() {
        height += PICK + SLIDERS_H + 16;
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
        height += shortcut_size.0 + 8;
    }
    if m.kind == ModalKind::ChangeShortcuts {
        height += CHANGE_BODY_H + 8;
    }
    if m.kind == ModalKind::Preferences {
        height += prefs_section(c, &prefs, Rect::new(0, 0, width, 0), 0, false, &mut None);
    }
    if m.kind == ModalKind::About {
        height += ABOUT_BUTTONS_H + if update_line.is_some() { ABOUT_NOTE_H } else { 0 };
    }
    let r = Rect::new((full.w - width) / 2, ((full.h - height) / 2).max(8), width, height);
    c.cv.blend_fill(Rect::new(r.x + 4, r.y + 6, r.w, r.h), 0, 100);
    c.cv.panel(r, 8, th.panel, th.border);
    // The About box leads with the logo, set level with the title.
    let mut title_x = r.x + 20;
    if m.kind == ModalKind::About {
        let logo_h = LOGO.len() as i32 * 3;
        draw_logo(c, title_x, r.y + 34 - logo_h / 2 - 6, 3);
        title_x += LOGO[0].len() as i32 * 3 + 12;
    }
    c.cv.text(title_x, r.y + 34, title, 16, th.text);
    let mut y = r.y + 52;

    for line in &body_lines {
        c.cv.text(r.x + 20, y + 14, line, FS, th.dim);
        y += 22;
    }
    if !body_lines.is_empty() {
        y += 8;
    }

    if let ModalKind::RecoveryManager(entries) = &m.kind {
        if !entries.is_empty() {
            let rows = entries.len().min(recovery_rows);
            let list = Rect::new(r.x + 16, y, width - 32, rows as i32 * 32);
            let wheel = c.take_wheel(list);
            if wheel < 0.0 || c.inp.keys.contains(&Key::Down) {
                m.choice = (m.choice + 1).min(entries.len() - 1);
            } else if wheel > 0.0 || c.inp.keys.contains(&Key::Up) {
                m.choice = m.choice.saturating_sub(1);
            }
            m.scroll = m.scroll.clamp((m.choice + 1).saturating_sub(rows), m.choice);
            for (i, entry) in entries.iter().enumerate().skip(m.scroll).take(rows) {
                let row = Rect::new(list.x, y, list.w, 32);
                if c.click(row) {
                    m.choice = i;
                    m.error = None;
                }
                let selected = i == m.choice;
                let fg = if selected { th.on_accent } else { th.text };
                let dim = if selected { th.on_accent } else { th.dim };
                if selected || c.hover(row) {
                    c.cv.fill_round(row, 5, if selected { th.accent } else { th.field });
                }
                let kind = if entry.history { "History" } else { "Unsaved" };
                let secs = entry.modified.elapsed().unwrap_or_default().as_secs();
                let age = match secs {
                    0..60 => format!("{secs}s ago"),
                    60..3600 => format!("{}m {}s ago", secs / 60, secs % 60),
                    3600..86400 => format!("{}h {}m ago", secs / 3600, secs / 60 % 60),
                    _ => format!("{}d {}h ago", secs / 86400, secs / 3600 % 24),
                };
                let label = fit_text(&c.cv, &shorten(&entry.name, 100), row.w - 198, FS);
                c.cv.text_mid(row.x + 10, row, kind, FS_SMALL, dim);
                c.cv.text_mid(row.x + 86, row, &label, FS, fg);
                c.cv.text_mid(row.right() - 10 - c.cv.measure(&age, FS_SMALL), row, &age, FS_SMALL, dim);
                y += 32;
            }
            let path = &entries[m.choice].original;
            let path = if path.is_empty() { "No original file" } else { path.as_str() };
            let detail = format!("{} of {}   ·   {}", m.choice + 1, entries.len(), shorten(path, 80));
            let detail = fit_text(&c.cv, &detail, width - 40, FS_SMALL);
            c.cv.text(r.x + 20, y + 20, &detail, FS_SMALL, th.dim);
            c.cv.text(r.x + 20, y + 42, "Open Copy creates an unsaved tab.", FS_SMALL, th.dim);
            y += 56;
        }
    }

    let mut pref_overlay = None;
    if m.kind == ModalKind::Preferences {
        y += prefs_section(c, &prefs, r, y, true, &mut pref_overlay);
    }

    if m.kind == ModalKind::About {
        let check = Rect::new(r.x + 20, y, 168, 30);
        if text_button(c, check, "Check for Updates", false) {
            c.cmds.push(Cmd::CheckForUpdates);
        }
        if download_ready {
            let open = Rect::new(check.right() + 8, y, 200, 30);
            if text_button(c, open, "Open Download Page", false) {
                c.cmds.push(Cmd::OpenRelease);
            }
        }
        y += ABOUT_BUTTONS_H;
        if let Some((line, tone)) = &update_line {
            let colour = match tone {
                UpdateTone::Neutral => th.dim,
                UpdateTone::Current => th.success,
                UpdateTone::Newer => th.danger,
            };
            c.cv.text(r.x + 20, y + 14, line, FS, colour);
            y += ABOUT_NOTE_H;
        }
    }

    if let Some(pk) = m.picker.as_mut() {
        picker_widget(c, pk, &mut m.fields[0], &mut m.fresh, Rect::new(r.x + 20, y, r.w - 40, PICK));
        y += PICK + SLIDERS_H + 16;
    }

    if m.kind == ModalKind::ChangeShortcuts {
        // The filter box sits in the title row, as in the Keyboard Shortcuts dialog.
        let focused = m.focus == 0;
        let fr = Rect::new(r.right() - 300, r.y + 16, 280, 32);
        c.cv.panel(fr, 5, th.field, if focused { th.accent } else { th.border });
        let shown = if change_query.is_empty() { "type to filter".to_string() } else { format!("{change_query}|") };
        let colour = if change_query.is_empty() { th.faint } else { th.text };
        c.cv.text_mid(fr.x + 12, fr, &shown, FS, colour);

        let body = Rect::new(r.x + 20, y, r.w - 40, CHANGE_BODY_H);
        let visible = (CHANGE_BODY_H / CHANGE_ROW_H) as usize;
        let wheel = c.take_wheel(body);
        if wheel != 0.0 {
            m.scroll = (m.scroll as i32 - wheel.signum() as i32).max(0) as usize;
        }
        let top = m.scroll.min(change_rows.len().saturating_sub(visible));
        m.scroll = top;
        if change_rows.is_empty() {
            c.cv.text(body.x + 12, body.y + 20, "No command matches", FS, th.faint);
        }
        for (k, (i, label, keys, capturing)) in change_rows.iter().skip(top).take(visible).enumerate() {
            let row = Rect::new(body.x, body.y + k as i32 * CHANGE_ROW_H, body.w, CHANGE_ROW_H - 2);
            let hov = c.hover(row);
            let lit = hov || *capturing;
            if lit {
                c.cv.fill_round(row, 4, th.accent);
            }
            let fg = if lit { th.on_accent } else { th.text };
            c.cv.text_mid(row.x + 12, row, label, FS, fg);
            let right = match (*capturing, keys.is_empty()) {
                (true, _) => "Press a key…",
                (false, true) => "None",
                (false, false) => keys.as_str(),
            };
            let kw = c.cv.measure(right, FS_SMALL);
            let dim = if lit { th.on_accent } else { th.dim };
            c.cv.text_mid(row.right() - 12 - kw, row, right, FS_SMALL, dim);
            if c.click(row) {
                c.cmds.push(Cmd::ShortcutChange(*i));
            }
        }
        y += CHANGE_BODY_H + 8;
    }

    if m.kind == ModalKind::Shortcuts {
        // The filter box sits in the title row, and what it holds narrows the list.
        let query = shortcut_query.clone();
        let focused = m.focus == 0;
        let fr = Rect::new(r.right() - 300, r.y + 16, 280, 32);
        c.cv.panel(fr, 5, th.field, if focused { th.accent } else { th.border });
        let shown = if query.is_empty() { "type to filter".to_string() } else { format!("{query}|") };
        let colour = if query.is_empty() { th.faint } else { th.text };
        c.cv.text_mid(fr.x + 12, fr, &shown, FS, colour);

        let body = Rect::new(r.x + 20, y, r.w - 40, shortcut_size.0);
        let col_w = SHORTCUT_COL_W;
        let sections = shortcut_list.clone();
        let rows: Vec<usize> = sections.iter().map(|(_, rows)| rows.len()).collect();
        let (cols, hidden) = plan_shortcut_columns(&rows, body.h);
        for (col, planned) in cols.iter().enumerate() {
            let x = body.x + col as i32 * col_w;
            let mut yy = body.y;
            for piece in planned {
                let (section, list) = &sections[piece.section];
                let title = if piece.start == 0 { section.to_string() } else { format!("{section} (continued)") };
                c.cv.text(x, yy + 18, &title, FS_SMALL, th.accent);
                c.cv.fill(Rect::new(x, yy + SHORTCUT_HEAD_H - 4, col_w - 16, 1), th.border);
                yy += SHORTCUT_HEAD_H;
                for (what, chips) in list.iter().skip(piece.start).take(piece.count) {
                    let mut cx = x + 4;
                    for chip in chips {
                        let w = c.cv.measure(chip, FS_SMALL) + 12;
                        let cr = Rect::new(cx, yy + 3, w, 16);
                        c.cv.panel(cr, 4, th.field, th.border);
                        c.cv.text_mid(cr.x + 6, cr, chip, FS_SMALL, th.text);
                        cx += w + 4;
                    }
                    let room = x + col_w - 16 - (cx + 6);
                    let text = fit_text(&c.cv, what, room, FS_SMALL + 1);
                    c.cv.text(cx + 6, yy + 16, &text, FS_SMALL + 1, th.dim);
                    yy += SHORTCUT_ROW_H;
                }
                yy += SHORTCUT_GAP_H;
            }
        }
        if hidden > 0 {
            let note = format!("{hidden} more rows: type to narrow the list");
            // In the footer, level with the buttons, so it never covers a row.
            c.cv.text_mid(body.x, Rect::new(body.x, r.bottom() - 50, body.w, 32), &note, FS_SMALL, th.dim);
        } else if sections.is_empty() {
            c.cv.text(body.x, body.y + 18, "Nothing matches that", FS, th.dim);
        }
        y += shortcut_size.0 + 8;
    }

    for (i, label) in labels.iter().enumerate() {
        c.cv.text(r.x + 20, y + 12, label, FS_SMALL, th.dim);
        let field_w = if preview { r.w - 40 - 44 } else { r.w - 40 };
        let fr = Rect::new(r.x + 20, y + 20, field_w, 34);
        let focused = m.focus == i;
        c.cv.panel(fr, 5, th.field, if focused { th.accent } else { th.border });
        let text = m.fields[i].clone();
        let old = c.cv.push_clip(fr.inset(2));
        // The x position of the caret at character `n`, and the selection drawn behind the text.
        let left = fr.x + 10;
        let at = |c: &mut Ctx, n: usize| left + c.cv.measure(&text.chars().take(n).collect::<String>(), FS);
        let (a, b) = if focused { m.selection() } else { (0, 0) };
        if a < b {
            let (x0, x1) = (at(c, a), at(c, b));
            c.cv.fill_round(Rect::new(x0, fr.y + 7, x1 - x0, fr.h - 14), 3, th.selection);
        }
        c.cv.text_mid(left, fr, &text, FS, th.text);
        if focused && a == b && (c.time * 2.0) as i64 % 2 == 0 {
            let x = at(c, m.caret_pos());
            c.cv.fill(Rect::new(x, fr.y + 8, 1, fr.h - 16), th.text);
        }
        c.cv.pop_clip(old);
        c.cursor_in(fr, CursorStyle::Ibeam, false);
        if c.click(fr) {
            m.focus = i;
            if c.inp.double {
                m.select_all();
            } else {
                let p = nearest_char(c, &text, left, c.inp.mx);
                m.place(p);
                m.dragging = true;
            }
        }
        // Dragging across the field from its press selects the text between.
        if m.dragging && focused {
            if c.inp.down[0] {
                let p = nearest_char(c, &text, left, c.inp.mx);
                m.move_caret(p, true);
            } else {
                m.dragging = false;
            }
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
    let closes_only =
        matches!(m.kind, ModalKind::Shortcuts | ModalKind::ChangeShortcuts | ModalKind::About | ModalKind::OnionSkin);
    if let Some(i) = choice {
        let cancels = i == cancel_index && buttons.len() > 1;
        if closes_only || cancels {
            app.modal = None;
        } else {
            app.modal_accept(i);
        }
    }
    // An open Preferences list is drawn last, over the buttons as well.
    if let Some(o) = &pref_overlay {
        draw_pref_list(c, o);
    }
    // Swallow clicks outside the dialog.
    c.inp.used = true;
}

#[cfg(test)]
mod tests {
    #[test]
    fn blended_thumbnail_runs_draw_the_same_pixels_as_one_pixel_at_a_time() {
        use crate::renderer::Canvas;
        let row = [
            Some([200, 10, 10, 255]),
            Some([200, 10, 10, 255]),
            None,
            Some([10, 200, 10, 128]),
            Some([10, 200, 10, 128]),
            Some([200, 10, 10, 255]),
            None,
        ];
        let mut runs = Ctx::new(Canvas::new(9, 2));
        runs.cv.clear(0x404040);
        super::blend_row(&mut runs, 1, 0, &row);
        let mut single = Canvas::new(9, 2);
        single.clear(0x404040);
        for (i, p) in row.iter().enumerate() {
            if let Some(p) = p {
                single.blend_px(1 + i as i32, 0, rgba_to_u32(*p), p[3] as u32);
            }
        }
        assert_eq!(runs.cv.buffer(), single.buffer());
    }

    #[test]
    fn a_preview_window_draws_the_source_sprite() {
        let mut src = editing_app();
        src.doc.cel_mut(0, 0).set(0, 0, [255, 0, 0, 255]);
        let mut own = App::new();
        own.preview_source = Some(0);
        let mut c = Ctx::new(Canvas::new(480, 360));
        draw_preview_window(&mut own, &src, &mut c);
        let red = c.cv.buffer().iter().any(|&p| (p >> 16) & 0xff > 200 && (p >> 8) & 0xff < 60 && p & 0xff < 60);
        assert!(red, "the source's red pixel shows in the window");
    }

    /// An app with a sprite open, so the editor's panels and tab bar are laid out.
    fn editing_app() -> App {
        let mut app = App::new();
        app.start_page = false;
        app
    }

    use super::*;

    fn rect(lay: &Layout, k: PanelKind) -> Rect {
        lay.rect_of(k).expect("panel is laid out")
    }

    fn between(lay: &Layout) -> Vec<(PanelKind, PanelKind)> {
        lay.splits
            .iter()
            .filter_map(|s| match s.kind {
                SplitKind::Between(a, b) => Some((a, b)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_folder_row_splits_into_above_inside_and_below() {
        assert_eq!(drop_side(2, 32, 1, true), (true, 1), "top quarter: above the folder, at its depth");
        assert_eq!(drop_side(16, 32, 1, true), (false, 2), "middle: inside the folder");
        assert_eq!(drop_side(28, 32, 1, true), (false, 1), "bottom quarter: below it, outside");
        assert_eq!(drop_side(2, 32, 1, false), (false, 1), "other rows always take the layer below");
    }

    #[test]
    fn overlapping_tags_stack_in_rows() {
        let tag =
            |name: &str, from, to| Tag { name: name.into(), from, to, direction: Default::default(), colour: None };
        let tags = [tag("Idle", 0, 15), tag("Down", 0, 3), tag("Up", 4, 7), tag("Right", 8, 11), tag("Left", 12, 15)];
        assert_eq!(tag_lanes(&tags), (vec![0, 1, 1, 1, 1], 2));
        assert_eq!(tag_lanes_height(&[]), 0);
        assert_eq!(tag_lanes_height(&tags[..1]), TAG_LANE + 2);
    }

    #[test]
    fn workspace_layout_text_round_trip() {
        let mut l = WorkspaceLayout {
            right_w: 400,
            frames_h: 200,
            palette_h: 90,
            frames_collapsed: true,
            ..Default::default()
        };
        l.dock_panel(PanelKind::Palette, Dock::Left, 0);
        l.dock[PanelKind::Frames.index()] = Dock::Floating(Rect::new(300, 200, 360, 180));
        assert_eq!(WorkspaceLayout::parse(&l.to_text()), Some(l));
        assert_eq!(WorkspaceLayout::parse("1,2"), None);
        assert_eq!(WorkspaceLayout::parse("a,2,3,000"), None);
        // Settings from before docking still load, with every panel on the right, except Frames, which goes under the canvas.
        let old = WorkspaceLayout::parse("300,180,0,010").unwrap();
        assert_eq!((old.right_w, old.frames_collapsed), (300, true));
        assert_eq!(old.dock[..3], [Dock::Right, Dock::Bottom, Dock::Right]);
        assert_eq!(old.dock[3], WorkspaceLayout::default().dock[3], "Preview takes its floating default");
        assert_eq!(old.order[3], PanelKind::Preview, "Preview is added to an older order");
        assert_eq!(old.order[4..], [PanelKind::Tiles, PanelKind::History], "Tiles and History are added after it");
    }

    #[test]
    fn a_palette_pick_leaves_the_tile_tool_only() {
        let mut app = editing_app();
        app.tool = Tool::Tile;
        leave_tile_tool(&mut app);
        assert_eq!(app.tool, Tool::Pencil, "a colour pick goes back to the Pencil");
        app.tool = Tool::Fill;
        leave_tile_tool(&mut app);
        assert_eq!(app.tool, Tool::Fill, "other tools are kept");
    }

    #[test]
    fn tiles_panel_is_saved_and_older_layouts_gain_it() {
        assert_eq!(PanelKind::from_letter('T'), Some(PanelKind::Tiles));
        assert_eq!(PanelKind::Tiles.name(), "Tiles");
        let mut l = WorkspaceLayout { tiles_collapsed: true, tiles_h: 300, ..Default::default() };
        l.hidden[PanelKind::Tiles.index()] = true;
        assert_eq!(WorkspaceLayout::parse(&l.to_text()), Some(l));
        // A layout from before Tiles has four docks, four order letters and four hidden flags.
        let older = WorkspaceLayout::parse("300,180,0,0100,272,R;B;R;F:72:200:210:220,LFPV,200,200,0000").unwrap();
        assert_eq!(older.dock[PanelKind::Tiles.index()], Dock::Right, "Tiles takes its default dock");
        assert_eq!(
            older.order[4..],
            [PanelKind::Tiles, PanelKind::History],
            "they are added to the end of an older order"
        );
        assert!(older.is_hidden(PanelKind::History), "History stays hidden in an older layout");
        assert!(!older.is_hidden(PanelKind::Tiles));
        assert!(!older.tiles_collapsed);
        assert_eq!(older.tiles_h, TILES_H);
        // The panel is laid out by default, docked in the right column.
        let app = editing_app();
        let lay = Layout::new(&app, 1280, 820);
        assert!(lay.rect_of(PanelKind::Tiles).is_some_and(|r| r.h >= TILES_MIN));
    }

    #[test]
    fn layout_uses_custom_sizes() {
        let mut app = editing_app();
        app.panels.layout.right_w = 400;
        app.panels.layout.bottom_h = 220;
        let lay = Layout::new(&app, 1600, 1000);
        assert_eq!((rect(&lay, PanelKind::Layers).w, rect(&lay, PanelKind::Frames).h), (400, 220));
        assert_eq!(rect(&lay, PanelKind::Layers).right(), 1600 - 8);
        assert_eq!(
            between(&lay),
            [(PanelKind::Layers, PanelKind::Palette), (PanelKind::Palette, PanelKind::Tiles)],
            "Frames is under the canvas"
        );
    }

    #[test]
    fn layout_fits_a_small_window() {
        let mut app = editing_app();
        app.panels.layout.right_w = 560;
        app.panels.layout.frames_h = FRAMES_MAX;
        let lay = Layout::new(&app, 700, 600);
        assert!(lay.view.w >= CANVAS_MIN, "the canvas keeps its minimum width");
        assert!(rect(&lay, PanelKind::Layers).h >= LAYERS_MIN);
        assert!(rect(&lay, PanelKind::Frames).h < FRAMES_MAX, "frames shrink when space runs out");
        assert!(rect(&lay, PanelKind::Palette).bottom() <= 600 - 36);
    }

    #[test]
    fn collapsed_panels_hide_their_dividers() {
        let mut app = editing_app();
        app.panels.layout.frames_collapsed = true;
        let lay = Layout::new(&app, 1280, 820);
        assert_eq!(rect(&lay, PanelKind::Frames).h, HEAD);
        // It sinks below the open panels, and no divider touches it.
        assert_eq!(between(&lay), [(PanelKind::Layers, PanelKind::Palette), (PanelKind::Palette, PanelKind::Tiles)]);
        assert!(rect(&lay, PanelKind::Frames).y > rect(&lay, PanelKind::Palette).y);
    }

    #[test]
    fn minimised_bottom_row_gives_its_space_back_to_the_canvas() {
        let mut app = editing_app();
        app.panels.layout.dock_panel(PanelKind::Frames, Dock::Bottom, 0);
        let open = Layout::new(&app, 1280, 820);
        app.panels.layout.frames_collapsed = true;
        let shut = Layout::new(&app, 1280, 820);
        assert_eq!(rect(&shut, PanelKind::Frames).h, HEAD);
        assert_eq!(rect(&shut, PanelKind::Frames).bottom(), rect(&open, PanelKind::Frames).bottom());
        assert!(shut.view.bottom() > open.view.bottom(), "the canvas grows down into the freed space");
        assert!(!shut.splits.iter().any(|s| s.kind == SplitKind::BottomRow));
    }

    #[test]
    fn docking_left_adds_a_column() {
        let mut app = editing_app();
        let before = Layout::new(&app, 1280, 820);
        app.panels.layout.dock_panel(PanelKind::Layers, Dock::Left, 0);
        let lay = Layout::new(&app, 1280, 820);
        let left = lay.left.expect("left column");
        assert_eq!(rect(&lay, PanelKind::Layers).x, left.x);
        assert!(lay.view.x > before.view.x, "the canvas moves right of the new column");
        assert!(lay.splits.iter().any(|s| s.kind == SplitKind::LeftColumn));
        // Frames stays under the canvas, so the right column keeps Palette and Tiles.
        assert_eq!(between(&lay), [(PanelKind::Palette, PanelKind::Tiles)]);
    }

    #[test]
    fn hidden_panels_are_not_laid_out_and_are_saved() {
        let mut app = editing_app();
        let before = Layout::new(&app, 1280, 820);
        assert!(before.panels.iter().any(|(k, _)| *k == PanelKind::Frames));
        app.run(Cmd::TogglePanelVisible(PanelKind::Frames));
        assert!(app.panels.layout.is_hidden(PanelKind::Frames));
        let lay = Layout::new(&app, 1280, 820);
        assert!(lay.panels.iter().all(|(k, _)| *k != PanelKind::Frames), "a hidden panel is not drawn");
        assert_eq!(
            between(&lay),
            [(PanelKind::Layers, PanelKind::Palette), (PanelKind::Palette, PanelKind::Tiles)],
            "the others close up"
        );
        assert_eq!(WorkspaceLayout::parse(&app.panels.layout.to_text()), Some(app.panels.layout));
        app.run(Cmd::TogglePanelVisible(PanelKind::Frames));
        assert!(Layout::new(&app, 1280, 820).rect_of(PanelKind::Frames).is_some(), "showing it again brings it back");
    }

    #[test]
    fn palette_sections_put_a_heading_row_before_each_named_section() {
        let plain = palette_slots(5, 4, &[]);
        assert_eq!(plain.0, vec![(0, 0), (0, 1), (0, 2), (0, 3), (1, 0), (1, 1)], "the add button comes last");
        assert!(plain.1.is_empty());
        assert_eq!(plain.2, 2);

        let secs = [
            crate::doc::PaletteSection { name: String::new(), start: 0 },
            crate::doc::PaletteSection { name: "Skin".into(), start: 2 },
        ];
        let (slots, heads, rows) = palette_slots(5, 4, &secs);
        assert_eq!(slots[..2], [(0, 0), (0, 1)], "the unnamed section has no heading");
        assert_eq!(heads, vec![(1, "Skin".to_string())]);
        assert_eq!(slots[2], (2, 0), "the named section starts on the row under its heading");
        assert_eq!(slots[5], (2, 3), "the add button follows the last swatch");
        assert_eq!(rows, 3);
    }

    #[test]
    fn palette_swatches_are_capped_at_20_pixels() {
        assert_eq!(palette_grid(false, 1000).0, SWATCH_MAX);
        assert!(palette_grid(false, 200).0 < SWATCH_MAX, "a narrow side column keeps its width-based size");
        let (s, cols) = palette_grid(false, 560);
        assert!(cols > PAL_COLS && s <= SWATCH_MAX, "a wide side column fits more swatches instead of bigger ones");
        assert_eq!(palette_grid(true, 500).0, BOTTOM_SWATCH);
    }

    #[test]
    fn bottom_row_sits_under_the_canvas_between_the_columns() {
        let mut app = editing_app();
        app.panels.layout.dock_panel(PanelKind::Layers, Dock::Bottom, 0);
        let lay = Layout::new(&app, 1280, 820);
        let band = lay.bottom.expect("a bottom row");
        let layers = rect(&lay, PanelKind::Layers);
        assert_eq!((layers.x, layers.y), (band.x, band.y), "the first bottom panel starts the row");
        assert!(lay.view.bottom() <= band.y - 8, "the canvas stops above the row");
        assert!(band.x > lay.tools.right(), "the row starts after the tool column");
        assert!(lay.right.is_some_and(|r| r.x >= band.right()), "the right column stays beside the row");
        app.panels.layout.dock_panel(PanelKind::Layers, Dock::Right, 0);
        app.panels.layout.dock[PanelKind::Frames.index()] = Dock::Floating(Rect::new(300, 200, 360, 180));
        assert!(Layout::new(&app, 1280, 820).bottom.is_none(), "with nothing docked at the bottom there is no row");
    }

    #[test]
    fn bottom_row_height_and_preview_collapse_are_saved() {
        let mut l = WorkspaceLayout::default();
        l.dock_panel(PanelKind::Frames, Dock::Bottom, 0);
        l.bottom_h = 260;
        l.preview_collapsed = true;
        l.preview_h = 320;
        assert_eq!(WorkspaceLayout::parse(&l.to_text()), Some(l));
        // Layouts saved before the bottom row have no height part, so it takes the default.
        let older = WorkspaceLayout::parse("300,180,0,0100,272,R;R;R;F:72:200:210:220,LFPV").unwrap();
        assert_eq!(older.bottom_h, BOTTOM_H);
    }

    #[test]
    fn the_shortcut_list_names_only_real_commands_and_shows_the_keys_in_use() {
        // Every placeholder must name a rebindable command, and every rebindable command must be in the list.
        let mut seen = std::collections::HashSet::new();
        for (_, _, keys) in SHORTCUTS.iter() {
            let mut rest = *keys;
            while let Some(open) = rest.find('{') {
                let close = rest[open..].find('}').map(|c| open + c).expect("a placeholder is closed");
                let id = &rest[open + 1..close];
                assert!(
                    crate::app::REBINDABLE.iter().any(|(name, _, _, _)| *name == id),
                    "{id} is not a rebindable command"
                );
                seen.insert(id.to_string());
                rest = &rest[close + 1..];
            }
        }
        // Only commands with a built-in shortcut are in the F1 list; the rest have no key to show.
        for (id, _, _, default) in crate::app::REBINDABLE {
            if default.is_some() {
                assert!(seen.contains(*id), "{id} is missing from the shortcut list");
            }
        }
        // With a shortcut changed, the list shows the new one, not the built-in one.
        let mut app = editing_app();
        app.set_shortcut("undo", crate::platform::Chord::new(crate::platform::Key::U, true, false, false)).unwrap();
        let undo = shortcut_sections(&app, "undo");
        let rows: Vec<_> = undo.iter().flat_map(|(_, rows)| rows.iter()).collect();
        assert!(rows.iter().any(|(what, chips)| *what == "Undo" && chips == &["Ctrl", "U"]), "{rows:?}");
        assert_eq!(expand_shortcuts(&app, "{nothing_like_this}"), "{nothing_like_this}");
    }

    #[test]
    fn each_key_is_its_own_row_and_the_filter_narrows_them() {
        let app = editing_app();
        let all = shortcut_sections(&app, "");
        let rows: usize = all.iter().map(|(_, r)| r.len()).sum();
        assert_eq!(rows, SHORTCUTS.len(), "no row is dropped and none is merged");
        for (_, list) in &all {
            for (_, chips) in list {
                assert!(!chips.is_empty() && chips.iter().all(|c| !c.is_empty()), "every row has keys");
            }
        }
        let zoom = shortcut_sections(&app, "zoom");
        assert!(zoom.iter().all(|(_, r)| r.iter().all(|(what, _)| what.to_lowercase().contains("zoom"))));
        assert!(!zoom.is_empty());
        assert!(shortcut_sections(&app, "zzz-no-such-thing").is_empty(), "nothing matches");
        let by_key = shortcut_sections(&app, "ctrl+k");
        assert!(
            by_key.iter().any(|(_, r)| r.iter().any(|(what, _)| *what == "Search commands")),
            "a key can be searched"
        );
    }

    #[test]
    fn a_long_list_says_how_many_rows_it_leaves_out() {
        let rows: Vec<usize> = shortcut_sections(&editing_app(), "").iter().map(|(_, r)| r.len()).collect();
        let (cols, hidden) = plan_shortcut_columns(&rows, SHORTCUT_BODY_H);
        let total: usize = rows.iter().sum();
        let shown: usize = cols.iter().flat_map(|c| c.iter()).map(|p| p.count).sum();
        assert_eq!(shown + hidden, total, "every row is either shown or counted");
        let tiny = plan_shortcut_columns(&rows, 120);
        assert!(tiny.1 > 0, "a short body leaves rows out");
        let on_screen: usize = tiny.0.iter().flat_map(|c| c.iter()).map(|p| p.count).sum();
        assert_eq!(on_screen + tiny.1, total);
    }

    #[test]
    fn the_history_panel_starts_hidden_and_its_state_is_saved() {
        let mut l = WorkspaceLayout::default();
        assert!(l.is_hidden(PanelKind::History), "a new panel does not crowd existing columns");
        l.toggle_hidden(PanelKind::History);
        l.toggle_collapsed(PanelKind::History);
        l.history_h = 300;
        let back = WorkspaceLayout::parse(&l.to_text()).unwrap();
        assert!(!back.is_hidden(PanelKind::History));
        assert!(back.collapsed(PanelKind::History));
        assert_eq!(back.history_h, 300);
        assert_eq!(PanelKind::from_letter('H'), Some(PanelKind::History));
    }

    #[test]
    fn dock_order_and_floating() {
        let mut l = WorkspaceLayout::default();
        l.dock_panel(PanelKind::Palette, Dock::Right, 0);
        assert_eq!(
            l.order,
            [
                PanelKind::Palette,
                PanelKind::Layers,
                PanelKind::Frames,
                PanelKind::Preview,
                PanelKind::Tiles,
                PanelKind::History
            ]
        );
        l.dock_panel(PanelKind::Palette, Dock::Right, 99);
        assert_eq!(
            l.order,
            [
                PanelKind::Layers,
                PanelKind::Frames,
                PanelKind::Preview,
                PanelKind::Tiles,
                PanelKind::History,
                PanelKind::Palette
            ],
            "Palette docks below the last panel in the column"
        );

        let mut app = editing_app();
        app.panels.layout.dock[PanelKind::Frames.index()] = Dock::Floating(Rect::new(5000, 300, 360, 180));
        let lay = Layout::new(&app, 1280, 820);
        let f = rect(&lay, PanelKind::Frames);
        assert!(f.x <= 1280 - 80, "a floating panel is kept inside the window");
        assert_eq!(
            between(&lay),
            [(PanelKind::Layers, PanelKind::Palette), (PanelKind::Palette, PanelKind::Tiles)],
            "the docked panels close up"
        );
        app.run(Cmd::TogglePanelFloat(PanelKind::Frames));
        assert_eq!(app.panels.layout.dock_of(PanelKind::Frames), Dock::Bottom, "Frames docks under the canvas again");
    }

    #[test]
    fn frames_only_docks_under_the_canvas_or_floats() {
        let mut app = editing_app();
        app.panels.layout.dock_panel(PanelKind::Frames, Dock::Left, 0);
        assert_eq!(app.panels.layout.dock_of(PanelKind::Frames), Dock::Bottom);
        app.panels.layout.dock_panel(PanelKind::Frames, Dock::Right, 0);
        assert_eq!(app.panels.layout.dock_of(PanelKind::Frames), Dock::Bottom);
        app.run(Cmd::TogglePanelFloat(PanelKind::Frames));
        assert!(matches!(app.panels.layout.dock_of(PanelKind::Frames), Dock::Floating(_)));
        app.panels.layout.dock_panel(PanelKind::Palette, Dock::Left, 0);
        assert_eq!(
            app.panels.layout.dock_of(PanelKind::Palette),
            Dock::Left,
            "the other panels still dock at the sides"
        );
    }

    #[test]
    fn a_submenu_belongs_only_to_the_menu_it_came_from() {
        let mut app = editing_app();
        app.recent = vec![std::path::PathBuf::from("/tmp/a.png")];
        assert!(submenu_belongs(&app, PopupKind::Menu(0), PopupKind::Recent));
        assert!(!submenu_belongs(&app, PopupKind::Menu(3), PopupKind::Recent), "Open Recent is not under Layer");
        assert!(submenu_belongs(&app, PopupKind::Menu(3), PopupKind::LayerType));
        assert!(submenu_belongs(&app, PopupKind::LayerCtx, PopupKind::LayerBlend));
    }

    #[test]
    fn command_search_ranking() {
        let app = editing_app();
        let labels =
            |q: &str| -> Vec<String> { search_commands(command_list(&app), q).into_iter().map(|e| e.label).collect() };
        assert_eq!(labels("sav")[..2], ["File › Save".to_string(), "File › Save As…".to_string()]);
        assert_eq!(labels("layer new")[0], "Layer › New Layer");
        let top = labels("lay")[0].clone();
        let name = top.rsplit(" › ").next().unwrap().to_lowercase();
        assert!(
            name.split_whitespace().any(|w| w.starts_with("lay")),
            "word starts in the name beat the menu name, but {top} came first"
        );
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
    fn command_search_finds_commands_inside_submenus() {
        let app = editing_app();
        let list = command_list(&app);
        let has = |label: &str| list.iter().any(|e| e.label == label);
        assert!(has("Sprite › Skew and Shear › Skew Horizontally…"));
        assert!(has("Select › Select Contour"));
        assert!(has("File › Export › Export Animated GIF…"));
        assert!(has("Layer › Arrange › Merge Down"));
        assert!(has("Layer › Layer Type › Reference Layer"));
        assert!(has("View › Show › Onion Skin"));
        assert!(has("Edit › Colours › Brightness…"));
        assert!(has("Layer › Align Layer › Align Layer Left"));
        assert!(has("View › Zoom › Zoom In"));
        assert!(has("Window › Layouts › Reset Layout"));
        assert!(has("Palette › Import & Export › Palette from Sprite…"));
        // A submenu's name is part of the path, so searching for it finds the commands inside.
        let found = search_commands(list, "skew");
        assert!(found.iter().any(|e| e.label == "Sprite › Skew and Shear › Skew Horizontally…"));
    }

    #[test]
    fn saved_layouts() {
        let mut app = editing_app();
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

#[cfg(test)]
mod menu_scroll_tests {
    use super::menu_window;

    #[test]
    fn a_tall_menu_shows_only_the_rows_that_fit() {
        let rows = vec![28; 100];
        // 8 margin + 10 rows of 28 = 288 fits; 11 would be 316.
        assert_eq!(menu_window(&rows, 0, 300), (10, 288));
        assert_eq!(menu_window(&rows, 90, 300), (10, 288), "the last rows show from the scroll position");
    }

    #[test]
    fn separators_take_less_room_than_rows() {
        let rows = [28, 9, 9, 28];
        assert_eq!(menu_window(&rows, 0, 100), (4, 82));
    }

    #[test]
    fn a_scroll_past_the_end_shows_nothing_without_panicking() {
        assert_eq!(menu_window(&[28, 28], 5, 300), (0, 8));
    }
}

#[cfg(test)]
mod start_page_tests {
    use super::shorten;

    #[test]
    fn long_folders_keep_their_end() {
        assert_eq!(shorten("/a/b", 10), "/a/b");
        assert_eq!(shorten("/very/long/folder/name", 8), "…er/name");
    }
}

#[cfg(test)]
mod home_layout_tests {
    use super::{menu_items, preset_swatch_width, Item, Layout, PanelKind};
    use crate::app::{App, PopupKind};

    #[test]
    fn preset_strips_are_as_wide_as_their_row_allows() {
        assert_eq!(preset_swatch_width(5, 260), 14, "few colours get wide swatches, up to 14 pixels");
        assert_eq!(preset_swatch_width(64, 240), 3);
        assert_eq!(preset_swatch_width(200, 240), 2, "many colours never shrink below 2 pixels");
    }

    #[test]
    fn the_palette_menu_leaves_the_presets_to_their_own_button() {
        let app = App::new();
        let items = menu_items(&app, PopupKind::Palette);
        assert!(items.iter().all(|i| !matches!(i, Item::Submenu { kind: PopupKind::PalettePresets, .. })));
        assert!(items.iter().any(|i| matches!(i, Item::Submenu { .. })), "the palette menu has submenus");
    }

    #[test]
    fn the_palette_can_be_dragged_taller_than_its_colours_need() {
        let mut app = App::new();
        app.start_page = false;
        app.palette = vec![[1, 2, 3, 255]; 9];
        let fit = Layout::new(&app, 1280, 820).rect_of(PanelKind::Palette).expect("palette is laid out").h;
        app.panels.layout.palette_h = 300;
        let roomy = Layout::new(&app, 1280, 820).rect_of(PanelKind::Palette).expect("palette is laid out").h;
        assert!(roomy > fit + 100, "dragged to 300 it is {roomy} tall, against {fit} when it fits its colours");
    }

    #[test]
    fn the_start_page_takes_the_space_under_the_menu_bar() {
        let mut app = App::new();
        let home = Layout::new(&app, 1280, 820);
        assert!(home.panels.is_empty(), "no panels on the start page");
        assert_eq!((home.view.x, home.view.y), (8, 56), "the page starts under the menu bar");
        app.start_page = false;
        let editing = Layout::new(&app, 1280, 820);
        assert!(!editing.panels.is_empty(), "panels come back with a sprite open");
        assert!(editing.view.y > home.view.y, "the tab bar and toolbars sit above the canvas");
    }
}

#[cfg(test)]
mod submenu_tests {
    use super::*;

    #[test]
    fn a_submenu_can_open_its_own_submenus() {
        let app = crate::app::App::new();
        let edit = PopupKind::Menu(1);
        assert!(submenu_belongs(&app, edit, PopupKind::EditShortcuts));
        assert!(submenu_belongs(&app, PopupKind::EditShortcuts, PopupKind::ShortcutProfiles));
        let change = menu_items(&app, PopupKind::EditShortcuts)
            .iter()
            .any(|it| matches!(it, Item::Act { cmd: Cmd::ChangeShortcuts, .. }));
        assert!(change, "Change a Shortcut opens its dialog rather than a long submenu");
        assert!(!submenu_belongs(&app, edit, PopupKind::ShortcutProfiles), "a menu's own submenus only");
    }
}

#[cfg(test)]
mod shortcut_dialog_tests {
    use super::*;

    #[test]
    fn the_shortcut_dialog_comes_back_after_its_question_is_answered() {
        let mut app = crate::app::App::new();
        app.modal = None;
        app.modal_behind = Some(crate::app::Modal::new(crate::app::ModalKind::ChangeShortcuts, vec![String::new()]));
        let mut ctx = Ctx::new(crate::renderer::Canvas::new(1280, 820));
        ctx.inp.mx = -1;
        ctx.inp.my = -1;
        ctx.inp.pmx = -1;
        ctx.inp.pmy = -1;
        draw(&mut app, &mut ctx);
        assert!(
            matches!(app.modal.as_ref().map(|m| &m.kind), Some(crate::app::ModalKind::ChangeShortcuts)),
            "the dialog is back on the next frame"
        );
        assert!(app.modal_behind.is_none());
    }
}

#[cfg(test)]
mod f1_list_tests {
    use super::*;

    #[test]
    fn the_shortcut_dialog_is_only_as_big_as_its_rows_need() {
        let app = crate::app::App::new();
        let screen = Rect::new(0, 0, 1920, 1080);
        let all = shortcut_sections(&app, "");
        let (h, w) = shortcut_fit(&all, screen);
        assert_eq!(w, SHORTCUT_COL_W * 4 + 40, "the full list uses four columns");
        assert_eq!(plan_shortcut_columns(&all.iter().map(|(_, r)| r.len()).collect::<Vec<_>>(), h).1, 0);
        assert!(
            plan_shortcut_columns(&all.iter().map(|(_, r)| r.len()).collect::<Vec<_>>(), h - 1).1 > 0,
            "as short as it can be"
        );
        let some = shortcut_sections(&app, "tool");
        let (h2, w2) = shortcut_fit(&some, screen);
        assert!(h2 < h && w2 <= w, "a shorter list makes a smaller dialog");
        let (h3, w3) = shortcut_fit(&shortcut_sections(&app, "no such shortcut"), screen);
        assert_eq!((h3, w3), (SHORTCUT_MIN_BODY_H, SHORTCUT_MIN_W), "nothing matching keeps it small");
        let (h4, _) = shortcut_fit(&all, Rect::new(0, 0, 800, 500));
        assert!(h4 <= 500 - SHORTCUT_CHROME_H - SHORTCUT_MARGIN * 2, "a small window cuts the list to fit");
    }

    #[test]
    fn a_long_section_continues_into_the_next_column_instead_of_hiding_rows() {
        // One section of 40 rows: the first column takes what fits, the rest goes on in another column.
        let (cols, hidden) = plan_shortcut_columns(&[40], SHORTCUT_BODY_H);
        assert_eq!(hidden, 0, "the empty columns take the rest");
        let pieces: Vec<_> = cols.iter().flat_map(|c| c.iter()).collect();
        assert!(pieces.len() > 1, "the section is split");
        assert_eq!(pieces.iter().map(|p| p.count).sum::<usize>(), 40);
        assert_eq!(pieces[0].start, 0);
        assert_eq!(pieces[1].start, pieces[0].count, "the second piece starts where the first ends");
    }

    #[test]
    fn searching_for_tool_lists_every_matching_tool_on_screen() {
        let app = crate::app::App::new();
        let rows: Vec<usize> = shortcut_sections(&app, "tool").iter().map(|(_, r)| r.len()).collect();
        let (_, hidden) = plan_shortcut_columns(&rows, SHORTCUT_BODY_H);
        assert_eq!(hidden, 0, "{rows:?}");
    }

    #[test]
    fn a_shortcut_the_user_sets_shows_in_the_list_even_for_a_command_it_does_not_name() {
        use crate::platform::{Chord, Key};
        let mut app = crate::app::App::new();
        app.set_shortcut("about", Chord::new(Key::Y, true, true, true)).unwrap();
        let rows: Vec<_> = shortcut_sections(&app, "about").into_iter().flat_map(|(_, rows)| rows).collect();
        assert!(
            rows.iter().any(|(what, chips)| *what == "About Sprixel" && chips == &["Ctrl", "Alt", "Shift", "Y"]),
            "{rows:?}"
        );
        // A command already listed by a placeholder row is not listed twice.
        let blur: Vec<_> = shortcut_sections(&app, "blur").into_iter().flat_map(|(_, rows)| rows).collect();
        assert_eq!(blur.iter().filter(|(w, _)| *w == "Blur").count(), 1, "{blur:?}");
    }
}

#[cfg(test)]
mod side_button_rows_tests {
    use super::*;

    #[test]
    fn the_side_button_rows_appear_once_a_side_button_is_used() {
        use crate::tools::ButtonAction;
        let mut app = crate::app::App::new();
        assert!(!side_buttons_shown(&app), "undecided, and no side button set: the rows stay hidden");
        let mut ctx = Ctx::new(crate::renderer::Canvas::new(1280, 820));
        ctx.inp.mx = -1;
        ctx.inp.my = -1;
        ctx.inp.pmx = -1;
        ctx.inp.pmy = -1;
        ctx.inp.pressed[3] = true;
        draw(&mut app, &mut ctx);
        assert_eq!(app.side_buttons, Some(true), "the press is remembered for next time");
        assert!(app.settings_dirty);
        // Turning them off hides the rows again, and a later press does not turn them back on.
        app.run(crate::app::Cmd::SetSideButtons(false));
        assert!(!side_buttons_shown(&app));
        ctx.inp.pressed[3] = true;
        draw(&mut app, &mut ctx);
        assert!(!side_buttons_shown(&app), "a press does not override a choice");
        // A setting already made keeps its rows, even before any press.
        let mut set = crate::app::App::new();
        set.forward_button = ButtonAction::Pan;
        assert!(side_buttons_shown(&set));
    }
}

#[cfg(test)]
mod help_menu_tests {
    use super::*;

    #[test]
    fn help_links_open_the_docs_and_the_website() {
        let app = crate::app::App::new();
        let items = menu_items(&app, PopupKind::Menu(8));
        let cmds: Vec<Cmd> =
            items.iter().filter_map(|it| if let Item::Act { cmd, .. } = it { Some(*cmd) } else { None }).collect();
        assert!(cmds.contains(&Cmd::OpenDocs), "Help has Documentation");
        assert!(cmds.contains(&Cmd::OpenWebsite), "Help has Sprixel Website");
        assert!(cmds.contains(&Cmd::OpenIssues), "Help has Report an Issue");
        assert_eq!(cmds.last(), Some(&Cmd::About), "About Sprixel is the last Help item");
        assert!(crate::app::DOCS_URL.starts_with("https://") && crate::app::WEBSITE_URL.starts_with("https://"));
        let list = command_list(&app);
        assert!(list.iter().any(|e| e.label == "Help › Documentation"));
        assert!(list.iter().any(|e| e.label == "Help › Sprixel Website"));
    }
}

#[cfg(test)]
mod update_window_tests {
    use super::*;
    use crate::update::{Outcome, Release};

    #[test]
    fn about_says_what_the_last_update_check_found() {
        let mut app = crate::app::App::new();
        assert_eq!(about_update_line(&app), None, "nothing is said before a check has run");
        let newer = Release {
            version: "0.5.0".into(),
            date: "2027-03-01".into(),
            url: "https://sprixel.org/".into(),
            latest: false,
        };
        app.updates.last = Some(Outcome::Newer(newer));
        assert_eq!(
            about_update_line(&app),
            Some(("Sprixel 0.5.0 is available, released 2027-03-01.".to_string(), UpdateTone::Newer))
        );
        app.updates.last = Some(Outcome::UpToDate);
        assert_eq!(
            about_update_line(&app),
            Some(("You have the latest version of Sprixel.".to_string(), UpdateTone::Current))
        );
    }

    #[test]
    fn the_preferences_checkbox_turns_the_launch_check_off_and_marks_settings_dirty() {
        let mut app = crate::app::App::new();
        assert!(app.check_updates, "on by default");
        app.run(crate::app::Cmd::SetCheckUpdates(false));
        assert!(!app.check_updates);
        assert!(app.settings_dirty, "the choice is saved with the other settings");
    }
}

#[cfg(test)]
mod pen_barrel_row_tests {
    use crate::tools::ButtonAction;

    #[test]
    fn the_pen_barrel_row_sets_the_barrel_action_and_saves_it() {
        let mut app = crate::app::App::new();
        assert_eq!(app.pen_barrel, None, "the tip paints as usual until a choice is made");
        app.run(crate::app::Cmd::SetPenBarrel(ButtonAction::Pick));
        assert_eq!(app.pen_barrel, Some(ButtonAction::Pick));
        assert_eq!(app.pen_barrel2, None, "the second button has its own mapping");
        app.run(crate::app::Cmd::SetPenBarrel2(ButtonAction::Erase));
        assert_eq!(app.pen_barrel2, Some(ButtonAction::Erase));
        assert_eq!(app.pen_barrel, Some(ButtonAction::Pick), "setting the second button leaves the first alone");
        assert!(app.settings_dirty, "the choice is saved with the other settings");
    }
}

#[cfg(test)]
mod file_selector_tests {
    use super::*;
    use crate::app::{DialogFor, Modal, ModalKind};
    use crate::platform::{FileDialog, FileSelector};

    #[test]
    fn the_wheel_scrolls_the_file_list_and_the_list_stays_scrolled() {
        let dir = std::env::temp_dir().join(format!("sprixel-wheel-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..30 {
            std::fs::write(dir.join(format!("f{i:02}.txt")), b"x").unwrap();
        }
        let mut sel = FileSelector::new("Open", &[("Text", &["txt"])], None, false);
        sel.go_to(dir.clone());
        let mut app = crate::app::App::new();
        app.file_dialog = Some((DialogFor::Open, FileDialog::Sprixel(Box::new(sel))));
        app.modal = Some(Modal::new(ModalKind::FileSelector, vec![]));

        let mut ctx = Ctx::new(crate::renderer::Canvas::new(1280, 820));
        // Over the list, which the dialog draws at (342, 160) to (938, 420) in a 1280 × 820 window.
        ctx.inp.mx = 640;
        ctx.inp.my = 300;
        ctx.inp.wheel = -1.0;
        draw(&mut app, &mut ctx);
        let first = |app: &App| match &app.file_dialog {
            Some((_, FileDialog::Sprixel(sel))) => sel.first,
            _ => usize::MAX,
        };
        assert_eq!(first(&app), 3, "one notch of the wheel scrolls three rows");
        // The next frames bring no wheel, and the list stays where it was scrolled.
        ctx.inp.wheel = 0.0;
        draw(&mut app, &mut ctx);
        draw(&mut app, &mut ctx);
        assert_eq!(first(&app), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_click_highlights_a_folder_and_a_double_click_opens_it() {
        let dir = std::env::temp_dir().join(format!("sprixel-dblclick-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("inner")).unwrap();
        let mut sel = FileSelector::new("Open", &[], None, false);
        sel.go_to(dir.clone());
        let mut app = crate::app::App::new();
        app.file_dialog = Some((DialogFor::Open, FileDialog::Sprixel(Box::new(sel))));
        app.modal = Some(Modal::new(ModalKind::FileSelector, vec![]));
        let mut ctx = Ctx::new(crate::renderer::Canvas::new(1280, 820));
        // The first row of the list, where the folder "inner" is.
        ctx.inp.mx = 640;
        ctx.inp.my = 176;
        let dir_now = |app: &App| match &app.file_dialog {
            Some((_, FileDialog::Sprixel(sel))) => sel.dir.clone(),
            _ => std::path::PathBuf::new(),
        };

        ctx.inp.pressed[0] = true;
        ctx.inp.down[0] = true;
        draw(&mut app, &mut ctx);
        assert_eq!(dir_now(&app), dir, "one click only highlights the folder");

        // A new frame's input: nothing used yet, and the press is a double-click.
        ctx.inp.used = false;
        ctx.inp.pressed[0] = true;
        ctx.inp.double = true;
        draw(&mut app, &mut ctx);
        assert_eq!(dir_now(&app), dir.join("inner"), "a double-click opens the folder");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
