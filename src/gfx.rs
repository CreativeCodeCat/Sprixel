//! Software renderer: a clipped 0xRRGGBB framebuffer with rectangles,
//! rounded panels, alpha blending, anti-aliased text and icon masks.

use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.right() && py < self.bottom()
    }
    pub fn inset(&self, d: i32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - 2 * d).max(0), (self.h - 2 * d).max(0))
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
}

/// Linear mix of two 0xRRGGBB colours; `a` is the weight of `src` (0..=255).
#[inline]
pub fn mix(dst: u32, src: u32, a: u32) -> u32 {
    if a == 0 {
        return dst;
    }
    if a >= 255 {
        return src;
    }
    let ia = 255 - a;
    let r = (((src >> 16) & 255) * a + ((dst >> 16) & 255) * ia) / 255;
    let g = (((src >> 8) & 255) * a + ((dst >> 8) & 255) * ia) / 255;
    let b = ((src & 255) * a + (dst & 255) * ia) / 255;
    (r << 16) | (g << 8) | b
}

pub fn rgba_to_u32(c: [u8; 4]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32
}

// ---------------------------------------------------------------- fonts

struct Glyph {
    xmin: i32,
    ymin: i32,
    w: usize,
    h: usize,
    adv: f32,
    bitmap: Vec<u8>,
}

pub struct Fonts {
    font: Option<fontdue::Font>,
    cache: HashMap<(char, u16), Rc<Glyph>>,
}

impl Fonts {
    /// Loads the desktop's sans-serif font (via fontconfig), falling back to
    /// common paths and finally to a built-in 5×7 bitmap font.
    pub fn load() -> Self {
        let mut candidates: Vec<String> = Vec::new();
        if let Ok(p) = std::env::var("SPRIXEL_FONT") {
            candidates.push(p);
        }
        for pattern in ["sans-serif:weight=medium", "sans-serif"] {
            if let Ok(out) = std::process::Command::new("fc-match").args(["-f", "%{file}", pattern]).output() {
                if out.status.success() {
                    candidates.push(String::from_utf8_lossy(&out.stdout).into_owned());
                }
            }
        }
        candidates.extend(
            [
                "/usr/share/fonts/noto/NotoSans-Medium.ttf",
                "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "C:\\Windows\\Fonts\\segoeui.ttf",
            ]
            .iter()
            .map(|s| s.to_string()),
        );
        let font = candidates.iter().find_map(|path| {
            let bytes = std::fs::read(path).ok()?;
            fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
        });
        Self { font, cache: HashMap::new() }
    }

    fn glyph(&mut self, ch: char, size: u16) -> Rc<Glyph> {
        if let Some(g) = self.cache.get(&(ch, size)) {
            return g.clone();
        }
        let g = match &self.font {
            Some(font) => {
                let (m, bitmap) = font.rasterize(ch, size as f32);
                Glyph { xmin: m.xmin, ymin: m.ymin, w: m.width, h: m.height, adv: m.advance_width, bitmap }
            }
            None => {
                let rows = bitmap_glyph(ch);
                let mut bitmap = vec![0u8; 5 * 7];
                for (y, bits) in rows.iter().enumerate() {
                    for x in 0..5 {
                        if bits & (1 << (4 - x)) != 0 {
                            bitmap[y * 5 + x] = 255;
                        }
                    }
                }
                Glyph { xmin: 0, ymin: 0, w: 5, h: 7, adv: 6.0, bitmap }
            }
        };
        let g = Rc::new(g);
        self.cache.insert((ch, size), g.clone());
        g
    }

