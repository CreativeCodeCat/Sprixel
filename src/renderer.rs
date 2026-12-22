//! Software renderer: a clipped 0xRRGGBB framebuffer with rectangles,
//! rounded panels, alpha blending, the built-in 5×7 pixel font and icon masks.

use crate::core::{mix, Rect, Rgba};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// The sprite as its parts, so that the GPU can build its picture from them. The software path builds the same
/// colours from these on the CPU, only when a software draw needs them. See `canvas::shade`.
pub struct SpriteLayers {
    /// The document's size.
    pub w: usize,
    pub h: usize,
    /// The visible layers, bottom first, blended onto clear pixels to make the composite.
    pub layers: Vec<crate::doc::BlendedLayer>,
    /// The checker's cell size and its two colours. None draws plain white.
    pub checker: Option<(i32, u32, u32)>,
    pub background: Option<Rgba>,
    /// Onion skin ghosts with their strengths (0 to 100), drawn in front of the composite when `ghosts_in_front`,
    /// and behind it otherwise.
    pub ghosts: Vec<(Arc<crate::doc::Image>, u32)>,
    pub ghosts_in_front: bool,
}

/// A rectangle of opaque 0xRRGGBB colours that is drawn as one step. See `Canvas::picture`.
///
/// The colours are either given (`from_pixels`), or worked out on the CPU only when a software draw needs them
/// (`lazy`). A GPU draw samples `scene`, the sprite's parts, instead. The drawn part starts at `origin` within a
/// source of `source` pixels.
pub struct Picture {
    /// The drawn part's size, in pixels.
    pub w: usize,
    pub h: usize,
    pub origin: (usize, usize),
    pub source: (usize, usize),
    pub scene: Option<Rc<SpriteLayers>>,
    pixels: OnceCell<Vec<u32>>,
    cpu: Option<Box<dyn Fn() -> Vec<u32>>>,
}

impl Picture {
    /// A picture of the given colours, `w` across.
    #[cfg(test)]
    pub fn from_pixels(w: usize, h: usize, pixels: Vec<u32>) -> Self {
        Self { w, h, origin: (0, 0), source: (w, h), scene: None, pixels: OnceCell::from(pixels), cpu: None }
    }

    /// The sprite's part at `origin` with size `w` by `h`, from `scene`. `cpu` gives the same colours on the CPU,
    /// and is called at most once, and only if they are needed.
    pub fn lazy(
        w: usize,
        h: usize,
        origin: (usize, usize),
        scene: Rc<SpriteLayers>,
        cpu: impl Fn() -> Vec<u32> + 'static,
    ) -> Self {
        Self {
            w,
            h,
            origin,
            source: (scene.w, scene.h),
            scene: Some(scene),
            pixels: OnceCell::new(),
            cpu: Some(Box::new(cpu)),
        }
    }

    /// The colours of the drawn part, row by row.
    pub fn pixels(&self) -> &[u32] {
        self.pixels.get_or_init(|| self.cpu.as_ref().map(|cpu| cpu()).unwrap_or_default())
    }
}

/// The narrowest icon atlas, in texels.
pub const ATLAS_MIN_WIDTH: u32 = 512;

// --------------------------------------------------------------- display list

/// One primitive drawing step. A frame's steps are recorded in order, then replayed onto the framebuffer by the
/// software path or drawn by the GPU. Rectangles are clipped when they are recorded.
pub enum Op {
    /// The whole framebuffer, ignoring the clip.
    Clear(u32),
    Fill {
        r: Rect,
        color: u32,
    },
    Blend {
        r: Rect,
        color: u32,
        a: u32,
    },
    BlendPx {
        x: i32,
        y: i32,
        color: u32,
        a: u32,
    },
    /// Each picture pixel as a `bw` by `bh` block; the picture's top-left block is at (x, y). Clipped like the rest.
    Picture {
        picture: Rc<Picture>,
        x: i32,
        y: i32,
        bw: i32,
        bh: i32,
        clip: Rect,
    },
    /// The icon's alpha mask at `size` by `size` pixels, drawn at (x, y) inside `clip`. The mask is looked up in
    /// the atlas when the list is drawn, so the atlas can be packed again while a frame is being recorded.
    Icon {
        icon: crate::icons::Icon,
        size: u16,
        x: i32,
        y: i32,
        color: u32,
        clip: Rect,
    },
}

