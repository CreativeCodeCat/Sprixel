//! Sprite sheets: the frames of a sprite laid out in one image, with the layout,
//! spacing, trimming and border options, and the JSON metadata that describes them.

use crate::core::IRect;
use crate::doc::{Image, Sprite};

/// How the frames are arranged in the sheet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// One row, left to right.
    Row,
    /// One column, top to bottom.
    Column,
    /// Rows of `columns` frames.
    Grid,
    /// Frames of their own sizes, packed onto shelves.
    Packed,
}

impl Layout {
    pub const ALL: [Layout; 4] = [Layout::Row, Layout::Column, Layout::Grid, Layout::Packed];

    /// The name in the metadata file.
    pub fn name(self) -> &'static str {
        match self {
            Layout::Row => "row",
            Layout::Column => "column",
            Layout::Grid => "grid",
            Layout::Packed => "packed",
        }
    }
}

/// What the sprite sheet export writes.
#[derive(Clone, PartialEq, Debug)]
pub struct SheetOptions {
    pub layout: Layout,
    /// Frames per row in the grid layout, 1 to `MAX_COLUMNS`.
    pub columns: usize,
    /// Empty margin around the whole sheet, in pixels.
    pub padding: usize,
    /// Gap between frames, in pixels.
    pub spacing: usize,
    /// Repeats each frame's edge pixels one pixel outwards, so filtered sampling does not bleed.
    pub extrude: bool,
    /// Crops each frame to its visible pixels; the metadata records where they were.
    pub trim: bool,
    /// Includes layers hidden with their eye toggle.
    pub include_hidden: bool,
    /// Writes the frames in reverse order.
    pub reverse: bool,
    /// Only the frames of this animation, or every frame when None.
    pub animation: Option<usize>,
    /// Writes a JSON file of frame rectangles and durations next to the PNG.
    pub json: bool,
    /// Opens the sheet in the default app after it is saved.
    pub open: bool,
}

/// The most frames a grid row can hold.
pub const MAX_COLUMNS: usize = 64;
/// The largest padding or spacing, in pixels.
pub const MAX_GAP: usize = 32;

impl Default for SheetOptions {
    fn default() -> Self {
        Self {
            layout: Layout::Row,
            columns: 4,
            padding: 0,
            spacing: 0,
            extrude: false,
            trim: false,
            include_hidden: false,
            reverse: false,
            animation: None,
            json: false,
            open: false,
        }
    }
}

/// One frame placed in the sheet.
#[derive(Clone, PartialEq, Debug)]
pub struct SheetFrame {
    /// Index of the frame in the sprite.
    pub frame: usize,
    pub name: String,
    /// Where the frame's pixels sit in the sheet.
    pub rect: IRect,
    /// Where the frame's pixels sit in the sprite (the whole frame unless trimmed).
    pub source: IRect,
    /// The frame's duration in milliseconds.
    pub duration: u32,
}

/// The finished sheet: the image and where each frame sits in it.
#[derive(Clone, PartialEq, Debug)]
pub struct Sheet {
    pub image: Image,
    pub frames: Vec<SheetFrame>,
}

/// The frames the options select, in output order.
pub fn frame_order(sprite: &Sprite, opts: &SheetOptions) -> Vec<usize> {
    let range = match opts.animation {
        Some(a) if a < sprite.animations.len() => sprite.anim_range(a),
        _ => 0..sprite.frames.len(),
    };
    let mut order: Vec<usize> = range.collect();
    if order.is_empty() {
        order.push(0);
    }
    if opts.reverse {
        order.reverse();
    }
    order
}

/// A frame ready to place: its pixels, with any border added, and where it came from.
struct Piece {
    frame: usize,
    pixels: Image,
    source: IRect,
    /// Size of the frame's cell: its pixels plus the border.
    w: i32,
    h: i32,
}

/// Lays out the selected frames of `sprite` as one sheet, without palette animation. `name` prefixes the
/// frame names.
#[cfg(test)]
pub fn build(sprite: &Sprite, name: &str, opts: &SheetOptions) -> Sheet {
    build_with_palette(sprite, &[], name, opts)
}

