//! Sprite document: a stack of layers across animation frames. Each
//! (frame, layer) pair owns one RGBA image ("cel") the size of the sprite.

pub type Rgba = [u8; 4];
pub const CLEAR: Rgba = [0, 0, 0, 0];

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

/// Straight-alpha "source over destination".
pub fn over(d: Rgba, s: Rgba) -> Rgba {
    let sa = s[3] as u32;
    if sa == 255 || d[3] == 0 {
        return s;
    }
    if sa == 0 {
        return d;
    }
    let da = d[3] as u32 * (255 - sa) / 255;
    let oa = sa + da;
    let ch = |i: usize| ((s[i] as u32 * sa + d[i] as u32 * da) / oa) as u8;
    [ch(0), ch(1), ch(2), oa as u8]
}

/// Integer rectangle in document coordinates.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct IRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl IRect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    /// Inclusive rectangle spanning two corner points.
    pub fn from_points(a: (i32, i32), b: (i32, i32)) -> Self {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        Self::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1)
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn intersect(&self, o: &IRect) -> IRect {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = (self.x + self.w).min(o.x + o.w);
        let y1 = (self.y + self.h).min(o.y + o.h);
        IRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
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
fn with_opacity(s: Rgba, opacity: u8) -> Rgba {
    [s[0], s[1], s[2], (s[3] as u32 * opacity as u32 / 255) as u8]
}

#[derive(Clone, PartialEq, Debug)]
pub struct Frame {
    pub duration: u32,
    /// One cel per layer, index 0 is the bottom layer.
    pub cels: Vec<Image>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    pub layers: Vec<Layer>,
    pub frames: Vec<Frame>,
}

impl Sprite {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            layers: vec![Layer::new("Layer 1")],
            frames: vec![Frame { duration: 100, cels: vec![Image::new(w, h)] }],
        }
    }

    pub fn from_image(img: Image) -> Self {
        let (w, h) = (img.w, img.h);
        Self { w, h, layers: vec![Layer::new("Layer 1")], frames: vec![Frame { duration: 100, cels: vec![img] }] }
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

    pub fn unique_layer_name(&self) -> String {
        let mut n = self.layers.len() + 1;
        loop {
            let name = format!("Layer {n}");
            if !self.layers.iter().any(|l| l.name == name) {
                return name;
            }
            n += 1;
        }
    }

    pub fn insert_layer(&mut self, at: usize, layer: Layer, cels: Option<Vec<Image>>) {
        self.layers.insert(at, layer);
        for (fi, f) in self.frames.iter_mut().enumerate() {
            let cel = match &cels {
                Some(c) => c[fi].clone(),
                None => Image::new(self.w, self.h),
            };
            f.cels.insert(at, cel);
        }
    }

    pub fn remove_layer(&mut self, at: usize) {
        self.layers.remove(at);
        for f in &mut self.frames {
            f.cels.remove(at);
        }
    }

    pub fn swap_layers(&mut self, a: usize, b: usize) {
        self.layers.swap(a, b);
        for f in &mut self.frames {
            f.cels.swap(a, b);
        }
    }

    /// Composites layer `at` onto the layer below it and removes it.
    pub fn merge_down(&mut self, at: usize) {
        if at == 0 {
            return;
        }
        let opacity = self.layers[at].opacity;
        for f in &mut self.frames {
            let mut top = f.cels[at].clone();
            for p in &mut top.px {
                *p = with_opacity(*p, opacity);
            }
            f.cels[at - 1].stamp(&top, 0, 0);
        }
        self.remove_layer(at);
    }

    /// Moves layer `from` to index `to`, shifting the layers in between.
    pub fn move_layer(&mut self, from: usize, to: usize) {
        let l = self.layers.remove(from);
        self.layers.insert(to, l);
        for f in &mut self.frames {
            let c = f.cels.remove(from);
            f.cels.insert(to, c);
        }
    }

    pub fn move_frame(&mut self, from: usize, to: usize) {
        let f = self.frames.remove(from);
        self.frames.insert(to, f);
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

// ------------------------------------------------------------ rasterising

/// Bresenham line through integer points, calling `plot` for each.
pub fn line(a: (i32, i32), b: (i32, i32), mut plot: impl FnMut(i32, i32)) {
    let (mut x0, mut y0) = a;
    let dx = (b.0 - x0).abs();
    let sx = if x0 < b.0 { 1 } else { -1 };
    let dy = -(b.1 - y0).abs();
    let sy = if y0 < b.1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        plot(x0, y0);
        if x0 == b.0 && y0 == b.1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

pub fn rect_outline(r: IRect, mut plot: impl FnMut(i32, i32)) {
    if r.is_empty() {
        return;
    }
    let (x1, y1) = (r.x + r.w - 1, r.y + r.h - 1);
    for x in r.x..=x1 {
        plot(x, r.y);
        plot(x, y1);
    }
    for y in r.y..=y1 {
        plot(r.x, y);
        plot(x1, y);
    }
}

/// Ellipse outline inscribed in `r`, sampled per column and per row so the
/// outline stays connected for any aspect ratio.
pub fn ellipse_outline(r: IRect, mut plot: impl FnMut(i32, i32)) {
    if r.is_empty() {
        return;
    }
    let (x0, y0) = (r.x as f32, r.y as f32);
    let (x1, y1) = ((r.x + r.w - 1) as f32, (r.y + r.h - 1) as f32);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    if rx < 0.5 || ry < 0.5 {
        rect_outline(r, plot);
        return;
    }
    for x in r.x..r.x + r.w {
        let t = ((x as f32 - cx) / rx).clamp(-1.0, 1.0);
        let o = ry * (1.0 - t * t).sqrt();
        plot(x, (cy - o + 0.5).floor() as i32);
        plot(x, (cy + o - 0.5).ceil() as i32);
    }
    for y in r.y..r.y + r.h {
        let t = ((y as f32 - cy) / ry).clamp(-1.0, 1.0);
        let o = rx * (1.0 - t * t).sqrt();
        plot((cx - o + 0.5).floor() as i32, y);
        plot((cx + o - 0.5).ceil() as i32, y);
    }
}

/// 4-connected flood fill of the region matching the colour at (x, y).
/// Every fully transparent colour counts as the same colour.
pub fn flood_fill(img: &mut Image, x: i32, y: i32, color: Rgba, limit: Option<IRect>) {
    let bounds = img_bounds(img);
    let inside = move |px: i32, py: i32| bounds.contains(px, py) && limit.is_none_or(|r| r.contains(px, py));
    if !inside(x, y) {
        return;
    }
    let same = |a: Rgba, b: Rgba| a == b || (a[3] == 0 && b[3] == 0);
    let target = img.get(x, y);
    if same(target, color) {
        return;
    }
    let mut seen = vec![false; img.w * img.h];
    let mut stack = vec![(x, y)];
    while let Some((px, py)) = stack.pop() {
        if !inside(px, py) {
            continue;
        }
        let i = py as usize * img.w + px as usize;
        if seen[i] || !same(img.px[i], target) {
            continue;
        }
        seen[i] = true;
        img.px[i] = color;
        stack.extend([(px + 1, py), (px - 1, py), (px, py + 1), (px, py - 1)]);
    }
}

/// Replaces every pixel matching the colour at (x, y), anywhere in the image
/// (inside `limit` if given). Fully transparent colours all match each other.
pub fn replace_color(img: &mut Image, x: i32, y: i32, color: Rgba, limit: Option<IRect>) {
    if !img.in_bounds(x, y) || limit.is_some_and(|r| !r.contains(x, y)) {
        return;
    }
    let target = img.get(x, y);
    let same = |a: Rgba| a == target || (a[3] == 0 && target[3] == 0);
    let w = img.w;
    for (i, p) in img.px.iter_mut().enumerate() {
        let (px, py) = ((i % w) as i32, (i / w) as i32);
        if same(*p) && limit.is_none_or(|r| r.contains(px, py)) {
            *p = color;
        }
    }
}

/// Offsets (relative to the brush centre) covered by a brush of `size`
/// pixels: square for sizes 1–2, round from 3 up (3 is a plus shape).
pub fn brush_offsets(size: i32) -> Vec<(i32, i32)> {
    let n = size.clamp(1, 64);
    let c = (n - 1) as f32 / 2.0;
    let limit = (n as f32 / 2.0).powi(2) - 0.5;
    let lo = -((n - 1) / 2);
    let mut v = Vec::with_capacity((n * n) as usize);
    for j in 0..n {
        for i in 0..n {
            let (fx, fy) = (i as f32 - c, j as f32 - c);
            if n <= 2 || fx * fx + fy * fy <= limit {
                v.push((lo + i, lo + j));
            }
        }
    }
    v
}

/// For a closed outline, the horizontal span (y, min x, max x) of each row.
pub fn row_spans(points: &[(i32, i32)]) -> Vec<(i32, i32, i32)> {
    let mut rows: std::collections::BTreeMap<i32, (i32, i32)> = std::collections::BTreeMap::new();
    for &(x, y) in points {
        let e = rows.entry(y).or_insert((x, x));
        e.0 = e.0.min(x);
        e.1 = e.1.max(x);
    }
    rows.into_iter().map(|(y, (a, b))| (y, a, b)).collect()
}

/// Constrains the end point of a line from `a` to horizontal, vertical or 45°.
pub fn snap_45(a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (ax, ay) = (dx.abs(), dy.abs());
    if ax > 2 * ay {
        (b.0, a.1)
    } else if ay > 2 * ax {
        (a.0, b.1)
    } else {
        let m = ax.max(ay);
        (a.0 + m * dx.signum(), a.1 + m * dy.signum())
    }
}

pub fn line_points(a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    line(a, b, |x, y| v.push((x, y)));
    v
}

fn img_bounds(img: &Image) -> IRect {
    IRect::new(0, 0, img.w as i32, img.h as i32)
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
    fn fill_respects_limit() {
        let mut img = Image::new(4, 4);
        flood_fill(&mut img, 0, 0, [9, 9, 9, 255], Some(IRect::new(0, 0, 2, 2)));
        assert_eq!(img.px.iter().filter(|p| p[3] == 255).count(), 4);
    }

    #[test]
    fn merge_down_composites() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer::new("Top"), None);
        s.cel_mut(0, 1).set(0, 0, [255, 0, 0, 255]);
        s.merge_down(1);
        assert_eq!(s.layers.len(), 1);
        assert_eq!(s.cel(0, 0).get(0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn opacity_scales_compositing() {
        let mut s = Sprite::new(1, 1);
        s.cel_mut(0, 0).set(0, 0, [200, 100, 50, 255]);
        s.layers[0].opacity = 128;
        assert_eq!(s.composite(0).get(0, 0)[3], 128);
        assert_eq!(s.sample(0, 0, 0)[3], 128);
    }

    #[test]
    fn move_layer_and_frame() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer::new("B"), None);
        s.insert_layer(2, Layer::new("C"), None);
        s.move_layer(0, 2);
        let names: Vec<_> = s.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["B", "C", "Layer 1"]);
        s.frames.push(Frame { duration: 7, cels: vec![Image::new(1, 1); 3] });
        s.move_frame(1, 0);
        assert_eq!(s.frames[0].duration, 7);
    }

    #[test]
    fn brush_shapes() {
        assert_eq!(brush_offsets(1), vec![(0, 0)]);
        assert_eq!(brush_offsets(2).len(), 4);
        // Size 3 is a plus, size 4 a 12-pixel disc.
        assert_eq!(brush_offsets(3).len(), 5);
        assert!(!brush_offsets(3).contains(&(-1, -1)));
        assert_eq!(brush_offsets(4).len(), 12);
    }

    #[test]
    fn global_replace_ignores_connectivity() {
        let mut img = Image::new(3, 1);
        img.set(1, 0, [1, 1, 1, 255]);
        replace_color(&mut img, 0, 0, [9, 9, 9, 255], None);
        assert_eq!(img.get(2, 0), [9, 9, 9, 255]);
        assert_eq!(img.get(1, 0), [1, 1, 1, 255]);
    }

    #[test]
    fn line_snapping() {
        assert_eq!(snap_45((0, 0), (10, 2)), (10, 0));
        assert_eq!(snap_45((0, 0), (1, 9)), (0, 9));
        assert_eq!(snap_45((0, 0), (6, -5)), (6, -6));
    }

    #[test]
    fn ellipse_is_symmetric() {
        let mut pts = Vec::new();
        ellipse_outline(IRect::new(0, 0, 9, 6), |x, y| pts.push((x, y)));
        for &(x, y) in &pts {
            assert!(pts.contains(&(8 - x, y)) && pts.contains(&(x, 5 - y)));
        }
    }
}
