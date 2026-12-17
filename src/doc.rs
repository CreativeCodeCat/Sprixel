//! Sprite document: a stack of layers across animation frames. Each
//! (frame, layer) pair owns one RGBA image ("cel") the size of the sprite.

use crate::core::{over, IRect, Rgba, CLEAR};

#[derive(Clone, PartialEq, Debug)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Rgba>,
}

impl Image {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![CLEAR; w * h] }
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h
    }

    pub fn get(&self, x: i32, y: i32) -> Rgba {
        if self.in_bounds(x, y) {
            self.px[y as usize * self.w + x as usize]
        } else {
            CLEAR
        }
    }

    pub fn set(&mut self, x: i32, y: i32, c: Rgba) {
        if self.in_bounds(x, y) {
            self.px[y as usize * self.w + x as usize] = c;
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

    /// Nearest-neighbour resample to w×h, which keeps pixel edges sharp.
    pub fn scaled(&self, w: usize, h: usize) -> Image {
        let mut o = Image::new(w, h);
        if self.w == 0 || self.h == 0 {
            return o;
        }
        for y in 0..h {
            let sy = y * self.h / h;
            for x in 0..w {
                o.px[y * w + x] = self.px[sy * self.w + x * self.w / w];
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
}

impl Layer {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), visible: true, opacity: 255 }
    }
}

/// `s` with its alpha scaled by a layer opacity.
pub(crate) fn with_opacity(s: Rgba, opacity: u8) -> Rgba {
    [s[0], s[1], s[2], (s[3] as u32 * opacity as u32 / 255) as u8]
}

#[derive(Clone, PartialEq, Debug)]
pub struct Frame {
    pub duration: u32,
    /// One cel per layer, index 0 is the bottom layer.
    pub cels: Vec<Image>,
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
    /// Colour behind the artwork in the editor and in exports; None is transparent.
    pub background: Option<Rgba>,
    /// Guide lines shown on the canvas. They are not saved in the file.
    pub guides: Vec<Guide>,
}

impl Sprite {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            layers: vec![Layer::new("Layer 1")],
            frames: vec![Frame { duration: 100, cels: vec![Image::new(w, h)] }],
            background: None,
            guides: Vec::new(),
        }
    }

    pub fn from_image(img: Image) -> Self {
        let (w, h) = (img.w, img.h);
        Self {
            w,
            h,
            layers: vec![Layer::new("Layer 1")],
            frames: vec![Frame { duration: 100, cels: vec![img] }],
            background: None,
            guides: Vec::new(),
        }
    }

    pub fn bounds(&self) -> IRect {
        IRect::new(0, 0, self.w as i32, self.h as i32)
    }

    pub fn cel(&self, frame: usize, layer: usize) -> &Image {
        &self.frames[frame].cels[layer]
    }

    pub fn cel_mut(&mut self, frame: usize, layer: usize) -> &mut Image {
        &mut self.frames[frame].cels[layer]
    }

    /// Visible layers of `frame` flattened into one image.
    pub fn composite(&self, frame: usize) -> Image {
        let mut out = Image::new(self.w, self.h);
        for (li, layer) in self.layers.iter().enumerate() {
            if !layer.visible {
                continue;
            }
            let cel = &self.frames[frame].cels[li];
            for (d, s) in out.px.iter_mut().zip(&cel.px) {
                if s[3] > 0 {
                    *d = over(*d, with_opacity(*s, layer.opacity));
                }
            }
        }
        out
    }

    /// `composite` with the background colour underneath, as exported to PNG, GIF and sprite sheets.
    pub fn exported(&self, frame: usize) -> Image {
        let mut img = self.composite(frame);
        if let Some(bg) = self.background {
            for p in &mut img.px {
                *p = over(bg, *p);
            }
        }
        img
    }

    /// Composited colour of one pixel (for thumbnails and the eyedropper).
    pub fn sample(&self, frame: usize, x: i32, y: i32) -> Rgba {
        let mut c = CLEAR;
        for (li, layer) in self.layers.iter().enumerate() {
            if layer.visible {
                let s = self.frames[frame].cels[li].get(x, y);
                if s[3] > 0 {
                    c = over(c, with_opacity(s, layer.opacity));
                }
            }
        }
        c
    }

    /// Smallest rectangle holding visible pixels on any layer or frame, or None if the sprite is empty.
    pub fn content_bounds(&self) -> Option<IRect> {
        self.frames.iter().flat_map(|f| &f.cels).filter_map(Image::content_bounds).reduce(|a, b| {
            let x = a.x.min(b.x);
            let y = a.y.min(b.y);
            IRect::new(x, y, (a.x + a.w).max(b.x + b.w) - x, (a.y + a.h).max(b.y + b.h) - y)
        })
    }

    pub fn map_cels(&mut self, w: usize, h: usize, f: impl Fn(&Image) -> Image) {
        for fr in &mut self.frames {
            for c in &mut fr.cels {
                *c = f(c);
            }
        }
        self.w = w;
        self.h = h;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        sprite.frames[0].cels.push(Image::new(6, 6));
        sprite.frames[0].cels[1].set(4, 5, [9, 9, 9, 255]);
        assert_eq!(sprite.content_bounds(), Some(IRect::new(1, 2, 4, 4)));
        assert_eq!(Sprite::new(3, 3).content_bounds(), None);
    }
}
