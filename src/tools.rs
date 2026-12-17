//! Tools: the tool list, what each tool does on the canvas, and the
//! rasterising they use (lines, rectangles, ellipses, fills).

use crate::app::App;
use crate::core::{IRect, Rgba, CLEAR};
use crate::doc::Image;
use crate::icons::Icon;
use crate::platform::Input;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Pencil,
    Eraser,
    Fill,
    Picker,
    Line,
    Rectangle,
    Ellipse,
    Freehand,
    Polygon,
    Spray,
    Airbrush,
    Gradient,
    Outline,
    Move,
    Hand,
}

impl Tool {
    pub const ALL: [Tool; 16] = [
        Tool::Select,
        Tool::Pencil,
        Tool::Eraser,
        Tool::Fill,
        Tool::Picker,
        Tool::Line,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Freehand,
        Tool::Polygon,
        Tool::Spray,
        Tool::Airbrush,
        Tool::Gradient,
        Tool::Outline,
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
            Tool::Line => Icon::Line,
            Tool::Rectangle => Icon::Rectangle,
            Tool::Ellipse => Icon::Ellipse,
            Tool::Freehand => Icon::Freehand,
            Tool::Polygon => Icon::Polygon,
            Tool::Spray => Icon::Spray,
            Tool::Airbrush => Icon::Airbrush,
            Tool::Gradient => Icon::Gradient,
            Tool::Outline => Icon::Outline,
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
            Tool::Line => "Line (L)",
            Tool::Rectangle => "Rectangle (U)",
            Tool::Ellipse => "Ellipse (O)",
            Tool::Freehand => "Freehand (F)",
            Tool::Polygon => "Polygon (P)",
            Tool::Spray => "Spray (S)",
            Tool::Airbrush => "Airbrush (A)",
            Tool::Gradient => "Gradient (D)",
            Tool::Outline => "Outline (T)",
            Tool::Move => "Move (V)",
            Tool::Hand => "Hand (H)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ShapeKind {
    Line,
    Rect,
    Ellipse,
}

pub enum Drag {
    /// Pencil/eraser stroke. With pixel-perfect on, `base` is the cel before
    /// the stroke and `trail` the recent points, so L-shaped corners can be undone.
    Paint {
        color: Rgba,
        last: (i32, i32),
        button: usize,
        trail: Vec<(i32, i32)>,
        base: Option<Image>,
    },
    Shape {
        kind: ShapeKind,
        start: (i32, i32),
        base: Image,
        color: Rgba,
        button: usize,
    },
    Select {
        start: (i32, i32),
        button: usize,
    },
    Move {
        start: (i32, i32),
        orig: (i32, i32),
        button: usize,
    },
    Pan {
        start: (i32, i32),
        pan0: (f32, f32),
        button: usize,
    },
    Pick {
        secondary: bool,
        button: usize,
    },
    /// A freehand shape: the path so far. Releasing closes it back to its start.
    Freehand {
        points: Vec<(i32, i32)>,
        color: Rgba,
        button: usize,
    },
    /// An airbrush stroke in progress: it builds up while held.
    Airbrush {
        color: Rgba,
        button: usize,
    },
    /// A spray in progress: its colour and the random state that places the dots.
    Spray {
        color: Rgba,
        seed: u32,
        button: usize,
    },
    /// A gradient being dragged out from `start`, over the picture as it was before.
    Gradient {
        start: (i32, i32),
        base: Image,
        from: Rgba,
        to: Rgba,
        button: usize,
    },
}

impl Drag {
    pub fn button(&self) -> usize {
        match self {
            Drag::Paint { button, .. }
            | Drag::Shape { button, .. }
            | Drag::Select { button, .. }
            | Drag::Move { button, .. }
            | Drag::Pan { button, .. }
            | Drag::Pick { button, .. }
            | Drag::Freehand { button, .. }
            | Drag::Spray { button, .. }
            | Drag::Airbrush { button, .. }
            | Drag::Gradient { button, .. } => *button,
        }
    }
}

/// A polygon being built with clicks: its points so far, and the picture from
/// before its first point (restored if it is cancelled).
pub struct PolygonDraft {
    pub pts: Vec<(i32, i32)>,
    pub base: Image,
    pub color: Rgba,
}

/// One step of a xorshift random generator (the state must not be zero).
fn next_rand(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}

/// Calls `plot` for every pixel inside the polygon (even-odd rule), row by row.
/// The outline is closed from the last point back to the first.
pub fn polygon_fill(points: &[(i32, i32)], mut plot: impl FnMut(i32, i32)) {
    if points.len() < 3 {
        return;
    }
    let y0 = points.iter().map(|p| p.1).min().unwrap_or(0);
    let y1 = points.iter().map(|p| p.1).max().unwrap_or(0);
    for y in y0..=y1 {
        let mut xs = Vec::new();
        for i in 0..points.len() {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            if a.1 == b.1 || y < a.1.min(b.1) || y >= a.1.max(b.1) {
                continue;
            }
            let x = a.0 as f64 + (y - a.1) as f64 * (b.0 - a.0) as f64 / (b.1 - a.1) as f64;
            xs.push(x.round() as i32);
        }
        xs.sort_unstable();
        for pair in xs.windows(2).step_by(2) {
            for x in pair[0]..=pair[1] {
                plot(x, y);
            }
        }
    }
}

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

impl App {
    /// Whether painting on the current layer is refused, because it is locked or hidden in this frame.
    pub(crate) fn layer_blocked(&mut self) -> bool {
        if self.doc.layers[self.layer].locked {
            self.set_status("The current layer is locked");
            return true;
        }
        let hidden = !self.doc.layer_shown(self.frame, self.layer);
        if hidden {
            self.set_status("The current layer is hidden in this frame");
        }
        hidden
    }