/// Draws `ops` onto `buf`, a framebuffer `w` pixels wide, in order. Icon masks come from `atlas`.
fn replay(buf: &mut [u32], w: i32, ops: &[Op], atlas: &IconAtlas) {
    for op in ops {
        match op {
            Op::Clear(color) => buf.fill(*color),
            Op::Fill { r, color } => {
                for y in r.y..r.bottom() {
                    let row = (y * w) as usize;
                    buf[row + r.x as usize..row + r.right() as usize].fill(*color);
                }
            }
            Op::Blend { r, color, a } => {
                for y in r.y..r.bottom() {
                    let row = (y * w) as usize;
                    for p in &mut buf[row + r.x as usize..row + r.right() as usize] {
                        *p = mix(*p, *color, *a);
                    }
                }
            }
            Op::BlendPx { x, y, color, a } => {
                let i = (y * w + x) as usize;
                buf[i] = mix(buf[i], *color, *a);
            }
            Op::Picture { picture, x, y, bw, bh, clip } => {
                let pixels = picture.pixels();
                let x0 = clip.x.max(*x);
                let y0 = clip.y.max(*y);
                let x1 = clip.right().min(x + bw * picture.w as i32);
                let y1 = clip.bottom().min(y + bh * picture.h as i32);
                for py in y0..y1 {
                    let j = ((py - y) / bh) as usize;
                    for px in x0..x1 {
                        let i = ((px - x) / bw) as usize;
                        buf[(py * w + px) as usize] = pixels[j * picture.w + i];
                    }
                }
            }
            Op::Icon { icon, size, x, y, color, clip } => {
                let Some(p) = atlas.place(*icon, *size) else { continue };
                let (texels, stride) = (atlas.alpha(), atlas.width() as i32);
                for yy in 0..*size as i32 {
                    for xx in 0..*size as i32 {
                        let a = texels[((p.y as i32 + yy) * stride + p.x as i32 + xx) as usize] as u32;
                        let (px, py) = (x + xx, y + yy);
                        if a > 0 && clip.contains(px, py) {
                            let i = (py * w + px) as usize;
                            buf[i] = mix(buf[i], *color, a);
                        }
                    }
                }
            }
        }
    }
}

// --------------------------------------------------------------- canvas