    pub fn measure(&mut self, s: &str, size: u16) -> i32 {
        let mut w = 0.0;
        for ch in s.chars() {
            w += self.glyph(ch, size).adv;
        }
        w.round() as i32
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
    pub buf: Vec<u32>,
    /// Physical clip rectangle.
    clip: Rect,
    pub fonts: Fonts,
    icon_cache: HashMap<(u8, u16), Rc<Vec<u8>>>,
    /// UI scale factor (1.0 = 100%).
    pub scale: f32,
}

impl Canvas {
    pub fn new(w: usize, h: usize, fonts: Fonts) -> Self {
        Self {
            w: w as i32,
            h: h as i32,
            buf: vec![0; w * h],
            clip: Rect::new(0, 0, w as i32, h as i32),
            fonts,
            icon_cache: HashMap::new(),
            scale: 1.0,
        }
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        if self.w == w as i32 && self.h == h as i32 {
            return;
        }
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

    pub fn clear(&mut self, color: u32) {
        self.buf.fill(color);
    }

    pub fn fill(&mut self, r: Rect, color: u32) {
        let p = self.sr(r);
        self.fill_p(p, color);
    }

    pub fn fill_p(&mut self, r: Rect, color: u32) {
        let r = r.intersect(&self.clip);
        if r.is_empty() {
            return;
        }
        for y in r.y..r.bottom() {
            let row = (y * self.w) as usize;
            self.buf[row + r.x as usize..row + r.right() as usize].fill(color);
        }
    }

    pub fn blend_fill(&mut self, r: Rect, color: u32, a: u32) {
        let p = self.sr(r);
        self.blend_fill_p(p, color, a);
    }

    pub fn blend_fill_p(&mut self, r: Rect, color: u32, a: u32) {
        let r = r.intersect(&self.clip);
        if r.is_empty() || a == 0 {
            return;
        }
        for y in r.y..r.bottom() {
            let row = (y * self.w) as usize;
            for p in &mut self.buf[row + r.x as usize..row + r.right() as usize] {
                *p = mix(*p, color, a);
            }
        }
    }

    /// Blends one physical pixel.
    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, color: u32, a: u32) {
        if self.clip.contains(x, y) {
            let i = (y * self.w + x) as usize;
            self.buf[i] = mix(self.buf[i], color, a);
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

    /// Draws `s` with its baseline at `baseline`; returns the advance width.
    pub fn text(&mut self, x: i32, baseline: i32, s: &str, size: u16, color: u32) -> i32 {
        let (px, pb, ps) = (self.sv(x), self.sv(baseline), self.font_px(size));
        let w = self.text_p(px, pb, s, ps, color);
        (w as f32 / self.scale).round() as i32
    }

    fn text_p(&mut self, x: i32, baseline: i32, s: &str, size: u16, color: u32) -> i32 {
        let mut pen = x as f32;
        for ch in s.chars() {
            let g = self.fonts.glyph(ch, size);
            let gx = pen.round() as i32 + g.xmin;
            let gy = baseline - g.h as i32 - g.ymin;
            for yy in 0..g.h {
                for xx in 0..g.w {
                    let a = g.bitmap[yy * g.w + xx] as u32;
                    if a > 0 {
                        self.blend_px(gx + xx as i32, gy + yy as i32, color, a);
                    }
                }
            }
            pen += g.adv;
        }
        (pen - x as f32).round() as i32
    }

    pub fn measure(&mut self, s: &str, size: u16) -> i32 {
        let ps = self.font_px(size);
        (self.fonts.measure(s, ps) as f32 / self.scale).round() as i32
    }

    /// Baseline that vertically centres capital letters inside `r`.
    pub fn mid_baseline(r: Rect, size: u16) -> i32 {
        r.y + r.h / 2 + (size as f32 * 0.36).round() as i32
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
        let key = (icon as u8, ps);
        let mask = match self.icon_cache.get(&key) {
            Some(m) => m.clone(),
            None => {
                let m = Rc::new(crate::icons::render(icon, ps as usize));
                self.icon_cache.insert(key, m.clone());
                m
            }
        };
        let s = ps as i32;
        for yy in 0..s {
            for xx in 0..s {
                let a = mask[(yy * s + xx) as usize] as u32;
                if a > 0 {
                    self.blend_px(px + xx, py + yy, color, a);
                }
            }
        }
    }

    pub fn icon_center(&mut self, icon: crate::icons::Icon, r: Rect, size: u16, color: u32) {
        let s = size as i32;
        self.icon(icon, r.x + (r.w - s) / 2, r.y + (r.h - s) / 2, size, color);
    }
}

/// Built-in 5×7 fallback font, used only when no system font can be loaded.
fn bitmap_glyph(ch: char) -> [u8; 7] {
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
        ' ' => [0; 7],
        _ => [31, 17, 5, 4, 4, 0, 4],
    }
}
