//! Sprite document: a stack of layers across animation frames. Each
//! (frame, layer) pair owns one RGBA image ("cel") the size of the sprite.

use crate::core::{blend, over, BlendMode, IRect, Rect, Rgba, CLEAR};
use std::ops::Range;
use std::sync::Arc;

/// The largest sprite, in pixels, that RotSprite rotation handles: it enlarges each cel
/// 8× first, which takes too much memory for bigger artwork.
pub const ROTATE_MAX_PIXELS: usize = 256 * 256;
/// The most pixels a perspective warp may produce.
pub const WARP_MAX_PIXELS: usize = 4_000_000;

/// `n` blank cels of `w` by `h`. They share one picture until a cel is changed, so a new layer or frame
/// costs no pixels until it is painted.
pub fn blank_cels(w: usize, h: usize, n: usize) -> Vec<Arc<Image>> {
    let blank = Arc::new(Image::new(w, h));
    vec![blank; n]
}

/// Pixels along each side of a storage tile.
const TILE: usize = 16;
/// Bytes in one full storage tile.
pub(crate) const TILE_BYTES: usize = TILE * TILE * 4;
/// The pixels of one storage tile, row by row. Pixels past the edge of the image stay clear.
type Tile = [Rgba; TILE * TILE];

/// A picture of `w` × `h` pixels. The pixels are kept in tiles of 16 × 16: a tile with only clear pixels takes no
/// memory, and changing a pixel copies only its tile, so an undo step shares every tile it did not change. Read
/// and change pixels through the methods below, so the storage can change without touching the callers.
#[derive(Clone, Debug)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    /// Tiles per row of the tile grid.
    cols: usize,
    /// The tiles, row by row. None is a tile of clear pixels.
    tiles: Vec<Option<Arc<Tile>>>,
}

impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        self.w == other.w
            && self.h == other.h
            && self.tiles.iter().zip(&other.tiles).all(|pair| match pair {
                (Some(a), Some(b)) => a == b,
                (Some(t), None) | (None, Some(t)) => t.iter().all(|&p| p == CLEAR),
                (None, None) => true,
            })
    }
}

impl Image {
    pub fn new(w: usize, h: usize) -> Self {
        let (cols, rows) = (w.div_ceil(TILE), h.div_ceil(TILE));
        Self { w, h, cols, tiles: vec![None; cols * rows] }
    }

    /// An image of `w` × `h` pixels taken from `px`, row by row. `px` must hold exactly `w * h` pixels.
    pub fn from_pixels(w: usize, h: usize, px: Vec<Rgba>) -> Self {
        assert_eq!(px.len(), w * h, "an image holds w × h pixels");
        let mut img = Self::new(w, h);
        for (i, c) in px.into_iter().enumerate() {
            if c != CLEAR {
                img.put(i % w, i / w, c);
            }
        }
        img
    }

    /// How many pixels the image holds.
    pub fn pixel_count(&self) -> usize {
        self.w * self.h
    }

    /// The memory the pixels take. A tile is counted once here, however many images share it.
    pub fn stored_bytes(&self) -> usize {
        self.stored_tiles().count() * TILE_BYTES
    }

    /// The tiles that hold pixels, by address, so that a tile shared by several images is counted once.
    pub(crate) fn stored_tiles(&self) -> impl Iterator<Item = *const Tile> + '_ {
        self.tiles.iter().flatten().map(Arc::as_ptr)
    }

    /// The rectangle covering every tile that differs between `self` and `other`, or None when none does. Tiles are
    /// compared by address, so a tile that was changed is always reported, even if it ends up with the same pixels.
    /// The images must be the same size; if they are not, the whole of `self` is reported.
    pub fn changed_rect(&self, other: &Image) -> Option<Rect> {
        if self.w != other.w || self.h != other.h {
            return Some(Rect::new(0, 0, self.w as i32, self.h as i32));
        }
        let mut out: Option<Rect> = None;
        for (i, (a, b)) in self.tiles.iter().zip(&other.tiles).enumerate() {
            let differs = match (a, b) {
                (None, None) => false,
                (Some(x), Some(y)) => !Arc::ptr_eq(x, y),
                _ => true,
            };
            if !differs {
                continue;
            }
            let (x0, y0) = ((i % self.cols) * TILE, (i / self.cols) * TILE);
            let (x1, y1) = ((x0 + TILE).min(self.w), (y0 + TILE).min(self.h));
            let tile = Rect::new(x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32);
            out = Some(match out {
                None => tile,
                Some(u) => {
                    let (x, y) = (u.x.min(tile.x), u.y.min(tile.y));
                    Rect::new(x, y, u.right().max(tile.right()) - x, u.bottom().max(tile.bottom()) - y)
                }
            });
        }
        out
    }

    /// The pixel at (x, y), which must be inside the image.
    fn at(&self, x: usize, y: usize) -> Rgba {
        match &self.tiles[(y / TILE) * self.cols + x / TILE] {
            Some(tile) => tile[(y % TILE) * TILE + x % TILE],
            None => CLEAR,
        }
    }

    /// Sets the pixel at (x, y), which must be inside the image. A clear pixel in a clear tile takes no memory.
    fn put(&mut self, x: usize, y: usize, c: Rgba) {
        let slot = &mut self.tiles[(y / TILE) * self.cols + x / TILE];
        if slot.is_none() {
            if c == CLEAR {
                return;
            }
            *slot = Some(Arc::new([CLEAR; TILE * TILE]));
        }
        if let Some(tile) = slot {
            Arc::make_mut(tile)[(y % TILE) * TILE + x % TILE] = c;
        }
    }

    /// The pixel at row-major index `i`.
    pub fn pixel(&self, i: usize) -> Rgba {
        self.at(i % self.w, i / self.w)
    }

    /// Sets the pixel at row-major index `i`.
    pub fn set_pixel(&mut self, i: usize, c: Rgba) {
        self.put(i % self.w, i / self.w, c);
    }

    /// Every pixel, row by row.
    pub fn pixels(&self) -> impl Iterator<Item = Rgba> + '_ {
        (0..self.pixel_count()).map(move |i| self.pixel(i))
    }

    /// Replaces every pixel with `f` of it, in reading order. A tile is copied only if one of its pixels changes.
    pub fn map_pixels(&mut self, mut f: impl FnMut(Rgba) -> Rgba) {
        for ty in 0..self.h.div_ceil(TILE) {
            for tx in 0..self.cols {
                let (x0, y0) = (tx * TILE, ty * TILE);
                let (x1, y1) = ((x0 + TILE).min(self.w), (y0 + TILE).min(self.h));
                let slot = ty * self.cols + tx;
                let mut tile = self.tiles[slot].take();
                for y in y0..y1 {
                    for x in x0..x1 {
                        let p = (y - y0) * TILE + (x - x0);
                        let old = tile.as_ref().map_or(CLEAR, |t| t[p]);
                        let new = f(old);
                        if new != old {
                            let t = tile.get_or_insert_with(|| Arc::new([CLEAR; TILE * TILE]));
                            Arc::make_mut(t)[p] = new;
                        }
                    }
                }
                self.tiles[slot] = tile;
            }
        }
    }

    /// A copy of every pixel, row by row.
    pub fn to_pixels(&self) -> Vec<Rgba> {
        self.pixels().collect()
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h
    }

    pub fn get(&self, x: i32, y: i32) -> Rgba {
        if self.in_bounds(x, y) {
            self.at(x as usize, y as usize)
        } else {
            CLEAR
        }
    }

    pub fn set(&mut self, x: i32, y: i32, c: Rgba) {
        if self.in_bounds(x, y) {
            self.put(x as usize, y as usize, c);
        }
    }

    /// Copies the region `r` (clipped to the image) into a new image of size r.w×r.h.
    pub fn crop(&self, r: IRect) -> Image {
        let mut out = Image::new(r.w.max(0) as usize, r.h.max(0) as usize);
        for y in 0..r.h {
            for x in 0..r.w {
                out.set(x, y, self.get(r.x + x, r.y + y));
            }
        }
        out
    }

    pub fn clear_rect(&mut self, r: IRect) {
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                self.set(x, y, CLEAR);
            }
        }
    }

    /// Alpha-composites `src` over this image with its top-left at (ox, oy).
    pub fn stamp(&mut self, src: &Image, ox: i32, oy: i32) {
        for y in 0..src.h as i32 {
            for x in 0..src.w as i32 {
                let s = src.get(x, y);
                if s[3] > 0 && self.in_bounds(ox + x, oy + y) {
                    let d = self.get(ox + x, oy + y);
                    self.set(ox + x, oy + y, over(d, s));
                }
            }
        }
    }

    pub fn flipped_h(&self) -> Image {
        let mut o = Image::new(self.w, self.h);
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                o.set(self.w as i32 - 1 - x, y, self.get(x, y));
            }
        }
        o
    }

    pub fn flipped_v(&self) -> Image {
        let mut o = Image::new(self.w, self.h);
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                o.set(x, self.h as i32 - 1 - y, self.get(x, y));
            }
        }
        o
    }

    pub fn rotated_cw(&self) -> Image {
        let mut o = Image::new(self.h, self.w);
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                o.set(self.h as i32 - 1 - y, x, self.get(x, y));
            }
        }
        o
    }

    pub fn rotated_ccw(&self) -> Image {
        let mut o = Image::new(self.h, self.w);
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                o.set(y, self.w as i32 - 1 - x, self.get(x, y));
            }
        }
        o
    }

    /// Rotates by `degrees` clockwise about the centre, keeping the same size (corners that
    /// leave the canvas are cut off). The RotSprite method: the image is enlarged 8× with
    /// Scale2x so the staircase steps are smoothed, rotated with nearest neighbour, then each
    /// 8×8 block takes its most common colour. Only colours already in the image appear.
    /// Returns None when the image is too large to enlarge in memory.
    pub fn rotated_by(&self, degrees: f64) -> Option<Image> {
        if self.w * self.h > ROTATE_MAX_PIXELS {
            return None;
        }
        if degrees.rem_euclid(360.0) == 0.0 {
            return Some(self.clone());
        }
        let big = self.scale2x().scale2x().scale2x();
        let (bw, bh) = (big.w as f64, big.h as f64);
        let (cx, cy) = (bw / 2.0, bh / 2.0);
        let (sin, cos) = degrees.to_radians().sin_cos();
        // Turned pixels: each destination pixel looks back to the source pixel it came from.
        let mut turned = Image::new(big.w, big.h);
        for y in 0..big.h {
            for x in 0..big.w {
                let dx = x as f64 + 0.5 - cx;
                let dy = y as f64 + 0.5 - cy;
                let sx = cx + dx * cos + dy * sin;
                let sy = cy - dx * sin + dy * cos;
                if sx >= 0.0 && sy >= 0.0 && sx < bw && sy < bh {
                    turned.set_pixel(y * big.w + x, big.pixel(sy as usize * big.w + sx as usize));
                }
            }
        }
        let mut out = Image::new(self.w, self.h);
        for by in 0..self.h {
            for bx in 0..self.w {
                let mut counts: Vec<(Rgba, u32)> = Vec::new();
                for y in 0..8 {
                    for x in 0..8 {
                        let c = turned.pixel((by * 8 + y) * big.w + bx * 8 + x);
                        match counts.iter_mut().find(|(k, _)| *k == c) {
                            Some(entry) => entry.1 += 1,
                            None => counts.push((c, 1)),
                        }
                    }
                }
                // Ties go to the colour seen first, so the result is the same on every run.
                let mut best = (CLEAR, 0);
                for (c, n) in counts {
                    if n > best.1 {
                        best = (c, n);
                    }
                }
                out.set_pixel(by * self.w + bx, best.0);
            }
        }
        Some(out)
    }

    /// Scale2x: doubles the image in each direction, smoothing diagonal edges without
    /// creating new colours. Edge pixels are read from the nearest pixel inside the image.
    fn scale2x(&self) -> Image {
        let mut o = Image::new(self.w * 2, self.h * 2);
        let at = |x: i32, y: i32| {
            let cx = x.clamp(0, self.w as i32 - 1);
            let cy = y.clamp(0, self.h as i32 - 1);
            self.pixel(cy as usize * self.w + cx as usize)
        };
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                let e = at(x, y);
                let b = at(x, y - 1); // up
                let d = at(x - 1, y); // left
                let f = at(x + 1, y); // right
                let h = at(x, y + 1); // down
                let e0 = if d == b && b != f && d != h { d } else { e };
                let e1 = if b == f && b != d && f != h { f } else { e };
                let e2 = if d == h && d != b && h != f { d } else { e };
                let e3 = if h == f && d != h && b != f { f } else { e };
                let (ox, oy) = (x as usize * 2, y as usize * 2);
                let w = o.w;
                o.set_pixel(oy * w + ox, e0);
                o.set_pixel(oy * w + ox + 1, e1);
                o.set_pixel((oy + 1) * w + ox, e2);
                o.set_pixel((oy + 1) * w + ox + 1, e3);
            }
        }
        o
    }

    /// Shrinks to `w` × `h` (no bigger than this image) by averaging the pixels each new pixel covers,
    /// colours weighted by their alpha. Shrinking blocky pixel art by a whole number gives it back exactly.
    pub fn shrunk(&self, w: usize, h: usize) -> Image {
        let mut o = Image::new(w, h);
        if w == 0 || h == 0 || self.w == 0 || self.h == 0 {
            return o;
        }
        let span = |i: usize, out: usize, size: usize| {
            let lo = i * size / out;
            (lo, ((i + 1) * size / out).clamp(lo + 1, size))
        };
        for y in 0..h {
            let (y0, y1) = span(y, h, self.h);
            for x in 0..w {
                let (x0, x1) = span(x, w, self.w);
                let (mut sum, mut n) = ([0u64; 4], 0u64);
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        let p = self.pixel(sy * self.w + sx);
                        let a = p[3] as u64;
                        for k in 0..3 {
                            sum[k] += p[k] as u64 * a;
                        }
                        sum[3] += a;
                        n += 1;
                    }
                }
                let a = sum[3];
                if a > 0 {
                    let ch = |k: usize| ((sum[k] + a / 2) / a) as u8;
                    o.set_pixel(y * w + x, [ch(0), ch(1), ch(2), ((a + n / 2) / n) as u8]);
                }
            }
        }
        o
    }

    /// Nearest-neighbour resample to w×h, which keeps pixel edges sharp.
    pub fn scaled(&self, w: usize, h: usize) -> Image {
        let mut o = Image::new(w, h);
        if self.w == 0 || self.h == 0 {
            return o;
        }
        for y in 0..h {
            let sy = y * self.h / h;
            for x in 0..w {
                o.set_pixel(y * w + x, self.pixel(sy * self.w + x * self.w / w));
            }
        }
        o
    }

    /// Smallest rectangle holding every non-transparent pixel, or None if there are none.
    pub fn content_bounds(&self) -> Option<IRect> {
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                if self.get(x, y)[3] > 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        (x0 <= x1).then(|| IRect::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1))
    }

    /// New canvas of w×h with this image placed at (ox, oy).
    pub fn recanvased(&self, w: usize, h: usize, ox: i32, oy: i32) -> Image {
        let mut o = Image::new(w, h);
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                o.set(x + ox, y + oy, self.get(x, y));
            }
        }
        o
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    /// 0 (transparent) to 255 (opaque); scales the layer's alpha when compositing.
    pub opacity: u8,
    /// A locked layer can't be painted on.
    pub locked: bool,
    /// How this layer's frames are continued.
    pub mode: FrameMode,
    /// Whether the onion skin shows this layer's previous frame.
    pub onion: bool,
    /// How many folders this layer sits inside. A folder lists the layers inside it directly below it,
    /// at a greater depth.
    pub depth: u8,
    /// A folder groups the layers below it. It has no pixels of its own.
    pub folder: bool,
    /// A collapsed folder's layers are left out of the Layers panel and the timeline.
    pub collapsed: bool,
    /// How the layer's colours mix with the layers under it. A folder's is not used.
    pub blend: BlendMode,
    /// A reference layer shows on the canvas as a guide, but can't be painted on and is left out of
    /// exports, thumbnails, the onion skin and flattening.
    pub reference: bool,
    /// The background layer: always the bottom layer, fully opaque, and never moved. Erasing on it paints
    /// the secondary colour instead of leaving clear pixels.
    pub background: bool,
    /// A tilemap layer's pixels are a grid of tiles from the sprite's tileset (see `Frame::grids`), so
    /// painting on one copy of a tile changes every copy.
    pub tilemap: bool,
    /// Effects drawn over every frame of this layer, in order. They change what is shown and exported, not
    /// the cels' pixels, until they are applied.
    pub effects: Vec<crate::effects::Filter>,
}