/// Framebuffer plus drawing state. Coordinates passed to the ordinary methods
/// are logical UI units, multiplied by `scale` to get physical pixels; the
/// `_p` methods take physical pixels (used for the sprite canvas, which must
/// map sprite pixels to whole screen pixels at any UI scale).
pub struct Canvas {
    /// Physical size in pixels.
    pub w: i32,
    pub h: i32,
    buf: Vec<u32>,
    /// Physical clip rectangle.
    clip: Rect,
    /// Primitives drawn since the framebuffer was last brought up to date, in drawing order.
    ops: Vec<Op>,
    /// How many of `ops` are already on `buf`.
    applied: usize,
    atlas: IconAtlas,
    /// The icon sizes in `atlas`, so that it can be packed again when a new size is needed.
    atlas_sizes: Vec<u16>,
    /// UI scale factor (1.0 = 100%).
    pub scale: f32,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w: w as i32,
            h: h as i32,
            buf: vec![0; w * h],
            clip: Rect::new(0, 0, w as i32, h as i32),
            ops: Vec::new(),
            applied: 0,
            atlas: IconAtlas::build(&[], &[], ATLAS_MIN_WIDTH),
            atlas_sizes: Vec::new(),
            scale: 1.0,
        }
    }

    /// The framebuffer, with every primitive of the frame applied to it.
    pub fn buffer(&mut self) -> &[u32] {
        replay(&mut self.buf, self.w, &self.ops[self.applied..], &self.atlas);
        self.applied = self.ops.len();
        &self.buf
    }

    /// The frame's primitives in drawing order, for the GPU.
    pub fn ops(&self) -> &[Op] {
        &self.ops
    }

    /// The icon masks the primitives refer to.
    pub fn atlas(&self) -> &IconAtlas {
        &self.atlas
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        if self.w == w as i32 && self.h == h as i32 {
            return;
        }
        self.applied = 0;
        self.w = w as i32;
        self.h = h as i32;
        self.buf = vec![0; w * h];
        self.clip = Rect::new(0, 0, self.w, self.h);
    }

    /// The window in logical units.
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, (self.w as f32 / self.scale) as i32, (self.h as f32 / self.scale) as i32)
    }

    /// Logical length to physical pixels.
    pub fn sv(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }

    /// Logical rectangle to physical pixels (edges rounded, so neighbouring
    /// rectangles stay adjacent).
    pub fn sr(&self, r: Rect) -> Rect {
        if self.scale == 1.0 {
            return r;
        }
        let (x0, y0) = (self.sv(r.x), self.sv(r.y));
        Rect::new(x0, y0, self.sv(r.right()) - x0, self.sv(r.bottom()) - y0)
    }

    /// Physical width of a 1-unit line.
    fn line_w(&self) -> i32 {
        (self.scale.round() as i32).max(1)
    }

    fn font_px(&self, size: u16) -> u16 {
        ((size as f32 * self.scale).round() as u16).max(1)
    }

    /// Restricts drawing to `r` (intersected with the current clip); returns the old clip.
    pub fn push_clip(&mut self, r: Rect) -> Rect {
        let p = self.sr(r);
        self.push_clip_p(p)
    }
    pub fn push_clip_p(&mut self, r: Rect) -> Rect {
        let old = self.clip;
        self.clip = r.intersect(&old);
        old
    }
    pub fn pop_clip(&mut self, old: Rect) {
        self.clip = old;
    }

    /// Starts a frame. The clear overwrites everything drawn before it, so those primitives are dropped.
    pub fn clear(&mut self, color: u32) {
        self.ops.clear();
        self.applied = 0;
        self.ops.push(Op::Clear(color));
    }

    pub fn fill(&mut self, r: Rect, color: u32) {
        let p = self.sr(r);
        self.fill_p(p, color);
    }

    pub fn fill_p(&mut self, r: Rect, color: u32) {
        let r = r.intersect(&self.clip);
        if !r.is_empty() {
            self.ops.push(Op::Fill { r, color });
        }
    }

    /// Draws `picture` with each of its pixels as a `bw` by `bh` block, the top-left block at (x, y). Pictures
    /// are opaque and replace what is below them. Use this rather than one `fill_p` per block: the GPU draws the
    /// whole picture as one step.
    pub fn picture(&mut self, picture: Rc<Picture>, x: i32, y: i32, bw: i32, bh: i32) {
        if picture.w > 0 && picture.h > 0 && bw > 0 && bh > 0 {
            self.ops.push(Op::Picture { picture, x, y, bw, bh, clip: self.clip });
        }
    }

    pub fn blend_fill(&mut self, r: Rect, color: u32, a: u32) {
        let p = self.sr(r);
        self.blend_fill_p(p, color, a);
    }

    pub fn blend_fill_p(&mut self, r: Rect, color: u32, a: u32) {
        let r = r.intersect(&self.clip);
        if !r.is_empty() && a != 0 {
            self.ops.push(Op::Blend { r, color, a });
        }
    }

    /// Blends one physical pixel.
    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, color: u32, a: u32) {
        if self.clip.contains(x, y) {
            self.ops.push(Op::BlendPx { x, y, color, a });
        }
    }

    pub fn stroke(&mut self, r: Rect, color: u32) {
        let (p, t) = (self.sr(r), self.line_w());
        self.stroke_p(p, color, t);
    }

    /// Outline `t` physical pixels thick, inside `r`.
    pub fn stroke_p(&mut self, r: Rect, color: u32, t: i32) {
        self.fill_p(Rect::new(r.x, r.y, r.w, t), color);
        self.fill_p(Rect::new(r.x, r.bottom() - t, r.w, t), color);
        self.fill_p(Rect::new(r.x, r.y, t, r.h), color);
        self.fill_p(Rect::new(r.right() - t, r.y, t, r.h), color);
    }

    /// Anti-aliased rounded rectangle fill.
    pub fn fill_round(&mut self, r: Rect, rad: i32, color: u32) {
        let (p, rad) = (self.sr(r), self.sv(rad));
        self.fill_round_p(p, rad, color);
    }

    fn fill_round_p(&mut self, r: Rect, rad: i32, color: u32) {
        let rad = rad.min(r.w / 2).min(r.h / 2).max(0);
        if rad == 0 {
            self.fill_p(r, color);
            return;
        }
        self.fill_p(Rect::new(r.x, r.y + rad, r.w, r.h - 2 * rad), color);
        let rf = rad as f32;
        for i in 0..rad {
            let top = r.y + i;
            let bot = r.bottom() - 1 - i;
            self.fill_p(Rect::new(r.x + rad, top, r.w - 2 * rad, 1), color);
            self.fill_p(Rect::new(r.x + rad, bot, r.w - 2 * rad, 1), color);
            for j in 0..rad {
                let dx = rf - (j as f32 + 0.5);
                let dy = rf - (i as f32 + 0.5);
                let cov = (rf - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
                let a = (cov * 255.0) as u32;
                let l = r.x + j;
                let rr = r.right() - 1 - j;
                self.blend_px(l, top, color, a);
                self.blend_px(rr, top, color, a);
                self.blend_px(l, bot, color, a);
                self.blend_px(rr, bot, color, a);
            }
        }
    }

    /// Rounded panel with a one-unit border.
    pub fn panel(&mut self, r: Rect, rad: i32, fill: u32, border: u32) {
        let (p, rad, t) = (self.sr(r), self.sv(rad), self.line_w());
        self.fill_round_p(p, rad, border);
        self.fill_round_p(p.inset(t), (rad - t).max(0), fill);
    }

    // ---- text

    /// Every text size is drawn in the same pixel font as the menu bar. The
    /// size only picks the pixel scale: 2× for headings, 1× for everything else.
    fn text_scale(size: u16) -> i32 {
        if size >= 15 {
            2
        } else {
            1
        }
    }

    /// Height of a line of capitals in the pixel font, in logical units.
    fn cap_height(scale: i32) -> i32 {
        7 * scale
    }

    /// Draws `s` with its baseline at `baseline`; returns the advance width.
    pub fn text(&mut self, x: i32, baseline: i32, s: &str, size: u16, color: u32) -> i32 {
        let scale = Self::text_scale(size);
        self.pixel_text(x, baseline - Self::cap_height(scale), s, scale, color)
    }

    /// Logical width of `s` at a text size.
    pub fn measure(&self, s: &str, size: u16) -> i32 {
        self.pixel_text_width(s, Self::text_scale(size))
    }

    /// Baseline that centres a line of text of this size vertically in `r`.
    pub fn mid_baseline(r: Rect, size: u16) -> i32 {
        r.y + (r.h + Self::cap_height(Self::text_scale(size))) / 2
    }

    pub fn text_mid(&mut self, x: i32, r: Rect, s: &str, size: u16, color: u32) -> i32 {
        self.text(x, Self::mid_baseline(r, size), s, size, color)
    }

    pub fn text_center(&mut self, r: Rect, s: &str, size: u16, color: u32) {
        let w = self.measure(s, size);
        self.text(r.x + (r.w - w) / 2, Self::mid_baseline(r, size), s, size, color);
    }

    /// Physical size of one pixel-font pixel: whole screen pixels only, so
    /// the font stays even at fractional UI scales.
    fn pixel_unit(&self, scale: i32) -> i32 {
        ((scale as f32 * self.scale).round() as i32).max(1)
    }

    /// Text in the built-in 5×7 pixel font with its top at `y`, each font
    /// pixel about `scale` units; returns the logical width drawn.
    pub fn pixel_text(&mut self, x: i32, y: i32, s: &str, scale: i32, color: u32) -> i32 {
        let u = self.pixel_unit(scale);
        let (x0, y0) = (self.sv(x), self.sv(y));
        let mut cx = x0;
        for ch in s.chars() {
            for (row, bits) in bitmap_glyph(ch).iter().enumerate() {
                for col in 0..5 {
                    if bits & (1 << (4 - col)) != 0 {
                        self.fill_p(Rect::new(cx + col * u, y0 + row as i32 * u, u, u), color);
                    }
                }
            }
            cx += 6 * u;
        }
        self.pixel_text_width(s, scale)
    }

    /// Logical width of `pixel_text`.
    pub fn pixel_text_width(&self, s: &str, scale: i32) -> i32 {
        let u = self.pixel_unit(scale);
        let physical = (s.chars().count() as i32 * 6 - 1).max(0) * u;
        (physical as f32 / self.scale).round() as i32
    }

    // ---- icons

    pub fn icon(&mut self, icon: crate::icons::Icon, x: i32, y: i32, size: u16, color: u32) {
        let (px, py, ps) = (self.sv(x), self.sv(y), self.font_px(size));
        if self.atlas.place(icon, ps).is_none() {
            self.atlas_sizes.push(ps);
            let widest = self.atlas_sizes.iter().copied().max().unwrap_or(0) as u32;
            let width = widest.next_power_of_two().max(ATLAS_MIN_WIDTH);
            self.atlas = IconAtlas::build(crate::icons::ALL, &self.atlas_sizes, width);
        }
        self.ops.push(Op::Icon { icon, size: ps, x: px, y: py, color, clip: self.clip });
    }

    pub fn icon_center(&mut self, icon: crate::icons::Icon, r: Rect, size: u16, color: u32) {
        let s = size as i32;
        self.icon(icon, r.x + (r.w - s) / 2, r.y + (r.h - s) / 2, size, color);
    }
}

