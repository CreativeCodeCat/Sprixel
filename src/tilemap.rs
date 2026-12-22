//! Tilemap layers: a layer whose pixels are a grid of tiles from the sprite's tileset.
//!
//! The cel pixels stay the picture that drawing, compositing and exports use. Each frame also keeps, per
//! tilemap layer, which tile every cell of the grid shows. Edits to the current frame are found by
//! comparing its cells with their tiles, and carried into the tileset and every other copy of the tile.

use crate::core::Rgba;
use crate::doc::{Image, Sprite, Tileset};
use std::sync::Arc;

/// Largest tile side, in pixels.
pub const MAX_TILE: usize = 256;

/// The `w` × `h` block of `cel` whose top-left is (`x0`, `y0`). Pixels past the edge are clear.
fn cut(cel: &Image, x0: usize, y0: usize, w: usize, h: usize) -> Image {
    let mut out = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            out.set(x as i32, y as i32, cel.get((x0 + x) as i32, (y0 + y) as i32));
        }
    }
    out
}

/// Draws `tile` onto `cel` with its top-left at (`x0`, `y0`), clipped to the cel.
fn paste(cel: &mut Image, x0: usize, y0: usize, tile: &Image) {
    for y in 0..tile.h {
        for x in 0..tile.w {
            cel.set((x0 + x) as i32, (y0 + y) as i32, tile.get(x as i32, y as i32));
        }
    }
}

/// Bits of a grid cell's value that turn or flip the tile shown there (see `orient`). The tile is the rest of
/// the value, under `TILE_MASK`. A tile with no bits set is shown as it is stored.
pub const TILE_TURN: u32 = 1 << 29;
pub const TILE_FLIP_Y: u32 = 1 << 30;
pub const TILE_FLIP_X: u32 = 1 << 31;
pub const TILE_MASK: u32 = TILE_TURN - 1;

/// The tile number of a grid value, without its orientation bits.
pub fn tile_index(v: u32) -> u32 {
    v & TILE_MASK
}

/// The picture a tile shows with the orientation in `bits`: turned a quarter clockwise when `TILE_TURN` is
/// set, and then flipped across when `TILE_FLIP_X` or `TILE_FLIP_Y` is. A turned tile must be square.
pub fn orient(img: &Image, bits: u32) -> Image {
    let turn = bits & TILE_TURN != 0;
    let (flip_x, flip_y) = (bits & TILE_FLIP_X != 0, bits & TILE_FLIP_Y != 0);
    let (w, h) = if turn { (img.h, img.w) } else { (img.w, img.h) };
    let mut out = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let xf = if flip_x { w - 1 - x } else { x };
            let yf = if flip_y { h - 1 - y } else { y };
            let (sx, sy) = if turn { (yf, img.h - 1 - xf) } else { (xf, yf) };
            out.set(x as i32, y as i32, img.get(sx as i32, sy as i32));
        }
    }
    out
}

/// The orientation bits for the eight ways a square tile can be turned and flipped, numbered 0 to 7.
fn orientation(n: u32) -> u32 {
    let mut bits = 0;
    if n & 1 != 0 {
        bits |= TILE_TURN;
    }
    if n & 2 != 0 {
        bits |= TILE_FLIP_X;
    }
    if n & 4 != 0 {
        bits |= TILE_FLIP_Y;
    }
    bits
}

/// The orientation that shows what `bits` shows with the orientation `op` applied to the picture. Found by
/// comparing a 2 × 2 sample with four different colours, which tells the eight orientations apart.
pub fn then(bits: u32, op: u32) -> u32 {
    let mut sample = Image::new(2, 2);
    sample.set(0, 0, [255, 0, 0, 255]);
    sample.set(1, 0, [0, 255, 0, 255]);
    sample.set(0, 1, [0, 0, 255, 255]);
    sample.set(1, 1, [255, 255, 255, 255]);
    let target = orient(&orient(&sample, bits), op);
    (0..8).map(orientation).find(|&b| orient(&sample, b) == target).unwrap_or(0)
}

/// The orientation that undoes `bits`.
fn undo(bits: u32) -> u32 {
    (0..8).map(orientation).find(|&b| then(bits, b) == 0).unwrap_or(0)
}

impl Sprite {
    /// Columns and rows of the tile grid, when the sprite has a tileset.
    pub fn grid_size(&self) -> Option<(usize, usize)> {
        let t = self.tileset.as_ref()?;
        Some((self.w.div_ceil(t.w), self.h.div_ceil(t.h)))
    }

    /// The tile grid of layer `li` in `frame`, when it has one.
    pub fn grid(&self, frame: usize, li: usize) -> Option<&Vec<u32>> {
        self.frames[frame].grids.get(li)?.as_ref()
    }

    /// The top-left pixel of grid cell `k`.
    fn cell_origin(&self, k: usize) -> (usize, usize) {
        let t = self.tileset.as_ref().expect("a tileset");
        let cols = self.w.div_ceil(t.w);
        (k % cols * t.w, k / cols * t.h)
    }

    /// The grid for layer `li` in `frame` as its pixels stand: each cell matched to a tile with the same
    /// pixels, or added to the tileset as a new one.
    fn grid_from_pixels(&mut self, frame: usize, li: usize) -> Vec<u32> {
        let (cols, rows) = self.grid_size().expect("a tileset");
        let mut grid = Vec::with_capacity(cols * rows);
        for k in 0..cols * rows {
            let (x0, y0) = self.cell_origin(k);
            let ts = self.tileset.as_mut().expect("a tileset");
            let cell = cut(&self.frames[frame].cels[li], x0, y0, ts.w, ts.h);
            let i = match ts.tiles.iter().position(|t| *t == cell) {
                Some(i) => i,
                None => {
                    ts.tiles.push(cell);
                    ts.tiles.len() - 1
                }
            };
            grid.push(i as u32);
        }
        grid
    }

