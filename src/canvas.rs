//! The sprite viewport: zoom, pan, screen↔sprite mapping, drawing the
//! sprite with its overlays, and canvas mouse input.

use crate::animation::OnionMode;
use crate::app::App;
use crate::core::{blend, mix, over, rgba_to_u32, Rect, Rgba, CLEAR};
use crate::doc::Guide;
use crate::doc::{with_opacity, BlendedLayer, Image};
use crate::effects::{run_pipeline, Filter};
use crate::platform::CursorStyle;
use crate::renderer::{Picture, SpriteLayers};
use crate::tools::Tool;
use crate::ui::{Ctx, WHITE};
use std::rc::Rc;
use std::sync::Arc;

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

impl App {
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

    /// Screen pixels per sprite pixel across: the zoom times the display aspect ratio.
    pub fn pixel_scale_x(&self) -> f32 {
        self.zoom * self.pixel_aspect as f32
    }

    /// Screen position of the sprite's top-left corner.
    pub fn origin(&self) -> (i32, i32) {
        let half_x = |n: usize| (n as f32 * self.pixel_scale_x() / 2.0).floor() as i32;
        let half_y = |n: usize| (n as f32 * self.zoom / 2.0).floor() as i32;
        (
            self.view.x + self.view.w / 2 - half_x(self.doc.w) + self.pan.0.round() as i32,
            self.view.y + self.view.h / 2 - half_y(self.doc.h) + self.pan.1.round() as i32,
        )
    }

    pub fn screen_to_doc(&self, mx: i32, my: i32) -> (i32, i32) {
        let (ox, oy) = self.origin();
        let to_x = |d: i32| (d as f32 / self.pixel_scale_x()).floor() as i32;
        let to_y = |d: i32| (d as f32 / self.zoom).floor() as i32;
        (to_x(mx - ox), to_y(my - oy))
    }
}

/// Width of the ruler strips along the top and left edges, in logical pixels.
const RULER: i32 = 16;

/// Gap between the two panes of a split canvas, in logical pixels.
const PANE_GAP: i32 = 4;
/// Narrowest pane a split canvas will draw; below this it shows one pane.
const PANE_MIN: i32 = 120;

pub(crate) fn canvas_view(app: &mut App, c: &mut Ctx, r: Rect) {
    let th = c.th;
    c.cv.panel(r, 6, th.canvas, th.border);
    if app.start_page {
        crate::ui::start_page(app, c, r.inset(1));
        return;
    }
    let area = r.inset(1);
    if !app.split_view || area.w < PANE_MIN * 2 + PANE_GAP {
        canvas_pane(app, c, area, false);
        return;
    }
    let half = (area.w - PANE_GAP) / 2;
    let left = Rect::new(area.x, area.y, half, area.h);
    let right = Rect::new(area.x + half + PANE_GAP, area.y, area.w - half - PANE_GAP, area.h);
    c.cv.fill(Rect::new(area.x + half, area.y, PANE_GAP, area.h), th.border);
    // Hovering the other pane makes it active, so its input and zoom apply to it. Not while dragging.
    if app.drag.is_none() && app.guide_drag.is_none() {
        let over_other = if app.active_pane == 0 { c.hover(right) } else { c.hover(left) };
        if over_other {
            app.switch_pane();
        }
    }
    let left_active = app.active_pane == 0;
    canvas_pane(app, c, left, !left_active);
    canvas_pane(app, c, right, left_active);
}