/// The built-in 5×7 pixel font, capitals only. The interface labels use it.
/// The text tool draws with `text_glyph`, which also has lowercase letters.
pub(crate) fn bitmap_glyph(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 18, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        ':' => [0, 4, 4, 0, 4, 4, 0],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ',' => [0, 0, 0, 0, 12, 4, 8],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '/' => [1, 2, 2, 4, 8, 8, 16],
        '%' => [24, 25, 2, 4, 8, 19, 3],
        '#' => [10, 31, 10, 10, 31, 10, 0],
        '(' => [2, 4, 8, 8, 8, 4, 2],
        ')' => [8, 4, 2, 2, 2, 4, 8],
        '×' => [0, 17, 10, 4, 10, 17, 0],
        '…' => [0, 0, 0, 0, 0, 0, 21],
        '!' => [4, 4, 4, 4, 4, 0, 4],
        '$' => [4, 15, 20, 14, 5, 30, 4],
        '&' => [12, 18, 20, 8, 21, 18, 13],
        '\'' => [4, 4, 8, 0, 0, 0, 0],
        '*' => [0, 4, 21, 14, 21, 4, 0],
        ';' => [0, 12, 12, 0, 12, 4, 8],
        '<' => [2, 4, 8, 16, 8, 4, 2],
        '=' => [0, 0, 31, 0, 31, 0, 0],
        '>' => [8, 4, 2, 1, 2, 4, 8],
        '?' => [14, 17, 1, 2, 4, 0, 4],
        '@' => [14, 17, 23, 21, 23, 16, 14],
        '[' => [14, 8, 8, 8, 8, 8, 14],
        '\\' => [16, 8, 8, 4, 2, 2, 1],
        ']' => [14, 2, 2, 2, 2, 2, 14],
        '^' => [4, 10, 17, 0, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        '`' => [8, 4, 0, 0, 0, 0, 0],
        '{' => [6, 8, 8, 16, 8, 8, 6],
        '|' => [4, 4, 4, 4, 4, 4, 4],
        '}' => [12, 2, 2, 1, 2, 2, 12],
        '~' => [0, 0, 8, 21, 2, 0, 0],
        '"' | '“' | '”' => [10, 10, 0, 0, 0, 0, 0],
        '–' | '—' | '−' => [0, 0, 0, 31, 0, 0, 0],
        '°' => [6, 9, 9, 6, 0, 0, 0],
        '·' => [0, 0, 0, 4, 0, 0, 0],
        '•' => [0, 0, 12, 12, 0, 0, 0],
        '●' => [0, 14, 31, 31, 31, 14, 0],
        '›' => [0, 8, 4, 2, 4, 8, 0],
        // Down then right, with the arrowhead on the right: marks a branch.
        '↳' => [16, 16, 18, 31, 2, 0, 0],
        ' ' => [0; 7],
        _ => [31, 17, 5, 4, 4, 0, 4],
    }
}