    fn set_grid(&mut self, frame: usize, li: usize, grid: Option<Vec<u32>>) {
        let n = self.layers.len();
        let grids = &mut self.frames[frame].grids;
        if grids.len() < n {
            grids.resize(n, None);
        }
        grids[li] = grid;
    }

    /// Makes layer `li` a tilemap of `w` × `h` tiles: every frame is cut into tiles, and identical tiles
    /// are kept once. Returns how many tiles the tileset holds, not counting the empty one.
    pub fn make_tilemap(&mut self, li: usize, w: usize, h: usize) -> Result<usize, String> {
        if self.layers[li].folder {
            return Err("A folder has no pixels to make tiles from".into());
        }
        if !(1..=MAX_TILE).contains(&w) || !(1..=MAX_TILE).contains(&h) {
            return Err(format!("Tiles are 1 to {MAX_TILE} pixels on a side"));
        }
        match &self.tileset {
            Some(t) if (t.w, t.h) != (w, h) => {
                return Err(format!("This sprite's tiles are {} × {}; it has one tile size", t.w, t.h));
            }
            Some(_) => {}
            None => self.tileset = Some(Tileset { w, h, tiles: vec![Image::new(w, h)], props: Default::default() }),
        }
        for f in 0..self.frames.len() {
            let grid = self.grid_from_pixels(f, li);
            self.set_grid(f, li, Some(grid));
        }
        self.layers[li].tilemap = true;
        Ok(self.tileset.as_ref().map_or(0, |t| t.tiles.len() - 1))
    }

    /// Cuts every tilemap layer again into tiles of `w` × `h`, keeping their pictures. The tiles are new, so
    /// their names and solid flags go. Returns how many tiles the new tileset holds, not counting the empty one.
    pub fn retile(&mut self, w: usize, h: usize) -> Result<usize, String> {
        let layers: Vec<usize> = (0..self.layers.len()).filter(|&li| self.layers[li].tilemap).collect();
        if layers.is_empty() {
            return Err("Make a tilemap layer first".into());
        }
        if !(1..=MAX_TILE).contains(&w) || !(1..=MAX_TILE).contains(&h) {
            return Err(format!("Tiles are 1 to {MAX_TILE} pixels on a side"));
        }
        self.tileset = None;
        let mut tiles = 0;
        for li in layers {
            tiles = self.make_tilemap(li, w, h)?;
        }
        Ok(tiles)
    }

    /// Whether a tileset of tiles `tw` × `th` can go in this sprite: it has none yet, or it has tiles
    /// of that size already.
    pub fn check_tile_size(&self, tw: usize, th: usize) -> Result<(), String> {
        match &self.tileset {
            Some(t) if (t.w, t.h) != (tw, th) => Err(format!("The sprite's tiles are {} × {}", t.w, t.h)),
            _ => Ok(()),
        }
    }

    /// Cuts the image `sheet` into tiles of `tw` × `th` (row by row, the last column and row padded with
    /// clear pixels) and adds each one that the tileset doesn't hold yet. Returns how many were added.
    pub fn import_tiles(&mut self, sheet: &Image, tw: usize, th: usize) -> Result<usize, String> {
        self.check_tile_size(tw, th)?;
        let (cols, rows) = (sheet.w.div_ceil(tw), sheet.h.div_ceil(th));
        if cols * rows == 0 {
            return Err("The image is empty".into());
        }
        let ts = self.tileset.get_or_insert_with(|| Tileset {
            w: tw,
            h: th,
            tiles: vec![Image::new(tw, th)],
            props: Default::default(),
        });
        let mut added = 0;
        for r in 0..rows {
            for c in 0..cols {
                let tile = cut(sheet, c * tw, r * th, tw, th);
                if !ts.tiles.contains(&tile) {
                    ts.tiles.push(tile);
                    added += 1;
                }
            }
        }
        Ok(added)
    }

    /// Sets the name and collision of tile `t`. A tile with no name and no collision goes back to having none.
    pub fn set_tile_props(&mut self, t: u32, props: crate::doc::TileProps) -> Result<(), String> {
        let ts = self.tileset.as_mut().ok_or("There is no tileset")?;
        if t as usize >= ts.tiles.len() || t == 0 {
            return Err("There is no such tile".into());
        }
        if props == crate::doc::TileProps::default() {
            ts.props.remove(&t);
        } else {
            ts.props.insert(t, props);
        }
        Ok(())
    }

    /// The cells of the grid that the pixel rectangle `r` touches, as (column, row, columns, rows), or None
    /// when it touches none or the sprite has no tileset.
    pub fn cells_in(&self, r: crate::core::IRect) -> Option<(usize, usize, usize, usize)> {
        let (cols, rows) = self.grid_size()?;
        let t = self.tileset.as_ref()?;
        let r = r.intersect(&crate::core::IRect { x: 0, y: 0, w: self.w as i32, h: self.h as i32 });
        if r.w <= 0 || r.h <= 0 {
            return None;
        }
        let c0 = (r.x as usize) / t.w;
        let r0 = (r.y as usize) / t.h;
        let c1 = ((r.x + r.w - 1) as usize / t.w).min(cols - 1);
        let r1 = ((r.y + r.h - 1) as usize / t.h).min(rows - 1);
        Some((c0, r0, c1 - c0 + 1, r1 - r0 + 1))
    }