impl Layer {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            visible: true,
            opacity: 255,
            locked: false,
            mode: FrameMode::Independent,
            onion: true,
            depth: 0,
            folder: false,
            collapsed: false,
            blend: BlendMode::Normal,
            reference: false,
            background: false,
            tilemap: false,
            effects: Vec::new(),
        }
    }

    /// A new folder, with no layers in it yet.
    pub fn folder(name: impl Into<String>) -> Self {
        Self { folder: true, ..Self::new(name) }
    }
}

/// `s` with its alpha scaled by a layer opacity.
pub(crate) fn with_opacity(s: Rgba, opacity: u8) -> Rgba {
    [s[0], s[1], s[2], (s[3] as u32 * opacity as u32 / 255) as u8]
}

/// One layer's share of a frame's composite, as `Document::blended_layers` gives it.
#[derive(Clone)]
pub struct BlendedLayer {
    /// The layer's index in the document.
    pub index: usize,
    pub cel: std::sync::Arc<Image>,
    pub filters: Vec<crate::effects::Filter>,
    pub opacity: u8,
    pub mode: crate::core::BlendMode,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Frame {
    pub duration: u32,
    /// One cel per layer, index 0 is the bottom layer.
    pub cels: Vec<std::sync::Arc<Image>>,
    /// Layers hidden in this frame only, by index. An empty list, or a missing entry, means shown.
    pub hidden: Vec<bool>,
    /// Per layer, the link group of a linked cel (cels with the same id share one picture). Empty means none.
    pub links: Vec<Option<u32>>,
    /// Palette animation: swatches whose pixels show another colour on this frame, as (swatch index,
    /// colour), sorted by index. Only the Preview panel shows them; the pixels don't change.
    pub recolours: Vec<(usize, Rgba)>,
    /// Per layer, the tile grid of a tilemap layer: the tileset index of each cell, row by row. Empty, a
    /// missing entry, or None means the layer has no grid in this frame.
    pub grids: Vec<Option<Vec<u32>>>,
    /// Per layer, the opacity of the cel in this frame: 255 is opaque, and it scales the cel's alpha on top
    /// of the layer's opacity. Empty, or a missing entry, means opaque.
    pub cel_opacity: Vec<u8>,
}

impl Frame {
    /// The opacity of layer `li`'s cel in this frame.
    pub fn cel_alpha(&self, li: usize) -> u8 {
        self.cel_opacity.get(li).copied().unwrap_or(255)
    }

    /// Sets the opacity of layer `li`'s cel. The list stays empty while every cel is opaque.
    pub fn set_cel_alpha(&mut self, li: usize, alpha: u8, layers: usize) {
        if self.cel_opacity.is_empty() {
            if alpha == 255 {
                return;
            }
            self.cel_opacity.resize(layers, 255);
        }
        self.cel_opacity[li] = alpha;
        if self.cel_opacity.iter().all(|&a| a == 255) {
            self.cel_opacity.clear();
        }
    }
}

/// How a layer's frames are continued from one frame (Frames › Continue Frames).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FrameMode {
    /// Each frame keeps its own picture.
    #[default]
    Independent,
    /// The frames take a one-time copy of the first frame's picture, then go their own way.
    Copied,
    /// The frames share one picture: editing any of them changes all of them.
    Linked,
}

/// A named run of consecutive frames. The animations of a sprite, in order, split its frames between them.
#[derive(Clone, PartialEq, Debug)]
pub struct Animation {
    pub name: String,
    /// How many frames it holds; always at least one.
    pub len: usize,
    /// Whether playback and the onion skin wrap round this section's ends, as its own Loop setting.
    pub looping: bool,
}

/// How a tag's frames play: forwards, backwards, or forwards and then backwards again (ping-pong).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TagDirection {
    #[default]
    Forward,
    Reverse,
    PingPong,
}