/// `build`, with the palette animation of `palette` (per-frame recolours and colour cycles) applied to
/// each frame.
pub fn build_with_palette(sprite: &Sprite, palette: &[crate::core::Rgba], name: &str, opts: &SheetOptions) -> Sheet {
    let border = if opts.extrude { 1 } else { 0 };
    let pieces: Vec<Piece> = frame_order(sprite, opts)
        .into_iter()
        .map(|f| {
            let img = sprite.exported_with_layers(f, opts.include_hidden, palette);
            let source = if opts.trim {
                img.content_bounds().unwrap_or(IRect::new(0, 0, 1, 1))
            } else {
                IRect::new(0, 0, img.w as i32, img.h as i32)
            };
            let pixels = img.crop(source);
            let (w, h) = (pixels.w as i32 + 2 * border, pixels.h as i32 + 2 * border);
            Piece { frame: f, pixels, source, w, h }
        })
        .collect();

    let gap = opts.spacing as i32;
    let cell_w = pieces.iter().map(|p| p.w).max().unwrap_or(1);
    let cell_h = pieces.iter().map(|p| p.h).max().unwrap_or(1);
    let n = pieces.len() as i32;
    // Where each piece's cell starts, and the size of the content before the padding.
    let (positions, width, height) = match opts.layout {
        Layout::Row => ((0..n).map(|i| (i * (cell_w + gap), 0)).collect(), n * cell_w + (n - 1) * gap, cell_h),
        Layout::Column => ((0..n).map(|i| (0, i * (cell_h + gap))).collect(), cell_w, n * cell_h + (n - 1) * gap),
        Layout::Grid => {
            let cols = opts.columns.clamp(1, MAX_COLUMNS) as i32;
            let rows = (n + cols - 1) / cols;
            let at = (0..n).map(|i| ((i % cols) * (cell_w + gap), (i / cols) * (cell_h + gap))).collect();
            (at, cols * cell_w + (cols - 1) * gap, rows * cell_h + (rows - 1) * gap)
        }
        Layout::Packed => pack(&pieces, gap),
    };

    let p = opts.padding as i32;
    let mut image = Image::new((width + 2 * p).max(1) as usize, (height + 2 * p).max(1) as usize);
    let mut frames = Vec::with_capacity(pieces.len());
    for (piece, &(x, y)) in pieces.iter().zip(&positions) {
        let (ox, oy) = (x + p, y + p);
        // Each cell's own pixels, with the border copied from the nearest edge pixel.
        for dy in 0..piece.h {
            for dx in 0..piece.w {
                let sx = (dx - border).clamp(0, piece.pixels.w as i32 - 1);
                let sy = (dy - border).clamp(0, piece.pixels.h as i32 - 1);
                image.set(ox + dx, oy + dy, piece.pixels.get(sx, sy));
            }
        }
        frames.push(SheetFrame {
            frame: piece.frame,
            name: format!("{name} {}", piece.frame + 1),
            rect: IRect::new(ox + border, oy + border, piece.pixels.w as i32, piece.pixels.h as i32),
            source: piece.source,
            duration: sprite.frames[piece.frame].duration,
        });
    }
    Sheet { image, frames }
}

/// Shelf packing: the tallest frames first, filled left to right in rows of about the sheet's
/// square size. Returns each piece's position (in `pieces` order) and the size used.
fn pack(pieces: &[Piece], gap: i32) -> (Vec<(i32, i32)>, i32, i32) {
    let area: i64 = pieces.iter().map(|p| p.w as i64 * p.h as i64).sum();
    let widest = pieces.iter().map(|p| p.w).max().unwrap_or(1);
    let target = (area as f64).sqrt().ceil() as i32;
    let target = target.max(widest);
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(pieces[i].h));
    let mut at = vec![(0, 0); pieces.len()];
    let (mut x, mut y, mut shelf) = (0, 0, 0);
    let (mut used_w, mut used_h) = (0, 0);
    for i in order {
        let p = &pieces[i];
        if x > 0 && x + p.w > target {
            y += shelf + gap;
            x = 0;
            shelf = 0;
        }
        at[i] = (x, y);
        x += p.w + gap;
        shelf = shelf.max(p.h);
        used_w = used_w.max(at[i].0 + p.w);
        used_h = used_h.max(y + p.h);
    }
    (at, used_w, used_h)
}