    /// Flips or turns a block of cells in `frame` on tilemap layer `li`: `op` is `TILE_FLIP_X`,
    /// `TILE_FLIP_Y` or `TILE_TURN`. Each cell moves to its new place in the block, shows its picture
    /// with `op` applied, and its pixels are drawn again. A turn needs a square block of square tiles.
    pub fn turn_block(
        &mut self,
        frame: usize,
        li: usize,
        block: (usize, usize, usize, usize),
        op: u32,
    ) -> Result<(), String> {
        let (c0, r0, w, h) = block;
        let (cols, _) = self.grid_size().ok_or("There is no tileset")?;
        let (tw, th) = self.tileset.as_ref().map(|t| (t.w, t.h)).ok_or("There is no tileset")?;
        let grid = self.grid(frame, li).ok_or("This layer has no tiles in this frame")?.clone();
        if op == TILE_TURN && (w != h || tw != th) {
            return Err("Turning needs a square block of square tiles".into());
        }
        let mut moved = grid.clone();
        for r in r0..r0 + h {
            for c in c0..c0 + w {
                let (tc, tr) = match op {
                    TILE_FLIP_X => (c0 + (w - 1 - (c - c0)), r),
                    TILE_FLIP_Y => (c, r0 + (h - 1 - (r - r0))),
                    _ => (c0 + (h - 1 - (r - r0)), r0 + (c - c0)),
                };
                let v = grid[r * cols + c];
                moved[tr * cols + tc] = tile_index(v) | then(v & !TILE_MASK, op);
            }
        }
        self.set_grid(frame, li, Some(moved.clone()));
        let tiles = self.tileset.as_ref().expect("a tileset").tiles.clone();
        for r in r0..r0 + h {
            for c in c0..c0 + w {
                let v = moved[r * cols + c];
                let picture = match tiles.get(tile_index(v) as usize) {
                    Some(tile) => orient(tile, v),
                    None => Image::new(tw, th),
                };
                paste(Arc::make_mut(&mut self.frames[frame].cels[li]), c * tw, r * th, &picture);
            }
        }
        Ok(())
    }

    /// The tileset as one picture (the atlas): its tiles in rows, `columns` to a row, the empty tile first.
    /// Returns the picture and the number of columns, or None without a tileset.
    pub fn atlas(&self) -> Option<(Image, usize)> {
        let ts = self.tileset.as_ref()?;
        let n = ts.tiles.len();
        let cols = (n as f64).sqrt().ceil().max(1.0) as usize;
        let rows = n.div_ceil(cols);
        let mut out = Image::new(cols * ts.w, rows * ts.h);
        for (i, tile) in ts.tiles.iter().enumerate() {
            paste(&mut out, (i % cols) * ts.w, (i / cols) * ts.h, tile);
        }
        Some((out, cols))
    }

    /// Fills every cell of tilemap layer `li` in `frame` with tile `t`, in its orientation. Returns how many
    /// cells there are, or None when the layer has no grid in that frame.
    pub fn fill_tiles(&mut self, frame: usize, li: usize, t: u32) -> Option<usize> {
        let (cols, rows) = self.grid_size()?;
        self.grid(frame, li)?;
        for k in 0..cols * rows {
            let (x0, y0) = self.cell_origin(k);
            self.place_tile(frame, li, (x0 as i32, y0 as i32), t);
        }
        Some(cols * rows)
    }

    /// Makes layer `li` an ordinary layer again, keeping its pixels. The tileset goes when no tilemap
    /// layer is left.
    pub fn make_pixels(&mut self, li: usize) {
        self.layers[li].tilemap = false;
        for f in &mut self.frames {
            if let Some(g) = f.grids.get_mut(li) {
                *g = None;
            }
            if f.grids.iter().all(Option::is_none) {
                f.grids.clear();
            }
        }
        if !self.layers.iter().any(|l| l.tilemap) {
            self.tileset = None;
        }
    }

    /// The grid cell under sprite pixel `p`, if it is on the sprite and the sprite has a tileset.
    fn cell_at(&self, p: (i32, i32)) -> Option<usize> {
        let t = self.tileset.as_ref()?;
        if p.0 < 0 || p.1 < 0 || p.0 as usize >= self.w || p.1 as usize >= self.h {
            return None;
        }
        let cols = self.w.div_ceil(t.w);
        Some(p.1 as usize / t.h * cols + p.0 as usize / t.w)
    }

    /// What a click with tile `t` would place in the cell under `p`: the cell's top-left pixel and the
    /// tile turned as it will be placed. None off the sprite, or without a tileset.
    pub fn brush_preview(&self, p: (i32, i32), t: u32) -> Option<((usize, usize), Image)> {
        let k = self.cell_at(p)?;
        let tile = orient(self.tileset.as_ref()?.tiles.get(tile_index(t) as usize)?, t);
        Some((self.cell_origin(k), tile))
    }

    /// The tile of the cell under `p` on tilemap layer `li` in `frame`.
    pub fn tile_at(&self, frame: usize, li: usize, p: (i32, i32)) -> Option<u32> {
        let k = self.cell_at(p)?;
        self.grid(frame, li)?.get(k).copied()
    }

    /// Puts tile `t` in the cell under `p` on tilemap layer `li` in `frame`, drawing its pixels. Returns
    /// the cell, or None when there is nothing to place there.
    pub fn place_tile(&mut self, frame: usize, li: usize, p: (i32, i32), t: u32) -> Option<usize> {
        let k = self.cell_at(p)?;
        let tile = orient(self.tileset.as_ref()?.tiles.get(tile_index(t) as usize)?, t);
        let grid = self.frames[frame].grids.get_mut(li)?.as_mut()?;
        *grid.get_mut(k)? = t;
        let (x0, y0) = self.cell_origin(k);
        paste(Arc::make_mut(&mut self.frames[frame].cels[li]), x0, y0, &tile);
        Some(k)
    }

    /// Copies tile `t` into the cell under `p` on an ordinary layer `li` in `frame`. Unlike `place_tile`
    /// the cell is only pixels: no grid, and the copy does not follow the tile when it is edited. On a
    /// background layer (`blank` is its secondary colour) transparent pixels take that colour instead, so
    /// the layer stays opaque. Returns the cell, or None when there is nothing to copy.
    pub fn stamp_tile(&mut self, frame: usize, li: usize, p: (i32, i32), t: u32, blank: Option<Rgba>) -> Option<usize> {
        let k = self.cell_at(p)?;
        let tile = orient(self.tileset.as_ref()?.tiles.get(tile_index(t) as usize)?, t);
        let (x0, y0) = self.cell_origin(k);
        let cel = Arc::make_mut(self.frames.get_mut(frame)?.cels.get_mut(li)?);
        for y in 0..tile.h {
            for x in 0..tile.w {
                let c = tile.get(x as i32, y as i32);
                let c = match blank {
                    Some(b) if c[3] == 0 => b,
                    _ => c,
                };
                cel.set((x0 + x) as i32, (y0 + y) as i32, c);
            }
        }
        Some(k)
    }