impl TagDirection {
    /// Every direction, in menu and file order.
    pub const ALL: [TagDirection; 3] = [TagDirection::Forward, TagDirection::Reverse, TagDirection::PingPong];

    pub fn name(self) -> &'static str {
        match self {
            TagDirection::Forward => "Forward",
            TagDirection::Reverse => "Reverse",
            TagDirection::PingPong => "Ping-pong",
        }
    }

    /// The direction stored as `v` in a `.sprixel` file.
    pub fn from_u8(v: u8) -> Option<TagDirection> {
        Self::ALL.get(v as usize).copied()
    }
}

/// A named run of frames, from `from` to `to` inclusive. Unlike animations, tags may overlap, and they
/// are how the Frames panel names a part of the sprite to play, such as an idle or a walk cycle.
#[derive(Clone, PartialEq, Debug)]
pub struct Tag {
    pub name: String,
    pub from: usize,
    pub to: usize,
    /// The order the frames play in.
    pub direction: TagDirection,
    /// The colour of the tag's bar, as an index into `TAG_COLOURS`; None for the default.
    pub colour: Option<u8>,
}

/// The colours a frame tag's bar can take, in the order the tag's Colour menu lists them.
pub const TAG_COLOURS: [Rgba; 8] = [
    [231, 76, 60, 255],
    [243, 156, 18, 255],
    [241, 196, 15, 255],
    [46, 204, 113, 255],
    [26, 188, 156, 255],
    [52, 152, 219, 255],
    [155, 89, 182, 255],
    [236, 112, 170, 255],
];

/// A named run of palette swatches: from `start` up to the next section's start, or the end. A section
/// with an empty name has no heading. When there are any sections, the first starts at 0.
#[derive(Clone, PartialEq, Debug)]
pub struct PaletteSection {
    pub name: String,
    pub start: usize,
}

/// The tiles a sprite's tilemap layers draw from, all `w` × `h`. Tile 0 is always the empty tile.
#[derive(Clone, PartialEq, Debug)]
pub struct Tileset {
    pub w: usize,
    pub h: usize,
    pub tiles: Vec<Image>,
    /// The name and collision of tiles that have them, by tile number. A tile not listed has neither.
    pub props: std::collections::BTreeMap<u32, TileProps>,
}

/// What a tile is called, and whether it blocks movement in a game (the export carries both).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TileProps {
    pub name: String,
    pub solid: bool,
}

/// Fewest and most milliseconds a palette cycle waits between steps.
pub const CYCLE_STEP_MIN: u32 = 10;
pub const CYCLE_STEP_MAX: u32 = 10_000;

/// Palette cycling: the swatches `from` to `to` (inclusive, `from < to`) pass their colours along by one,
/// wrapping round, every `step_ms` in the Preview panel. The pixels themselves don't change.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PaletteCycle {
    pub from: usize,
    pub to: usize,
    pub step_ms: u32,
}

/// A guide line at a sprite pixel position: the row (horizontal) or column (vertical) it sits on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Guide {
    Horizontal(i32),
    Vertical(i32),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    pub layers: Vec<Layer>,
    pub frames: Vec<Frame>,
    /// Consecutive runs of `frames`. Their lengths always add up to `frames.len()`.
    pub animations: Vec<Animation>,
    /// Colour behind the artwork in the editor and in exports; None is transparent.
    pub background: Option<Rgba>,
    /// Guide lines shown on the canvas. They are not saved in the file.
    pub guides: Vec<Guide>,
    /// The name of a colour profile the pixels are still in, because an import could not convert them
    /// to sRGB. None once the pixels are sRGB.
    pub colour_profile: Option<String>,
    /// An indexed sprite keeps its colours to the palette: every pixel is a palette colour or clear.
    /// The palette is kept up to date when edits finish, and saved as one index per pixel.
    pub indexed: bool,
    /// Grayscale mode: colours picked while it is on are turned grey. It is saved with the sprite.
    pub grayscale: bool,
    /// The frame tags, in the order they were made. They may overlap.
    pub tags: Vec<Tag>,
    /// The sections of the palette, in order. They are kept with the sprite, so undo restores them too.
    pub palette_sections: Vec<PaletteSection>,
    /// The palette's colour cycles, in swatch order. They never overlap.
    pub palette_cycles: Vec<PaletteCycle>,
    /// The tiles the tilemap layers use. None when no layer is a tilemap.
    pub tileset: Option<Tileset>,
    /// The slices: named rectangles of the sprite, in the order they were made. Later ones are on top.
    pub slices: Vec<Slice>,
}

/// A named rectangle of the sprite: a slice. Its pivot and centre points are relative to its top-left corner
/// and may sit anywhere inside it, edges included.
#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub name: String,
    pub rect: IRect,
    pub pivot: Option<(i32, i32)>,
    pub centre: Option<(i32, i32)>,
}

/// The longest name a slice can have, in characters.
pub const SLICE_NAME_MAX: usize = 64;

/// A slice name with the spaces at its ends removed, which must not be empty and is cut to `SLICE_NAME_MAX`.
pub fn clean_slice_name(name: &str) -> Result<String, String> {
    let name: String = name.trim().chars().take(SLICE_NAME_MAX).collect();
    if name.is_empty() {
        return Err("A slice needs a name".into());
    }
    Ok(name)
}