/// The pixel-font glyph for the text tool: lowercase letters have their own shapes, and anything
/// else is the capital glyph from `bitmap_glyph`.
pub(crate) fn text_glyph(ch: char) -> [u8; 7] {
    match ch {
        'a' => [0, 0, 14, 1, 15, 17, 15],
        'b' => [16, 16, 22, 25, 17, 17, 30],
        'c' => [0, 0, 14, 17, 16, 17, 14],
        'd' => [1, 1, 13, 19, 17, 17, 15],
        'e' => [0, 0, 14, 17, 31, 16, 14],
        'f' => [6, 9, 8, 28, 8, 8, 8],
        'g' => [0, 0, 15, 17, 15, 1, 14],
        'h' => [16, 16, 22, 25, 17, 17, 17],
        'i' => [4, 0, 12, 4, 4, 4, 14],
        'j' => [2, 0, 6, 2, 2, 18, 12],
        'k' => [16, 16, 18, 20, 24, 20, 18],
        'l' => [12, 4, 4, 4, 4, 4, 14],
        'm' => [0, 0, 26, 21, 21, 21, 21],
        'n' => [0, 0, 22, 25, 17, 17, 17],
        'o' => [0, 0, 14, 17, 17, 17, 14],
        'p' => [0, 0, 30, 17, 30, 16, 16],
        'q' => [0, 0, 15, 17, 15, 1, 1],
        'r' => [0, 0, 22, 25, 16, 16, 16],
        's' => [0, 0, 15, 16, 14, 1, 30],
        't' => [8, 8, 28, 8, 8, 9, 6],
        'u' => [0, 0, 17, 17, 17, 19, 13],
        'v' => [0, 0, 17, 17, 17, 10, 4],
        'w' => [0, 0, 17, 17, 21, 21, 10],
        'x' => [0, 0, 17, 10, 4, 10, 17],
        'y' => [0, 0, 17, 17, 15, 1, 14],
        'z' => [0, 0, 31, 2, 4, 8, 31],
        _ => bitmap_glyph(ch),
    }
}