    /// The tile whose pixels equal the cell under `p` on an ordinary layer `li` in `frame`, if one does.
    pub fn tile_matching(&self, frame: usize, li: usize, p: (i32, i32)) -> Option<u32> {
        let k = self.cell_at(p)?;
        let ts = self.tileset.as_ref()?;
        let (x0, y0) = self.cell_origin(k);
        let cell = cut(self.frames.get(frame)?.cels.get(li)?, x0, y0, ts.w, ts.h);
        ts.tiles.iter().position(|t| *t == cell).map(|i| i as u32)
    }

    /// Drops the tiles no cell uses, in any frame or tilemap layer, and renumbers the grids to match. The
    /// empty tile always stays. Returns how many tiles went, and each old tile's new number (None for a
    /// tile that went).
    pub fn remove_unused_tiles(&mut self) -> (usize, Vec<Option<u32>>) {
        let Some(n) = self.tileset.as_ref().map(|t| t.tiles.len()) else { return (0, Vec::new()) };
        let mut used = vec![false; n];
        used[0] = true;
        for f in &self.frames {
            for (li, grid) in f.grids.iter().enumerate() {
                if self.layers.get(li).is_some_and(|l| l.tilemap) {
                    for &t in grid.iter().flatten() {
                        if let Some(u) = used.get_mut(tile_index(t) as usize) {
                            *u = true;
                        }
                    }
                }
            }
        }
        let mut map = vec![None; n];
        let mut next = 0u32;
        for (i, &u) in used.iter().enumerate() {
            if u {
                map[i] = Some(next);
                next += 1;
            }
        }
        let removed = n - next as usize;
        if removed > 0 {
            let ts = self.tileset.as_mut().expect("a tileset");
            let tiles = std::mem::take(&mut ts.tiles);
            ts.tiles = tiles.into_iter().zip(&used).filter(|(_, &u)| u).map(|(t, _)| t).collect();
            // A tile's name and collision move with it, and go with a tile that went.
            ts.props = std::mem::take(&mut ts.props)
                .into_iter()
                .filter_map(|(old, p)| map.get(old as usize).copied().flatten().map(|new| (new, p)))
                .collect();
            for f in &mut self.frames {
                for t in f.grids.iter_mut().flatten().flatten() {
                    if let Some(new) = map.get(tile_index(*t) as usize).copied().flatten() {
                        *t = new | (*t & !TILE_MASK);
                    }
                }
            }
        }
        (removed, map)
    }

    /// Whether every cell of layer `li` in `frame` shows its tile.
    fn grid_matches(&self, frame: usize, li: usize) -> bool {
        let (Some(ts), Some((cols, rows)), Some(grid)) = (&self.tileset, self.grid_size(), self.grid(frame, li)) else {
            return false;
        };
        grid.len() == cols * rows
            && grid.iter().enumerate().all(|(k, &t)| {
                let (x0, y0) = self.cell_origin(k);
                ts.tiles
                    .get(tile_index(t) as usize)
                    .is_some_and(|tile| cut(&self.frames[frame].cels[li], x0, y0, ts.w, ts.h) == orient(tile, t))
            })
    }

    /// Keeps the tilemap layers sound after a change. A frame with no grid yet (a new one) gets one from
    /// its pixels. A tilemap layer whose grid no longer matches its pixels in some frame other than
    /// `skip`, or whose grid no longer fits the sprite, becomes an ordinary layer, keeping its pixels.
    /// Returns the names of the layers that did.
    pub fn fix_tilemaps(&mut self, skip: Option<usize>) -> Vec<String> {
        let mut dropped = Vec::new();
        for li in 0..self.layers.len() {
            if !self.layers[li].tilemap {
                continue;
            }
            let Some((cols, rows)) = self.grid_size() else {
                self.layers[li].tilemap = false;
                dropped.push(self.layers[li].name.clone());
                continue;
            };
            for f in 0..self.frames.len() {
                if self.grid(f, li).is_none() {
                    let grid = self.grid_from_pixels(f, li);
                    self.set_grid(f, li, Some(grid));
                }
            }
            let broken = (0..self.frames.len()).any(|f| {
                let wrong_size = self.grid(f, li).is_none_or(|g| g.len() != cols * rows);
                wrong_size || Some(f) != skip && !self.grid_matches(f, li)
            });
            if broken {
                dropped.push(self.layers[li].name.clone());
                self.make_pixels(li);
            }
        }
        if !self.layers.iter().any(|l| l.tilemap) {
            self.tileset = None;
            for f in &mut self.frames {
                f.grids.clear();
            }
        }
        dropped
    }