/// The rectangle with two corners `a` and `b`, in either order.
pub fn rect_between(a: (i32, i32), b: (i32, i32)) -> IRect {
    IRect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

/// Whether a point relative to a rectangle of `w` by `h` lies within it, edges included.
fn within(p: (i32, i32), w: i32, h: i32) -> bool {
    (0..=w).contains(&p.0) && (0..=h).contains(&p.1)
}

impl Sprite {
    /// Index of the animation that holds `frame`.
    pub fn anim_of(&self, frame: usize) -> usize {
        let mut start = 0;
        for (i, a) in self.animations.iter().enumerate() {
            if frame < start + a.len {
                return i;
            }
            start += a.len;
        }
        self.animations.len().saturating_sub(1)
    }

    /// The frame indices of animation `anim`.
    pub fn anim_range(&self, anim: usize) -> Range<usize> {
        let start: usize = self.animations[..anim].iter().map(|a| a.len).sum();
        start..start + self.animations[anim].len
    }

    /// The frame indices of the animation that holds `frame`.
    pub fn frames_of(&self, frame: usize) -> Range<usize> {
        self.anim_range(self.anim_of(frame))
    }

    /// Inserts `f` after `frame`, in the same animation. Returns its index. A tag that holds `frame`
    /// grows to take the new frame.
    pub fn insert_frame_after(&mut self, frame: usize, f: Frame) -> usize {
        let a = self.anim_of(frame);
        self.frames.insert(frame + 1, f);
        self.animations[a].len += 1;
        for t in &mut self.tags {
            if t.from > frame {
                t.from += 1;
            }
            if t.to > frame {
                t.to += 1;
            }
        }
        frame + 1
    }

    /// Removes `frame`. An animation left empty is removed too, unless it is the last one. A tag
    /// shrinks to fit, and goes if no frame is left in it.
    pub fn remove_frame(&mut self, frame: usize) {
        let a = self.anim_of(frame);
        self.frames.remove(frame);
        self.animations[a].len -= 1;
        if self.animations[a].len == 0 && self.animations.len() > 1 {
            self.animations.remove(a);
        }
        self.tags.retain_mut(|t| {
            let from = t.from - usize::from(t.from > frame);
            let to = t.to as isize - isize::from(t.to >= frame);
            t.from = from;
            to >= from as isize && {
                t.to = to as usize;
                true
            }
        });
    }

    /// Adds a tag over frames `range`, named "Tag" and its number. Returns its index.
    pub fn add_tag(&mut self, range: Range<usize>) -> usize {
        let name = format!("Tag {}", self.tags.len() + 1);
        self.tags.push(Tag {
            name,
            from: range.start,
            to: range.end - 1,
            direction: TagDirection::Forward,
            colour: None,
        });
        self.tags.len() - 1
    }

    /// The frames of tag `i`, if it exists.
    pub fn tag_range(&self, i: usize) -> Option<Range<usize>> {
        self.tags.get(i).map(|t| t.from..t.to + 1)
    }

    /// Appends an animation of one new frame, which takes `duration` and one blank cel per layer.
    /// Returns the index of that frame. The editor doesn't add animations yet, so only tests use this.
    #[cfg(test)]
    pub fn add_animation(&mut self, duration: u32) -> usize {
        let name = format!("Animation {}", self.animations.len() + 1);
        let cels = blank_cels(self.w, self.h, self.layers.len());
        self.frames.push(Frame {
            duration,
            cels,
            hidden: Vec::new(),
            links: Vec::new(),
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        });
        self.animations.push(Animation { name, len: 1, looping: true });
        self.frames.len() - 1
    }

    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            layers: vec![Layer::new("Layer 1")],
            frames: vec![Frame {
                duration: 100,
                cels: vec![Arc::new(Image::new(w, h))],
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            }],
            animations: vec![Animation { name: "Animation 1".into(), len: 1, looping: true }],
            background: None,
            guides: Vec::new(),
            colour_profile: None,
            indexed: false,
            grayscale: false,
            tags: Vec::new(),
            palette_sections: Vec::new(),
            palette_cycles: Vec::new(),
            tileset: None,
            slices: Vec::new(),
        }
    }

    /// The distinct colours of every cel, in the order they first appear. Fully
    /// transparent pixels are left out.
    pub fn colours_used(&self) -> Vec<Rgba> {
        let mut seen = std::collections::HashSet::new();
        let mut colours = Vec::new();
        for frame in &self.frames {
            for cel in &frame.cels {
                for c in cel.pixels().filter(|c| c[3] != 0) {
                    if seen.insert(c) {
                        colours.push(c);
                    }
                }
            }
        }
        colours
    }

    pub fn from_image(img: Image) -> Self {
        let (w, h) = (img.w, img.h);
        Self {
            w,
            h,
            layers: vec![Layer::new("Layer 1")],
            frames: vec![Frame {
                duration: 100,
                cels: vec![Arc::new(img)],
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            }],
            animations: vec![Animation { name: "Animation 1".into(), len: 1, looping: true }],
            background: None,
            guides: Vec::new(),
            colour_profile: None,
            indexed: false,
            grayscale: false,
            tags: Vec::new(),
            palette_sections: Vec::new(),
            palette_cycles: Vec::new(),
            tileset: None,
            slices: Vec::new(),
        }
    }

    pub fn bounds(&self) -> IRect {
        IRect::new(0, 0, self.w as i32, self.h as i32)
    }

    pub fn cel(&self, frame: usize, layer: usize) -> &Image {
        &self.frames[frame].cels[layer]
    }

    /// Mutable access to a cel. A cel shared with an undo step is copied first, so the step keeps its pixels.
    pub fn cel_mut(&mut self, frame: usize, layer: usize) -> &mut Image {
        Arc::make_mut(&mut self.frames[frame].cels[layer])
    }

    /// Whether layer `li` is shown in `frame`: visible in the Layers list, with every folder it sits in
    /// visible too, and not hidden in this frame.
    pub fn layer_shown(&self, frame: usize, li: usize) -> bool {
        self.layer_visible(li) && !self.frames[frame].hidden.get(li).copied().unwrap_or(false)
    }

    /// The link group of the cel at (`frame`, `li`), if it is linked.
    pub fn link_of(&self, frame: usize, li: usize) -> Option<u32> {
        self.frames[frame].links.get(li).copied().flatten()
    }

    /// Sets the link group of the cel at (`frame`, `li`). The list stays empty while nothing is linked.
    pub(crate) fn set_link(&mut self, frame: usize, li: usize, id: Option<u32>) {
        let n = self.layers.len();
        let links = &mut self.frames[frame].links;
        if links.is_empty() {
            if id.is_none() {
                return;
            }
            links.resize(n, None);
        }
        links[li] = id;
        if links.iter().all(Option::is_none) {
            links.clear();
        }
    }

    /// A link group id that no cel uses yet.
    pub(crate) fn new_link_id(&self) -> u32 {
        self.frames.iter().flat_map(|f| f.links.iter().flatten()).max().map_or(1, |m| m + 1)
    }

    /// Continues the frames of `range` for layer `li`, by the layer's mode: from the first frame of the range,
    /// each later frame takes its picture (copied, or shared with the first frame when linked).
    pub fn continue_layer(&mut self, li: usize, range: std::ops::Range<usize>) {
        let mode = self.layers[li].mode;
        if mode == FrameMode::Independent || range.len() < 2 {
            return;
        }
        let src = range.start;
        let image = self.frames[src].cels[li].clone();
        let group = (mode == FrameMode::Linked).then(|| {
            self.link_of(src, li).unwrap_or_else(|| {
                let id = self.new_link_id();
                self.set_link(src, li, Some(id));
                id
            })
        });
        for f in range.start + 1..range.end {
            self.frames[f].cels[li] = image.clone();
            self.set_link(f, li, group);
        }
    }

    /// Adds a frame after `frame` for a new frame in the sprite. Its cels follow each layer's mode: a copied
    /// layer takes a copy of `frame`'s picture, a linked layer joins `frame`'s link group, and a free layer is blank.
    /// Returns the index of the new frame.
    pub fn new_frame_after(&mut self, frame: usize) -> usize {
        let n = self.layers.len();
        let duration = self.frames[frame].duration;
        let mut cels: Vec<Arc<Image>> = blank_cels(self.w, self.h, n);
        let mut links: Vec<Option<u32>> = Vec::new();
        for li in 0..n {
            match self.layers[li].mode {
                FrameMode::Independent => {}
                FrameMode::Copied => cels[li] = self.frames[frame].cels[li].clone(),
                FrameMode::Linked => {
                    let id = self.link_of(frame, li).unwrap_or_else(|| {
                        let id = self.new_link_id();
                        self.set_link(frame, li, Some(id));
                        id
                    });
                    cels[li] = self.frames[frame].cels[li].clone();
                    if links.is_empty() {
                        links = vec![None; n];
                    }
                    links[li] = Some(id);
                }
            }
        }
        self.insert_frame_after(
            frame,
            Frame {
                duration,
                cels,
                hidden: Vec::new(),
                links,
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            },
        )
    }

    /// Copies the picture of linked cels in frame `from` to the other frames they are linked with.
    pub fn sync_links(&mut self, from: usize) {
        let links = self.frames[from].links.clone();
        for (li, link) in links.iter().enumerate() {
            let Some(id) = *link else { continue };
            let image = self.frames[from].cels[li].clone();
            for (f, fr) in self.frames.iter_mut().enumerate() {
                if f != from && fr.links.get(li).copied().flatten() == Some(id) {
                    fr.cels[li] = image.clone();
                }
            }
        }
    }

    /// Hides or shows layer `li` in `frame` only. The list stays empty while no layer is hidden there.
    pub fn toggle_layer_in_frame(&mut self, frame: usize, li: usize) {
        let n = self.layers.len();
        let hidden = &mut self.frames[frame].hidden;
        if hidden.is_empty() {
            hidden.resize(n, false);
        }
        hidden[li] = !hidden[li];
        if hidden.iter().all(|&h| !h) {
            hidden.clear();
        }
    }

    /// Visible layers of `frame` flattened into one image.
    #[cfg(test)]
    pub fn composite(&self, frame: usize) -> Image {
        self.composite_where(frame, |_| true)
    }

    /// The cel of layer `li` in `frame` as it is shown: with the layer's effects applied.
    pub fn shown_cel(&self, frame: usize, li: usize) -> std::borrow::Cow<'_, Image> {
        let cel = &self.frames[frame].cels[li];
        match self.layers.get(li) {
            Some(layer) if !layer.effects.is_empty() => {
                std::borrow::Cow::Owned(crate::effects::run_pipeline(&layer.effects, cel))
            }
            _ => std::borrow::Cow::Borrowed(cel),
        }
    }

    /// The layers the onion skin shows for `frame`: the visible ones that are marked for it.
    /// `only` limits the skin to one layer, for the current layer only.
    pub fn onion_composite(&self, frame: usize, only: Option<usize>) -> Image {
        self.composite_where(frame, |li| {
            only.is_none_or(|o| o == li) && self.layers[li].onion && !self.layers[li].reference
        })
    }

    /// The artwork of `frame`: its visible layers without the reference layers.
    pub fn artwork(&self, frame: usize) -> Image {
        self.composite_where(frame, |li| !self.layers[li].reference)
    }

    fn composite_where(&self, frame: usize, include: impl Fn(usize) -> bool) -> Image {
        self.composite_layers(frame, |li| include(li) && self.layer_shown(frame, li))
    }

    /// The layers `keep` accepts, bottom first, with what each one adds to the composite of `frame`: its cel
    /// before effects, its effects, and how it is blended. Blending them in order gives `composite`.
    pub fn blended_layers(&self, frame: usize, keep: impl Fn(usize) -> bool) -> Vec<BlendedLayer> {
        (0..self.layers.len())
            .filter(|&li| keep(li))
            .map(|li| BlendedLayer {
                index: li,
                cel: self.frames[frame].cels[li].clone(),
                filters: self.layers[li].effects.clone(),
                opacity: (self.layer_opacity(li) as u32 * self.frames[frame].cel_alpha(li) as u32 / 255) as u8,
                mode: self.layers[li].blend,
            })
            .collect()
    }

    /// Blends the cels of the layers `keep` accepts, bottom first.
    fn composite_layers(&self, frame: usize, keep: impl Fn(usize) -> bool) -> Image {
        let mut out = Image::new(self.w, self.h);
        for li in 0..self.layers.len() {
            if !keep(li) {
                continue;
            }
            let cel = self.shown_cel(frame, li);
            let cel_alpha = self.frames[frame].cel_alpha(li);
            let opacity = (self.layer_opacity(li) as u32 * cel_alpha as u32 / 255) as u8;
            let mode = self.layers[li].blend;
            for i in 0..out.pixel_count() {
                let s = cel.pixel(i);
                if s[3] > 0 {
                    let d = out.pixel(i);
                    out.set_pixel(i, blend(d, with_opacity(s, opacity), mode));
                }
            }
        }
        out
    }

    /// `composite` with the background colour underneath, without palette animation.
    #[cfg(test)]
    pub fn exported(&self, frame: usize) -> Image {
        self.exported_with_layers(frame, false, &[])
    }

    /// `exported` with the palette animation of `palette` applied, as exported to GIF.
    pub fn exported_animated(&self, frame: usize, palette: &[Rgba]) -> Image {
        self.exported_with_layers(frame, false, palette)
    }

    /// How palette animation shows `frame`: each colour it changes, mapped to the colour shown instead. The
    /// frame's own recolours come first, then the colour cycles as they stand when the frame starts.
    pub fn palette_map(&self, frame: usize, palette: &[Rgba]) -> std::collections::HashMap<Rgba, Rgba> {
        let mut map = crate::palette::recolour_map(palette, &self.frames[frame].recolours);
        let start: f64 = self.frames[..frame].iter().map(|f| f.duration as f64).sum();
        for (from, to) in crate::palette::cycle_map(palette, &self.palette_cycles, start) {
            map.entry(from).or_insert(to);
        }
        map
    }

    /// `exported`, optionally with the layers hidden by their eye toggle included, and with the palette
    /// animation of `palette` applied (none for an empty palette). Layers hidden in this frame only stay
    /// out either way.
    pub fn exported_with_layers(&self, frame: usize, include_hidden: bool, palette: &[Rgba]) -> Image {
        let mut img = if include_hidden {
            self.composite_layers(frame, |li| {
                !self.layers[li].reference && !self.frames[frame].hidden.get(li).copied().unwrap_or(false)
            })
        } else {
            self.artwork(frame)
        };
        let map = self.palette_map(frame, palette);
        if !map.is_empty() {
            img.map_pixels(|p| map.get(&p).copied().unwrap_or(p));
        }
        if let Some(bg) = self.background {
            img.map_pixels(|p| over(bg, p));
        }
        img
    }

    /// Composited colour of one pixel (for thumbnails and the eyedropper).
    pub fn sample(&self, frame: usize, x: i32, y: i32) -> Rgba {
        self.sample_where(frame, x, y, true)
    }

    /// `sample` without the reference layers: the artwork, as thumbnails show it.
    pub fn sample_artwork(&self, frame: usize, x: i32, y: i32) -> Rgba {
        self.sample_where(frame, x, y, false)
    }

    fn sample_where(&self, frame: usize, x: i32, y: i32, references: bool) -> Rgba {
        let mut c = CLEAR;
        for li in 0..self.layers.len() {
            if self.layer_shown(frame, li) && (references || !self.layers[li].reference) {
                let s = self.frames[frame].cels[li].get(x, y);
                if s[3] > 0 {
                    c = blend(c, with_opacity(s, self.layer_opacity(li)), self.layers[li].blend);
                }
            }
        }
        c
    }

    /// Smallest rectangle holding visible pixels on any layer or frame, or None if the sprite is empty.
    pub fn content_bounds(&self) -> Option<IRect> {
        self.frames.iter().flat_map(|f| &f.cels).filter_map(|c| c.content_bounds()).reduce(|a, b| {
            let x = a.x.min(b.x);
            let y = a.y.min(b.y);
            IRect::new(x, y, (a.x + a.w).max(b.x + b.w) - x, (a.y + a.h).max(b.y + b.h) - y)
        })
    }

    /// Like `map_cels`, but only the cels that `keep(frame, layer)` accepts change. The canvas is
    /// set to `w` by `h`, which the caller keeps as it is when only some cels change.
    pub fn map_cels_where(
        &mut self,
        w: usize,
        h: usize,
        keep: impl Fn(usize, usize) -> bool,
        f: impl Fn(&Image) -> Image,
    ) {
        for (fi, fr) in self.frames.iter_mut().enumerate() {
            for (li, c) in fr.cels.iter_mut().enumerate() {
                if keep(fi, li) {
                    *c = Arc::new(f(c.as_ref()));
                }
            }
        }
        self.w = w;
        self.h = h;
    }

    pub fn map_cels(&mut self, w: usize, h: usize, f: impl Fn(&Image) -> Image) {
        for fr in &mut self.frames {
            for c in &mut fr.cels {
                *c = Arc::new(f(c.as_ref()));
            }
        }
        self.w = w;
        self.h = h;
    }
}