// --------------------------------------------------------------- icon atlas

/// Where one icon mask sits in an `IconAtlas`, in texels. The mask is `size` by `size` texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasRect {
    pub x: u32,
    pub y: u32,
    pub size: u32,
}

/// The alpha masks of icons at several sizes, packed into one texture, so the GPU can draw every icon from a single
/// texture. Masks are packed in shelves, tallest first. A mask wider than the texture is left out; `place` then
/// returns None for it, and the caller draws it on the CPU instead.
pub struct IconAtlas {
    width: u32,
    height: u32,
    alpha: Vec<u8>,
    places: HashMap<(u8, u16), AtlasRect>,
    /// Differs for every atlas built, so the GPU knows when to upload again.
    version: u64,
}

static NEXT_ATLAS_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl IconAtlas {
    /// Packs every icon in `icons` at every size in `sizes`, `width` texels across.
    pub fn build(icons: &[crate::icons::Icon], sizes: &[u16], width: u32) -> Self {
        let mut jobs: Vec<(crate::icons::Icon, u16)> =
            icons.iter().flat_map(|&icon| sizes.iter().map(move |&size| (icon, size))).collect();
        jobs.sort_by_key(|&(_, size)| std::cmp::Reverse(size));

        let mut places = HashMap::new();
        let (mut x, mut y, mut shelf) = (0u32, 0u32, 0u32);
        for &(icon, size) in &jobs {
            let s = size as u32;
            if s == 0 || s > width {
                continue;
            }
            if x + s > width {
                x = 0;
                y += shelf;
                shelf = 0;
            }
            places.insert((icon as u8, size), AtlasRect { x, y, size: s });
            x += s;
            shelf = shelf.max(s);
        }
        let height = (y + shelf).max(1);

        let mut alpha = vec![0u8; (width * height) as usize];
        for &(icon, size) in &jobs {
            let Some(r) = places.get(&(icon as u8, size)) else { continue };
            let mask = crate::icons::render(icon, size as usize);
            for row in 0..r.size as usize {
                let dst = (r.y as usize + row) * width as usize + r.x as usize;
                let src = row * r.size as usize;
                alpha[dst..dst + r.size as usize].copy_from_slice(&mask[src..src + r.size as usize]);
            }
        }
        let version = NEXT_ATLAS_VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self { width, height, alpha, places, version }
    }

    /// Identifies this atlas's contents; a different atlas has a different version.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Texels across the texture.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Texels down the texture.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The alpha of every texel, row by row.
    pub fn alpha(&self) -> &[u8] {
        &self.alpha
    }

    /// Where `icon` at `size` px is in the texture, or None if it was not packed.
    pub fn place(&self, icon: crate::icons::Icon, size: u16) -> Option<AtlasRect> {
        self.places.get(&(icon as u8, size)).copied()
    }
}