    /// Carries pixel edits on the tilemap layers of `frame` into their tiles. A cell that no longer shows
    /// its tile changes that tile, and every other copy of it that still shows the old tile is redrawn.
    /// An edited empty cell, or a second copy edited differently at the same time, gets a new tile of
    /// its own. Tiles are kept as they are stored (unturned), so an edit to a turned or flipped cell is
    /// turned back before it goes into its tile. Returns whether anything changed.
    pub fn sync_tile_edits(&mut self, frame: usize) -> bool {
        let Some((cols, rows)) = self.grid_size() else { return false };
        let (tw, th) = self.tileset.as_ref().map(|t| (t.w, t.h)).expect("a tileset");
        let mut changed = false;
        for li in 0..self.layers.len() {
            if !self.layers[li].tilemap || self.grid(frame, li).is_none_or(|g| g.len() != cols * rows) {
                continue;
            }
            let mut taken: Vec<u32> = Vec::new();
            for k in 0..cols * rows {
                let (x0, y0) = self.cell_origin(k);
                let cell = cut(&self.frames[frame].cels[li], x0, y0, tw, th);
                let t = self.grid(frame, li).expect("a grid")[k];
                let idx = tile_index(t);
                let blank = cell.px.iter().all(|p| p[3] == 0);
                let tiles = &self.tileset.as_ref().expect("a tileset").tiles;
                if tiles.get(idx as usize).map(|tile| orient(tile, t)).as_ref() == Some(&cell) {
                    continue;
                }
                changed = true;
                // An erased cell shows the empty tile; the other cells are not given a tile of nothing.
                if blank {
                    self.set_grid_cell(frame, li, k, 0);
                    let ts = self.tileset.as_mut().expect("a tileset");
                    if let Some(slot) = ts.tiles.get_mut(idx as usize).filter(|_| idx != 0) {
                        let old = std::mem::replace(slot, Image::new(tw, th));
                        taken.push(idx);
                        self.redraw_copies(idx, &old, &Image::new(tw, th), true, (frame, li, k));
                    }
                    continue;
                }
                let plain = orient(&cell, undo(t));
                let tiles = &mut self.tileset.as_mut().expect("a tileset").tiles;
                if idx == 0 || taken.contains(&idx) || idx as usize >= tiles.len() {
                    tiles.push(plain);
                    let new = (tiles.len() - 1) as u32;
                    self.set_grid_cell(frame, li, k, new | (t & !TILE_MASK));
                    continue;
                }
                let old = std::mem::replace(&mut tiles[idx as usize], plain.clone());
                taken.push(idx);
                self.redraw_copies(idx, &old, &plain, false, (frame, li, k));
                self.set_grid_cell(frame, li, k, idx | (t & !TILE_MASK));
            }
        }
        changed
    }

    /// Sets the tile value of cell `k` on tilemap layer `li` in `frame`.
    fn set_grid_cell(&mut self, frame: usize, li: usize, k: usize, v: u32) {
        if let Some(Some(g)) = self.frames[frame].grids.get_mut(li) {
            g[k] = v;
        }
    }