/// Whole-pixel shifts for the lines of a slanted image, and how much wider or taller the result
/// needs to be. Line `i` moves by `(i - anchor) * amount / period`, rounded down, so no pixel is
/// ever blended. The shifts are returned relative to the smallest one, so nothing lands off the canvas.
pub fn slant_offsets(lines: usize, amount: i32, period: u32, anchor: usize) -> (Vec<i32>, i32) {
    let raw: Vec<i32> = (0..lines)
        .map(|i| ((i as i64 - anchor as i64) * amount as i64).div_euclid(period.max(1) as i64) as i32)
        .collect();
    let min = raw.iter().copied().min().unwrap_or(0);
    let max = raw.iter().copied().max().unwrap_or(0);
    (raw.into_iter().map(|v| v - min).collect(), max - min)
}

impl Image {
    /// Skews (`centred` false: the top or left edge stays put) or shears (`centred` true: the
    /// middle line stays put) the image one whole pixel at a time. Horizontal slants move each row
    /// sideways; vertical slants move each column up or down. Pixels are copied, never blended.
    pub fn slant(&self, amount: i32, period: u32, vertical: bool, centred: bool) -> Image {
        let (lines, len) = if vertical { (self.w, self.h) } else { (self.h, self.w) };
        let anchor = if centred { lines / 2 } else { 0 };
        let (offsets, extra) = slant_offsets(lines, amount, period, anchor);
        let extra = extra as usize;
        let (w, h) = if vertical { (self.w, self.h + extra) } else { (self.w + extra, self.h) };
        let mut out = Image::new(w, h);
        for (i, &off) in offsets.iter().enumerate() {
            for j in 0..len as i32 {
                let (sx, sy, dx, dy) =
                    if vertical { (i as i32, j, i as i32, j + off) } else { (j, i as i32, j + off, i as i32) };
                out.set(dx, dy, self.get(sx, sy));
            }
        }
        out
    }
}

/// Solves the eight unknowns of an 8×8 linear system given as rows of coefficients followed by the
/// right-hand side (Gauss-Jordan with partial pivoting). None when the system has no single answer.
fn solve_eight(mut a: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for col in 0..8 {
        let pivot = (col..8).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-9 {
            return None;
        }
        a.swap(col, pivot);
        for row in 0..8 {
            if row != col {
                let f = a[row][col] / a[col][col];
                for k in col..9 {
                    a[row][k] -= f * a[col][k];
                }
            }
        }
    }
    let mut x = [0.0; 8];
    for (i, xi) in x.iter_mut().enumerate() {
        *xi = a[i][8] / a[i][i];
    }
    Some(x)
}

/// The perspective transform (its ninth entry fixed at 1) that takes each `from` point to the
/// matching `to` point.
fn homography(from: [(f64, f64); 4], to: [(f64, f64); 4]) -> Option<[f64; 8]> {
    let mut a = [[0.0; 9]; 8];
    for i in 0..4 {
        let ((x, y), (u, v)) = (from[i], to[i]);
        a[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -x * u, -y * u, u];
        a[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -x * v, -y * v, v];
    }
    solve_eight(a)
}

/// Applies a homography to a point. None where the point maps to infinity.
fn project(h: &[f64; 8], x: f64, y: f64) -> Option<(f64, f64)> {
    let d = h[6] * x + h[7] * y + 1.0;
    if d.abs() < 1e-12 {
        return None;
    }
    Some(((h[0] * x + h[1] * y + h[2]) / d, (h[3] * x + h[4] * y + h[5]) / d))
}

impl Image {
    /// Maps the picture's corners (top-left, top-right, bottom-right, bottom-left) onto `dst`, a
    /// quadrilateral in pixels, with a perspective transform. Each output pixel takes the nearest
    /// source pixel, so edges stay hard. Returns the picture and its top-left corner.
    pub fn warped(&self, dst: [(f64, f64); 4]) -> Option<(Image, (i32, i32))> {
        let (w, h) = (self.w as f64, self.h as f64);
        let src = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        // Output pixels look back through the inverse: from the destination to the source.
        let inverse = homography(dst, src)?;
        let x0 = dst.iter().map(|p| p.0).fold(f64::INFINITY, f64::min).floor();
        let y0 = dst.iter().map(|p| p.1).fold(f64::INFINITY, f64::min).floor();
        let x1 = dst.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max).ceil();
        let y1 = dst.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max).ceil();
        let (ow, oh) = ((x1 - x0) as usize, (y1 - y0) as usize);
        if ow == 0 || oh == 0 || ow.saturating_mul(oh) > WARP_MAX_PIXELS {
            return None;
        }
        let mut out = Image::new(ow, oh);
        for y in 0..oh {
            for x in 0..ow {
                let (px, py) = (x0 + x as f64 + 0.5, y0 + y as f64 + 0.5);
                if let Some((sx, sy)) = project(&inverse, px, py) {
                    if sx >= 0.0 && sy >= 0.0 && sx < w && sy < h {
                        out.set_pixel(y * ow + x, self.get(sx as i32, sy as i32));
                    }
                }
            }
        }
        Some((out, (x0 as i32, y0 as i32)))
    }

    /// Scales to `w` by `h` with bilinear smoothing. Colours are mixed weighted by their alpha, so
    /// a transparent pixel does not darken its neighbours. Unlike `scaled`, the edges blend.
    pub fn scaled_smooth(&self, w: usize, h: usize) -> Image {
        let mut o = Image::new(w, h);
        if self.w == 0 || self.h == 0 || w == 0 || h == 0 {
            return o;
        }
        let axis = |i: usize, out: usize, size: usize| {
            let f = ((i as f64 + 0.5) * size as f64 / out as f64 - 0.5).max(0.0);
            let lo = f.floor();
            ((lo as usize), (lo as usize + 1).min(size - 1), f - lo)
        };
        for y in 0..h {
            let (y0, y1, ty) = axis(y, h, self.h);
            for x in 0..w {
                let (x0, x1, tx) = axis(x, w, self.w);
                let taps = [
                    (x0, y0, (1.0 - tx) * (1.0 - ty)),
                    (x1, y0, tx * (1.0 - ty)),
                    (x0, y1, (1.0 - tx) * ty),
                    (x1, y1, tx * ty),
                ];
                let (mut weight, mut r, mut g, mut b, mut a) = (0.0, 0.0, 0.0, 0.0, 0.0);
                for (sx, sy, t) in taps {
                    let p = self.pixel(sy * self.w + sx);
                    let k = t * p[3] as f64 / 255.0;
                    weight += k;
                    r += k * p[0] as f64;
                    g += k * p[1] as f64;
                    b += k * p[2] as f64;
                    a += t * p[3] as f64;
                }
                let c = if weight > 0.0 {
                    [
                        (r / weight).round() as u8,
                        (g / weight).round() as u8,
                        (b / weight).round() as u8,
                        a.round() as u8,
                    ]
                } else {
                    CLEAR
                };
                o.set_pixel(y * w + x, c);
            }
        }
        o
    }
}

impl Sprite {
    /// `r` cut down to the sprite; None when none of it is on the sprite.
    pub fn clip_to_sprite(&self, r: IRect) -> Option<IRect> {
        let x0 = r.x.max(0);
        let y0 = r.y.max(0);
        let x1 = (r.x + r.w).min(self.w as i32);
        let y1 = (r.y + r.h).min(self.h as i32);
        (x1 > x0 && y1 > y0).then(|| IRect::new(x0, y0, x1 - x0, y1 - y0))
    }

    /// Adds a slice covering `r`, cut to the sprite, with the first free "Slice" name. Returns its index, or
    /// None when none of `r` is on the sprite.
    pub fn add_slice(&mut self, r: IRect) -> Option<usize> {
        let rect = self.clip_to_sprite(r)?;
        let mut n = self.slices.len() + 1;
        let name = loop {
            let name = format!("Slice {n}");
            if !self.slices.iter().any(|s| s.name == name) {
                break name;
            }
            n += 1;
        };
        self.slices.push(Slice { name, rect, pivot: None, centre: None });
        Some(self.slices.len() - 1)
    }

    /// Deletes slice `i`, if there is one.
    pub fn remove_slice(&mut self, i: usize) {
        if i < self.slices.len() {
            self.slices.remove(i);
        }
    }

    /// Renames slice `i`; see `clean_slice_name` for what a name may be.
    pub fn rename_slice(&mut self, i: usize, name: &str) -> Result<(), String> {
        let name = clean_slice_name(name)?;
        let s = self.slices.get_mut(i).ok_or("There is no such slice")?;
        s.name = name;
        Ok(())
    }