    pub(crate) fn pick(&mut self, p: (i32, i32), secondary: bool) {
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

    pub(crate) fn shape_rect(start: (i32, i32), p: (i32, i32), square: bool) -> IRect {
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
        let tool = if inp.alt
            && matches!(
                self.tool,
                Tool::Pencil
                    | Tool::Fill
                    | Tool::Line
                    | Tool::Rectangle
                    | Tool::Ellipse
                    | Tool::Freehand
                    | Tool::Polygon
            ) {
            Tool::Picker
        } else {
            self.tool
        };
        match tool {
            Tool::Pencil | Tool::Eraser => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let c = if tool == Tool::Eraser { CLEAR } else { color };
                let base = (tool == Tool::Pencil && self.pixel_perfect && self.brush == 1).then(|| self.cel().clone());
                let pts = match self.last_paint {
                    Some(last) if inp.shift => line_points(last, p),
                    _ => vec![p],
                };
                let mut trail = Vec::new();
                self.paint_points(&pts, c, &mut trail, base.as_ref());
                self.drag = Some(Drag::Paint { color: c, last: p, button, trail, base });
            }
            Tool::Fill => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let limit = self.selection;
                let (f, l) = (self.frame, self.layer);
                for (x, y) in self.mirrored(p.0, p.1) {
                    let cel = self.doc.cel_mut(f, l);
                    if self.contiguous {
                        flood_fill(cel, x, y, color, limit);
                    } else {
                        replace_color(cel, x, y, color, limit);
                    }
                }
            }
            Tool::Picker => {
                self.pick(p, button == 1);
                self.drag = Some(Drag::Pick { secondary: button == 1, button });
            }
            Tool::Line | Tool::Rectangle | Tool::Ellipse => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let base = self.cel().clone();
                let kind = match tool {
                    Tool::Line => ShapeKind::Line,
                    Tool::Rectangle => ShapeKind::Rect,
                    _ => ShapeKind::Ellipse,
                };
                self.drag = Some(Drag::Shape { kind, start: p, base, color, button });
                self.canvas_drag(p, mouse, inp.shift);
            }
            Tool::Freehand => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                self.stamp(p.0, p.1, color);
                self.drag = Some(Drag::Freehand { points: vec![p], color, button });
            }
            Tool::Polygon => {
                if self.layer_blocked() {
                    return;
                }
                if self.polygon.is_none() {
                    self.push_undo();
                    self.polygon = Some(PolygonDraft { pts: Vec::new(), base: self.cel().clone(), color });
                }
                let Some(draft) = self.polygon.as_mut() else { return };
                // Clicking the first point closes the shape; a double-click finishes it.
                let closes = draft.pts.len() > 1 && draft.pts.first() == Some(&p);
                if !closes && draft.pts.last() != Some(&p) {
                    draft.pts.push(p);
                }
                if inp.double || closes {
                    self.finish_polygon();
                } else {
                    self.redraw_polygon();
                }
            }
            Tool::Airbrush => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                self.airbrush_at(p, color);
                self.drag = Some(Drag::Airbrush { color, button });
            }
            Tool::Spray => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let mut seed = ((p.0 as u32).wrapping_mul(2_654_435_761) ^ (p.1 as u32).wrapping_mul(40_503)) | 1;
                self.spray_at(p, color, &mut seed);
                self.drag = Some(Drag::Spray { color, seed, button });
            }
            Tool::Gradient => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                let base = self.cel().clone();
                self.drag = Some(Drag::Gradient { start: p, base, from: self.primary, to: self.secondary, button });
                self.canvas_drag(p, mouse, inp.shift);
            }
            Tool::Outline => {
                if self.layer_blocked() {
                    return;
                }
                self.push_undo();
                self.outline_shapes(color);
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
            Drag::Paint { color, last, trail, base, .. } => {
                if *last != p {
                    let pts = line_points(*last, p);
                    self.paint_points(&pts[1..], *color, trail, base.as_ref());
                    *last = p;
                }
            }
            Drag::Shape { kind, start, base, color, .. } => {
                *self.cel_mut() = base.clone();
                let c = *color;
                if *kind == ShapeKind::Line {
                    let end = if shift { snap_45(*start, p) } else { p };
                    for (x, y) in line_points(*start, end) {
                        self.stamp(x, y, c);
                    }
                } else {
                    let r = Self::shape_rect(*start, p, shift);
                    let mut outline = Vec::new();
                    if *kind == ShapeKind::Ellipse {
                        ellipse_outline(r, |x, y| outline.push((x, y)));
                    } else {
                        rect_outline(r, |x, y| outline.push((x, y)));
                    }
                    if self.fill_shapes {
                        for (y, x0, x1) in row_spans(&outline) {
                            for x in x0..=x1 {
                                self.put(x, y, c);
                            }
                        }
                    }
                    for (x, y) in outline {
                        self.stamp(x, y, c);
                    }
                }
            }
            Drag::Freehand { points, color, .. } => {
                if let Some(&last) = points.last() {
                    if last != p {
                        for (x, y) in line_points(last, p).into_iter().skip(1) {
                            self.stamp(x, y, *color);
                        }
                        points.push(p);
                    }
                }
            }
            Drag::Airbrush { color, .. } => {
                let c = *color;
                self.airbrush_at(p, c);
            }
            Drag::Spray { color, seed, .. } => {
                let c = *color;
                self.spray_at(p, c, seed);
            }
            Drag::Gradient { start, base, from, to, .. } => {
                let (s, e) = (*start, p);
                let (dx, dy) = ((e.0 - s.0) as f64, (e.1 - s.1) as f64);
                let len2 = dx * dx + dy * dy;
                let (from, to) = (*from, *to);
                *self.cel_mut() = base.clone();
                let area = self.selection.unwrap_or(self.doc.bounds());
                for y in area.y..area.y + area.h {
                    for x in area.x..area.x + area.w {
                        // Position along the drag, 0 at the start and 1 at the end.
                        let t = if len2 == 0.0 {
                            0.0
                        } else {
                            (((x - s.0) as f64 * dx + (y - s.1) as f64 * dy) / len2).clamp(0.0, 1.0)
                        };
                        let mix = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round() as u8;
                        let c = [mix(from[0], to[0]), mix(from[1], to[1]), mix(from[2], to[2]), mix(from[3], to[3])];
                        self.cel_mut().set(x, y, c);
                    }
                }
            }
            Drag::Select { start, .. } => {
                let r = IRect::from_points(*start, p).intersect(&self.doc.bounds());
                self.selection = if p == *start || r.is_empty() { None } else { Some(r) };
            }
            Drag::Move { start, orig, .. } => {
                let (dx, dy) = (self.snap_coord(p.0 - start.0), self.snap_coord(p.1 - start.1));
                if let Some(f) = &mut self.floating {
                    f.x = orig.0 + dx;
                    f.y = orig.1 + dy;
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

    /// Adds a soft dab of `c` around `p`: strongest at the centre, fading to nothing
    /// at the edge of a disc that grows with the brush size. Each dab is blended over
    /// what is there, so holding still builds the colour up.
    fn airbrush_at(&mut self, p: (i32, i32), c: Rgba) {
        const FLOW: f64 = 0.08;
        let r = 2 * self.brush + 2;
        for dy in -r..=r {
            for dx in -r..=r {
                let d = ((dx * dx + dy * dy) as f64).sqrt();
                if d > r as f64 {
                    continue;
                }
                let alpha = (c[3] as f64 * (1.0 - d / r as f64) * FLOW).round() as u8;
                if alpha == 0 {
                    continue;
                }
                let src = [c[0], c[1], c[2], alpha];
                for (x, y) in self.mirrored(p.0 + dx, p.1 + dy) {
                    let dst = self.cel().get(x, y);
                    self.plot(x, y, crate::core::over(dst, src));
                }
            }
        }
    }

    /// Scatters dots of `c` at random within a disc around `p`. The disc grows with
    /// the brush size, and so does the number of dots.
    fn spray_at(&mut self, p: (i32, i32), c: Rgba, seed: &mut u32) {
        let r = 3 * self.brush;
        for _ in 0..6 * self.brush * self.brush {
            let dx = (next_rand(seed) % (2 * r as u32 + 1)) as i32 - r;
            let dy = (next_rand(seed) % (2 * r as u32 + 1)) as i32 - r;
            if dx * dx + dy * dy <= r * r {
                self.put(p.0 + dx, p.1 + dy, c);
            }
        }
    }

    /// Paints `c` on the transparent pixels next to the picture's opaque pixels
    /// (including diagonally), so the shapes get a one-pixel outline. The shapes
    /// themselves don't change.
    fn outline_shapes(&mut self, c: Rgba) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let cel = self.cel().clone();
        let mut edge = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if cel.get(x, y)[3] != 0 {
                    continue;
                }
                let touches = (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| {
                        let (nx, ny) = (x + dx, y + dy);
                        nx >= 0 && ny >= 0 && nx < w && ny < h && cel.get(nx, ny)[3] != 0
                    })
                });
                if touches {
                    edge.push((x, y));
                }
            }
        }
        for (x, y) in edge {
            self.plot(x, y, c);
        }
    }

    /// Draws the outline through `pts` with the brush, closed back to the first
    /// point when `closed` is set. Drawing again over the same pixels is harmless.
    fn draw_outline(&mut self, pts: &[(i32, i32)], closed: bool, c: Rgba) {
        if let [only] = pts {
            self.stamp(only.0, only.1, c);
            return;
        }
        for w in pts.windows(2) {
            for (x, y) in line_points(w[0], w[1]) {
                self.stamp(x, y, c);
            }
        }
        if closed && pts.len() > 2 {
            for (x, y) in line_points(pts[pts.len() - 1], pts[0]) {
                self.stamp(x, y, c);
            }
        }
    }

    /// Shows the polygon in progress: its picture so far plus the outline of its points.
    fn redraw_polygon(&mut self) {
        let Some(draft) = self.polygon.take() else { return };
        *self.cel_mut() = draft.base.clone();
        self.draw_outline(&draft.pts, false, draft.color);
        self.polygon = Some(draft);
    }

    /// Completes the polygon in progress: closed, and filled when Filled is on.
    pub(crate) fn finish_polygon(&mut self) {
        let Some(draft) = self.polygon.take() else { return };
        *self.cel_mut() = draft.base;
        self.draw_outline(&draft.pts, true, draft.color);
        if self.fill_shapes {
            polygon_fill(&draft.pts, |x, y| self.put(x, y, draft.color));
        }
    }

    /// Drops the polygon in progress, and its undo step, so the picture is as it was.
    pub(crate) fn cancel_polygon(&mut self) {
        if let Some(draft) = self.polygon.take() {
            *self.cel_mut() = draft.base;
            self.undo.pop();
        }
    }

    /// Ends a freehand shape: the path closes back to its start, filled when Filled is on.
    fn close_freehand(&mut self, points: &[(i32, i32)], c: Rgba) {
        self.draw_outline(points, true, c);
        if self.fill_shapes {
            polygon_fill(points, |x, y| self.put(x, y, c));
        }
    }

    pub fn canvas_release(&mut self) {
        let freehand = match &self.drag {
            Some(Drag::Freehand { points, color, .. }) => Some((points.clone(), *color)),
            _ => None,
        };
        if let Some((points, color)) = freehand {
            self.close_freehand(&points, color);
        }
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;

    fn input() -> Input {
        Input::default()
    }

    #[test]
    fn spray_scatters_dots_within_its_radius() {
        let mut app = sketch_app();
        app.tool = Tool::Spray;
        let inp = input();
        app.canvas_press(0, (6, 6), (0, 0), &inp);
        for _ in 0..5 {
            app.canvas_drag((6, 6), (0, 0), false);
        }
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        let mut marks = 0;
        for y in 0..12 {
            for x in 0..12 {
                if cel.get(x, y) != CLEAR {
                    marks += 1;
                    assert!((x - 6).pow(2) + (y - 6).pow(2) <= 9, "({x}, {y}) is outside the spray radius");
                }
            }
        }
        assert!(marks > 0, "the spray leaves dots");
    }

    #[test]
    fn gradient_runs_from_primary_to_secondary_along_the_drag() {
        let mut app = sketch_app();
        app.tool = Tool::Gradient;
        app.primary = [255, 0, 0, 255];
        app.secondary = [0, 0, 255, 255];
        let inp = input();
        app.canvas_press(0, (0, 0), (0, 0), &inp);
        app.canvas_drag((10, 0), (0, 0), false);
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(0, 3), [255, 0, 0, 255]);
        assert_eq!(cel.get(10, 3), [0, 0, 255, 255]);
        assert_eq!(cel.get(5, 3), [128, 0, 128, 255], "halfway is the mix");
    }

    #[test]
    fn outline_rings_the_shapes_without_changing_them() {
        let mut app = sketch_app();
        app.tool = Tool::Outline;
        app.primary = [7, 7, 7, 255];
        for y in 2..4 {
            for x in 2..4 {
                app.doc.cel_mut(0, 0).set(x, y, [1, 2, 3, 255]);
            }
        }
        app.canvas_press(0, (0, 0), (0, 0), &input());
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(1, 1), [7, 7, 7, 255], "diagonal neighbour is outlined");
        assert_eq!(cel.get(4, 3), [7, 7, 7, 255], "side neighbour is outlined");
        assert_eq!(cel.get(2, 2), [1, 2, 3, 255], "the shape is untouched");
        assert_eq!(cel.get(0, 0), CLEAR, "far pixels stay clear");
    }

    #[test]
    fn airbrush_is_strongest_in_the_middle_and_builds_up_while_held() {
        let mut app = sketch_app();
        app.tool = Tool::Airbrush;
        let inp = input();
        app.canvas_press(0, (6, 6), (0, 0), &inp);
        let once = app.doc.cel(0, 0).get(6, 6)[3];
        for _ in 0..9 {
            app.canvas_drag((6, 6), (0, 0), false);
        }
        app.canvas_release();
        let cel = app.doc.cel(0, 0);
        let centre = cel.get(6, 6)[3];
        assert!(once > 0 && once < 255, "one dab is partial");
        assert!(centre > once, "holding still builds the colour up");
        assert!(cel.get(9, 6)[3] < centre, "the edge is softer than the centre");
        assert_eq!(cel.get(0, 0)[3], 0, "far pixels stay clear");
    }

    fn sketch_app() -> App {
        let mut app = App::new();
        app.doc = crate::doc::Sprite::new(12, 12);
        app.layer = 0;
        app.frame = 0;
        app
    }

    #[test]
    fn polygon_clicks_build_a_closed_outline() {
        let mut app = sketch_app();
        app.tool = Tool::Polygon;
        let inp = input();
        for p in [(1, 1), (9, 1), (9, 9), (1, 9)] {
            app.canvas_press(0, p, (0, 0), &inp);
        }
        assert!(app.polygon.is_some(), "still drawing until it is closed");
        app.canvas_press(0, (1, 1), (0, 0), &inp);
        assert!(app.polygon.is_none());
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(5, 1), app.primary, "top edge");
        assert_eq!(cel.get(1, 5), app.primary, "closing edge back to the first point");
        assert_eq!(cel.get(5, 5), CLEAR, "not filled unless Filled is on");
    }

    #[test]
    fn polygon_fills_when_asked_and_a_double_click_finishes() {
        let mut app = sketch_app();
        app.tool = Tool::Polygon;
        app.fill_shapes = true;
        let inp = input();
        for p in [(1, 1), (9, 1), (5, 9)] {
            app.canvas_press(0, p, (0, 0), &inp);
        }
        let mut double = input();
        double.double = true;
        app.canvas_press(0, (5, 9), (0, 0), &double);
        assert!(app.polygon.is_none());
        assert_eq!(app.doc.cel(0, 0).get(5, 4), app.primary, "inside is filled");
        assert_eq!(app.doc.cel(0, 0).get(0, 0), CLEAR, "outside is untouched");
    }

    #[test]
    fn cancelling_a_polygon_restores_the_picture_and_its_undo_step() {
        let mut app = sketch_app();
        app.tool = Tool::Polygon;
        let before = app.doc.cel(0, 0).px.clone();
        let undo_steps = app.undo.len();
        let inp = input();
        app.canvas_press(0, (2, 2), (0, 0), &inp);
        app.canvas_press(0, (8, 2), (0, 0), &inp);
        app.cancel_polygon();
        assert!(app.polygon.is_none());
        assert_eq!(app.doc.cel(0, 0).px, before);
        assert_eq!(app.undo.len(), undo_steps);
    }

    #[test]
    fn freehand_closes_back_to_its_start_and_fills_when_asked() {
        let mut app = sketch_app();
        app.tool = Tool::Freehand;
        app.fill_shapes = true;
        let inp = input();
        app.canvas_press(0, (2, 2), (0, 0), &inp);
        for p in [(8, 2), (8, 8), (2, 8)] {
            app.canvas_drag(p, (0, 0), false);
        }
        app.canvas_release();
        assert!(app.drag.is_none());
        let cel = app.doc.cel(0, 0);
        assert_eq!(cel.get(5, 5), app.primary, "filled");
        assert_eq!(cel.get(2, 5), app.primary, "the closing edge back to the start is drawn");
    }

    #[test]
    fn polygon_fill_covers_the_inside_only() {
        let mut inside = Vec::new();
        polygon_fill(&[(0, 0), (6, 0), (0, 6)], |x, y| inside.push((x, y)));
        assert!(inside.contains(&(1, 1)));
        assert!(!inside.contains(&(5, 5)));
        assert!(!inside.contains(&(-1, 0)));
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
    fn pixel_perfect_removes_l_corners() {
        let mut app = App::new();
        app.pixel_perfect = true;
        // (0,0) -> (1,0) -> (1,1) makes an L; the corner (1,0) is dropped.
        app.canvas_press(0, (0, 0), (0, 0), &input());
        app.canvas_drag((1, 0), (0, 0), false);
        app.canvas_drag((1, 1), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.cel().get(1, 0), CLEAR);
        assert_eq!(app.cel().get(1, 1), app.primary);
    }

    #[test]
    fn mirror_and_brush_size() {
        let mut app = App::new();
        app.mirror_x = true;
        app.brush = 2;
        app.canvas_press(0, (0, 0), (0, 0), &input());
        app.canvas_release();
        // 2px brush at (0,0) covers (0..=1, 0..=1); mirrored to x 62..=63.
        assert_eq!(app.cel().get(1, 1), app.primary);
        assert_eq!(app.cel().get(62, 0), app.primary);
        assert_eq!(app.cel().get(63, 1), app.primary);
    }

    #[test]
    fn filled_rectangle_and_line_tool() {
        let mut app = App::new();
        app.tool = Tool::Rectangle;
        app.fill_shapes = true;
        app.canvas_press(0, (2, 2), (0, 0), &input());
        app.canvas_drag((5, 5), (0, 0), false);
        app.canvas_release();
        assert_eq!(app.cel().get(3, 4), app.primary);
        app.tool = Tool::Line;
        app.canvas_press(0, (10, 10), (0, 0), &input());
        app.canvas_drag((20, 12), (0, 0), true);
        app.canvas_release();
        assert_eq!(app.cel().get(20, 10), app.primary, "shift snaps to horizontal");
        assert_eq!(app.cel().get(20, 12), CLEAR);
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
    fn fill_respects_limit() {
        let mut img = Image::new(4, 4);
        flood_fill(&mut img, 0, 0, [9, 9, 9, 255], Some(IRect::new(0, 0, 2, 2)));
        assert_eq!(img.px.iter().filter(|p| p[3] == 255).count(), 4);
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