    /// Redraws every cell that shows tile `t` with its old pixels `old` as `new`, apart from `except`. A
    /// redrawn cell keeps its orientation and shows the tile `t` unless `blank`, when it shows the empty tile.
    fn redraw_copies(&mut self, t: u32, old: &Image, new: &Image, blank: bool, except: (usize, usize, usize)) {
        for f in 0..self.frames.len() {
            for li in 0..self.layers.len() {
                if !self.layers[li].tilemap {
                    continue;
                }
                let Some(grid) = self.grid(f, li).cloned() else { continue };
                for (k, &g) in grid.iter().enumerate() {
                    if tile_index(g) != t || (f, li, k) == except {
                        continue;
                    }
                    let (x0, y0) = self.cell_origin(k);
                    if cut(&self.frames[f].cels[li], x0, y0, old.w, old.h) == orient(old, g) {
                        paste(Arc::make_mut(&mut self.frames[f].cels[li]), x0, y0, &orient(new, g));
                        let v = if blank { 0 } else { t | (g & !TILE_MASK) };
                        self.set_grid_cell(f, li, k, v);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Layer;

    /// A 4 × 2 sprite, one layer: two identical red 2 × 2 blocks side by side.
    fn twin_blocks() -> Sprite {
        let mut s = Sprite::new(4, 2);
        for y in 0..2 {
            for x in 0..4 {
                s.cel_mut(0, 0).set(x, y, [200, 0, 0, 255]);
            }
        }
        s
    }

    #[test]
    fn making_a_tilemap_keeps_identical_tiles_once() {
        let mut s = twin_blocks();
        assert_eq!(s.make_tilemap(0, 2, 2), Ok(1), "the two blocks are one tile");
        assert_eq!(s.grid(0, 0), Some(&vec![1, 1]));
        assert!(s.layers[0].tilemap);
        assert!(s.make_tilemap(0, 3, 3).is_err(), "a second tile size is refused");
        s.make_pixels(0);
        assert!(s.tileset.is_none(), "the tileset goes with the last tilemap");
        assert_eq!(s.cel(0, 0).get(3, 1), [200, 0, 0, 255], "the pixels stay");
    }

    #[test]
    fn painting_one_copy_of_a_tile_changes_every_copy() {
        let mut s = twin_blocks();
        s.make_tilemap(0, 2, 2).unwrap();
        s.cel_mut(0, 0).set(0, 0, [0, 0, 255, 255]);
        assert!(s.sync_tile_edits(0));
        assert_eq!(s.cel(0, 0).get(2, 0), [0, 0, 255, 255], "the other copy follows");
        assert_eq!(s.tileset.as_ref().unwrap().tiles[1].get(0, 0), [0, 0, 255, 255]);
        assert!(!s.sync_tile_edits(0), "nothing more to carry");
    }

    /// A 2 × 2 tile with one blue pixel in its top-left corner, and the rest red.
    fn lopsided() -> Image {
        let mut t = Image::new(2, 2);
        for y in 0..2 {
            for x in 0..2 {
                t.set(x, y, [200, 0, 0, 255]);
            }
        }
        t.set(0, 0, [0, 0, 200, 255]);
        t
    }

    #[test]
    fn retiling_keeps_the_pictures_and_cuts_them_at_the_new_size() {
        let mut s = Sprite::new(4, 4);
        s.cel_mut(0, 0).set(0, 0, [200, 0, 0, 255]);
        s.cel_mut(0, 0).set(3, 3, [0, 0, 200, 255]);
        s.make_tilemap(0, 2, 2).unwrap();
        let picture = s.cel(0, 0).clone();
        assert_eq!(s.retile(4, 4), Ok(1), "the one 4 × 4 cell is one tile");
        assert_eq!(s.tileset.as_ref().map(|t| (t.w, t.h)), Some((4, 4)));
        assert!(s.cel(0, 0) == &picture, "the picture is unchanged");
        assert_eq!(s.frames[0].grids[0].as_ref().map(Vec::len), Some(1), "one cell of 4 × 4");
        assert!(s.retile(0, 4).is_err(), "a zero size is refused");
        let mut plain = Sprite::new(2, 2);
        assert!(plain.retile(1, 1).is_err(), "a sprite with no tilemap has nothing to cut");
    }

    #[test]
    fn every_orientation_composes_with_every_other() {
        let mut sample = Image::new(2, 2);
        sample.set(0, 0, [1, 0, 0, 255]);
        sample.set(1, 0, [2, 0, 0, 255]);
        sample.set(0, 1, [3, 0, 0, 255]);
        sample.set(1, 1, [4, 0, 0, 255]);
        let all: Vec<u32> = (0..8).map(orientation).collect();
        for &a in &all {
            for &op in &all {
                assert_eq!(orient(&orient(&sample, a), op), orient(&sample, then(a, op)), "{a:#x} then {op:#x}");
            }
            assert_eq!(then(a, undo(a)), 0, "undoing {a:#x} gives the plain tile");
        }
    }

    #[test]
    fn a_turn_is_a_quarter_clockwise_and_a_flip_is_across() {
        let t = lopsided();
        let turned = orient(&t, TILE_TURN);
        assert_eq!(turned.get(1, 0), t.get(0, 0), "the top-left corner goes to the top-right");
        assert_eq!(turned.get(0, 0), t.get(0, 1));
        assert_eq!(orient(&t, TILE_FLIP_X).get(1, 0), t.get(0, 0));
        assert_eq!(orient(&t, TILE_FLIP_Y).get(0, 1), t.get(0, 0));
    }

    #[test]
    fn the_brush_preview_is_the_tile_turned_as_it_will_be_placed() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        s.tileset.as_mut().unwrap().tiles.push(lopsided());
        // The cell under (3, 1) is the second one, which starts at (2, 0).
        let (origin, tile) = s.brush_preview((3, 1), 1 | TILE_FLIP_X).unwrap();
        assert_eq!(origin, (2, 0));
        assert_eq!(tile.get(1, 0), [0, 0, 200, 255], "the blue corner is at the top-right, as it is placed");
        assert!(s.brush_preview((4, 0), 1).is_none(), "off the sprite there is no preview");
    }

    #[test]
    fn a_placed_flipped_tile_draws_its_flipped_picture() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        s.tileset.as_mut().unwrap().tiles.push(lopsided());
        s.place_tile(0, 0, (2, 0), 1 | TILE_FLIP_X).unwrap();
        assert_eq!(s.cel(0, 0).get(3, 0), [0, 0, 200, 255], "the blue corner moves to the top-right");
        assert_eq!(s.tile_at(0, 0, (2, 0)), Some(1 | TILE_FLIP_X));
        assert!(!s.sync_tile_edits(0), "a placed tile is not an edit to carry");
    }

    #[test]
    fn an_edit_to_a_flipped_cell_is_carried_back_unflipped() {
        let (red, blue, green) = ([200, 0, 0, 255], [0, 0, 200, 255], [0, 200, 0, 255]);
        let mut s = Sprite::new(4, 2);
        for y in 0..2 {
            for x in 0..4 {
                s.cel_mut(0, 0).set(x, y, red);
            }
        }
        s.cel_mut(0, 0).set(0, 0, blue);
        // Cell 1 is cell 0 flipped across: its blue corner is at the top-right.
        s.cel_mut(0, 0).set(2, 0, red);
        s.cel_mut(0, 0).set(3, 0, blue);
        s.make_tilemap(0, 2, 2).unwrap();
        s.frames[0].grids[0].as_mut().unwrap()[1] = 1 | TILE_FLIP_X;
        assert!(!s.sync_tile_edits(0), "the flipped cell already shows its tile");
        // Paint the bottom-left corner of cell 1, which is the bottom-right of tile 1 once it is unflipped.
        s.cel_mut(0, 0).set(2, 1, green);
        assert!(s.sync_tile_edits(0));
        let tiles = &s.tileset.as_ref().unwrap().tiles;
        assert_eq!(tiles[1].get(1, 1), green, "the edit is stored in the unturned tile");
        assert_eq!(s.cel(0, 0).get(1, 1), green, "the plain copy follows");
        assert_eq!(s.cel(0, 0).get(0, 0), blue, "the rest of the tile is unchanged");
        assert_eq!(s.grid(0, 0), Some(&vec![1, 1 | TILE_FLIP_X]), "the flipped cell keeps its flip");
    }

    #[test]
    fn removing_unused_tiles_keeps_each_cells_orientation() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        let ts = s.tileset.as_mut().unwrap();
        ts.tiles.insert(1, Image::new(2, 2)); // unused
        ts.tiles.push(lopsided());
        s.frames[0].grids[0] = Some(vec![2 | TILE_FLIP_X | TILE_TURN, 0]);
        assert_eq!(s.remove_unused_tiles().0, 1);
        assert_eq!(s.grid(0, 0), Some(&vec![1 | TILE_FLIP_X | TILE_TURN, 0]));
    }

    #[test]
    fn filling_a_layer_places_one_tile_in_every_cell() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        s.tileset.as_mut().unwrap().tiles.push(lopsided());
        assert_eq!(s.fill_tiles(0, 0, 1 | TILE_TURN), Some(2), "two cells");
        assert_eq!(s.grid(0, 0), Some(&vec![1 | TILE_TURN, 1 | TILE_TURN]));
        assert_eq!(s.cel(0, 0).get(3, 0), orient(&lopsided(), TILE_TURN).get(1, 0));
    }

    #[test]
    fn the_atlas_lays_the_tiles_out_in_rows() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        s.tileset.as_mut().unwrap().tiles.push(lopsided());
        s.tileset.as_mut().unwrap().tiles.push(lopsided());
        let (img, cols) = s.atlas().unwrap();
        assert_eq!(cols, 2, "three tiles make a 2 × 2 grid");
        assert_eq!((img.w, img.h), (4, 4));
        assert_eq!(img.get(0, 2), lopsided().get(0, 0), "the third tile is in the second row");
    }