    /// Sets slice `i` to `rect`, which must have a size and lie on the sprite, with its points, which must lie
    /// within it.
    pub fn set_slice(
        &mut self,
        i: usize,
        rect: IRect,
        pivot: Option<(i32, i32)>,
        centre: Option<(i32, i32)>,
    ) -> Result<(), String> {
        if rect.w <= 0 || rect.h <= 0 {
            return Err("A slice needs a width and a height".into());
        }
        if self.clip_to_sprite(rect) != Some(rect) {
            return Err("The slice is outside the sprite".into());
        }
        for (what, p) in [("pivot", pivot), ("centre", centre)] {
            if p.is_some_and(|p| !within(p, rect.w, rect.h)) {
                return Err(format!("The {what} is outside the slice"));
            }
        }
        let s = self.slices.get_mut(i).ok_or("There is no such slice")?;
        s.rect = rect;
        s.pivot = pivot;
        s.centre = centre;
        Ok(())
    }

    /// Resizes slice `i` to `r`, cut to the sprite. Its points stay where they were, moved in if the slice
    /// shrank past them.
    pub fn resize_slice(&mut self, i: usize, r: IRect) {
        let Some(rect) = self.clip_to_sprite(r) else { return };
        let Some(s) = self.slices.get_mut(i) else { return };
        let clamp = |p: (i32, i32)| (p.0.clamp(0, rect.w), p.1.clamp(0, rect.h));
        s.pivot = s.pivot.map(clamp);
        s.centre = s.centre.map(clamp);
        s.rect = rect;
    }

    /// Moves slice `i` by (`dx`, `dy`), keeping it on the sprite.
    pub fn move_slice(&mut self, i: usize, dx: i32, dy: i32) {
        let Some(s) = self.slices.get_mut(i) else { return };
        let r = s.rect;
        let x = (r.x + dx).clamp(0, (self.w as i32 - r.w).max(0));
        let y = (r.y + dy).clamp(0, (self.h as i32 - r.h).max(0));
        s.rect = IRect::new(x, y, r.w, r.h);
    }