/// Draws one pane of the canvas. An inactive pane is drawn with its own zoom and
/// pan, and takes no input.
fn canvas_pane(app: &mut App, c: &mut Ctx, area: Rect, inactive: bool) {
    let live = inactive.then(|| {
        let saved = (app.zoom, app.pan, app.view);
        let (z, pan) = app.other_view;
        app.zoom = z;
        app.pan = pan;
        saved
    });
    let view = area;
    // With rulers on, the sprite area starts after the strips.
    let rulers = app.show_rulers && view.w > RULER * 2 && view.h > RULER * 2;
    let content = if rulers { Rect::new(view.x + RULER, view.y + RULER, view.w - RULER, view.h - RULER) } else { view };
    // The sprite works in physical pixels so each sprite pixel covers whole
    // screen pixels at any UI scale.
    let view_p = c.cv.sr(content);
    app.view = view_p;
    if app.fit_pending && !inactive && content.w > 0 && content.h > 0 {
        app.zoom_fit();
        app.fit_pending = false;
    }

    let old = c.cv.push_clip(content.inset(1));
    draw_sprite(app, c, view_p);
    draw_tiling(app, c, view_p);
    draw_tile_preview(app, c, view_p, content);
    draw_slices(app, c, view_p);
    c.cv.pop_clip(old);
    if rulers {
        draw_rulers(app, c, view, content);
    }
    if let Some((z, pan, live_view)) = live {
        app.other_view = (app.zoom, app.pan);
        app.zoom = z;
        app.pan = pan;
        app.view = live_view;
        return;
    }

    // Input.
    let (mx, my) = (c.inp.pmx, c.inp.pmy);
    let p = app.screen_to_doc(mx, my);
    app.pen_pressure = c.inp.contact_pressure.unwrap_or(1.0);
    app.pen_nib = if app.pen_nib_angle {
        c.inp.pen.and_then(|p| crate::brushes::nib_angle_from_pen(p.tilt, p.rotation))
    } else {
        None
    };
    // Guides: press a ruler to pull a guide out, drag it, and release it off the sprite to remove it.
    if rulers && app.guide_drag.is_none() && !c.inp.used && c.inp.pressed[0] {
        let top = Rect::new(view.x + RULER, view.y, view.w - RULER, RULER);
        let left = Rect::new(view.x, view.y + RULER, RULER, view.h - RULER);
        if c.hover(top) {
            c.inp.used = true;
            app.guide_press(true, p);
        } else if c.hover(left) {
            c.inp.used = true;
            app.guide_press(false, p);
        }
    }
    if app.guide_drag.is_some() {
        if c.inp.down[0] {
            app.guide_move(p);
        } else {
            app.guide_release();
        }
    }
    let over = c.hover(content);
    app.hover_px = (over && app.doc.bounds().contains(p.0, p.1)).then_some(p);
    let wheel = c.take_wheel(content);
    if wheel != 0.0 && app.drag.is_none() {
        // The wheel zooms, or scrolls when Preferences says so; Ctrl does the other. Shift scrolls sideways.
        if app.wheel_scrolls != c.inp.ctrl {
            let step = 48.0 * wheel.signum();
            if c.inp.shift {
                app.pan.0 += step;
            } else {
                app.pan.1 += step;
            }
        } else {
            let z = app.next_zoom(if wheel > 0.0 { 1 } else { -1 });
            app.zoom_at(z, mx, my);
        }
    }
    // Two fingers pan the view, and pinch to zoom it about the point between them. The gesture comes in
    // physical pixels, so it is divided by the UI scale as the pointer is.
    if let Some(g) = c.inp.touch {
        let s = c.cv.scale;
        app.pan.0 += g.pan.0 / s;
        app.pan.1 += g.pan.1 / s;
        if (g.zoom - 1.0).abs() > 1e-4 {
            let at = ((g.centre.0 as f32 / s).floor() as i32, (g.centre.1 as f32 / s).floor() as i32);
            app.zoom_at(app.zoom * g.zoom, at.0, at.1);
        }
    }
    match &app.drag {
        None => {
            if over && !c.inp.used {
                if let Some(b) = (0..crate::platform::BUTTONS).find(|&b| c.inp.pressed[b]) {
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

    use crate::tools::Drag;
    let style = match (&app.drag, app.tool) {
        (Some(Drag::Pan { .. }), _) => CursorStyle::ClosedHand,
        (_, Tool::Hand) => CursorStyle::OpenHand,
        _ if c.inp.space => CursorStyle::OpenHand,
        (_, Tool::Move) => CursorStyle::ResizeAll,
        _ => CursorStyle::Crosshair,
    };
    c.cursor_in(content, style, app.drag.is_some());
}

/// The slices: each one's outline, its name, its pivot (a cross) and its centre (a dot). The selected slice is
/// drawn in the accent colour with a handle at its bottom-right corner. A slice being drawn shows as it is
/// dragged out.
fn draw_slices(app: &App, c: &mut Ctx, view: Rect) {
    let th = c.th;
    let (ox, oy) = app.origin();
    let sx = |d: i32| ox + (d as f32 * app.pixel_scale_x()).floor() as i32;
    let sy = |d: i32| oy + (d as f32 * app.zoom).floor() as i32;
    let selected = app.slice_selected();
    let mut shown: Vec<(&crate::doc::Slice, bool)> =
        app.doc.slices.iter().enumerate().map(|(i, s)| (s, Some(i) == selected)).collect();
    let draft = match &app.drag {
        Some(crate::tools::Drag::Slice(crate::tools::SliceDrag::New { start, end })) => Some(crate::doc::Slice {
            name: String::new(),
            rect: crate::doc::rect_between(*start, *end),
            pivot: None,
            centre: None,
        }),
        _ => None,
    };
    if let Some(d) = &draft {
        shown.push((d, true));
    }
    for (s, is_sel) in shown {
        let r = s.rect;
        let (l, t, rt, b) = (sx(r.x), sy(r.y), sx(r.x + r.w), sy(r.y + r.h));
        // Every slice is in the accent colour so it reads on the checkerboard; the selected one is thicker.
        let (colour, alpha) = (th.accent, if is_sel { 255 } else { 190 });
        let thick = if is_sel { 2 } else { 1 };
        let edges = [
            Rect::new(l, t, rt - l, thick),
            Rect::new(l, b - thick, rt - l, thick),
            Rect::new(l, t, thick, b - t),
            Rect::new(rt - thick, t, thick, b - t),
        ];
        for e in edges {
            c.cv.blend_fill_p(e.intersect(&view), colour, alpha);
        }
        if !s.name.is_empty() {
            let label = Rect::new(l + 3, t + 2, (rt - l - 6).max(1), 14);
            c.cv.text_mid(l + 3, label, &s.name, 12, colour);
        }
        if let Some((px, py)) = s.pivot {
            let (cx, cy) = (sx(r.x + px), sy(r.y + py));
            c.cv.blend_fill_p(Rect::new(cx - 4, cy, 9, 1).intersect(&view), th.accent, 255);
            c.cv.blend_fill_p(Rect::new(cx, cy - 4, 1, 9).intersect(&view), th.accent, 255);
        }
        if let Some((px, py)) = s.centre {
            let (cx, cy) = (sx(r.x + px), sy(r.y + py));
            c.cv.blend_fill_p(Rect::new(cx - 1, cy - 1, 3, 3).intersect(&view), th.accent, 255);
        }
        if is_sel && draft.is_none() {
            c.cv.blend_fill_p(Rect::new(rt - 4, b - 4, 7, 7).intersect(&view), th.accent, 255);
        }
    }
}

/// With the Tile tool, the tile a click would place, drawn faintly in the cell under the pointer, with the
/// cell outlined. Nothing is drawn off the sprite or without a tileset.
fn draw_tile_preview(app: &App, c: &mut Ctx, view: Rect, content: Rect) {
    if app.tool != Tool::Tile || !c.hover(content) {
        return;
    }
    let p = app.screen_to_doc(c.inp.pmx, c.inp.pmy);
    let Some(((cx, cy), tile)) = app.doc.brush_preview(p, app.tile_brush) else {
        return;
    };
    let th = c.th;
    let (ox, oy) = app.origin();
    let sx = |d: i32| ox + (d as f32 * app.pixel_scale_x()).floor() as i32;
    let sy = |d: i32| oy + (d as f32 * app.zoom).floor() as i32;
    let (x0, y0) = (cx as i32, cy as i32);
    let (x1, y1) = (x0 + tile.w as i32, y0 + tile.h as i32);
    // The outline first, so the picture reads over it.
    let (l, r, t, b) = (sx(x0), sx(x1), sy(y0), sy(y1));
    let edges = [
        Rect::new(l, t, r - l, 1),
        Rect::new(l, b - 1, r - l, 1),
        Rect::new(l, t, 1, b - t),
        Rect::new(r - 1, t, 1, b - t),
    ];
    for e in edges {
        c.cv.blend_fill_p(e.intersect(&view), th.accent, 200);
    }
    for y in 0..tile.h {
        for x in 0..tile.w {
            let px = tile.get(x as i32, y as i32);
            if px[3] == 0 {
                continue;
            }
            let (dx, dy) = (x0 + x as i32, y0 + y as i32);
            let cell = Rect::new(sx(dx), sy(dy), (sx(dx + 1) - sx(dx)).max(1), (sy(dy + 1) - sy(dy)).max(1));
            c.cv.blend_fill_p(cell.intersect(&view), rgba_to_u32(px), (px[3] as u32 * 160 / 255).max(1));
        }
    }
}

/// Rulers along the top and left edges: a tick and number every few sprite
/// pixels, with the step chosen so labels stay at least 40 screen pixels apart.
fn draw_rulers(app: &App, c: &mut Ctx, view: Rect, content: Rect) {
    let th = c.th;
    let s = c.cv.scale;
    let phys = |v: i32| (v as f32 * s).round() as i32;
    let logical = |v: i32| (v as f32 / s).round() as i32;
    c.cv.fill(Rect::new(view.x, view.y, view.w, RULER), th.panel);
    c.cv.fill(Rect::new(view.x, view.y, RULER, view.h), th.panel);
    c.cv.fill(Rect::new(view.x, content.y - 1, view.w, 1), th.border);
    c.cv.fill(Rect::new(content.x - 1, view.y, 1, view.h), th.border);

    let z = app.zoom;
    let (ox, oy) = app.origin();
    let (w, h) = (app.doc.w as i32, app.doc.h as i32);
    let vis = app.view;
    let step: usize = [1, 2, 4, 5, 8, 10, 16, 20, 25, 50, 100, 200, 500, 1000]
        .into_iter()
        .find(|&n| n as f32 * z >= 40.0 * s)
        .unwrap_or(1000);
    for d in (0..=w).step_by(step) {
        let x = ox + (d as f32 * app.pixel_scale_x()).floor() as i32;
        if x >= vis.x && x < vis.right() {
            c.cv.fill_p(Rect::new(x, phys(content.y - 5), 1, phys(5)), th.dim);
            c.cv.pixel_text(logical(x) + 2, view.y + 3, &d.to_string(), 1, th.dim);
        }
    }
    for d in (0..=h).step_by(step) {
        let y = oy + (d as f32 * z).floor() as i32;
        if y >= vis.y && y < vis.bottom() {
            c.cv.fill_p(Rect::new(phys(content.x - 5), y, phys(5), 1), th.dim);
            // Stacked digits: the strip is too narrow for a horizontal label.
            for (i, ch) in d.to_string().chars().enumerate() {
                c.cv.pixel_text(view.x + 4, logical(y) + 2 + i as i32 * 8, &ch.to_string(), 1, th.dim);
            }
        }
    }
}

/// Draws the sprite in physical pixels (`view` is physical too).
/// Tiled drawing's marks, drawn over the sprite: a line along each edge that strokes wrap across, and,
/// when the tile preview is on, the sprite's picture faded in the eight places around it.
fn draw_tiling(app: &App, c: &mut Ctx, view: Rect) {
    let th = c.th;
    let (ox, oy) = app.origin();
    let (w, h) = (app.doc.w as i32, app.doc.h as i32);
    let sx = |d: i32| ox + (d as f32 * app.pixel_scale_x()).floor() as i32;
    let sy = |d: i32| oy + (d as f32 * app.zoom).floor() as i32;
    let (x0, x1, y0, y1) = (sx(0), sx(w), sy(0), sy(h));
    if app.tiling.wraps_x() {
        for x in [x0, x1 - 2] {
            c.cv.blend_fill_p(Rect::new(x, y0, 2, y1 - y0).intersect(&view), th.accent, 200);
        }
    }
    if app.tiling.wraps_y() {
        for y in [y0, y1 - 2] {
            c.cv.blend_fill_p(Rect::new(x0, y, x1 - x0, 2).intersect(&view), th.accent, 200);
        }
    }
    if !app.tile_preview {
        return;
    }
    // Each copy is the composite drawn at its offset, one sprite pixel at a time, and only the pixels in view.
    let (bw, bh) = (x1 - x0, y1 - y0);
    // Each copy's visible part of the sprite, found first so the sprite is composited only where the copies show it.
    let mut copies = Vec::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            if (dx, dy) == (0, 0) {
                continue;
            }
            let (bx, by) = (x0 + dx * bw, y0 + dy * bh);
            let area = Rect::new(bx, by, bw, bh).intersect(&view);
            if area.is_empty() {
                continue;
            }
            let px0 = (((area.x - bx) as f32) / app.pixel_scale_x()).floor().max(0.0) as i32;
            let px1 = ((((area.right() - bx) as f32) / app.pixel_scale_x()).ceil() as i32).min(w);
            let py0 = (((area.y - by) as f32) / app.zoom).floor().max(0.0) as i32;
            let py1 = ((((area.bottom() - by) as f32) / app.zoom).ceil() as i32).min(h);
            if px0 < px1 && py0 < py1 {
                copies.push((bx, by, Rect::new(px0, py0, px1 - px0, py1 - py0)));
            }
        }
    }
    let Some(shown) = copies.iter().map(|c| c.2).reduce(union_rect) else {
        return;
    };
    let layers = sprite_layers(app);
    let region = composite_region(&layers, app.doc.w, shown, &app.filter_cache);
    // Neighbouring cells of one colour in a row are drawn as one block. Their pixels are the same as cell by cell.
    let mut runs: Vec<(Rect, u32, u32)> = Vec::new();
    for (bx, by, sprite_part) in copies {
        for y in sprite_part.y..sprite_part.bottom() {
            let row_start = runs.len();
            for x in sprite_part.x..sprite_part.right() {
                let p = region[((y - shown.y) * shown.w + (x - shown.x)) as usize];
                if p[3] == 0 {
                    continue;
                }
                let (l, r) = (bx + sx(x) - x0, bx + sx(x + 1) - x0);
                let (t, b) = (by + sy(y) - y0, by + sy(y + 1) - y0);
                let cell = Rect::new(x0 + l, y0 + t, (r - l).max(1), (b - t).max(1));
                push_run(&mut runs, row_start, cell, rgba_to_u32(p), (p[3] as u32 * 110 / 255).max(1));
            }
        }
    }
    for (rect, color, alpha) in runs {
        c.cv.blend_fill_p(rect.intersect(&view), color, alpha);
    }
}

/// Adds the cell `cell`, blended with `color` at `alpha`, to `runs`. It extends the last run when that run is in the
/// same row (it starts at or after `row_start`), touches the cell on its right, and has the same colour and alpha.
fn push_run(runs: &mut Vec<(Rect, u32, u32)>, row_start: usize, cell: Rect, color: u32, alpha: u32) {
    let merge = runs.len() > row_start
        && runs.last().is_some_and(|(rect, c, a)| {
            rect.right() == cell.x && rect.y == cell.y && rect.h == cell.h && *c == color && *a == alpha
        });
    if merge {
        if let Some(last) = runs.last_mut() {
            last.0.w += cell.w;
        }
    } else {
        runs.push((cell, color, alpha));
    }
}

/// The colours of the screen pixels `vis` of a zoomed-out sprite. Each screen pixel takes the sprite pixel that
/// `map_x` and `map_y` give for its column and row. Only the sprite pixels the screen shows are worked out, each once,
/// and only when the colours are first needed.
fn zoomed_out_picture(
    scene: Rc<SpriteLayers>,
    cache: Rc<std::cell::RefCell<FilterCache>>,
    vis: Rect,
    map_x: impl Fn(i32) -> i32,
    map_y: impl Fn(i32) -> i32,
) -> Picture {
    let sprite_x: Vec<i32> = (vis.x..vis.right()).map(&map_x).collect();
    let sprite_y: Vec<i32> = (vis.y..vis.bottom()).map(&map_y).collect();
    let mut xs = sprite_x.clone();
    xs.sort_unstable();
    xs.dedup();
    let mut ys = sprite_y.clone();
    ys.sort_unstable();
    ys.dedup();
    let cols: Vec<usize> = sprite_x.iter().map(|x| xs.binary_search(x).unwrap_or(0)).collect();
    let rows: Vec<usize> = sprite_y.iter().map(|y| ys.binary_search(y).unwrap_or(0)).collect();
    let (w, h) = (vis.w.max(0) as usize, vis.h.max(0) as usize);
    Picture::computed(w, h, move || {
        let picked = shade_at(&scene, &xs, &ys, Some(&cache));
        let mut out = Vec::with_capacity(cols.len() * rows.len());
        for &row in &rows {
            out.extend(cols.iter().map(|&col| picked[row * xs.len() + col]));
        }
        out
    })
}

/// The smallest rectangle holding both `a` and `b`.
fn union_rect(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
}

/// The visible layers of the sprite as the canvas blends them, bottom first. While a dialog previews an edit, the
/// preview's cel stands in for the layer's cel, as `display_composite` does.
fn sprite_layers(app: &App) -> Vec<BlendedLayer> {
    let mut layers = app.doc.blended_layers(app.frame, |li| app.doc.layer_shown(app.frame, li));
    if app.modal.is_some() {
        if let Some(p) = app.preview.as_ref().filter(|p| p.frame == app.frame && p.layer == app.layer) {
            for layer in layers.iter_mut().filter(|l| l.index == p.layer) {
                layer.cel = Arc::new(p.cel.clone());
            }
        }
    }
    layers
}

/// The composite of `layers` (raw colours with alpha, not shown on white) over the sprite's `rect`, row by row.
/// Each layer's effects come from `cache`, so they are not run again while the cel is unchanged.
fn composite_region(
    layers: &[BlendedLayer],
    sprite_w: usize,
    rect: Rect,
    cache: &std::cell::RefCell<FilterCache>,
) -> Vec<Rgba> {
    let mut out = vec![CLEAR; (rect.w * rect.h).max(0) as usize];
    for layer in layers {
        let filtered: Arc<Image>;
        let cel: &Image = if layer.filters.is_empty() {
            &layer.cel
        } else {
            filtered = cache.borrow_mut().filtered(&layer.cel, &layer.filters);
            &filtered
        };
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                let sp = cel.pixel(y as usize * sprite_w + x as usize);
                if sp[3] > 0 {
                    let d = &mut out[((y - rect.y) * rect.w + (x - rect.x)) as usize];
                    *d = blend(*d, with_opacity(sp, layer.opacity), layer.mode);
                }
            }
        }
    }
    out
}