    #[test]
    fn tile_names_and_solid_flags_follow_their_tiles() {
        use crate::doc::TileProps;
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        let ts = s.tileset.as_mut().unwrap();
        ts.tiles.insert(1, Image::new(2, 2)); // unused
        ts.tiles.push(lopsided());
        s.frames[0].grids[0] = Some(vec![2, 0]);
        let wall = TileProps { name: "Wall".into(), solid: true };
        assert!(s.set_tile_props(0, wall.clone()).is_err(), "the empty tile has no properties");
        s.set_tile_props(2, wall.clone()).unwrap();
        assert_eq!(s.remove_unused_tiles().0, 1);
        let props = &s.tileset.as_ref().unwrap().props;
        assert_eq!(props.get(&1), Some(&wall), "the wall moved down with its tile");
        assert_eq!(props.len(), 1);
        s.set_tile_props(1, TileProps::default()).unwrap();
        assert!(s.tileset.as_ref().unwrap().props.is_empty(), "no name and no collision is no entry");
    }

    #[test]
    fn a_selection_covers_the_cells_it_touches() {
        use crate::core::IRect;
        let mut s = Sprite::new(4, 4);
        s.make_tilemap(0, 2, 2).unwrap();
        assert_eq!(s.cells_in(IRect { x: 1, y: 0, w: 2, h: 1 }), Some((0, 0, 2, 1)));
        assert_eq!(s.cells_in(IRect { x: 0, y: 0, w: 4, h: 4 }), Some((0, 0, 2, 2)));
        assert_eq!(s.cells_in(IRect { x: 9, y: 9, w: 2, h: 2 }), None);
    }