    /// The topmost slice under `p`, if any.
    pub fn slice_at(&self, p: (i32, i32)) -> Option<usize> {
        self.slices.iter().rposition(|s| {
            let r = s.rect;
            p.0 >= r.x && p.0 < r.x + r.w && p.1 >= r.y && p.1 < r.y + r.h
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2×2 sprite with `n` frames, where frame `i` has its one pixel set to red `i` on layer 0.
    fn strip_of(n: usize) -> Sprite {
        let mut s = Sprite::new(2, 2);
        for i in 1..n {
            s.insert_frame_after(
                i - 1,
                Frame {
                    duration: 50,
                    cels: vec![Arc::new(Image::new(2, 2))],
                    hidden: Vec::new(),
                    links: Vec::new(),
                    recolours: Vec::new(),
                    grids: Vec::new(),
                    cel_opacity: Vec::new(),
                },
            );
        }
        for i in 0..n {
            s.cel_mut(i, 0).set(0, 0, [i as u8 + 1, 0, 0, 255]);
        }
        s
    }

    #[test]
    fn slices_are_cut_to_the_sprite_and_named_in_turn() {
        let mut s = Sprite::new(8, 8);
        let i = s.add_slice(IRect::new(-2, -2, 6, 6)).unwrap();
        assert_eq!(s.slices[i].rect, IRect::new(0, 0, 4, 4), "the part off the sprite is cut away");
        assert_eq!(s.slices[i].name, "Slice 1");
        let j = s.add_slice(IRect::new(4, 4, 4, 4)).unwrap();
        assert_eq!(s.slices[j].name, "Slice 2");
        assert!(s.add_slice(IRect::new(20, 20, 4, 4)).is_none(), "a slice off the sprite is refused");
    }

    #[test]
    fn the_topmost_slice_is_the_one_under_the_pointer() {
        let mut s = Sprite::new(8, 8);
        s.add_slice(IRect::new(0, 0, 6, 6));
        s.add_slice(IRect::new(2, 2, 4, 4));
        assert_eq!(s.slice_at((3, 3)), Some(1), "the later slice is on top");
        assert_eq!(s.slice_at((0, 0)), Some(0));
        assert_eq!(s.slice_at((7, 7)), None, "the far edge is outside a slice");
    }

    #[test]
    fn a_moved_slice_stays_on_the_sprite_and_keeps_its_size() {
        let mut s = Sprite::new(8, 8);
        s.add_slice(IRect::new(2, 2, 3, 3));
        s.move_slice(0, 10, -10);
        assert_eq!(s.slices[0].rect, IRect::new(5, 0, 3, 3));
        s.move_slice(0, -20, 0);
        assert_eq!(s.slices[0].rect, IRect::new(0, 0, 3, 3));
    }

    #[test]
    fn a_resized_slice_moves_its_points_in_and_set_slice_checks_them() {
        let mut s = Sprite::new(8, 8);
        s.add_slice(IRect::new(0, 0, 6, 6));
        s.set_slice(0, IRect::new(0, 0, 6, 6), Some((5, 5)), Some((1, 1))).unwrap();
        s.resize_slice(0, IRect::new(0, 0, 3, 3));
        assert_eq!(s.slices[0].pivot, Some((3, 3)), "the pivot moves in with the edge");
        assert_eq!(s.slices[0].centre, Some((1, 1)));
        assert!(s.set_slice(0, IRect::new(0, 0, 3, 3), Some((4, 0)), None).is_err(), "a pivot outside is refused");
        assert!(s.set_slice(0, IRect::new(6, 6, 4, 4), None, None).is_err(), "a slice off the sprite is refused");
        assert!(s.set_slice(0, IRect::new(0, 0, 0, 2), None, None).is_err(), "an empty slice is refused");
        assert_eq!(s.slices[0].rect, IRect::new(0, 0, 3, 3), "a refused change changes nothing");
    }

    #[test]
    fn a_slice_needs_a_name_and_keeps_at_most_its_limit() {
        let mut s = Sprite::new(8, 8);
        s.add_slice(IRect::new(0, 0, 2, 2));
        assert!(s.rename_slice(0, "   ").is_err());
        s.rename_slice(0, "  hero  ").unwrap();
        assert_eq!(s.slices[0].name, "hero");
        s.rename_slice(0, &"x".repeat(100)).unwrap();
        assert_eq!(s.slices[0].name.chars().count(), SLICE_NAME_MAX);
    }

    #[test]
    fn copied_frames_take_one_copy_then_go_their_own_way() {
        let mut s = strip_of(5);
        s.layers[0].mode = FrameMode::Copied;
        s.continue_layer(0, 1..4);
        assert_eq!(s.frames[2].cels[0], s.frames[1].cels[0]);
        assert_eq!(s.frames[3].cels[0], s.frames[1].cels[0]);
        assert_eq!(s.frames[4].cels[0].get(0, 0), [5, 0, 0, 255], "outside the range is untouched");
        s.cel_mut(2, 0).set(1, 1, [9, 9, 9, 255]);
        s.sync_links(2);
        assert_eq!(s.frames[3].cels[0].get(1, 1)[3], 0, "a copy doesn't follow the frame it came from");
    }

    #[test]
    fn linked_frames_share_one_picture() {
        let mut s = strip_of(5);
        s.layers[0].mode = FrameMode::Linked;
        s.continue_layer(0, 1..4);
        assert_eq!(s.link_of(1, 0), s.link_of(2, 0));
        assert_eq!(s.link_of(3, 0), s.link_of(1, 0));
        assert_eq!(s.link_of(4, 0), None);
        s.cel_mut(2, 0).set(1, 1, [9, 9, 9, 255]);
        s.sync_links(2);
        assert_eq!(s.frames[1].cels[0].get(1, 1), [9, 9, 9, 255], "an edit to one linked frame reaches the others");
        assert_eq!(s.frames[3].cels[0].get(1, 1), [9, 9, 9, 255]);
        assert_eq!(s.frames[0].cels[0].get(1, 1)[3], 0, "frames outside the link stay as they were");
    }

    #[test]
    fn independent_layers_are_not_continued() {
        let mut s = strip_of(3);
        s.continue_layer(0, 0..3);
        assert_eq!(s.frames[2].cels[0].get(0, 0), [3, 0, 0, 255]);
        assert!(s.frames[1].links.is_empty());
    }

    #[test]
    fn a_layer_hidden_in_one_frame_only_leaves_the_others() {
        let mut s = Sprite::new(2, 2);
        s.insert_layer(1, Layer::new("Top"), None);
        s.cel_mut(0, 0).set(0, 0, [255, 0, 0, 255]);
        s.insert_frame_after(
            0,
            Frame {
                duration: 50,
                cels: vec![Arc::new(Image::new(2, 2)), Arc::new(Image::new(2, 2))],
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            },
        );
        s.cel_mut(1, 0).set(0, 0, [255, 0, 0, 255]);
        s.toggle_layer_in_frame(1, 0);
        assert!(s.layer_shown(0, 0));
        assert!(!s.layer_shown(1, 0));
        assert_eq!(s.composite(0).get(0, 0)[3], 255);
        assert_eq!(s.composite(1).get(0, 0)[3], 0, "the hidden layer is gone from that frame");
        assert_eq!(s.sample(1, 0, 0)[3], 0);
        // Hiding a layer in the Layers list hides it everywhere, as before.
        s.layers[0].visible = false;
        assert!(!s.layer_shown(0, 0));
    }

    #[test]
    fn per_frame_hidden_layers_move_with_their_layers() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer::new("B"), None);
        s.insert_layer(2, Layer::new("C"), None);
        s.toggle_layer_in_frame(0, 0);
        s.move_block(0..1, 3);
        assert!(!s.layer_shown(0, 2), "layer A moved to the top with its hidden flag");
        assert!(s.layer_shown(0, 0));
        // Layers now run B, C, Layer 1 (hidden in frame 0). Swap B and C, then delete Layer 1.
        s.swap_blocks(0..1, 1..2);
        assert_eq!(s.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["C", "B", "Layer 1"]);
        assert!(!s.layer_shown(0, 2) && s.layer_shown(0, 0));
        s.remove_layer(2);
        assert_eq!(s.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["C", "B"]);
        assert!(s.layer_shown(0, 0) && s.layer_shown(0, 1));
    }

    #[test]
    fn tags_follow_the_frames_they_name() {
        let mut s = Sprite::new(1, 1);
        let f = s.frames[0].clone();
        for at in 0..3 {
            s.insert_frame_after(at, f.clone());
        }
        let walk = s.add_tag(1..4);
        assert_eq!(s.tag_range(walk), Some(1..4));
        // A frame inserted inside the tag grows it; one after the tag leaves it alone.
        s.insert_frame_after(2, f.clone());
        assert_eq!(s.tag_range(walk), Some(1..5));
        s.insert_frame_after(4, f.clone());
        assert_eq!(s.tag_range(walk), Some(1..5));
        // A frame removed before the tag moves it back; one removed inside shrinks it.
        s.remove_frame(0);
        assert_eq!(s.tag_range(walk), Some(0..4));
        s.remove_frame(1);
        assert_eq!(s.tag_range(walk), Some(0..3));
        // A tag left with no frames goes.
        let one = s.add_tag(2..3);
        s.remove_frame(2);
        assert_eq!(s.tag_range(one), None);
        assert_eq!(s.tags.len(), 1);
    }

    #[test]
    fn animations_split_the_frames_and_keep_their_order() {
        let mut s = Sprite::new(2, 2);
        s.insert_frame_after(
            0,
            Frame {
                duration: 50,
                cels: vec![Arc::new(Image::new(2, 2))],
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            },
        );
        let second = s.add_animation(70);
        assert_eq!(second, 2);
        assert_eq!(s.animations.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Animation 1", "Animation 2"]);
        assert_eq!(s.anim_of(1), 0);
        assert_eq!(s.anim_of(2), 1);
        assert_eq!(s.frames_of(0), 0..2);
        assert_eq!(s.frames_of(2), 2..3);
        // A frame inserted after the first animation's last frame stays in that animation.
        let idx = s.insert_frame_after(
            1,
            Frame {
                duration: 60,
                cels: vec![Arc::new(Image::new(2, 2))],
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            },
        );
        assert_eq!((idx, s.anim_of(idx)), (2, 0));
        assert_eq!(s.frames[3].duration, 70, "the second animation's frame moved along with it");
        // Removing the only frame of an animation removes the animation.
        s.remove_frame(3);
        assert_eq!(s.animations.len(), 1);
        assert_eq!(s.frames.len(), 3);
    }

    #[test]
    fn rotation_by_zero_keeps_the_image() {
        let mut img = Image::new(5, 4);
        img.set(1, 2, [255, 0, 0, 255]);
        assert_eq!(img.rotated_by(0.0), Some(img.clone()));
        assert_eq!(img.rotated_by(360.0), Some(img.clone()));
    }

    #[test]
    fn rotation_only_uses_colours_already_in_the_image() {
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        let mut img = Image::new(6, 5);
        for i in 0..img.pixel_count() {
            let c = if (i * 7) % 3 == 0 {
                red
            } else if i % 4 == 0 {
                blue
            } else {
                CLEAR
            };
            img.set_pixel(i, c);
        }
        for degrees in [17.0, 45.0, 90.0, 200.0] {
            let out = img.rotated_by(degrees).unwrap();
            assert_eq!((out.w, out.h), (img.w, img.h), "size is kept");
            assert!(out.pixels().all(|c| img.pixels().any(|p| p == c)), "no new colours at {degrees}°");
        }
    }

    #[test]
    fn a_square_turned_by_45_degrees_keeps_its_centre_and_loses_its_corners() {
        let red = [255, 0, 0, 255];
        let mut img = Image::new(8, 8);
        img.map_pixels(|_| red);
        let out = img.rotated_by(45.0).unwrap();
        assert_eq!(out.get(4, 4), red);
        assert_eq!(out.get(0, 0), CLEAR);
        assert_eq!(out.get(7, 7), CLEAR);
    }

    #[test]
    fn rotation_refuses_sprites_too_large_to_enlarge() {
        assert!(Image::new(300, 300).rotated_by(10.0).is_none());
    }

    #[test]
    fn a_skew_moves_each_row_by_whole_pixels_and_grows_the_canvas() {
        // Every row moves one more pixel than the row above, so the canvas gains one column.
        let (offsets, extra) = slant_offsets(4, 1, 1, 0);
        assert_eq!(offsets, vec![0, 1, 2, 3]);
        assert_eq!(extra, 3);
        let mut img = Image::new(2, 2);
        img.set(0, 0, [1, 1, 1, 255]);
        img.set(1, 0, [1, 1, 1, 255]);
        img.set(0, 1, [2, 2, 2, 255]);
        img.set(1, 1, [2, 2, 2, 255]);
        let out = img.slant(1, 1, false, false);
        assert_eq!((out.w, out.h), (3, 2));
        assert_eq!(out.get(0, 0), [1, 1, 1, 255]);
        assert_eq!(out.get(1, 0), [1, 1, 1, 255]);
        assert_eq!(out.get(0, 1), CLEAR, "the row that moved right leaves a gap at the left");
        assert_eq!(out.get(1, 1), [2, 2, 2, 255]);
        assert_eq!(out.get(2, 1), [2, 2, 2, 255]);
    }

    #[test]
    fn a_shear_keeps_the_middle_line_still() {
        // Four lines, shifted by (i - 2) * 1 / 2 rounded down: -1, -1, 0, 0. The middle two stay put.
        let (offsets, extra) = slant_offsets(4, 1, 2, 2);
        assert_eq!(offsets, vec![0, 0, 1, 1]);
        assert_eq!(extra, 1);
        let mut img = Image::new(1, 4);
        for y in 0..4 {
            img.set(0, y, [y as u8 + 1, 0, 0, 255]);
        }
        let out = img.slant(1, 2, false, true);
        assert_eq!((out.w, out.h), (2, 4));
        // Rows 0 and 1 stay in the left column, rows 2 and 3 lean into the right one.
        assert_eq!(out.get(0, 0), [1, 0, 0, 255]);
        assert_eq!(out.get(0, 1), [2, 0, 0, 255]);
        assert_eq!(out.get(1, 2), [3, 0, 0, 255]);
        assert_eq!(out.get(1, 3), [4, 0, 0, 255]);
        assert_eq!(out.get(0, 2), CLEAR);
    }

    #[test]
    fn a_vertical_skew_only_copies_pixels_it_already_had() {
        let mut img = Image::new(3, 2);
        img.set(0, 0, [5, 5, 5, 255]);
        img.set(2, 1, [7, 7, 7, 255]);
        let out = img.slant(-1, 1, true, false);
        assert_eq!((out.w, out.h), (3, 4));
        let colours: Vec<_> = out.pixels().filter(|p| p[3] != 0).collect();
        assert_eq!(colours.len(), 2, "no pixel is added or blended");
        assert!(colours.iter().all(|p| *p == [5, 5, 5, 255] || *p == [7, 7, 7, 255]));
    }

    #[test]
    fn rotate_round_trip() {
        let mut img = Image::new(3, 2);
        img.set(2, 0, [1, 2, 3, 255]);
        assert_eq!(img.rotated_cw().rotated_ccw(), img);
        assert_eq!(img.rotated_cw().get(1, 2), [1, 2, 3, 255]);
    }

    #[test]
    fn background_sits_under_the_artwork() {
        let mut s = Sprite::new(2, 1);
        s.cel_mut(0, 0).set(0, 0, [10, 20, 30, 128]);
        s.background = Some([200, 200, 200, 255]);
        let out = s.exported(0);
        assert_eq!(out.get(1, 0), [200, 200, 200, 255]);
        assert_eq!(out.get(0, 0)[3], 255, "an opaque background makes the export opaque");
        assert_ne!(out.get(0, 0), [200, 200, 200, 255]);
        assert_eq!(s.composite(0).get(1, 0), CLEAR, "the editor's composite stays unchanged");
    }

    #[test]
    fn a_reference_layer_shows_on_the_canvas_but_not_in_the_artwork() {
        let mut s = Sprite::new(2, 1);
        s.cel_mut(0, 0).set(0, 0, [1, 2, 3, 255]);
        s.insert_layer(1, Layer { reference: true, ..Layer::new("Ref") }, None);
        s.cel_mut(0, 1).set(1, 0, [9, 9, 9, 255]);
        assert_eq!(s.composite(0).get(1, 0), [9, 9, 9, 255], "the canvas shows it");
        assert_eq!(s.sample(0, 1, 0), [9, 9, 9, 255], "the eyedropper can pick from it");
        assert_eq!(s.artwork(0).get(1, 0)[3], 0);
        assert_eq!(s.exported(0).get(1, 0)[3], 0, "exports leave it out");
        assert_eq!(s.exported_with_layers(0, true, &[]).get(1, 0)[3], 0, "even with hidden layers included");
        assert_eq!(s.onion_composite(0, None).get(1, 0)[3], 0, "the onion skin leaves it out");
        assert_eq!(s.sample_artwork(0, 1, 0)[3], 0, "thumbnails leave it out");
        assert!(s.layer_locked(1), "it can't be painted on");
        s.flatten();
        assert_eq!(s.frames[0].cels[0].get(1, 0)[3], 0, "flattening drops it");
        assert_eq!(s.frames[0].cels[0].get(0, 0), [1, 2, 3, 255]);
    }

    #[test]
    fn palette_animation_shows_in_the_animated_export() {
        let mut s = Sprite::new(3, 1);
        let f = s.frames[0].clone();
        s.insert_frame_after(0, f);
        let (a, b, c) = ([10, 0, 0, 255], [20, 0, 0, 255], [30, 0, 0, 255]);
        for fr in 0..2 {
            s.cel_mut(fr, 0).set(0, 0, a);
            s.cel_mut(fr, 0).set(1, 0, b);
            s.cel_mut(fr, 0).set(2, 0, c);
            s.frames[fr].duration = 100;
        }
        let palette = [a, b, c];
        s.frames[1].recolours = vec![(0, [99, 99, 99, 255])];
        s.palette_cycles = vec![PaletteCycle { from: 1, to: 2, step_ms: 100 }];

        let first = s.exported_animated(0, &palette);
        assert_eq!((first.get(0, 0), first.get(1, 0), first.get(2, 0)), (a, b, c), "nothing has moved yet");
        let second = s.exported_animated(1, &palette);
        assert_eq!(second.get(0, 0), [99, 99, 99, 255], "the frame's recolour");
        assert_eq!((second.get(1, 0), second.get(2, 0)), (c, b), "the cycle has taken one step by 100 ms");
        assert_eq!(s.exported(1).get(0, 0), a, "the plain export keeps the real colours");
    }

    #[test]
    fn shrinking_averages_and_gives_blocky_art_back_exactly() {
        let mut img = Image::new(4, 2);
        for y in 0..2 {
            for x in 0..2 {
                img.set(x, y, [200, 10, 10, 255]);
                img.set(x + 2, y, [10, 10, 200, 255]);
            }
        }
        let small = img.shrunk(2, 1);
        assert_eq!(small.to_pixels(), vec![[200, 10, 10, 255], [10, 10, 200, 255]]);
        let mut dot = Image::new(2, 2);
        dot.set(0, 0, [80, 80, 80, 255]);
        assert_eq!(dot.shrunk(1, 1).get(0, 0), [80, 80, 80, 64], "a clear pixel thins the alpha, not the colour");
    }

    #[test]
    fn scale_keeps_pixel_edges() {
        let mut img = Image::new(2, 2);
        img.set(1, 0, [1, 2, 3, 255]);
        let big = img.scaled(4, 4);
        assert_eq!(big.get(2, 0), [1, 2, 3, 255]);
        assert_eq!(big.get(3, 1), [1, 2, 3, 255]);
        assert_eq!(big.get(0, 0), CLEAR);
        assert_eq!(big.get(0, 3), CLEAR);
    }

    #[test]
    fn content_bounds_span_every_cel() {
        let mut img = Image::new(6, 6);
        assert_eq!(img.content_bounds(), None);
        img.set(1, 2, [9, 9, 9, 255]);
        assert_eq!(img.content_bounds(), Some(IRect::new(1, 2, 1, 1)));

        let mut sprite = Sprite::new(6, 6);
        sprite.cel_mut(0, 0).set(1, 2, [9, 9, 9, 255]);
        sprite.layers.push(Layer::new("top"));
        sprite.frames[0].cels.push(Arc::new(Image::new(6, 6)));
        std::sync::Arc::make_mut(&mut sprite.frames[0].cels[1]).set(4, 5, [9, 9, 9, 255]);
        assert_eq!(sprite.content_bounds(), Some(IRect::new(1, 2, 4, 4)));
        assert_eq!(Sprite::new(3, 3).content_bounds(), None);
    }

    #[test]
    fn the_onion_skin_shows_only_the_layers_marked_for_it() {
        let mut s = Sprite::new(2, 2);
        s.insert_layer(1, Layer::new("Top"), None);
        s.cel_mut(0, 0).set(0, 0, [255, 0, 0, 255]);
        s.cel_mut(0, 1).set(1, 1, [0, 255, 0, 255]);
        assert_eq!(s.onion_composite(0, None).get(0, 0)[3], 255, "both layers are marked by default");
        s.layers[0].onion = false;
        assert_eq!(s.onion_composite(0, None).get(0, 0)[3], 0, "the bottom layer is left out");
        s.layers[0].onion = true;
        assert_eq!(s.onion_composite(0, Some(1)).get(0, 0)[3], 0, "only the layer given is shown");
        assert_eq!(s.onion_composite(0, Some(1)).get(1, 1)[3], 255, "and it is shown");
        assert_eq!(s.onion_composite(0, None).get(1, 1)[3], 255, "the top layer still shows");
        assert_eq!(s.composite(0).get(0, 0)[3], 255, "the frame itself still shows every layer");
    }
}

#[cfg(test)]
mod transform_tests {
    use super::*;

    const RED: Rgba = [255, 0, 0, 255];
    const BLUE: Rgba = [0, 0, 255, 255];

    fn two_by_two() -> Image {
        let mut img = Image::new(2, 2);
        img.set(0, 0, RED);
        img.set(1, 0, BLUE);
        img.set(0, 1, BLUE);
        img.set(1, 1, RED);
        img
    }

    #[test]
    fn a_warp_onto_the_picture_s_own_corners_changes_nothing() {
        let img = two_by_two();
        let (out, at) = img.warped([(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)]).unwrap();
        assert_eq!(at, (0, 0));
        assert_eq!(out, img);
    }

    #[test]
    fn a_warp_onto_a_bigger_square_doubles_each_pixel() {
        let (out, _) = two_by_two().warped([(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]).unwrap();
        assert_eq!((out.w, out.h), (4, 4));
        assert_eq!(out.get(1, 1), RED);
        assert_eq!(out.get(3, 1), BLUE);
        assert_eq!(out.get(0, 3), BLUE);
    }

    #[test]
    fn a_warp_reports_where_its_picture_lands() {
        let (out, at) = two_by_two().warped([(3.0, 1.0), (5.0, 1.0), (5.0, 3.0), (3.0, 3.0)]).unwrap();
        assert_eq!(at, (3, 1));
        assert_eq!(out.get(0, 0), RED);
    }

    #[test]
    fn a_flat_quadrilateral_is_refused() {
        assert!(two_by_two().warped([(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (3.0, 3.0)]).is_none());
    }

    #[test]
    fn a_smooth_scale_blends_the_edge_between_two_colours() {
        let mut img = Image::new(2, 1);
        img.set(0, 0, [0, 0, 0, 255]);
        img.set(1, 0, [255, 255, 255, 255]);
        let out = img.scaled_smooth(4, 1);
        assert!(out.get(1, 0)[0] > 0 && out.get(1, 0)[0] < 128, "near the dark end");
        assert!(out.get(2, 0)[0] > 128 && out.get(2, 0)[0] < 255, "near the light end");
        assert!(out.get(2, 0)[0] > out.get(1, 0)[0]);
    }

    #[test]
    fn a_smooth_scale_does_not_darken_next_to_transparency() {
        let mut img = Image::new(2, 1);
        img.set(0, 0, RED);
        let out = img.scaled_smooth(3, 1);
        let mid = out.get(1, 0);
        assert_eq!([mid[0], mid[1], mid[2]], [255, 0, 0], "the colour is still red");
        assert!(mid[3] > 0 && mid[3] < 255, "and it fades out");
    }

    #[test]
    fn a_cel_map_changes_only_the_cels_it_keeps() {
        let mut s = Sprite::new(2, 2);
        s.layers.push(Layer::new("Top"));
        for f in &mut s.frames {
            f.cels.push(Arc::new(Image::new(2, 2)));
        }
        s.cel_mut(0, 0).set(0, 0, RED);
        s.cel_mut(0, 1).set(0, 0, RED);
        s.map_cels_where(2, 2, |_, layer| layer == 1, |c| c.flipped_h());
        assert_eq!(s.cel(0, 0).get(0, 0), RED, "the bottom layer is kept");
        assert_eq!(s.cel(0, 1).get(1, 0), RED, "the top layer is flipped");
    }
}

#[cfg(test)]
mod changed_rect_tests {
    use super::*;

    #[test]
    fn only_the_tiles_that_changed_are_reported() {
        let mut a = Image::new(40, 20);
        a.set(1, 1, [9, 9, 9, 255]);
        // A copy shares every tile, so nothing differs.
        let mut b = a.clone();
        assert_eq!(b.changed_rect(&a), None);
        // Changing one pixel copies its tile; the rectangle is that tile, clipped to the image.
        b.set(35, 17, [1, 2, 3, 255]);
        assert_eq!(b.changed_rect(&a), Some(Rect::new(32, 16, 8, 4)));
        // Changes in two tiles give the rectangle covering both.
        b.set(0, 0, [4, 4, 4, 255]);
        assert_eq!(b.changed_rect(&a), Some(Rect::new(0, 0, 40, 20)));
    }
}

#[cfg(test)]
mod image_storage_tests {
    use super::*;

    #[test]
    fn a_blank_image_takes_no_tile_memory_however_big() {
        let img = Image::new(2048, 2048);
        assert_eq!(img.stored_bytes(), 0);
        assert_eq!(img.pixel(2047 * 2048 + 2047), CLEAR);
    }

    #[test]
    fn painting_one_pixel_stores_one_tile_and_an_undo_copy_shares_the_rest() {
        let mut img = Image::new(2048, 2048);
        img.set(100, 100, [9, 9, 9, 255]);
        assert_eq!(img.stored_bytes(), TILE_BYTES);
        let before = img.clone();
        img.set(1000, 1000, [1, 2, 3, 255]);
        assert_eq!(img.stored_bytes(), 2 * TILE_BYTES);
        assert_eq!(before.stored_bytes(), TILE_BYTES);
        assert_eq!(before.get(1000, 1000), CLEAR, "the earlier copy keeps its old pixels");
        assert_eq!(img.get(100, 100), [9, 9, 9, 255]);
        let shared: Vec<_> = img.stored_tiles().collect();
        assert!(
            before.stored_tiles().all(|p| shared.contains(&p)),
            "the earlier copy shares the tile it did not change"
        );
    }

    #[test]
    fn pixels_round_trip_at_odd_sizes_and_outside_the_edges_is_clear() {
        let (w, h) = (17, 5);
        let px: Vec<Rgba> = (0..w * h).map(|i| if i % 3 == 0 { [i as u8, 1, 2, 255] } else { CLEAR }).collect();
        let img = Image::from_pixels(w, h, px.clone());
        assert_eq!(img.to_pixels(), px);
        assert_eq!(img.get(16, 4), px[4 * 17 + 16]);
        assert_eq!(img.get(17, 0), CLEAR);
        assert_eq!(img.get(0, 5), CLEAR);
    }

    #[test]
    fn map_pixels_copies_only_the_tiles_that_change() {
        let mut img = Image::new(64, 64);
        img.set(0, 0, [5, 5, 5, 255]);
        let before = img.clone();
        img.map_pixels(|p| if p == CLEAR { CLEAR } else { [0, 0, 0, 255] });
        assert_eq!(img.stored_bytes(), TILE_BYTES, "clear tiles stay unallocated");
        assert_eq!(img.get(0, 0), [0, 0, 0, 255]);
        assert_ne!(before, img);
    }

    #[test]
    fn an_erased_image_equals_a_blank_one() {
        let mut img = Image::new(32, 32);
        img.set(3, 3, [1, 1, 1, 255]);
        img.set(3, 3, CLEAR);
        assert_eq!(img, Image::new(32, 32));
    }
}