/// A texture atlas: every slice of the sprite cut from every frame of every animation, packed into one image.
/// Each piece is named for its animation, slice and frame number. None when the sprite has no slices.
pub fn atlas(sprite: &Sprite) -> Option<Sheet> {
    if sprite.slices.is_empty() {
        return None;
    }
    let mut pieces = Vec::new();
    let mut names = Vec::new();
    for f in 0..sprite.frames.len() {
        let art = sprite.artwork(f);
        let anim = &sprite.animations[sprite.anim_of(f)].name;
        for s in &sprite.slices {
            let pixels = art.crop(s.rect);
            names.push((format!("{anim}/{}/{}", s.name, f + 1), f));
            let (w, h) = (pixels.w as i32, pixels.h as i32);
            pieces.push(Piece { frame: f, pixels, source: s.rect, w, h });
        }
    }
    let (at, width, height) = pack(&pieces, 0);
    let mut image = Image::new(width.max(1) as usize, height.max(1) as usize);
    let mut frames = Vec::with_capacity(pieces.len());
    for ((piece, (x0, y0)), (name, f)) in pieces.iter().zip(at).zip(names) {
        for y in 0..piece.h {
            for x in 0..piece.w {
                image.set(x0 + x, y0 + y, piece.pixels.get(x, y));
            }
        }
        let rect = IRect::new(x0, y0, piece.w, piece.h);
        frames.push(SheetFrame { frame: f, name, rect, source: piece.source, duration: sprite.frames[f].duration });
    }
    Some(Sheet { image, frames })
}