fn draw_sprite(app: &App, c: &mut Ctx, view: Rect) {
    let th = c.th;
    let z = app.zoom;
    let (ox, oy) = app.origin();
    let (w, h) = (app.doc.w as i32, app.doc.h as i32);
    // Screen position of a sprite-pixel edge (exact for every zoom level).
    let sx = |d: i32| ox + (d as f32 * app.pixel_scale_x()).floor() as i32;
    let sy = |d: i32| oy + (d as f32 * z).floor() as i32;
    let sprite = Rect::new(ox, oy, sx(w) - ox, sy(h) - oy);
    let vis = sprite.intersect(&view);
    if vis.is_empty() {
        return;
    }

    // Drop shadow under the sprite.
    c.cv.blend_fill_p(Rect::new(ox + 4, oy + 5, sprite.w, sprite.h), 0, 70);

    // The sprite as its parts. The GPU builds the picture from them; the CPU builds the same colours in `shade`
    // only when a software draw needs them.
    let blended = sprite_layers(app);
    // The onion skin shows the nearby frames of the same animation, fainter the further away they are.
    // With a frame tag chosen, the frames before and after wrap round within the tag when looping.
    let range = app.doc.frames_of(app.frame);
    let tag = app.play_tag.and_then(|i| app.doc.tag_range(i)).filter(|r| r.contains(&app.frame));
    // Selected frames are the onion skin when several are selected; otherwise the frames before and after.
    let selection = app.frame_range();
    let strength = app.onion_opacity as u32;
    let shown = match tag {
        Some(tag) => {
            onion_frames(tag, app.frame, app.onion_before, app.onion_after, app.doc.loops_at(app.frame), strength)
        }
        None if selection.len() > 1 => selected_onion_frames(selection, app.frame, strength),
        None => {
            onion_frames(range, app.frame, app.onion_before, app.onion_after, app.doc.loops_at(app.frame), strength)
        }
    };
    let only = app.onion_current_only.then_some(app.layer);
    let ghosts: Vec<(crate::doc::Image, u32)> = if app.onion {
        shown
            .into_iter()
            .map(|(f, strength, before)| {
                let mut ghost = app.doc.onion_composite(f, only);
                // Red/blue colours the frames before and after apart. Otherwise a tint replaces the
                // ghost's colours, keeping its shape and opacity.
                let tint = match app.onion_mode {
                    OnionMode::RedBlue if before => Some(ONION_RED),
                    OnionMode::RedBlue => Some(ONION_BLUE),
                    _ => app.onion_tint,
                };
                if let Some(t) = tint {
                    ghost.map_pixels(|p| if p[3] > 0 { [t[0], t[1], t[2], p[3]] } else { p });
                }
                (ghost, strength)
            })
            .collect()
    } else {
        Vec::new()
    };
    let onions = match app.onion_mode {
        OnionMode::Merged => merged_ghost(&ghosts).into_iter().collect(),
        _ => ghosts,
    };
    // Checker squares stay about 16 screen pixels at every zoom.
    let cell = ((16.0 / z).round() as i32).max(1);
    let scene = std::rc::Rc::new(SpriteLayers {
        w: app.doc.w,
        h: app.doc.h,
        layers: blended,
        checker: app.show_transparent.then_some((cell, th.checker_light, th.checker_dark)),
        background: app.doc.background,
        ghosts: onions.into_iter().map(|(g, s)| (std::sync::Arc::new(g), s)).collect(),
        // The onion skin goes in front of the frame's pixels when it is set to.
        ghosts_in_front: app.onion_in_front,
    });

    if z >= 1.0 {
        // One block per visible sprite pixel: zi screen pixels tall and zx wide, where zx is
        // stretched by the display pixel aspect ratio (1 keeps square pixels).
        let zi = z as i32;
        let zx = zi * app.pixel_aspect as i32;
        let x0 = (vis.x - ox) / zx;
        let x1 = ((vis.right() - ox + zx - 1) / zx).min(w);
        let y0 = (vis.y - oy) / zi;
        let y1 = ((vis.bottom() - oy + zi - 1) / zi).min(h);
        // The visible part goes to the renderer as one picture, so the GPU draws it in one step.
        let (pw, ph) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
        let cpu_scene = std::rc::Rc::clone(&scene);
        let cache = std::rc::Rc::clone(&app.filter_cache);
        let picture = Picture::lazy(pw, ph, (x0 as usize, y0 as usize), scene.clone(), move || {
            shade_with(&cpu_scene, x0, y0, x1, y1, Some(&cache))
        });
        c.cv.picture(Rc::new(picture), ox + x0 * zx, oy + y0 * zi, zx, zi);

        // Grid: faint pixel grid when zoomed in, stronger line every grid_size pixels.
        if app.show_grid {
            let gs = app.grid_size.max(2) as i32;
            let (top, height) = (oy + y0 * zi, (y1 - y0) * zi);
            let (left, width) = (ox + x0 * zx, (x1 - x0) * zx);
            for x in x0..=x1 {
                let a = if x % gs == 0 {
                    60
                } else if zi >= 6 {
                    22
                } else {
                    0
                };
                if a > 0 {
                    c.cv.blend_fill_p(Rect::new(ox + x * zx, top, 1, height), 0x202838, a);
                }
            }
            for y in y0..=y1 {
                let a = if y % gs == 0 {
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
        // On a tilemap layer, the edges of its cells.
        if let (true, true, Some(t)) = (app.show_tile_grid, app.doc.layers[app.layer].tilemap, &app.doc.tileset) {
            let (tw, th) = (t.w as i32, t.h as i32);
            let (top, height) = (oy + y0 * zi, (y1 - y0) * zi);
            let (left, width) = (ox + x0 * zx, (x1 - x0) * zx);
            for x in (x0..=x1).filter(|x| x % tw == 0) {
                c.cv.blend_fill_p(Rect::new(ox + x * zx, top, 1, height), c.th.accent, 150);
            }
            for y in (y0..=y1).filter(|y| y % th == 0) {
                c.cv.blend_fill_p(Rect::new(left, oy + y * zi, width, 1), c.th.accent, 150);
            }
        }
    } else {
        // Zoomed out: each screen pixel shows the sprite pixel at its top-left
        // (nearest neighbour keeps pixel art crisp). No grid at this size.
        let step = (1.0 / z).round() as i32;
        let dx_of = |px: i32| (((px - ox) as f32 / app.pixel_scale_x()).floor() as i32).min(w - 1);
        let dy_of = |py: i32| ((py - oy) * step).min(h - 1);
        // The visible screen pixels are one picture, drawn 1:1, so the GPU draws them in one step.
        let picture = zoomed_out_picture(scene.clone(), app.filter_cache.clone(), vis, dx_of, dy_of);
        c.cv.picture(Rc::new(picture), vis.x, vis.y, 1, 1);
    }

    // Guides: one-pixel lines across the whole sprite.
    for g in &app.doc.guides {
        match *g {
            Guide::Horizontal(y) if (0..=h).contains(&y) => {
                let gy = oy + (y as f32 * z).floor() as i32;
                c.cv.fill_p(Rect::new(sprite.x, gy, sprite.w, 1), th.accent);
            }
            Guide::Vertical(x) if (0..=w).contains(&x) => {
                let gx = ox + (x as f32 * app.pixel_scale_x()).floor() as i32;
                c.cv.fill_p(Rect::new(gx, sprite.y, 1, sprite.h), th.accent);
            }
            _ => {}
        }
    }

    // Outline around the sprite, drawn over its edge so it reads on any colour.
    c.cv.fill_p(Rect::new(sprite.x - 1, sprite.y - 1, sprite.w + 2, 1), th.border);
    c.cv.fill_p(Rect::new(sprite.x - 1, sprite.bottom(), sprite.w + 2, 1), th.border);
    c.cv.fill_p(Rect::new(sprite.x - 1, sprite.y, 1, sprite.h), th.border);
    c.cv.fill_p(Rect::new(sprite.right(), sprite.y, 1, sprite.h), th.border);

    // Mirror axes.
    let accent_a = 200;
    if app.mirror_x {
        let ax = ox + ((app.mirror_sum_x() + 1) as f32 * app.pixel_scale_x() / 2.0) as i32;
        for y in (sprite.y..sprite.bottom()).step_by(6) {
            c.cv.blend_fill_p(Rect::new(ax, y, 1, 3), th.accent, accent_a);
        }
    }
    if app.mirror_y {
        let ay = oy + ((app.mirror_sum_y() + 1) as f32 * z / 2.0) as i32;
        for x in (sprite.x..sprite.right()).step_by(6) {
            c.cv.blend_fill_p(Rect::new(x, ay, 3, 1), th.accent, accent_a);
        }
    }

    // Brush preview: every pixel the tool would touch (at least one screen
    // pixel each, even when zoomed out).
    if let (Some(p), None) = (app.hover_px, &app.drag) {
        if matches!(
            app.tool,
            Tool::Pencil
                | Tool::Eraser
                | Tool::Line
                | Tool::Rectangle
                | Tool::Ellipse
                | Tool::FilledRectangle
                | Tool::FilledEllipse
                | Tool::Fill
                | Tool::Freehand
                | Tool::Polygon
        ) {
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

    // Marching-ants edge around the picked pixels of a contour selection.
    if let (Some(sel), Some(m)) = (app.selection, &app.selection_mask) {
        if m.rect == sel {
            let phase = (c.time * 16.0) as i32;
            let ant = |i: i32| if ((i + phase) / 4) % 2 == 0 { 0x000000 } else { WHITE };
            for y in m.rect.y..m.rect.y + m.rect.h {
                for x in m.rect.x..m.rect.x + m.rect.w {
                    if !m.get(x, y) {
                        continue;
                    }
                    let pr = Rect::new(sx(x), sy(y), (sx(x + 1) - sx(x)).max(1), (sy(y + 1) - sy(y)).max(1));
                    if !m.get(x, y - 1) {
                        c.cv.fill_p(Rect::new(pr.x, pr.y, pr.w, 1), ant(x));
                    }
                    if !m.get(x, y + 1) {
                        c.cv.fill_p(Rect::new(pr.x, pr.bottom() - 1, pr.w, 1), ant(x));
                    }
                    if !m.get(x - 1, y) {
                        c.cv.fill_p(Rect::new(pr.x, pr.y, 1, pr.h), ant(y));
                    }
                    if !m.get(x + 1, y) {
                        c.cv.fill_p(Rect::new(pr.right() - 1, pr.y, 1, pr.h), ant(y));
                    }
                }
            }
        }
    }

    // Marching-ants selection (not while handles are shown over it).
    if let (Some(s), None) = (app.selection, app.transform.as_ref()) {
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

    // Handles for Free Transform or Perspective: the outline the pixels will land on, a square at
    // each corner and, for Free Transform, a round-ended stalk to the turning handle.
    if let Some(draft) = &app.transform {
        let sxf = |x: f64| ox + (x * app.pixel_scale_x() as f64).floor() as i32;
        let syf = |y: f64| oy + (y * z as f64).floor() as i32;
        let edge = th.accent;
        let q = draft.quad.map(|(x, y)| (sxf(x), syf(y)));
        let mut sides: Vec<((i32, i32), (i32, i32))> = (0..4).map(|i| (q[i], q[(i + 1) % 4])).collect();
        let mut points = q.to_vec();
        if draft.kind == crate::handles::Kind::Free {
            let mid = ((q[0].0 + q[1].0) / 2, (q[0].1 + q[1].1) / 2);
            let t = draft.turn_handle();
            let turn = (sxf(t.0), syf(t.1));
            sides.push((mid, turn));
            points.push(turn);
        }
        for (a, b) in sides {
            let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
            for i in 0..=n {
                let x = a.0 + (b.0 - a.0) * i / n;
                let y = a.1 + (b.1 - a.1) * i / n;
                c.cv.fill_p(Rect::new(x, y, 1, 1), edge);
            }
        }
        for (x, y) in points {
            c.cv.fill_p(Rect::new(x - 3, y - 3, 7, 7), 0x101318);
            c.cv.fill_p(Rect::new(x - 2, y - 2, 5, 5), WHITE);
        }
    }

    // Text being typed: a box around the text, and a caret at the insertion point.
    if let Some(d) = &app.text_draft {
        let (x0, y0) = (d.at.0 - 1, d.at.1 - 1);
        let (x1, y1) = (d.at.0 + d.layout.width() + 1, d.at.1 + d.layout.height + 1);
        let (left, top) = (sx(x0), sy(y0));
        let (right, bottom) = (sx(x1), sy(y1));
        let (bw, bh) = ((right - left).max(1), (bottom - top).max(1));
        let edge = th.accent;
        c.cv.fill_p(Rect::new(left, top, bw, 1), edge);
        c.cv.fill_p(Rect::new(left, bottom - 1, bw, 1), edge);
        c.cv.fill_p(Rect::new(left, top, 1, bh), edge);
        c.cv.fill_p(Rect::new(right - 1, top, 1, bh), edge);
        // Always shown (no blinking): a white bar with a dark edge, as tall as the letters,
        // so it reads on both the light checkerboard and the letters.
        let caret_x = d.layout.starts.get(d.caret).copied().unwrap_or(0);
        let cx = sx(d.at.0 + caret_x - 1);
        let (top, h) = (sy(d.at.1), (sy(d.at.1 + d.layout.height) - sy(d.at.1)).max(1));
        let cw = ((z * 0.25).round() as i32).max(2);
        c.cv.fill_p(Rect::new(cx - 1, top - 1, cw + 2, h + 2), 0x101318);
        c.cv.fill_p(Rect::new(cx, top, cw, h), WHITE);
    }
}

/// Red for the frames before the current one, in red/blue mode.
const ONION_RED: Rgba = [255, 72, 72, 255];
/// Blue for the frames after the current one, in red/blue mode.
const ONION_BLUE: Rgba = [72, 136, 255, 255];

/// The selected frames, other than `frame`, as the onion skin shows them: each with its strength in
/// percent, and whether it comes before `frame`. The strength falls with the distance from `frame`,
/// and the furthest come first.
fn selected_onion_frames(selection: std::ops::Range<usize>, frame: usize, strength: u32) -> Vec<(usize, u32, bool)> {
    let mut found: Vec<(usize, usize)> = selection.filter(|&f| f != frame).map(|f| (f, f.abs_diff(frame))).collect();
    found.sort_by_key(|&(_, d)| std::cmp::Reverse(d));
    found.into_iter().map(|(f, d)| (f, strength / d.max(1) as u32, f < frame)).collect()
}

/// The frames the onion skin shows around `frame` within its animation `range`: each with its strength
/// in percent, and whether it comes before `frame`. The nearest frames are strongest, and come last so
/// they end up on top. A looping animation wraps round its ends; otherwise the onion stops at them.
fn onion_frames(
    range: std::ops::Range<usize>,
    frame: usize,
    before: i32,
    after: i32,
    looping: bool,
    strength: u32,
) -> Vec<(usize, u32, bool)> {
    let len = range.len() as i64;
    if len < 2 || !range.contains(&frame) {
        return Vec::new();
    }
    let pos = (frame - range.start) as i64;
    let mut found: Vec<(usize, i32, bool)> = Vec::new();
    for d in 1..=before.max(after).max(0) {
        for (side, reach) in [(-1i64, before), (1, after)] {
            if d > reach {
                continue;
            }
            let p = pos + side * i64::from(d);
            let p = if looping {
                p.rem_euclid(len)
            } else if (0..len).contains(&p) {
                p
            } else {
                continue;
            };
            let f = range.start + p as usize;
            if f != frame && !found.iter().any(|&(g, _, _)| g == f) {
                found.push((f, d, side < 0));
            }
        }
    }
    found.sort_by_key(|&(_, d, _)| std::cmp::Reverse(d));
    found.into_iter().map(|(f, d, before)| (f, strength / d as u32, before)).collect()
}

/// The sprite's colours for the pixels `x0..x1` by `y0..y1`, row by row, worked out on the CPU: the composite,
/// laid over the background and checker, with the onion skin behind or in front of it. The GPU builds the same
/// colours from the same parts.
/// Filtered layer cels, kept while the cel and its filters stay the same. A cel that is edited is a new
/// picture, so it is filtered again. The cache keeps the newest entries within a byte budget.
pub struct FilterCache {
    entries: Vec<FilterEntry>,
    budget: usize,
}

impl Default for FilterCache {
    fn default() -> Self {
        Self::with_budget(FILTER_CACHE_BYTES)
    }
}

struct FilterEntry {
    /// The cel that was filtered. Held here so its address is not reused while the entry lives.
    cel: Arc<Image>,
    steps: Vec<Filter>,
    out: Arc<Image>,
}

/// The most memory the filtered cels may take, in bytes. Each entry holds two pictures of the sprite's size (the
/// filtered cel and the cel it came from, which the cache keeps alive), at four bytes a pixel.
const FILTER_CACHE_BYTES: usize = 256 << 20;

impl FilterCache {
    /// A cache that keeps the newest entries within `budget` bytes. The newest entry is kept even if it is over.
    pub fn with_budget(budget: usize) -> Self {
        Self { entries: Vec::new(), budget }
    }

    fn bytes(entry: &FilterEntry) -> usize {
        2 * entry.out.w * entry.out.h * 4
    }

    /// The cel with `steps` applied, from the cache when it was filtered before.
    pub fn filtered(&mut self, cel: &Arc<Image>, steps: &[Filter]) -> Arc<Image> {
        if let Some(e) = self.entries.iter().find(|e| Arc::ptr_eq(&e.cel, cel) && e.steps == steps) {
            return Arc::clone(&e.out);
        }
        let out = Arc::new(run_pipeline(steps, cel));
        self.entries.push(FilterEntry { cel: Arc::clone(cel), steps: steps.to_vec(), out: Arc::clone(&out) });
        while self.entries.len() > 1 && self.entries.iter().map(Self::bytes).sum::<usize>() > self.budget {
            self.entries.remove(0);
        }
        out
    }
}

/// The colours of the sprite's rectangle from (`x0`, `y0`) to (`x1`, `y1`), row by row, as the canvas shows them.
/// Only that rectangle is blended, so a view of part of a large sprite costs what it shows, not what the sprite
/// holds. The rectangle is clamped to the sprite.
#[cfg(test)]
pub(crate) fn shade(s: &SpriteLayers, x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<u32> {
    shade_with(s, x0, y0, x1, y1, None)
}

/// `shade`, with the layers' filtered cels taken from `cache` when one is given.
pub(crate) fn shade_with(
    s: &SpriteLayers,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    cache: Option<&std::cell::RefCell<FilterCache>>,
) -> Vec<u32> {
    let (w, h) = (s.w as i32, s.h as i32);
    let (x0, y0) = (x0.clamp(0, w), y0.clamp(0, h));
    let (x1, y1) = (x1.clamp(x0, w), y1.clamp(y0, h));
    let xs: Vec<i32> = (x0..x1).collect();
    let ys: Vec<i32> = (y0..y1).collect();
    shade_at(s, &xs, &ys, cache)
}

pub(crate) fn shade_at(
    s: &SpriteLayers,
    xs: &[i32],
    ys: &[i32],
    cache: Option<&std::cell::RefCell<FilterCache>>,
) -> Vec<u32> {
    // The filtered cels are made here, on this thread, because the cache is not shared between threads.
    let cels: Vec<Arc<Image>> = s
        .layers
        .iter()
        .map(|layer| match (layer.filters.is_empty(), cache) {
            (true, _) => Arc::clone(&layer.cel),
            (false, Some(cache)) => cache.borrow_mut().filtered(&layer.cel, &layer.filters),
            (false, None) => Arc::new(run_pipeline(&layer.filters, &layer.cel)),
        })
        .collect();
    let nx = xs.len();
    let mut out = vec![0; nx * ys.len()];
    let threads = match nx * ys.len() {
        n if n < PARALLEL_SHADE_PIXELS => 1,
        _ => std::thread::available_parallelism().map_or(1, |n| n.get()).min(MAX_SHADE_THREADS),
    };
    if threads <= 1 {
        shade_rows(s, &cels, xs, ys, &mut out);
    } else {
        // Each thread takes a band of rows; every pixel is worked out on its own, so the result is the same.
        let rows_per = ys.len().div_ceil(threads);
        std::thread::scope(|scope| {
            for (band_ys, band_out) in ys.chunks(rows_per).zip(out.chunks_mut(rows_per * nx)) {
                let cels = &cels;
                scope.spawn(move || shade_rows(s, cels, xs, band_ys, band_out));
            }
        });
    }
    out
}

/// Below this many pixels shading stays on one thread, since starting threads would cost more than it saves.
const PARALLEL_SHADE_PIXELS: usize = 65_536;

/// The most threads one shading uses.
const MAX_SHADE_THREADS: usize = 8;

/// The colours of the pixels at `xs` by `ys` into `out` (`ys.len() * xs.len()` entries, row by row), with the
/// layers' cels already filtered (`cels` holds one per layer of `s`, bottom first).
fn shade_rows(s: &SpriteLayers, cels: &[Arc<Image>], xs: &[i32], ys: &[i32], out: &mut [u32]) {
    let w = s.w as i32;
    let nx = xs.len();
    let mut comp = vec![CLEAR; nx * ys.len()];
    for (layer, cel) in s.layers.iter().zip(cels) {
        for (row, &y) in ys.iter().enumerate() {
            for (col, &x) in xs.iter().enumerate() {
                let sp = cel.pixel((y * w + x) as usize);
                if sp[3] > 0 {
                    let d = &mut comp[row * nx + col];
                    *d = blend(*d, with_opacity(sp, layer.opacity), layer.mode);
                }
            }
        }
    }
    for (row, &y) in ys.iter().enumerate() {
        for (col, &x) in xs.iter().enumerate() {
            let i = (y * w + x) as usize;
            let mut col_value = match s.checker {
                None => WHITE,
                Some((cell, light, dark)) => {
                    if ((x / cell) + (y / cell)) % 2 == 0 {
                        light
                    } else {
                        dark
                    }
                }
            };
            if let Some(bg) = s.background {
                col_value = mix(col_value, rgba_to_u32(bg), bg[3] as u32);
            }
            let ghosts_over = |mut col: u32| {
                for (ghost, strength) in &s.ghosts {
                    let p = ghost.pixel(i);
                    if p[3] > 0 {
                        col = mix(col, rgba_to_u32(p), p[3] as u32 * strength / 100);
                    }
                }
                col
            };
            if !s.ghosts_in_front {
                col_value = ghosts_over(col_value);
            }
            let p = comp[row * nx + col];
            if p[3] > 0 {
                col_value = mix(col_value, rgba_to_u32(p), p[3] as u32);
            }
            if s.ghosts_in_front {
                col_value = ghosts_over(col_value);
            }
            out[row * nx + col] = col_value;
        }
    }
}

/// The onion skin ghosts combined into one, for the merged mode. Each ghost's alpha is scaled by its
/// strength, and they are laid over each other in order, so the nearest frames end up on top.
/// None when there are no ghosts.
fn merged_ghost(ghosts: &[(crate::doc::Image, u32)]) -> Option<(crate::doc::Image, u32)> {
    let (first, _) = ghosts.first()?;
    let mut merged = crate::doc::Image::new(first.w, first.h);
    for (ghost, strength) in ghosts {
        for i in 0..merged.pixel_count() {
            let p = ghost.pixel(i);
            let a = p[3] as u32 * strength / 100;
            let m = merged.pixel(i);
            merged.set_pixel(i, over(m, [p[0], p[1], p[2], a as u8]));
        }
    }
    Some((merged, 100))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;

    #[test]
    fn filtered_cels_come_from_the_cache_until_the_cel_changes() {
        let mut img = Image::new(6, 6);
        img.set(2, 2, [200, 100, 50, 255]);
        let cel = Arc::new(img);
        let steps = [Filter::Blur];
        let mut cache = FilterCache::default();
        let first = cache.filtered(&cel, &steps);
        assert!(Arc::ptr_eq(&first, &cache.filtered(&cel, &steps)), "the same cel is not filtered again");
        assert!(!Arc::ptr_eq(&first, &cache.filtered(&cel, &[Filter::Sharpen])), "other filters are another entry");
        let edited = Arc::new((*cel).clone());
        assert!(!Arc::ptr_eq(&first, &cache.filtered(&edited, &steps)), "an edited cel is filtered again");
        assert_eq!(*first, run_pipeline(&steps, &cel), "the cached result is the filtered cel");
        for _ in 0..20 {
            cache.filtered(&Arc::new((*cel).clone()), &steps);
        }
        let total: usize = cache.entries.iter().map(FilterCache::bytes).sum();
        assert!(total <= FILTER_CACHE_BYTES, "the cache stays within its budget");
    }

    #[test]
    fn the_filter_cache_drops_its_oldest_entries_to_stay_within_budget() {
        // A 6 × 6 picture costs 2 × 6 × 6 × 4 = 288 bytes an entry, so a budget of 700 keeps two.
        let cel = Arc::new(Image::new(6, 6));
        let mut cache = FilterCache::with_budget(700);
        let steps = [Filter::Blur];
        let first = cache.filtered(&cel, &steps);
        cache.filtered(&cel, &[Filter::Sharpen]);
        cache.filtered(&cel, &[Filter::Outline([0, 0, 0, 255])]);
        assert_eq!(cache.entries.len(), 2, "the oldest entry is dropped");
        assert!(!Arc::ptr_eq(&first, &cache.filtered(&cel, &steps)), "the dropped entry is filtered again");
        let newest = cache.filtered(&cel, &[Filter::Outline([0, 0, 0, 255])]);
        assert_eq!(cache.entries.len(), 2, "a hit does not change the entries");
        assert!(Arc::ptr_eq(&newest, &cache.filtered(&cel, &[Filter::Outline([0, 0, 0, 255])])));
    }

    #[test]
    fn the_newest_filtered_cel_is_kept_even_when_it_is_over_budget() {
        let cel = Arc::new(Image::new(6, 6));
        let mut cache = FilterCache::with_budget(10);
        let out = cache.filtered(&cel, &[Filter::Blur]);
        assert!(Arc::ptr_eq(&out, &cache.filtered(&cel, &[Filter::Blur])), "it is still cached");
    }

    #[test]
    fn a_part_of_the_composite_matches_the_whole_composite() {
        use crate::core::BlendMode;
        let (w, h) = (9, 6);
        let mut s = crate::doc::Sprite::new(w, h);
        s.insert_layer(1, crate::doc::Layer::new("top"), None);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if (x + y) % 3 != 0 {
                    s.cel_mut(0, 0).set(x, y, [(x * 25) as u8, 80, (y * 40) as u8, 255]);
                }
                if x % 2 == 0 {
                    s.cel_mut(0, 1).set(x, y, [220, (y * 30) as u8, 30, 170]);
                }
            }
        }
        s.layers[1].opacity = 180;
        s.layers[1].blend = BlendMode::Multiply;
        s.layers[1].effects = vec![Filter::Outline([0, 0, 0, 255])];
        let cache = std::cell::RefCell::new(FilterCache::default());
        let whole = s.composite(0);
        let layers = s.blended_layers(0, |li| s.layer_shown(0, li));
        let full = composite_region(&layers, w, Rect::new(0, 0, w as i32, h as i32), &cache);
        assert_eq!(full, (0..w * h).map(|i| whole.pixel(i)).collect::<Vec<_>>(), "the whole sprite matches");
        for rect in [Rect::new(2, 1, 4, 3), Rect::new(8, 5, 1, 1), Rect::new(0, 0, 3, 6)] {
            let part = composite_region(&layers, w, rect, &cache);
            let mut expected = Vec::new();
            for y in rect.y..rect.bottom() {
                for x in rect.x..rect.right() {
                    expected.push(whole.get(x, y));
                }
            }
            assert_eq!(part, expected, "the rectangle {rect:?} matches");
        }
    }

    #[test]
    fn a_large_region_shaded_in_bands_matches_one_thread() {
        use crate::core::BlendMode;
        use crate::doc::BlendedLayer;
        // 400 × 300 pixels is over the threshold, so `shade_at` splits the rows across threads.
        let (w, h) = (400, 300);
        let mut bottom = Image::new(w, h);
        let mut top = Image::new(w, h);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if (x + 2 * y) % 5 != 0 {
                    bottom.set(x, y, [(x % 251) as u8, (y % 241) as u8, 90, 255]);
                }
                if x % 3 == 1 {
                    top.set(x, y, [200, (y % 200) as u8, 30, 140]);
                }
            }
        }
        let scene = SpriteLayers {
            w,
            h,
            layers: vec![
                BlendedLayer {
                    index: 0,
                    cel: Arc::new(bottom),
                    filters: Vec::new(),
                    opacity: 255,
                    mode: BlendMode::Normal,
                },
                BlendedLayer {
                    index: 1,
                    cel: Arc::new(top),
                    filters: vec![Filter::Sharpen],
                    opacity: 200,
                    mode: BlendMode::Multiply,
                },
            ],
            checker: Some((4, 0xcccccc, 0x999999)),
            background: Some([10, 20, 30, 200]),
            ghosts: Vec::new(),
            ghosts_in_front: false,
        };
        let xs: Vec<i32> = (0..w as i32).collect();
        let ys: Vec<i32> = (0..h as i32).collect();
        let cels: Vec<Arc<Image>> = scene.layers.iter().map(|l| Arc::new(run_pipeline(&l.filters, &l.cel))).collect();
        let mut one_thread = vec![0; xs.len() * ys.len()];
        shade_rows(&scene, &cels, &xs, &ys, &mut one_thread);
        assert_eq!(shade_at(&scene, &xs, &ys, None), one_thread, "the bands give the same pixels");
    }

    #[test]
    fn sampled_pixels_are_shaded_the_same_as_the_whole_sprite() {
        use crate::core::BlendMode;
        use crate::doc::BlendedLayer;
        let (w, h) = (11, 7);
        let mut img = Image::new(w, h);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if (x * 3 + y) % 4 != 0 {
                    img.set(x, y, [(x * 20) as u8, (y * 30) as u8, 120, 200]);
                }
            }
        }
        let scene = SpriteLayers {
            w,
            h,
            layers: vec![BlendedLayer {
                index: 0,
                cel: Arc::new(img),
                filters: vec![Filter::Blur],
                opacity: 255,
                mode: BlendMode::Normal,
            }],
            checker: Some((3, 0xcccccc, 0x999999)),
            background: None,
            ghosts: Vec::new(),
            ghosts_in_front: false,
        };
        let whole = shade(&scene, 0, 0, w as i32, h as i32);
        let xs = [0, 4, 5, 10];
        let ys = [1, 2, 6];
        let picked = shade_at(&scene, &xs, &ys, None);
        for (row, &y) in ys.iter().enumerate() {
            for (col, &x) in xs.iter().enumerate() {
                assert_eq!(picked[row * xs.len() + col], whole[(y * w as i32 + x) as usize], "pixel ({x}, {y})");
            }
        }
    }

    #[test]
    fn shading_with_the_cache_matches_shading_without_it() {
        use crate::core::BlendMode;
        use crate::doc::BlendedLayer;
        let mut img = Image::new(8, 5);
        for x in 0..8 {
            img.set(x, x % 5, [(x * 30) as u8, 90, 160, 255]);
        }
        let scene = SpriteLayers {
            w: 8,
            h: 5,
            layers: vec![BlendedLayer {
                index: 0,
                cel: Arc::new(img),
                filters: vec![Filter::Outline([0, 0, 0, 255])],
                opacity: 255,
                mode: BlendMode::Normal,
            }],
            checker: None,
            background: None,
            ghosts: Vec::new(),
            ghosts_in_front: false,
        };
        let cache = std::cell::RefCell::new(FilterCache::default());
        let plain = shade(&scene, 1, 0, 7, 4);
        assert_eq!(shade_with(&scene, 1, 0, 7, 4, Some(&cache)), plain);
        assert_eq!(shade_with(&scene, 1, 0, 7, 4, Some(&cache)), plain, "the second view uses the cache");
        assert_eq!(cache.borrow().entries.len(), 1);
    }

    #[test]
    fn a_part_of_the_sprite_is_shaded_the_same_as_the_whole() {
        use crate::core::BlendMode;
        use crate::doc::{BlendedLayer, Image};
        use std::sync::Arc;
        let (w, h) = (13, 9);
        let mut bottom = Image::new(w, h);
        let mut top = Image::new(w, h);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if (x + y) % 3 != 0 {
                    bottom.set(x, y, [(x * 19) as u8, (y * 27) as u8, 90, 255]);
                }
                if x % 4 == 1 {
                    top.set(x, y, [200, 40, (y * 25) as u8, 150]);
                }
            }
        }
        let mut ghost = Image::new(w, h);
        ghost.set(5, 5, [10, 240, 10, 255]);
        let scene = SpriteLayers {
            w,
            h,
            layers: vec![
                BlendedLayer {
                    index: 0,
                    cel: Arc::new(bottom),
                    filters: Vec::new(),
                    opacity: 255,
                    mode: BlendMode::Normal,
                },
                BlendedLayer {
                    index: 1,
                    cel: Arc::new(top),
                    filters: Vec::new(),
                    opacity: 180,
                    mode: BlendMode::Multiply,
                },
            ],
            checker: Some((2, 0xcccccc, 0x999999)),
            background: Some([20, 30, 40, 128]),
            ghosts: vec![(Arc::new(ghost), 60)],
            ghosts_in_front: false,
        };
        let whole = shade(&scene, 0, 0, w as i32, h as i32);
        for (x0, y0, x1, y1) in [(0, 0, 13, 9), (3, 2, 9, 7), (12, 8, 13, 9), (-4, -2, 5, 4), (7, 5, 40, 30)] {
            let part = shade(&scene, x0, y0, x1, y1);
            let (cx0, cy0, cx1, cy1) =
                (x0.clamp(0, w as i32), y0.clamp(0, h as i32), x1.clamp(0, w as i32), y1.clamp(0, h as i32));
            let mut expected = Vec::new();
            for y in cy0..cy1 {
                for x in cx0..cx1 {
                    expected.push(whole[(y * w as i32 + x) as usize]);
                }
            }
            assert_eq!(part, expected, "the rectangle ({x0}, {y0}) to ({x1}, {y1}) matches the whole sprite");
        }
    }

    #[test]
    fn the_onion_skin_reaches_frames_on_both_sides() {
        // Frames 0 to 4 of one animation, with frame 2 current.
        assert_eq!(onion_frames(0..5, 2, 1, 1, false, 50), vec![(1, 50, true), (3, 50, false)]);
        assert_eq!(
            onion_frames(0..5, 2, 2, 0, false, 50),
            vec![(0, 25, true), (1, 50, true)],
            "only before, further back fainter"
        );
        assert_eq!(onion_frames(0..5, 2, 0, 0, false, 50), Vec::new(), "no frames shown");
    }

    #[test]
    fn the_onion_skin_stops_at_the_ends_unless_the_animation_loops() {
        assert_eq!(onion_frames(0..5, 0, 1, 0, false, 50), Vec::new(), "nothing before the first frame");
        assert_eq!(onion_frames(0..5, 0, 1, 0, true, 50), vec![(4, 50, true)], "a loop wraps to the last frame");
        assert_eq!(onion_frames(0..1, 0, 3, 3, true, 50), Vec::new(), "a single frame has no onion skin");
    }

    #[test]
    fn the_onion_skin_loops_through_a_frame_tag() {
        // A tag over frames 2 to 4 of 0 to 6: a loop wraps from the tag's first frame to its last.
        assert_eq!(onion_frames(2..5, 2, 1, 0, true, 50), vec![(4, 50, true)], "wraps to the tag's last frame");
        assert_eq!(
            onion_frames(2..5, 2, 1, 0, false, 50),
            Vec::new(),
            "stops at the tag's first frame when not looping"
        );
    }

    #[test]
    fn selected_frames_are_the_onion_skin() {
        // Frames 0 to 3 selected, with frame 1 current: frame 3 is two away, so it is fainter.
        assert_eq!(selected_onion_frames(0..4, 1, 50), vec![(3, 25, false), (0, 50, true), (2, 50, false)]);
        assert_eq!(selected_onion_frames(0..1, 0, 50), Vec::new(), "the current frame alone shows nothing extra");
    }

    #[test]
    fn the_onion_skin_never_repeats_a_frame() {
        // Two frames looping, asking for three before: the frames wrap onto each other.
        assert_eq!(onion_frames(0..2, 0, 3, 0, true, 50), vec![(1, 50, true)]);
    }

    #[test]
    fn a_wrapped_frame_counts_as_before_the_current_one() {
        // Frame 0 looping with one frame before: frame 3 comes before it, so it is red in red/blue mode.
        assert_eq!(onion_frames(0..4, 0, 1, 0, true, 50), vec![(3, 50, true)]);
    }

    #[test]
    fn the_merged_onion_skin_lays_the_ghosts_over_each_other() {
        use crate::doc::Image;
        let mut near = Image::new(2, 1);
        near.set_pixel(0, [0, 0, 255, 255]);
        let mut far = Image::new(2, 1);
        far.set_pixel(0, [255, 0, 0, 255]);
        far.set_pixel(1, [255, 0, 0, 255]);
        // The far frame at 50% is laid under the near frame, which covers the first pixel.
        let (merged, strength) = merged_ghost(&[(far, 50), (near, 100)]).unwrap();
        assert_eq!(strength, 100, "the strength is in the alpha already");
        assert_eq!(merged.pixel(0), [0, 0, 255, 255], "the nearest frame is on top");
        assert_eq!(merged.pixel(1)[3], 127, "the far frame shows at half strength where nothing covers it");
        assert!(merged_ghost(&[]).is_none(), "no frames, no ghost");
    }

    #[test]
    fn a_zoomed_out_view_shows_the_colours_of_the_sprite_pixels_it_maps_to() {
        use crate::core::BlendMode;
        let (w, h) = (9usize, 6usize);
        let mut img = Image::new(w, h);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if (x + 2 * y) % 3 != 0 {
                    img.set(x, y, [(x * 25) as u8, (y * 40) as u8, 90, 180]);
                }
            }
        }
        let scene = SpriteLayers {
            w,
            h,
            layers: vec![BlendedLayer {
                index: 0,
                cel: Arc::new(img),
                filters: vec![Filter::Sharpen],
                opacity: 255,
                mode: BlendMode::Normal,
            }],
            checker: Some((2, 0xcccccc, 0x999999)),
            background: None,
            ghosts: Vec::new(),
            ghosts_in_front: false,
        };
        let whole = shade(&scene, 0, 0, w as i32, h as i32);
        // Screen pixels three to a sprite column and two to a row, the view starting at (5, 7).
        let vis = Rect::new(5, 7, 13, 9);
        let (map_x, map_y) = (|px: i32| ((px - 5) / 3).min(w as i32 - 1), |py: i32| ((py - 7) / 2).min(h as i32 - 1));
        let cache = Rc::new(std::cell::RefCell::new(FilterCache::default()));
        let picture = zoomed_out_picture(Rc::new(scene), cache, vis, map_x, map_y);
        assert_eq!((picture.w, picture.h), (13, 9));
        let pixels = picture.pixels();
        for py in vis.y..vis.bottom() {
            for px in vis.x..vis.right() {
                let (sx, sy) = (map_x(px), map_y(py));
                let got = pixels[((py - vis.y) * vis.w + (px - vis.x)) as usize];
                assert_eq!(got, whole[(sy * w as i32 + sx) as usize], "screen pixel ({px}, {py})");
            }
        }
    }

    #[test]
    fn merged_tiling_cells_draw_the_same_pixels_as_cell_by_cell() {
        use crate::renderer::Canvas;
        let (red, blue) = (0xff0000, 0x0000ff);
        // Cells in two rows: three red in a row, a blue, red again (a gap of colour), and a red on the next row.
        let cells = [
            (Rect::new(0, 0, 3, 1), red),
            (Rect::new(3, 0, 3, 1), red),
            (Rect::new(6, 0, 2, 1), blue),
            (Rect::new(8, 0, 2, 1), red),
            (Rect::new(0, 1, 2, 1), red),
            (Rect::new(2, 1, 2, 1), red),
        ];
        let mut per_cell = Canvas::new(12, 3);
        for (rect, color) in cells {
            per_cell.blend_fill_p(rect, color, 110);
        }
        let mut runs = Vec::new();
        let mut row_start = 0;
        for (i, (rect, color)) in cells.into_iter().enumerate() {
            if i == 4 {
                row_start = runs.len();
            }
            push_run(&mut runs, row_start, rect, color, 110);
        }
        assert_eq!(runs.len(), 4, "the first row's red cells become one run, and the second row's cells another");
        let mut merged = Canvas::new(12, 3);
        for (rect, color, alpha) in runs {
            merged.blend_fill_p(rect, color, alpha);
        }
        assert_eq!(merged.buffer(), per_cell.buffer());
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
}