    #[test]
    fn a_flipped_block_moves_its_cells_and_flips_their_pictures() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        s.tileset.as_mut().unwrap().tiles.push(lopsided());
        s.place_tile(0, 0, (0, 0), 1).unwrap();
        s.turn_block(0, 0, (0, 0, 2, 1), TILE_FLIP_X).unwrap();
        assert_eq!(s.grid(0, 0), Some(&vec![TILE_FLIP_X, 1 | TILE_FLIP_X]));
        assert_eq!(s.cel(0, 0).get(3, 0), [0, 0, 200, 255], "the blue corner is now at the top-right");
        assert_eq!(s.cel(0, 0).get(0, 0)[3], 0, "the empty cell moved left");
    }

    #[test]
    fn a_turned_block_moves_each_cell_clockwise() {
        let mut s = Sprite::new(4, 4);
        s.make_tilemap(0, 2, 2).unwrap();
        s.tileset.as_mut().unwrap().tiles.push(lopsided());
        s.place_tile(0, 0, (0, 0), 1).unwrap();
        s.turn_block(0, 0, (0, 0, 2, 2), TILE_TURN).unwrap();
        // The top-left cell goes to the top-right.
        assert_eq!(s.grid(0, 0).unwrap()[1], 1 | TILE_TURN);
        assert_eq!(s.cel(0, 0).get(2 + 1, 0), orient(&lopsided(), TILE_TURN).get(1, 0));
        assert!(s.turn_block(0, 0, (0, 0, 2, 1), TILE_TURN).is_err(), "a turn needs a square block");
    }

    #[test]
    fn importing_a_sheet_adds_its_distinct_tiles() {
        // Two 2 × 2 tiles, red and blue, and a third copy of red in a 6 × 2 sheet with a padded last column.
        let mut sheet = Image::new(6, 2);
        for y in 0..2 {
            for x in 0..2 {
                sheet.set(x, y, [200, 0, 0, 255]);
                sheet.set(x + 2, y, [0, 0, 200, 255]);
                sheet.set(x + 4, y, [200, 0, 0, 255]);
            }
        }
        let mut s = Sprite::new(4, 2);
        assert_eq!(s.import_tiles(&sheet, 2, 2), Ok(2), "red and blue, once each");
        let ts = s.tileset.as_ref().unwrap();
        assert_eq!((ts.w, ts.h, ts.tiles.len()), (2, 2, 3), "the clear tile, then the two colours");
        assert_eq!(s.import_tiles(&sheet, 2, 2), Ok(0), "a second import adds nothing new");
        assert!(s.import_tiles(&sheet, 3, 3).is_err(), "a different tile size is refused");
    }

    #[test]
    fn a_partly_filled_last_column_is_padded_with_clear_pixels() {
        let mut sheet = Image::new(3, 2);
        sheet.set(2, 0, [1, 2, 3, 255]);
        let mut s = Sprite::new(4, 2);
        assert_eq!(s.import_tiles(&sheet, 2, 2), Ok(1));
        let tile = &s.tileset.as_ref().unwrap().tiles[1];
        assert_eq!(tile.get(0, 0), [1, 2, 3, 255]);
        assert_eq!(tile.get(1, 1)[3], 0, "the pixels past the sheet's edge are clear");
    }

    #[test]
    fn erasing_one_copy_of_a_tile_erases_every_copy() {
        let mut s = twin_blocks();
        s.make_tilemap(0, 2, 2).unwrap();
        for y in 0..2 {
            for x in 0..2 {
                s.cel_mut(0, 0).set(x, y, [0, 0, 0, 0]);
            }
        }
        assert!(s.sync_tile_edits(0));
        assert_eq!(s.cel(0, 0).get(3, 1)[3], 0, "the other copy is erased too");
        assert_eq!(s.grid(0, 0), Some(&vec![0, 0]), "both cells are the empty tile");
    }

    #[test]
    fn painting_an_empty_cell_makes_a_new_tile() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        assert_eq!(s.grid(0, 0), Some(&vec![0, 0]));
        s.cel_mut(0, 0).set(3, 1, [1, 2, 3, 255]);
        s.sync_tile_edits(0);
        assert_eq!(s.grid(0, 0), Some(&vec![0, 1]));
        assert_eq!(s.cel(0, 0).get(1, 1)[3], 0, "the other empty cell stays empty");
    }

    #[test]
    fn a_change_to_other_frames_turns_the_layer_back_into_pixels() {
        let mut s = twin_blocks();
        let f = s.frames[0].clone();
        s.insert_frame_after(0, f);
        s.make_tilemap(0, 2, 2).unwrap();
        assert!(s.fix_tilemaps(Some(0)).is_empty(), "every frame matches its grid");
        s.cel_mut(1, 0).set(0, 0, [9, 9, 9, 255]);
        assert_eq!(s.fix_tilemaps(Some(0)), vec!["Layer 1".to_string()]);
        assert!(!s.layers[0].tilemap);
        assert_eq!(s.cel(1, 0).get(0, 0), [9, 9, 9, 255]);
    }

    #[test]
    fn a_placed_tile_draws_its_pixels_and_can_be_picked_back() {
        let mut s = twin_blocks();
        s.make_tilemap(0, 2, 2).unwrap();
        assert_eq!(s.place_tile(0, 0, (3, 1), 0), Some(1));
        assert_eq!(s.cel(0, 0).get(3, 1)[3], 0, "the empty tile clears the cell");
        assert_eq!(s.tile_at(0, 0, (2, 0)), Some(0));
        assert_eq!(s.place_tile(0, 0, (2, 0), 1), Some(1));
        assert_eq!(s.cel(0, 0).get(3, 1), [200, 0, 0, 255]);
        assert_eq!(s.place_tile(0, 0, (9, 9), 1), None, "off the sprite");
        assert_eq!(s.place_tile(0, 0, (0, 0), 7), None, "no such tile");
        assert!(!s.sync_tile_edits(0), "a placed tile is not an edit to carry");
    }

    #[test]
    fn stamping_copies_a_tile_without_a_grid() {
        let mut s = twin_blocks();
        s.make_tilemap(0, 2, 2).unwrap();
        s.insert_layer(1, Layer::new("Plain"), None);
        assert_eq!(s.stamp_tile(0, 1, (2, 0), 1, None), Some(1));
        assert_eq!(s.cel(0, 1).get(3, 1), [200, 0, 0, 255], "the tile's pixels are copied");
        assert!(s.grid(0, 1).is_none(), "an ordinary layer keeps no grid");
        assert!(!s.layers[1].tilemap);
        assert_eq!(s.stamp_tile(0, 1, (2, 0), 0, None), Some(1));
        assert_eq!(s.cel(0, 1).get(3, 1)[3], 0, "the empty tile clears the cell");
        assert_eq!(s.stamp_tile(0, 1, (2, 0), 0, Some([5, 6, 7, 255])), Some(1));
        assert_eq!(s.cel(0, 1).get(2, 0), [5, 6, 7, 255], "a background's empty tile takes the colour");
        assert_eq!(s.stamp_tile(0, 1, (9, 9), 1, None), None, "off the sprite");
        assert_eq!(s.stamp_tile(0, 1, (0, 0), 7, None), None, "no such tile");
    }

    #[test]
    fn alt_picks_the_tile_an_ordinary_cell_matches() {
        let mut s = twin_blocks();
        s.make_tilemap(0, 2, 2).unwrap();
        s.insert_layer(1, Layer::new("Plain"), None);
        s.stamp_tile(0, 1, (2, 0), 1, None);
        assert_eq!(s.tile_matching(0, 1, (3, 1)), Some(1));
        assert_eq!(s.tile_matching(0, 1, (0, 0)), Some(0), "an empty cell matches the empty tile");
        s.cel_mut(0, 1).set(0, 0, [9, 9, 9, 255]);
        assert_eq!(s.tile_matching(0, 1, (0, 0)), None, "a cell that matches no tile");
    }

    #[test]
    fn unused_tiles_go_and_the_grid_is_renumbered() {
        let mut s = Sprite::new(6, 2);
        for (x, c) in [(0, [1, 0, 0, 255]), (2, [2, 0, 0, 255]), (4, [3, 0, 0, 255])] {
            s.cel_mut(0, 0).set(x, 0, c);
        }
        s.make_tilemap(0, 2, 2).unwrap();
        assert_eq!(s.grid(0, 0), Some(&vec![1, 2, 3]));
        s.place_tile(0, 0, (2, 0), 0);
        let (removed, map) = s.remove_unused_tiles();
        assert_eq!(removed, 1);
        assert_eq!(map, vec![Some(0), Some(1), None, Some(2)]);
        assert_eq!(s.grid(0, 0), Some(&vec![1, 0, 2]));
        assert_eq!(s.tileset.as_ref().unwrap().tiles.len(), 3);
        assert_eq!(s.cel(0, 0).get(4, 0), [3, 0, 0, 255], "the pixels don't change");
        assert!(s.fix_tilemaps(None).is_empty(), "the renumbered grid still matches");
        assert_eq!(s.remove_unused_tiles().0, 0, "nothing more to remove");
    }

    #[test]
    fn a_new_frame_gets_a_grid_from_its_pixels() {
        let mut s = twin_blocks();
        s.make_tilemap(0, 2, 2).unwrap();
        let blank = crate::doc::Frame {
            duration: 100,
            cels: vec![Arc::new(Image::new(4, 2))],
            hidden: Vec::new(),
            links: Vec::new(),
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        };
        s.frames.push(blank);
        assert!(s.fix_tilemaps(Some(0)).is_empty());
        assert_eq!(s.grid(1, 0), Some(&vec![0, 0]));
        s.insert_layer(1, Layer::new("Top"), None);
        assert!(s.grid(0, 1).is_none(), "a new layer is not a tilemap");
    }
}