/// The JSON for a texture atlas saved as `image_name`: each piece's name, rectangle in the image, rectangle
/// in the sprite, and duration.
pub fn atlas_metadata(sheet: &Sheet, image_name: &str) -> String {
    let frames: Vec<serde_json::Value> = sheet
        .frames
        .iter()
        .map(|f| {
            serde_json::json!({
                "name": f.name,
                "x": f.rect.x,
                "y": f.rect.y,
                "w": f.rect.w,
                "h": f.rect.h,
                "sourceX": f.source.x,
                "sourceY": f.source.y,
                "sourceW": f.source.w,
                "sourceH": f.source.h,
                "duration": f.duration,
            })
        })
        .collect();
    let doc = serde_json::json!({
        "image": image_name,
        "width": sheet.image.w,
        "height": sheet.image.h,
        "frames": frames,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// The JSON metadata for a sheet saved as `image_name`: its size and each frame's rectangle,
/// source rectangle and duration in milliseconds.
pub fn metadata(sheet: &Sheet, sprite: &Sprite, opts: &SheetOptions, image_name: &str) -> String {
    let rect = |r: &IRect| serde_json::json!({ "x": r.x, "y": r.y, "w": r.w, "h": r.h });
    let frames: Vec<serde_json::Value> = sheet
        .frames
        .iter()
        .map(|f| {
            serde_json::json!({
                "name": f.name,
                "frame": f.frame,
                "rect": rect(&f.rect),
                "source": rect(&f.source),
                "sourceSize": { "w": sprite.w, "h": sprite.h },
                "duration": f.duration,
            })
        })
        .collect();
    let value = serde_json::json!({
        "image": image_name,
        "size": { "w": sheet.image.w, "h": sheet.image.h },
        "layout": opts.layout.name(),
        "padding": opts.padding,
        "spacing": opts.spacing,
        "extruded": opts.extrude,
        "frames": frames,
    });
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::CLEAR;
    use crate::doc::{Animation, Frame};

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    /// A sprite of `n` frames of `w`×`h`, one layer, each frame 50 ms.
    fn sprite_of(n: usize, w: usize, h: usize) -> Sprite {
        let mut s = Sprite::new(w, h);
        s.frames[0].duration = 50;
        for _ in 1..n {
            let at = s.frames.len() - 1;
            s.insert_frame_after(
                at,
                Frame {
                    duration: 50,
                    cels: vec![std::sync::Arc::new(Image::new(w, h))],
                    hidden: vec![],
                    links: vec![],
                    recolours: Vec::new(),
                    grids: Vec::new(),
                    cel_opacity: Vec::new(),
                },
            );
        }
        s
    }

    #[test]
    fn the_atlas_packs_every_slice_of_every_frame() {
        use crate::core::IRect;
        let mut s = Sprite::new(4, 2);
        s.frames.push(s.frames[0].clone());
        s.animations[0].len = 2;
        s.add_slice(IRect::new(0, 0, 2, 2)).unwrap();
        s.add_slice(IRect::new(2, 0, 2, 2)).unwrap();
        s.rename_slice(1, "right").unwrap();
        let made = atlas(&s).expect("slices make an atlas");
        assert_eq!(made.frames.len(), 4, "two slices in each of two frames");
        assert!(made.frames.iter().any(|f| f.name == "Animation 1/right/2"));
        // Each piece is inside the image and no two overlap.
        for (i, a) in made.frames.iter().enumerate() {
            let r = a.rect;
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= made.image.w as i32 && r.y + r.h <= made.image.h as i32);
            for b in &made.frames[i + 1..] {
                let q = b.rect;
                let apart = r.x + r.w <= q.x || q.x + q.w <= r.x || r.y + r.h <= q.y || q.y + q.h <= r.y;
                assert!(apart, "{:?} and {:?} overlap", a.name, b.name);
            }
        }
        let json = atlas_metadata(&made, "atlas.png");
        assert!(json.contains("\"image\": \"atlas.png\""));
        assert!(json.contains("Animation 1/Slice 1/1"));
        s.slices.clear();
        assert!(atlas(&s).is_none(), "no slices, no atlas");
    }

    #[test]
    fn a_row_puts_frames_side_by_side_with_spacing_and_padding() {
        let s = sprite_of(3, 4, 4);
        let opts = SheetOptions { spacing: 1, padding: 2, ..Default::default() };
        let sheet = build(&s, "Hero", &opts);
        assert_eq!((sheet.image.w, sheet.image.h), (4 * 3 + 2 + 4, 4 + 4));
        let xs: Vec<i32> = sheet.frames.iter().map(|f| f.rect.x).collect();
        assert_eq!(xs, vec![2, 7, 12]);
        assert!(sheet.frames.iter().all(|f| f.rect.y == 2));
        assert_eq!(sheet.frames[1].name, "Hero 2");
        assert_eq!(sheet.frames[0].duration, 50);
    }

    #[test]
    fn a_column_stacks_frames_top_to_bottom() {
        let s = sprite_of(2, 3, 5);
        let sheet = build(&s, "", &SheetOptions { layout: Layout::Column, spacing: 2, ..Default::default() });
        assert_eq!((sheet.image.w, sheet.image.h), (3, 5 * 2 + 2));
        assert_eq!(sheet.frames[1].rect.y, 7);
    }

    #[test]
    fn a_grid_wraps_after_the_chosen_number_of_columns() {
        let s = sprite_of(5, 2, 2);
        let sheet = build(&s, "", &SheetOptions { layout: Layout::Grid, columns: 2, ..Default::default() });
        assert_eq!((sheet.image.w, sheet.image.h), (4, 6));
        let at: Vec<(i32, i32)> = sheet.frames.iter().map(|f| (f.rect.x, f.rect.y)).collect();
        assert_eq!(at, vec![(0, 0), (2, 0), (0, 2), (2, 2), (0, 4)]);
    }

    #[test]
    fn trimming_crops_each_frame_and_records_where_it_was() {
        let mut s = sprite_of(1, 4, 4);
        std::sync::Arc::make_mut(&mut s.frames[0].cels[0]).set(1, 2, RED);
        std::sync::Arc::make_mut(&mut s.frames[0].cels[0]).set(2, 2, BLUE);
        let sheet = build(&s, "", &SheetOptions { trim: true, ..Default::default() });
        assert_eq!((sheet.image.w, sheet.image.h), (2, 1));
        assert_eq!(sheet.frames[0].source, IRect::new(1, 2, 2, 1));
        assert_eq!(sheet.image.get(0, 0), RED);
        assert_eq!(sheet.image.get(1, 0), BLUE);
    }

    #[test]
    fn an_empty_trimmed_frame_still_gets_a_pixel() {
        let s = sprite_of(1, 4, 4);
        let sheet = build(&s, "", &SheetOptions { trim: true, ..Default::default() });
        assert_eq!((sheet.image.w, sheet.image.h), (1, 1));
        assert_eq!(sheet.image.get(0, 0), CLEAR);
    }

    #[test]
    fn extrusion_repeats_each_frames_edge_pixels_outwards() {
        let mut s = sprite_of(2, 2, 2);
        std::sync::Arc::make_mut(&mut s.frames[0].cels[0]).set(0, 0, RED);
        std::sync::Arc::make_mut(&mut s.frames[1].cels[0]).set(1, 1, BLUE);
        let sheet = build(&s, "", &SheetOptions { extrude: true, spacing: 0, ..Default::default() });
        assert_eq!((sheet.image.w, sheet.image.h), (8, 4));
        assert_eq!(sheet.frames[0].rect, IRect::new(1, 1, 2, 2));
        // The top-left border copies the top-left pixel, the first frame's cell is 4×4.
        assert_eq!(sheet.image.get(0, 0), RED);
        assert_eq!(sheet.image.get(3, 3), CLEAR);
        // The second frame's bottom-right pixel is repeated into its border.
        assert_eq!(sheet.image.get(7, 3), BLUE);
        assert_eq!(sheet.image.get(6, 3), BLUE);
    }

    #[test]
    fn packed_frames_do_not_overlap_and_fit_the_sheet() {
        let mut s = sprite_of(4, 6, 3);
        // Frames of different sizes: trim each to a different block.
        for (i, f) in s.frames.iter_mut().enumerate() {
            let cel = std::sync::Arc::make_mut(&mut f.cels[0]);
            for y in 0..(1 + i as i32) {
                for x in 0..(1 + 2 * i as i32).min(6) {
                    cel.set(x, y, RED);
                }
            }
        }
        let sheet =
            build(&s, "", &SheetOptions { layout: Layout::Packed, trim: true, spacing: 1, ..Default::default() });
        let rects: Vec<IRect> = sheet.frames.iter().map(|f| f.rect).collect();
        for (i, a) in rects.iter().enumerate() {
            assert!(a.x >= 0 && a.y >= 0 && a.x + a.w <= sheet.image.w as i32 && a.y + a.h <= sheet.image.h as i32);
            for b in &rects[i + 1..] {
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn animation_selection_and_reverse_order() {
        let mut s = sprite_of(3, 2, 2);
        s.animations = vec![
            Animation { name: "Walk".into(), len: 2, looping: true },
            Animation { name: "Idle".into(), len: 1, looping: true },
        ];
        let all = frame_order(&s, &SheetOptions::default());
        assert_eq!(all, vec![0, 1, 2]);
        let walk = frame_order(&s, &SheetOptions { animation: Some(0), reverse: true, ..Default::default() });
        assert_eq!(walk, vec![1, 0]);
        let idle = frame_order(&s, &SheetOptions { animation: Some(1), ..Default::default() });
        assert_eq!(idle, vec![2]);
    }

    #[test]
    fn hidden_layers_are_left_out_unless_included() {
        let mut s = sprite_of(1, 2, 2);
        s.layers[0].visible = false;
        std::sync::Arc::make_mut(&mut s.frames[0].cels[0]).set(0, 0, RED);
        let without = build(&s, "", &SheetOptions::default());
        assert_eq!(without.image.get(0, 0), CLEAR);
        let with = build(&s, "", &SheetOptions { include_hidden: true, ..Default::default() });
        assert_eq!(with.image.get(0, 0), RED);
    }

    #[test]
    fn metadata_lists_each_frame() {
        let s = sprite_of(2, 4, 4);
        let opts = SheetOptions { json: true, ..Default::default() };
        let sheet = build(&s, "Hero", &opts);
        let v: serde_json::Value = serde_json::from_str(&metadata(&sheet, &s, &opts, "hero.png")).unwrap();
        assert_eq!(v["image"], "hero.png");
        assert_eq!(v["size"]["w"], 8);
        assert_eq!(v["layout"], "row");
        let frames = v["frames"].as_array().unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1]["name"], "Hero 2");
        assert_eq!(frames[1]["rect"]["x"], 4);
        assert_eq!(frames[1]["duration"], 50);
    }
}