#[cfg(test)]
mod atlas_tests {
    use super::*;
    use crate::icons::{self, Icon};

    const SIZES: [u16; 4] = [8, 12, 16, 24];

    #[test]
    fn every_icon_at_every_size_is_packed_inside_the_texture_without_overlap() {
        let atlas = IconAtlas::build(icons::ALL, &SIZES, 128);
        let mut rects = Vec::new();
        for &icon in icons::ALL {
            for &size in &SIZES {
                let r = atlas.place(icon, size).expect("fits the texture");
                assert_eq!(r.size, size as u32);
                assert!(r.x + r.size <= atlas.width() && r.y + r.size <= atlas.height());
                rects.push(r);
            }
        }
        for (i, a) in rects.iter().enumerate() {
            for b in &rects[i + 1..] {
                let apart = a.x + a.size <= b.x || b.x + b.size <= a.x || a.y + a.size <= b.y || b.y + b.size <= a.y;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
        assert_eq!(atlas.alpha().len(), (atlas.width() * atlas.height()) as usize);
    }

    #[test]
    fn a_packed_mask_is_the_icon_drawn_at_that_size() {
        let atlas = IconAtlas::build(icons::ALL, &SIZES, 128);
        for icon in [Icon::Lasso, Icon::MagicWand, Icon::Pencil] {
            for &size in &SIZES {
                let r = atlas.place(icon, size).unwrap();
                let mask = icons::render(icon, size as usize);
                for row in 0..size as usize {
                    let start = (r.y as usize + row) * atlas.width() as usize + r.x as usize;
                    let texels = &atlas.alpha()[start..start + size as usize];
                    assert_eq!(texels, &mask[row * size as usize..(row + 1) * size as usize], "{icon:?} at {size}");
                }
            }
        }
    }

    #[test]
    fn a_mask_wider_than_the_texture_is_not_packed() {
        let atlas = IconAtlas::build(&[Icon::Lasso], &[16, 4], 8);
        assert_eq!(atlas.place(Icon::Lasso, 16), None, "the caller draws it on the CPU instead");
        assert!(atlas.place(Icon::Lasso, 4).is_some());
    }
}

#[cfg(test)]
mod display_list_tests {
    use super::*;
    use crate::icons::Icon;

    #[test]
    fn a_clear_starts_the_frame_and_drops_what_came_before() {
        let mut cv = Canvas::new(8, 8);
        cv.clear(1);
        cv.fill(Rect::new(0, 0, 4, 4), 2);
        cv.clear(3);
        assert_eq!(cv.ops().len(), 1, "only the new clear is left");
        assert!(cv.buffer().iter().all(|&p| p == 3));
    }

    #[test]
    fn a_picture_draws_the_same_pixels_as_one_fill_per_block() {
        let pixels = vec![0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff];
        let mut blocks = Canvas::new(40, 24);
        blocks.clear(0x101010);
        let old = blocks.push_clip(Rect::new(6, 0, 30, 24));
        for j in 0..2 {
            for i in 0..3 {
                blocks.fill_p(Rect::new(4 + i * 5, 3 + j * 4, 5, 4), pixels[(j * 3 + i) as usize]);
            }
        }
        blocks.pop_clip(old);
        let expected = blocks.buffer().to_vec();

        let mut picture = Canvas::new(40, 24);
        picture.clear(0x101010);
        let old = picture.push_clip(Rect::new(6, 0, 30, 24));
        picture.picture(Rc::new(Picture::from_pixels(3, 2, pixels)), 4, 3, 5, 4);
        picture.pop_clip(old);
        assert_eq!(picture.buffer(), expected.as_slice());
    }

    #[test]
    fn asking_for_the_buffer_twice_does_not_draw_twice() {
        let mut cv = Canvas::new(8, 8);
        cv.clear(0);
        cv.blend_fill(Rect::new(0, 0, 8, 8), 0xffffff, 128);
        let once = cv.buffer().to_vec();
        let twice = cv.buffer().to_vec();
        assert_eq!(once, twice);
        assert_eq!(once[0], mix(0, 0xffffff, 128));
    }

    #[test]
    fn packing_the_atlas_again_for_a_bigger_icon_keeps_the_smaller_ones() {
        let mut alone = Canvas::new(64, 64);
        alone.clear(0);
        alone.icon(Icon::Lasso, 0, 0, 8, 0xffffff);
        let expected = alone.buffer().to_vec();

        // The bigger icon is drawn first, so the small one is packed into an atlas that was rebuilt for it.
        let mut mixed = Canvas::new(64, 64);
        mixed.clear(0);
        mixed.icon(Icon::Lasso, 40, 0, 32, 0xffffff);
        mixed.icon(Icon::Lasso, 0, 0, 8, 0xffffff);
        let got = mixed.buffer();
        for y in 0..8 {
            for x in 0..8 {
                assert_eq!(got[y * 64 + x], expected[y * 64 + x], "pixel ({x}, {y})");
            }
        }
    }
}
