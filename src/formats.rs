//! File formats: the native `.sprixel` project format plus PNG, sprite
//! sheet and animated GIF export.
//!
//! `.sprixel` layout: the magic `SPRX`, a little-endian u32 version, then a
//! zlib stream holding: width, height, layer count, each layer (visible u8,
//! opacity u8 [version 2+], name length u32, UTF-8 name, locked u8 [version 7+]),
//! frame count, each
//! frame (duration u32 then one raw RGBA cel per layer, bottom first),
//! background flag u8 and, if set, its RGBA colour [version 3+], guide count
//! u32 and each guide (kind u8: 0 horizontal, 1 vertical; position i32)
//! [version 4+], palette length and colours, then the animations [version 5+]:
//! their count, and each one's name (length u32, UTF-8 name) and frame count.
//! Each frame also has, after its cels, the count of layers hidden in that
//! frame and their indices [version 6+].
//! Older files still load: version 1 has no opacity, version 2 no background,
//! version 3 no guides, version 4 has no animations, so every frame is in one,
//! and version 5 has no hidden layers. Version 9 adds each layer's onion skin flag (u8) after its
//! frame mode; older layers are all in the onion skin. Version 10 adds, after the animations, a
//! colour profile flag (u8) and, if it is 1, the profile name (u32 length, UTF-8).
//! Version 27 adds, after the slices, each layer's effects: a count (u32), then each effect as a tag byte and
//! its settings (see `put_filter`).

use crate::core::{Rgba, CLEAR};
use crate::doc::{Animation, Frame, FrameMode, Guide, Image, Layer, Sprite, Tag};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

const MAGIC: &[u8; 4] = b"SPRX";
const VERSION: u32 = 27;
const MAX_SIDE: u32 = 8192;
/// Guides past this count in a file are ignored.
const MAX_GUIDES: u32 = 4096;
/// The longest colour profile name kept in a file, in bytes.
const MAX_PROFILE_NAME: usize = 4096;
/// The most colours an indexed sprite can have.
pub const MAX_INDEXED: usize = 256;
static TEMP_FILE_ID: AtomicU64 = AtomicU64::new(0);

/// Writes beside the destination and renames the complete file over it, so a failed write leaves an existing file intact.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace_file(path, |file| file.write_all(bytes), || Ok(()))
}

/// Run the backup only once the new file is complete and synced.
fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> io::Result<()>,
    before_replace: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    // Follow existing links without replacing the link itself. Refuse dangling links and special files.
    let resolved;
    let (path, existing) = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_symlink() => {
            resolved = path.canonicalize()?;
            (resolved.as_path(), Some(std::fs::metadata(&resolved)?))
        }
        Ok(meta) => (path, Some(meta)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (path, None),
        Err(e) => return Err(e),
    };
    if existing.as_ref().is_some_and(|meta| !meta.is_file() || meta.permissions().readonly()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "Destination is not a writable file"));
    }
    if path.file_name().is_none() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "File name is missing"));
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        if path.extension().is_some_and(|ext| ext == "bak") {
            options.mode(0o600);
        } else if let Some(meta) = existing {
            options.mode(meta.permissions().mode() & 0o777);
        }
    }
    for _ in 0..128 {
        let id = TEMP_FILE_ID.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_file_name(format!(".sprixel-{}-{id}.tmp", std::process::id()));
        if temp == path {
            continue;
        }
        let mut file = match options.open(&temp) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = write(&mut file).and_then(|()| file.sync_all());
        drop(file);
        if let Err(e) = result {
            std::fs::remove_file(&temp).ok();
            return Err(e);
        }
        if let Err(e) = before_replace().and_then(|()| std::fs::rename(&temp, path)) {
            std::fs::remove_file(&temp).ok();
            return Err(e);
        }
        return Ok(());
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "could not choose a temporary file name"))
}

pub fn save_project(path: &Path, sprite: &Sprite, palette: &[Rgba]) -> Result<(), String> {
    write_atomically(path, &encode_project(sprite, palette)?).map_err(|e| e.to_string())
}

/// Editor saves retain one previous version. Recovery snapshots and conversions use save_project.
pub fn save_project_with_backup(path: &Path, sprite: &Sprite, palette: &[Rgba]) -> Result<(), String> {
    let bytes = encode_project(sprite, palette)?;
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    let backup = Path::new(&name);
    replace_file(
        path,
        |file| file.write_all(&bytes),
        || {
            back_up_previous(path, backup, &bytes)
                .map_err(|e| io::Error::new(e.kind(), format!("Could not back up to {}: {e}", backup.display())))
        },
    )
    .map_err(|e| e.to_string())
}

fn back_up_previous(path: &Path, backup: &Path, bytes: &[u8]) -> io::Result<()> {
    if !path.try_exists()? {
        return Ok(());
    }
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::other("The project is not a regular file"));
    }
    let old = std::fs::read(path)?;
    if old.is_empty() || old == bytes {
        return Ok(());
    }
    if !old.starts_with(MAGIC) {
        return Err(io::Error::other("The existing file is not a Sprixel project. Choose a different name"));
    }
    // Avoid replacing an unrelated file or link that happens to have the backup name.
    match std::fs::symlink_metadata(backup) {
        Ok(meta) => {
            let mut magic = [0; 4];
            if !meta.is_file() || std::fs::File::open(backup)?.read_exact(&mut magic).is_err() || &magic != MAGIC {
                return Err(io::Error::other("The backup name is already in use"));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    write_atomically(backup, &old)
}

pub(crate) fn encode_project(sprite: &Sprite, palette: &[Rgba]) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    let put = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
    // An indexed sprite needs a palette of up to 65535 colours; without one it is saved as RGBA.
    let indexed = sprite.indexed && !palette.is_empty() && palette.len() <= MAX_INDEXED;
    put(&mut body, sprite.w as u32);
    put(&mut body, sprite.h as u32);
    body.push(indexed as u8);
    put(&mut body, sprite.layers.len() as u32);
    for l in &sprite.layers {
        body.push(l.visible as u8);
        body.push(l.opacity);
        put(&mut body, l.name.len() as u32);
        body.extend_from_slice(l.name.as_bytes());
        body.push(l.locked as u8);
        body.push(match l.mode {
            FrameMode::Independent => 0,
            FrameMode::Copied => 1,
            FrameMode::Linked => 2,
        });
        body.push(l.onion as u8);
        // Version 13 adds the folder depth, whether the layer is a folder, and whether it is collapsed.
        body.push(l.depth);
        body.push(l.folder as u8);
        body.push(l.collapsed as u8);
    }
    put(&mut body, sprite.frames.len() as u32);
    for f in &sprite.frames {
        put(&mut body, f.duration);
        for cel in &f.cels {
            if indexed {
                // Each pixel is 0 for clear, or one more than the index of its palette colour.
                for p in cel.pixels() {
                    let i = if p[3] < 128 { 0 } else { crate::palette::nearest_index(p, palette) as u16 + 1 };
                    body.extend_from_slice(&i.to_le_bytes());
                }
            } else {
                for p in cel.pixels() {
                    body.extend_from_slice(&p);
                }
            }
        }
        let hidden: Vec<u32> =
            (0..sprite.layers.len()).filter(|&li| f.hidden.get(li) == Some(&true)).map(|li| li as u32).collect();
        put(&mut body, hidden.len() as u32);
        for li in hidden {
            put(&mut body, li);
        }
        // Linked cels: the layer and its link group, for each linked cel of the frame (version 8+).
        let links: Vec<(u32, u32)> =
            f.links.iter().enumerate().filter_map(|(li, l)| l.map(|id| (li as u32, id))).collect();
        put(&mut body, links.len() as u32);
        for (li, id) in links {
            put(&mut body, li);
            put(&mut body, id);
        }
    }
    match sprite.background {
        Some(c) => {
            body.push(1);
            body.extend_from_slice(&c);
        }
        None => body.push(0),
    }
    put(&mut body, sprite.guides.len() as u32);
    for g in &sprite.guides {
        let (kind, pos) = match g {
            Guide::Horizontal(y) => (0u8, *y),
            Guide::Vertical(x) => (1u8, *x),
        };
        body.push(kind);
        body.extend_from_slice(&pos.to_le_bytes());
    }
    put(&mut body, palette.len() as u32);
    for c in palette {
        body.extend_from_slice(c);
    }
    put(&mut body, sprite.animations.len() as u32);
    for a in &sprite.animations {
        put(&mut body, a.name.len() as u32);
        body.extend_from_slice(a.name.as_bytes());
        put(&mut body, a.len as u32);
    }
    match &sprite.colour_profile {
        Some(name) => {
            // Longer names are cut at a character boundary, and the reader accepts up to that length.
            let mut end = name.len().min(MAX_PROFILE_NAME);
            while !name.is_char_boundary(end) {
                end -= 1;
            }
            body.push(1);
            put(&mut body, end as u32);
            body.extend_from_slice(&name.as_bytes()[..end]);
        }
        None => body.push(0),
    }

    // Version 12 adds the grayscale mode flag, after the colour profile.
    body.push(sprite.grayscale as u8);

    // Version 14 adds the frame tags: each one's name, then its first and last frame.
    put(&mut body, sprite.tags.len() as u32);
    for t in &sprite.tags {
        put(&mut body, t.name.len() as u32);
        body.extend_from_slice(t.name.as_bytes());
        put(&mut body, t.from as u32);
        put(&mut body, t.to as u32);
        // Version 22 adds each tag's direction: 0 forward, 1 reverse, 2 ping-pong.
        body.push(t.direction as u8);
    }

    // Version 15 adds the palette sections: each one's name, then the swatch it starts at.
    let sections: Vec<_> = sprite.palette_sections.iter().filter(|s| s.start < palette.len()).collect();
    put(&mut body, sections.len() as u32);
    for s in sections {
        put(&mut body, s.name.len() as u32);
        body.extend_from_slice(s.name.as_bytes());
        put(&mut body, s.start as u32);
    }

    // Version 16 adds the palette cycles: each one's first and last swatch and its milliseconds per step.
    let cycles: Vec<_> = sprite.palette_cycles.iter().filter(|c| c.from < c.to && c.to < palette.len()).collect();
    put(&mut body, cycles.len() as u32);
    for c in cycles {
        put(&mut body, c.from as u32);
        put(&mut body, c.to as u32);
        put(&mut body, c.step_ms);
    }

    // Version 17 adds each frame's palette recolours: per frame, a count, then each swatch index and colour.
    for f in &sprite.frames {
        let list: Vec<_> = f.recolours.iter().filter(|(i, _)| *i < palette.len()).collect();
        put(&mut body, list.len() as u32);
        for (i, c) in list {
            put(&mut body, *i as u32);
            body.extend_from_slice(c);
        }
    }

    // Version 18 adds each layer's blend mode, one byte per layer, bottom first.
    for l in &sprite.layers {
        body.push(l.blend as u8);
    }

    // Version 19 adds whether each layer is a reference layer, one byte per layer, bottom first.
    for l in &sprite.layers {
        body.push(l.reference as u8);
    }

    // Version 20 adds whether each layer is the background layer, one byte per layer, bottom first.
    for l in &sprite.layers {
        body.push(l.background as u8);
    }

    // Version 21 adds the tilemaps: whether there is a tileset, and if so its tile width, height and
    // count, then each tile's RGBA pixels; whether each layer is a tilemap; then for every frame, each
    // tilemap layer's cell count and the tile index of every cell, row by row. Version 24 lets a cell's
    // number carry the turn and flip bits of `tilemap::TILE_MASK`; a file of version 23 has none.
    match &sprite.tileset {
        None => body.push(0),
        Some(t) => {
            body.push(1);
            put(&mut body, t.w as u32);
            put(&mut body, t.h as u32);
            put(&mut body, t.tiles.len() as u32);
            for tile in &t.tiles {
                for p in tile.pixels() {
                    body.extend_from_slice(&p);
                }
            }
        }
    }
    for l in &sprite.layers {
        body.push(l.tilemap as u8);
    }
    for f in &sprite.frames {
        for (li, l) in sprite.layers.iter().enumerate() {
            if l.tilemap {
                let grid = f.grids.get(li).and_then(|g| g.as_ref());
                put(&mut body, grid.map_or(0, |g| g.len() as u32));
                for &t in grid.into_iter().flatten() {
                    put(&mut body, t);
                }
            }
        }
    }
    // Version 23 adds each frame's cel opacities: a count, then the layer and opacity of each cel that is not
    // opaque. Then each animation's loop flag, and each tag's colour: 0 for the default, else its index plus one.
    for f in &sprite.frames {
        let list: Vec<(usize, u8)> = f
            .cel_opacity
            .iter()
            .enumerate()
            .filter(|&(li, &a)| li < sprite.layers.len() && a != 255)
            .map(|(li, &a)| (li, a))
            .collect();
        put(&mut body, list.len() as u32);
        for (li, a) in list {
            put(&mut body, li as u32);
            body.push(a);
        }
    }
    for a in &sprite.animations {
        body.push(a.looping as u8);
    }
    for t in &sprite.tags {
        body.push(t.colour.map_or(0, |c| c + 1));
    }
    // Version 25: the tile properties, as a count, then each tile's number, name length, name and solid flag.
    let props: Vec<(&u32, &crate::doc::TileProps)> = sprite.tileset.iter().flat_map(|t| t.props.iter()).collect();
    put(&mut body, props.len() as u32);
    for (t, p) in props {
        put(&mut body, *t);
        put(&mut body, p.name.len() as u32);
        body.extend_from_slice(p.name.as_bytes());
        body.push(p.solid as u8);
    }
    // Version 26: the slices, as a count, then each slice's name, rectangle and optional pivot and centre points.
    put(&mut body, sprite.slices.len() as u32);
    for sl in &sprite.slices {
        put(&mut body, sl.name.len() as u32);
        body.extend_from_slice(sl.name.as_bytes());
        for v in [sl.rect.x, sl.rect.y, sl.rect.w, sl.rect.h] {
            put(&mut body, v as u32);
        }
        for p in [sl.pivot, sl.centre] {
            match p {
                Some((x, y)) => {
                    body.push(1);
                    put(&mut body, x as u32);
                    put(&mut body, y as u32);
                }
                None => body.push(0),
            }
        }
    }

    // Version 27: each layer's effects, in layer order.
    for layer in &sprite.layers {
        put(&mut body, layer.effects.len() as u32);
        for f in &layer.effects {
            put_filter(&mut body, f);
        }
    }

    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    let mut z = flate2::write::ZlibEncoder::new(out, flate2::Compression::default());
    z.write_all(&body).map_err(|e| e.to_string())?;
    z.finish().map_err(|e| e.to_string())
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> Result<&[u8], String> {
        let end = self.i.checked_add(n).filter(|&e| e <= self.b.len()).ok_or("File is truncated")?;
        let s = &self.b[self.i..end];
        self.i = end;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.bytes(1)?[0])
    }
}

pub fn load_project(path: &Path) -> Result<(Sprite, Option<Vec<Rgba>>), String> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    if raw.len() < 8 || &raw[0..4] != MAGIC {
        return Err("Not a Sprixel file".into());
    }
    let version = u32::from_le_bytes(raw[4..8].try_into().unwrap());
    if !(1..=VERSION).contains(&version) {
        return Err(format!("Unsupported Sprixel file version {version}"));
    }
    let mut body = Vec::new();
    flate2::read::ZlibDecoder::new(&raw[8..]).read_to_end(&mut body).map_err(|e| e.to_string())?;
    let mut r = Reader { b: &body, i: 0 };

    let (w, h) = (r.u32()?, r.u32()?);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err("Invalid sprite size".into());
    }
    // Version 11 adds the indexed flag; earlier files are RGBA.
    let indexed = version >= 11 && r.u8()? != 0;
    let nl = r.u32()? as usize;
    if nl == 0 || nl > 4096 {
        return Err("Invalid layer count".into());
    }
    let mut layers = Vec::with_capacity(nl);
    for _ in 0..nl {
        let visible = r.u8()? != 0;
        let opacity = if version >= 2 { r.u8()? } else { 255 };
        let len = r.u32()? as usize;
        let name = String::from_utf8_lossy(r.bytes(len)?).into_owned();
        let locked = version >= 7 && r.u8()? != 0;
        let mode = if version >= 8 {
            match r.u8()? {
                0 => FrameMode::Independent,
                1 => FrameMode::Copied,
                2 => FrameMode::Linked,
                _ => return Err("Invalid frame mode".into()),
            }
        } else {
            FrameMode::Independent
        };
        let onion = version < 9 || r.u8()? != 0;
        let (depth, folder, collapsed) =
            if version >= 13 { (r.u8()?, r.u8()? != 0, r.u8()? != 0) } else { (0, false, false) };
        layers.push(Layer {
            name,
            visible,
            opacity,
            locked,
            mode,
            onion,
            depth,
            folder,
            collapsed,
            blend: crate::core::BlendMode::Normal,
            reference: false,
            background: false,
            tilemap: false,
            effects: Vec::new(),
        });
    }
    let nf = r.u32()? as usize;
    if nf == 0 || nf > 100_000 {
        return Err("Invalid frame count".into());
    }
    let (w, h) = (w as usize, h as usize);
    let mut frames = Vec::with_capacity(nf.min(1024));
    let mut raw_cels: Vec<Vec<u16>> = Vec::new();
    for _ in 0..nf {
        let duration = r.u32()?.clamp(1, 60_000);
        let mut cels = Vec::with_capacity(nl);
        for _ in 0..nl {
            if indexed {
                // Resolved to colours once the palette has been read, below.
                let data = r.bytes(w * h * 2)?;
                raw_cels.push(data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect());
                // Indexed cels are filled in once the palette has been read.
                cels.push(Arc::new(Image::new(w, h)));
            } else {
                let data = r.bytes(w * h * 4)?;
                let px = data.as_chunks::<4>().0.to_vec();
                cels.push(Arc::new(Image::from_pixels(w, h, px)));
            }
        }
        // Empty means every layer is shown, as it is in files before version 6.
        let mut hidden = Vec::new();
        if version >= 6 {
            let n = r.u32()? as usize;
            if n > nl {
                return Err("Invalid hidden layer count".into());
            }
            if n > 0 {
                hidden = vec![false; nl];
            }
            for _ in 0..n {
                let li = r.u32()? as usize;
                if li >= nl {
                    return Err("Invalid hidden layer".into());
                }
                hidden[li] = true;
            }
        }
        // Version 8 adds the linked cels of the frame; earlier files have none.
        let mut links = Vec::new();
        if version >= 8 {
            let n = r.u32()? as usize;
            if n > nl * 4 {
                return Err("Invalid linked cel count".into());
            }
            for _ in 0..n {
                let li = r.u32()? as usize;
                let id = r.u32()?;
                if li >= nl {
                    return Err("Invalid linked cel".into());
                }
                if links.is_empty() {
                    links = vec![None; nl];
                }
                links[li] = Some(id);
            }
        }
        frames.push(Frame {
            duration,
            cels,
            hidden,
            links,
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        });
    }
    let background = if version >= 3 && r.u8()? != 0 {
        let c = r.bytes(4)?;
        Some([c[0], c[1], c[2], c[3]])
    } else {
        None
    };
    let mut guides = Vec::new();
    if version >= 4 {
        for _ in 0..r.u32()?.min(MAX_GUIDES) {
            let kind = r.u8()?;
            let pos = i32::from_le_bytes(r.bytes(4)?.try_into().unwrap());
            guides.push(if kind == 0 { Guide::Horizontal(pos) } else { Guide::Vertical(pos) });
        }
    }
    let palette = match r.u32() {
        Ok(n) if n <= 1024 => {
            let mut p = Vec::new();
            for _ in 0..n {
                let c = r.bytes(4)?;
                p.push([c[0], c[1], c[2], c[3]]);
            }
            Some(p).filter(|p: &Vec<Rgba>| !p.is_empty())
        }
        _ => None,
    };
    if indexed {
        let pal = palette.as_deref().ok_or("An indexed sprite has no palette")?;
        let mut raw = raw_cels.into_iter();
        for f in frames.iter_mut() {
            for cel in f.cels.iter_mut() {
                let cel = Arc::make_mut(cel);
                let idx = raw.next().ok_or("Missing cel data")?;
                let (w, h) = (cel.w, cel.h);
                if idx.len() != w * h {
                    return Err("Cel data does not match its size".into());
                }
                let px: Vec<Rgba> = idx
                    .into_iter()
                    .map(|i| match i {
                        0 => Ok(CLEAR),
                        i => pal.get(i as usize - 1).copied().ok_or("Invalid palette index in a cel"),
                    })
                    .collect::<Result<_, _>>()?;
                *cel = Image::from_pixels(w, h, px);
            }
        }
    }
    let mut animations = if version >= 5 {
        let n = r.u32()? as usize;
        if n == 0 || n > nf {
            return Err("Invalid animation count".into());
        }
        let mut anims = Vec::with_capacity(n);
        for _ in 0..n {
            let len = r.u32()? as usize;
            let name = String::from_utf8_lossy(r.bytes(len)?).into_owned();
            let len = r.u32()? as usize;
            if len == 0 {
                return Err("An animation has no frames".into());
            }
            anims.push(Animation { name, len, looping: true });
        }
        if anims.iter().map(|a| a.len).sum::<usize>() != nf {
            return Err("The animations don't add up to the frame count".into());
        }
        anims
    } else {
        vec![Animation { name: "Animation 1".into(), len: nf, looping: true }]
    };
    let colour_profile = if version >= 10 {
        match r.u8()? {
            0 => None,
            1 => {
                let n = r.u32()? as usize;
                if n > MAX_PROFILE_NAME {
                    return Err("The colour profile name is too long".into());
                }
                Some(String::from_utf8_lossy(r.bytes(n)?).into_owned())
            }
            _ => return Err("Invalid colour profile flag".into()),
        }
    } else {
        None
    };
    let grayscale = version >= 12 && r.u8()? != 0;
    let mut tags = Vec::new();
    if version >= 14 {
        for _ in 0..r.u32()? {
            let n = r.u32()? as usize;
            let name = String::from_utf8_lossy(r.bytes(n)?).into_owned();
            let (from, to) = (r.u32()? as usize, r.u32()? as usize);
            let direction = if version >= 22 {
                crate::doc::TagDirection::from_u8(r.u8()?).ok_or("A frame tag has an unknown direction")?
            } else {
                crate::doc::TagDirection::Forward
            };
            if from > to || to >= nf {
                return Err("A frame tag is outside the frames".into());
            }
            tags.push(Tag { name, from, to, direction, colour: None });
        }
    }
    let mut palette_sections: Vec<crate::doc::PaletteSection> = Vec::new();
    if version >= 15 {
        let plen = palette.as_ref().map_or(0, |p| p.len());
        for _ in 0..r.u32()? {
            let n = r.u32()? as usize;
            let name = String::from_utf8_lossy(r.bytes(n)?).into_owned();
            let start = r.u32()? as usize;
            let first_ok = !palette_sections.is_empty() || start == 0;
            if start >= plen || !first_ok || palette_sections.last().is_some_and(|l| start <= l.start) {
                return Err("A palette section is outside the palette".into());
            }
            palette_sections.push(crate::doc::PaletteSection { name, start });
        }
    }
    let mut palette_cycles: Vec<crate::doc::PaletteCycle> = Vec::new();
    if version >= 16 {
        let plen = palette.as_ref().map_or(0, |p| p.len());
        for _ in 0..r.u32()? {
            let (from, to, step_ms) = (r.u32()? as usize, r.u32()? as usize, r.u32()?);
            let step_ok = (crate::doc::CYCLE_STEP_MIN..=crate::doc::CYCLE_STEP_MAX).contains(&step_ms);
            if from >= to || to >= plen || !step_ok {
                return Err("A palette cycle is outside the palette".into());
            }
            palette_cycles.push(crate::doc::PaletteCycle { from, to, step_ms });
        }
    }
    if version >= 17 {
        let plen = palette.as_ref().map_or(0, |p| p.len());
        for f in &mut frames {
            for _ in 0..r.u32()? {
                let i = r.u32()? as usize;
                let c = r.bytes(4)?;
                if i >= plen || f.recolours.last().is_some_and(|l: &(usize, Rgba)| i <= l.0) {
                    return Err("A frame recolours a swatch that is not in the palette".into());
                }
                f.recolours.push((i, [c[0], c[1], c[2], c[3]]));
            }
        }
    }
    if version >= 18 {
        for l in &mut layers {
            l.blend = crate::core::BlendMode::from_u8(r.u8()?).ok_or("A layer has an unknown blend mode")?;
        }
    }
    if version >= 19 {
        for l in &mut layers {
            l.reference = r.u8()? != 0;
        }
    }
    if version >= 20 {
        for l in &mut layers {
            l.background = r.u8()? != 0;
        }
        // Only an ordinary bottom layer can be the background.
        for (li, l) in layers.iter_mut().enumerate() {
            if li > 0 || l.folder || l.depth > 0 {
                l.background = false;
            }
        }
    }
    let mut tileset = None;
    if version >= 21 {
        if r.u8()? == 1 {
            let (w, h, n) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
            let max = crate::tilemap::MAX_TILE;
            if !(1..=max).contains(&w) || !(1..=max).contains(&h) || !(1..=65_536).contains(&n) {
                return Err("The tileset is the wrong size".into());
            }
            let mut tiles = Vec::with_capacity(n);
            for _ in 0..n {
                let bytes = r.bytes(w * h * 4)?;
                tiles.push(Image::from_pixels(w, h, bytes.as_chunks::<4>().0.to_vec()));
            }
            tileset = Some(crate::doc::Tileset { w, h, tiles, props: Default::default() });
        }
        let tile_count = tileset.as_ref().map_or(0, |t: &crate::doc::Tileset| t.tiles.len());
        for l in &mut layers {
            l.tilemap = r.u8()? != 0;
        }
        for f in &mut frames {
            f.grids = vec![None; layers.len()];
            for (li, l) in layers.iter().enumerate() {
                if l.tilemap {
                    let n = r.u32()? as usize;
                    let mut grid = Vec::with_capacity(n.min(1 << 20));
                    for _ in 0..n {
                        let t = r.u32()?;
                        if crate::tilemap::tile_index(t) as usize >= tile_count {
                            return Err("A tilemap uses a tile that is not in the tileset".into());
                        }
                        grid.push(t);
                    }
                    f.grids[li] = (n > 0).then_some(grid);
                }
            }
        }
    }
    // Version 23: each frame's cel opacities, then each animation's loop flag, then each tag's colour.
    if version >= 23 {
        for f in &mut frames {
            for _ in 0..r.u32()? {
                let li = r.u32()? as usize;
                let alpha = r.u8()?;
                if li >= layers.len() || alpha == 255 {
                    return Err("A cel's opacity is outside the layers or is not a change".into());
                }
                f.set_cel_alpha(li, alpha, layers.len());
            }
        }
        for a in &mut animations {
            a.looping = r.u8()? != 0;
        }
        for t in &mut tags {
            t.colour = match r.u8()? {
                0 => None,
                i if (i as usize) <= crate::doc::TAG_COLOURS.len() => Some(i - 1),
                _ => return Err("A frame tag has an unknown colour".into()),
            };
        }
    }
    // Version 25: the tile properties, which are only kept for a tileset that is there.
    if version >= 25 {
        for _ in 0..r.u32()? {
            let t = r.u32()?;
            let len = r.u32()? as usize;
            let name =
                String::from_utf8(r.bytes(len)?.to_vec()).map_err(|_| "A tile's name is not text".to_string())?;
            let solid = r.u8()? != 0;
            match tileset.as_mut() {
                Some(ts) if (t as usize) < ts.tiles.len() && t != 0 => {
                    ts.props.insert(t, crate::doc::TileProps { name, solid });
                }
                _ => return Err("A tile's properties are for a tile that is not there".into()),
            }
        }
    }
    // Version 26: the slices. Each must lie on the sprite, and its points within it.
    let mut slices = Vec::new();
    if version >= 26 {
        for _ in 0..r.u32()? {
            let len = r.u32()? as usize;
            let name =
                String::from_utf8(r.bytes(len)?.to_vec()).map_err(|_| "A slice's name is not text".to_string())?;
            let rect = crate::core::IRect::new(r.u32()? as i32, r.u32()? as i32, r.u32()? as i32, r.u32()? as i32);
            let mut points = [None, None];
            for p in &mut points {
                if r.u8()? != 0 {
                    *p = Some((r.u32()? as i32, r.u32()? as i32));
                }
            }
            let [pivot, centre] = points;
            let inside = rect.w > 0
                && rect.h > 0
                && rect.x >= 0
                && rect.y >= 0
                && rect.x + rect.w <= w as i32
                && rect.y + rect.h <= h as i32;
            if !inside || !points_within(&[pivot, centre], rect) {
                return Err("A slice is outside the sprite".into());
            }
            slices.push(crate::doc::Slice { name, rect, pivot, centre });
        }
    }
    // Version 27: each layer's effects.
    if version >= 27 {
        for layer in &mut layers {
            for _ in 0..r.u32()? {
                layer.effects.push(read_filter(&mut r)?);
            }
        }
    }
    Ok((
        Sprite {
            w,
            h,
            layers,
            frames,
            animations,
            background,
            guides,
            colour_profile,
            indexed,
            grayscale,
            tags,
            palette_sections,
            palette_cycles,
            tileset,
            slices,
        },
        palette,
    ))
    .map(|(mut sprite, palette)| {
        // A tilemap whose grid doesn't match its pixels is kept as an ordinary layer.
        sprite.fix_tilemaps(None);
        (sprite, palette)
    })
}

/// Writes one effect: a tag byte, then its settings. `read_filter` reads it back.
fn put_filter(out: &mut Vec<u8>, f: &crate::effects::Filter) {
    use crate::effects::Filter;
    match *f {
        Filter::Sharpen => out.push(0),
        Filter::Blur => out.push(1),
        Filter::Outline(c) => {
            out.push(2);
            out.extend_from_slice(&c);
        }
        Filter::DropShadow => out.push(3),
        Filter::Glow(c) => {
            out.push(4);
            out.extend_from_slice(&c);
        }
        Filter::GradientMap(dark, light) => {
            out.push(5);
            out.extend_from_slice(&dark);
            out.extend_from_slice(&light);
        }
        Filter::Noise(amount) => {
            out.push(6);
            out.extend_from_slice(&(amount as u32).to_le_bytes());
        }
        Filter::Dither(levels) => {
            out.push(7);
            out.extend_from_slice(&(levels as u32).to_le_bytes());
        }
        Filter::Pixelate(block) => {
            out.push(8);
            out.extend_from_slice(&(block as u32).to_le_bytes());
        }
    }
}

/// Reads one effect written by `put_filter`. Settings out of range are refused, not used.
fn read_filter(r: &mut Reader) -> Result<crate::effects::Filter, String> {
    use crate::effects::Filter;
    fn colour(r: &mut Reader) -> Result<Rgba, String> {
        let b = r.bytes(4)?;
        Ok([b[0], b[1], b[2], b[3]])
    }
    Ok(match r.u8()? {
        0 => Filter::Sharpen,
        1 => Filter::Blur,
        2 => Filter::Outline(colour(r)?),
        3 => Filter::DropShadow,
        4 => Filter::Glow(colour(r)?),
        5 => Filter::GradientMap(colour(r)?, colour(r)?),
        6 => match r.u32()? as i32 {
            amount @ 1..=100 => Filter::Noise(amount),
            _ => return Err("A noise effect's amount is out of range".into()),
        },
        7 => match r.u32()? as i32 {
            levels @ 2..=16 => Filter::Dither(levels),
            _ => return Err("A dither effect's levels are out of range".into()),
        },
        8 => match r.u32()? as usize {
            block @ 2..=64 => Filter::Pixelate(block),
            _ => return Err("A pixelate effect's block size is out of range".into()),
        },
        _ => return Err("A layer has an effect this version does not know".into()),
    })
}

/// Reads a still image (see `IMAGE_EXTENSIONS`), without its colour profile.
pub fn load_image(path: &Path) -> Result<Image, String> {
    load_image_profiled(path).map(|import| import.image)
}

/// A still image as imported: its pixels, and what happened to its embedded colour profile.
pub struct ImageImport {
    pub image: Image,
    /// The name of a profile the pixels are still in, because it could not be converted to sRGB.
    pub profile: Option<String>,
    /// The name of the profile the pixels were converted from to sRGB.
    pub converted_from: Option<String>,
}

/// Reads a PNG, BMP, TGA, JPEG or PCX file. An embedded colour profile (PNG and JPEG) is converted to sRGB
/// when it is a kind `icc` can handle; otherwise the pixels are kept and the profile's name is returned.
pub fn load_image_profiled(path: &Path) -> Result<ImageImport, String> {
    use image::ImageDecoder;
    if extension_of(path) == "pcx" {
        let image = load_pcx(path)?;
        return Ok(ImageImport { image, profile: None, converted_from: None });
    }
    let mut reader = image::ImageReader::open(path).map_err(|e| e.to_string())?;
    reader = reader.with_guessed_format().map_err(|e| e.to_string())?;
    // TGA files have no signature, so the extension is all there is to go on.
    if reader.format().is_none() {
        if let Some(format) = image::ImageFormat::from_extension(extension_of(path)) {
            reader.set_format(format);
        }
    }
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let profile = decoder.icc_profile().map_err(|e| e.to_string())?;
    let img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = img.dimensions();
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(format!("Image is too large ({w} × {h})"));
    }
    let mut px: Vec<Rgba> = img.pixels().map(|p| p.0).collect();
    let (mut name, mut converted_from) = (None, None);
    if let Some(icc) = profile {
        let described = icc_description(&icc).unwrap_or_else(|| "embedded profile".into());
        if crate::icc::convert(&icc, &mut px) {
            converted_from = Some(described);
        } else {
            name = Some(described);
        }
    }
    let image = Image::from_pixels(w as usize, h as usize, px);
    Ok(ImageImport { image, profile: name, converted_from })
}

/// The description text of an ICC profile, such as "sRGB IEC61966-2.1". Reads the 'desc' tag of
/// version 2 profiles and the 'mluc' tag of version 4 profiles. A profile that doesn't parse gives None.
pub fn icc_description(p: &[u8]) -> Option<String> {
    let be32 = |at: usize| -> Option<usize> { Some(u32::from_be_bytes(p.get(at..at + 4)?.try_into().ok()?) as usize) };
    let count = be32(128)?;
    for i in 0..count {
        let entry = 132 + i * 12;
        if p.get(entry..entry + 4)? != b"desc" {
            continue;
        }
        let (off, len) = (be32(entry + 4)?, be32(entry + 8)?);
        let tag = p.get(off..off.checked_add(len)?)?;
        let text: String = match tag.get(0..4)? {
            b"desc" => {
                let n = u32::from_be_bytes(tag.get(8..12)?.try_into().ok()?) as usize;
                let bytes = tag.get(12..12usize.checked_add(n)?)?;
                let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                bytes[..end].iter().map(|&b| b as char).collect()
            }
            b"mluc" => {
                let n = u32::from_be_bytes(tag.get(12..16)?.try_into().ok()?) as usize;
                let at = u32::from_be_bytes(tag.get(20..24)?.try_into().ok()?) as usize;
                let bytes = tag.get(at..at.checked_add(n)?)?;
                let units = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c));
                char::decode_utf16(units).filter_map(Result::ok).collect()
            }
            _ => return None,
        };
        let text = text.trim_matches(char::from(0)).trim().to_string();
        return (!text.is_empty()).then_some(text);
    }
    None
}

fn to_rgba_image(img: &Image) -> image::RgbaImage {
    let raw: Vec<u8> = img.pixels().flatten().collect();
    image::RgbaImage::from_raw(img.w as u32, img.h as u32, raw).expect("buffer size matches")
}

/// Stream encoded images to the temporary file and surface buffered write errors before replacement.
fn write_image(
    path: &Path,
    encode: impl FnOnce(&mut io::BufWriter<&mut std::fs::File>) -> io::Result<()>,
) -> Result<(), String> {
    replace_file(
        path,
        |file| {
            let mut writer = io::BufWriter::new(file);
            encode(&mut writer)?;
            writer.flush()
        },
        || Ok(()),
    )
    .map_err(|e| e.to_string())
}

fn save_rgba(path: &Path, img: &Image, format: image::ImageFormat) -> Result<(), String> {
    write_image(path, |writer| to_rgba_image(img).write_to(writer, format).map_err(io::Error::other))
}

pub fn save_png(path: &Path, img: &Image) -> Result<(), String> {
    save_rgba(path, img, image::ImageFormat::Png)
}

// ------------------------------------------------------------ Other still images

/// The extensions (lower case) of the still images Sprixel reads and writes.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "bmp", "tga", "jpg", "jpeg", "pcx"];

/// The lower-case extension of `path`, or "" when it has none.
pub fn extension_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Writes `img` in the format its extension names: PNG, BMP, TGA, JPEG or PCX (see `IMAGE_EXTENSIONS`), and
/// PNG for any other extension. JPEG and PCX have no alpha, so clear pixels are written white.
pub fn save_image(path: &Path, img: &Image) -> Result<(), String> {
    use image::ImageEncoder;
    match extension_of(path).as_str() {
        "bmp" => save_rgba(path, img, image::ImageFormat::Bmp),
        "tga" => save_rgba(path, img, image::ImageFormat::Tga),
        "jpg" | "jpeg" => write_image(path, |writer| {
            let raw: Vec<u8> = flatten_on_white(img).concat();
            image::codecs::jpeg::JpegEncoder::new_with_quality(writer, 92)
                .write_image(&raw, img.w as u32, img.h as u32, image::ExtendedColorType::Rgb8)
                .map_err(io::Error::other)
        }),
        "pcx" => write_atomically(path, &encode_pcx(img)?).map_err(|e| e.to_string()),
        _ => save_png(path, img),
    }
}

/// Writes each image beside `path` as `NAME-0001.EXT`, `NAME-0002.EXT` and so on, in the format `path`'s
/// extension names. Returns how many were written.
pub fn save_sequence(path: &Path, images: &[Image]) -> Result<usize, String> {
    let dir = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "sprite".into());
    let ext = extension_of(path);
    for (i, img) in images.iter().enumerate() {
        save_image(&dir.join(format!("{stem}-{:04}.{ext}", i + 1)), img)?;
    }
    Ok(images.len())
}

/// Reads an animated GIF as a sprite: each frame is composited onto the GIF's screen, as its disposal methods
/// say (a frame's area is cleared to transparent, or the screen is restored, after it is shown), and its delay
/// becomes the frame's duration. A delay of 0 is shown as 100 ms, as browsers show it.
pub fn load_gif(path: &Path) -> Result<Sprite, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
    let (w, h) = (decoder.width() as usize, decoder.height() as usize);
    if w == 0 || h == 0 || w > MAX_SIDE as usize || h > MAX_SIDE as usize {
        return Err(format!("Image is too large ({w} × {h})"));
    }
    let mut canvas = vec![CLEAR; w * h];
    let mut frames: Vec<(Image, u32)> = Vec::new();
    while let Some(frame) = decoder.read_next_frame().map_err(|e| e.to_string())? {
        let (left, top) = (frame.left as usize, frame.top as usize);
        let (fw, fh) = (frame.width as usize, frame.height as usize);
        let saved = (frame.dispose == gif::DisposalMethod::Previous).then(|| canvas.clone());
        for y in 0..fh {
            for x in 0..fw {
                let (cx, cy) = (left + x, top + y);
                let i = (y * fw + x) * 4;
                if cx < w && cy < h && frame.buffer[i + 3] != 0 {
                    let p = &frame.buffer[i..i + 4];
                    canvas[cy * w + cx] = [p[0], p[1], p[2], 255];
                }
            }
        }
        let delay = if frame.delay == 0 { 10 } else { frame.delay as u32 };
        frames.push((Image::from_pixels(w, h, canvas.clone()), delay * 10));
        match frame.dispose {
            gif::DisposalMethod::Background => {
                for y in top..(top + fh).min(h) {
                    canvas[y * w + left..y * w + (left + fw).min(w)].fill(CLEAR);
                }
            }
            gif::DisposalMethod::Previous => canvas = saved.unwrap_or(canvas),
            _ => {}
        }
    }
    let mut frames = frames.into_iter();
    let (first, first_delay) = frames.next().ok_or("the GIF has no frames")?;
    let mut sprite = Sprite::from_image(first);
    sprite.frames[0].duration = first_delay;
    let mut at = 0;
    for (img, duration) in frames {
        let frame = Frame {
            duration,
            cels: vec![Arc::new(img)],
            hidden: Vec::new(),
            links: Vec::new(),
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        };
        at = sprite.insert_frame_after(at, frame);
    }
    Ok(sprite)
}

/// Loads a sprite from any file Sprixel can open: a `.sprixel` project, an Aseprite file, an animated GIF, or a
/// still image (which becomes a one-frame sprite).
pub fn load_any(path: &Path) -> Result<Sprite, String> {
    match extension_of(path).as_str() {
        "sprixel" => load_project(path).map(|(sprite, _)| sprite),
        "ase" | "aseprite" => load_aseprite(path).map(|(sprite, _)| sprite),
        "gif" => load_gif(path),
        _ => load_image(path).map(Sprite::from_image),
    }
}

/// Converts `input` to the format named by `ext` (a still image format, or `gif`), writing it into `out_dir`
/// or beside the input. A sprite with several frames writes one numbered image per frame, or one animated GIF.
/// Returns how many files were written. Refuses to write over the input itself.
#[cfg(test)]
pub fn convert_file(input: &Path, ext: &str, out_dir: Option<&Path>) -> Result<usize, String> {
    let sprite = load_any(input)?;
    write_converted(input, &sprite, &sprite.colours_used(), ext, out_dir, &crate::sheet::SheetOptions::default())
}

/// A sprite and its palette as read from `path`: a `.sprixel` project brings its own palette, other files none.
pub fn load_with_palette(path: &Path) -> Result<(Sprite, Option<Vec<Rgba>>), String> {
    if extension_of(path) == "sprixel" {
        load_project(path)
    } else {
        load_any(path).map(|s| (s, None))
    }
}

/// Writes `sprite`, which came from `input`, as `format`: a still image format (one numbered image per frame
/// when there are several), `gif` (an animated GIF), `sprixel` (a project with `palette`) or `sheet` (a sprite
/// sheet, `NAME-sheet.png`, laid out by `sheet`, with `NAME-sheet.json` beside it when `sheet.json` is set). The
/// files go in `out_dir`, or beside the input, named after it. Returns how many were written. Refuses to write
/// over the input itself.
pub fn write_converted(
    input: &Path,
    sprite: &Sprite,
    palette: &[Rgba],
    format: &str,
    out_dir: Option<&Path>,
    sheet: &crate::sheet::SheetOptions,
) -> Result<usize, String> {
    let stem = input.file_stem().ok_or("the file has no name")?;
    let dir = out_dir.or_else(|| input.parent()).unwrap_or_else(|| Path::new(""));
    let out = match format {
        "sheet" => dir.join(format!("{}-sheet.png", stem.to_string_lossy())),
        ext => dir.join(stem).with_extension(ext),
    };
    // Compare where the two files really are, so that `./art.png` and `art.png` count as the same file.
    let same_file = match (std::fs::canonicalize(&out), std::fs::canonicalize(input)) {
        (Ok(a), Ok(b)) => a == b,
        _ => out == input,
    };
    if same_file {
        return Err("the output would overwrite the input".into());
    }
    match format {
        "gif" => {
            save_gif(&out, sprite, &sprite.colours_used(), 1)?;
            Ok(1)
        }
        "sprixel" => {
            save_project(&out, sprite, palette)?;
            Ok(1)
        }
        "sheet" => {
            // Frames are named after the sprite; the metadata names the image file.
            let image_name = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let built = crate::sheet::build_with_palette(sprite, palette, &stem.to_string_lossy(), sheet);
            save_png(&out, &built.image)?;
            if !sheet.json {
                return Ok(1);
            }
            let json = crate::sheet::metadata(&built, sprite, sheet, &image_name);
            write_atomically(&out.with_extension("json"), json.as_bytes()).map_err(|e| e.to_string())?;
            Ok(2)
        }
        _ => {
            let images: Vec<Image> = (0..sprite.frames.len()).map(|f| sprite.artwork(f)).collect();
            if images.len() == 1 {
                save_image(&out, &images[0])?;
                Ok(1)
            } else {
                save_sequence(&out, &images)
            }
        }
    }
}

/// The pixels as opaque RGB, with clear pixels taken as white.
fn flatten_on_white(img: &Image) -> Vec<[u8; 3]> {
    img.pixels()
        .map(|p| {
            let a = p[3] as u32;
            let mix = |c: u8| ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
            [mix(p[0]), mix(p[1]), mix(p[2])]
        })
        .collect()
}

/// Reads a PCX file: 8-bit pixels with a palette at the end of the file, or 24-bit colour in three planes,
/// either run-length encoded or not. Other depths are refused.
fn load_pcx(path: &Path) -> Result<Image, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    decode_pcx(&data)
}

fn decode_pcx(d: &[u8]) -> Result<Image, String> {
    let u16_at = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as usize;
    if d.len() < 128 || d[0] != 0x0A {
        return Err("not a PCX file".into());
    }
    let (x0, y0, x1, y1) = (u16_at(4), u16_at(6), u16_at(8), u16_at(10));
    if x1 < x0 || y1 < y0 {
        return Err("PCX file has an empty picture".into());
    }
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    if w > MAX_SIDE as usize || h > MAX_SIDE as usize {
        return Err(format!("Image is too large ({w} × {h})"));
    }
    let (bpp, planes, bpl) = (d[3], d[65] as usize, u16_at(66));
    if bpp != 8 || (planes != 1 && planes != 3) {
        return Err(format!("PCX files with {bpp} bits and {planes} planes are not supported"));
    }
    if bpl < w {
        return Err("PCX file has lines shorter than its picture".into());
    }
    // Each scanline holds every plane in turn, `bpl` bytes each.
    let total = bpl * planes * h;
    let mut lines = Vec::with_capacity(total);
    let mut pos = 128;
    while lines.len() < total {
        let b = *d.get(pos).ok_or("PCX picture data ends early")?;
        pos += 1;
        if d[2] == 1 && b & 0xC0 == 0xC0 {
            let v = *d.get(pos).ok_or("PCX picture data ends early")?;
            pos += 1;
            let n = ((b & 0x3F) as usize).min(total - lines.len());
            lines.extend(std::iter::repeat_n(v, n));
        } else {
            lines.push(b);
        }
    }
    let palette = if planes == 1 {
        // The palette is 256 colours after a 0x0C byte at the end of the file.
        if d.len() < pos + 769 || d[pos] != 0x0C {
            return Err("PCX file has no palette".into());
        }
        Some(&d[pos + 1..pos + 769])
    } else {
        None
    };
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &lines[y * bpl * planes..(y + 1) * bpl * planes];
        for x in 0..w {
            px.push(match palette {
                Some(p) => {
                    let i = row[x] as usize * 3;
                    [p[i], p[i + 1], p[i + 2], 255]
                }
                None => [row[x], row[bpl + x], row[2 * bpl + x], 255],
            });
        }
    }
    Ok(Image::from_pixels(w, h, px))
}

/// Encodes `img` as a 24-bit PCX file (version 5, run-length encoded). Clear pixels are written white.
fn encode_pcx(img: &Image) -> Result<Vec<u8>, String> {
    if img.w == 0 || img.h == 0 || img.w > u16::MAX as usize || img.h > u16::MAX as usize {
        return Err("the image is too large for PCX".into());
    }
    let (w, h) = (img.w, img.h);
    let bpl = w + (w & 1); // PCX lines have an even length
    let rgb = flatten_on_white(img);
    let mut out = vec![0u8; 128];
    out[0] = 0x0A;
    out[1] = 5;
    out[2] = 1;
    out[3] = 8;
    out[8..10].copy_from_slice(&((w - 1) as u16).to_le_bytes());
    out[10..12].copy_from_slice(&((h - 1) as u16).to_le_bytes());
    out[12..14].copy_from_slice(&72u16.to_le_bytes());
    out[14..16].copy_from_slice(&72u16.to_le_bytes());
    out[65] = 3;
    out[66..68].copy_from_slice(&(bpl as u16).to_le_bytes());
    out[68..70].copy_from_slice(&1u16.to_le_bytes());
    out[70..72].copy_from_slice(&(w as u16).to_le_bytes());
    out[72..74].copy_from_slice(&(h as u16).to_le_bytes());
    for y in 0..h {
        for plane in [0, 1, 2] {
            let line: Vec<u8> = (0..bpl).map(|x| if x < w { rgb[y * w + x][plane] } else { 0 }).collect();
            encode_pcx_line(&line, &mut out);
        }
    }
    Ok(out)
}

/// Run-length encodes one plane of a scanline: a run of 2 to 63 equal bytes, or a single byte that would
/// look like a run marker (0xC0 or more), is written as a count byte with the 0xC0 bits set, then the value.
fn encode_pcx_line(line: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < line.len() {
        let v = line[i];
        let mut run = 1;
        while i + run < line.len() && run < 63 && line[i + run] == v {
            run += 1;
        }
        if run > 1 || v >= 0xC0 {
            out.push(0xC0 | run as u8);
            out.push(v);
        } else {
            out.push(v);
        }
        i += run;
    }
}

/// Whether each present point lies within `rect`'s own size, edges included.
fn points_within(points: &[Option<(i32, i32)>], rect: crate::core::IRect) -> bool {
    points.iter().flatten().all(|p| (0..=rect.w).contains(&p.0) && (0..=rect.h).contains(&p.1))
}

/// The slices as JSON: a list of names, rectangles and pivot and centre points (null when not set). Points are
/// relative to each slice's top-left corner.
pub fn slices_json(slices: &[crate::doc::Slice]) -> String {
    let point = |p: Option<(i32, i32)>| match p {
        Some((x, y)) => serde_json::json!({ "x": x, "y": y }),
        None => serde_json::Value::Null,
    };
    let list: Vec<serde_json::Value> = slices
        .iter()
        .map(|s| {
            serde_json::json!({
                "name": s.name,
                "x": s.rect.x,
                "y": s.rect.y,
                "w": s.rect.w,
                "h": s.rect.h,
                "pivot": point(s.pivot),
                "centre": point(s.centre),
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({ "slices": list })).unwrap_or_default()
}

/// Reads slices written by `slices_json` for a sprite of `w` by `h`. Each needs a name and a size, must lie on
/// the sprite, and its points must lie within it. Errors name the slice that is wrong.
pub fn slices_from_json(text: &str, w: usize, h: usize) -> Result<Vec<crate::doc::Slice>, String> {
    use serde_json::Value;
    let v: Value = serde_json::from_str(text).map_err(|e| format!("Not a slice file: {e}"))?;
    let list = v.get("slices").and_then(Value::as_array).ok_or("The file has no \"slices\" list")?;
    let int = |o: &Value, key: &str, n: usize| -> Result<i32, String> {
        o.get(key)
            .and_then(Value::as_i64)
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| format!("Slice {n} has no whole number \"{key}\""))
    };
    let point = |o: &Value, n: usize| -> Result<Option<(i32, i32)>, String> {
        match o {
            Value::Null => Ok(None),
            p => Ok(Some((int(p, "x", n)?, int(p, "y", n)?))),
        }
    };
    let mut out = Vec::new();
    for (i, item) in list.iter().enumerate() {
        let n = i + 1;
        let name = item.get("name").and_then(Value::as_str).unwrap_or("");
        let name = crate::doc::clean_slice_name(name).map_err(|_| format!("Slice {n} has no name"))?;
        let rect =
            crate::core::IRect::new(int(item, "x", n)?, int(item, "y", n)?, int(item, "w", n)?, int(item, "h", n)?);
        if rect.w <= 0 || rect.h <= 0 {
            return Err(format!("Slice {n} needs a width and a height"));
        }
        let inside = rect.x >= 0 && rect.y >= 0 && rect.x + rect.w <= w as i32 && rect.y + rect.h <= h as i32;
        if !inside {
            return Err(format!("Slice {n} is outside the sprite"));
        }
        let pivot = point(item.get("pivot").unwrap_or(&Value::Null), n)?;
        let centre = point(item.get("centre").unwrap_or(&Value::Null), n)?;
        if !points_within(&[pivot, centre], rect) {
            return Err(format!("Slice {n}'s pivot or centre is outside the slice"));
        }
        out.push(crate::doc::Slice { name, rect, pivot, centre });
    }
    Ok(out)
}

/// Writes the tileset as a PNG atlas at `png`, and the tilemap layers as JSON next to it: each tile's size,
/// the atlas layout, and for every tilemap layer and frame the cells' tile numbers and turns. Returns the
/// number of tiles, including the empty one.
pub fn export_tilemaps(png: &Path, sprite: &Sprite) -> Result<usize, String> {
    let (atlas, columns) = sprite.atlas().ok_or("There is no tileset to export")?;
    let ts = sprite.tileset.as_ref().expect("a tileset");
    save_png(png, &atlas)?;
    let layers: Vec<serde_json::Value> = sprite
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.tilemap)
        .map(|(li, l)| {
            let frames: Vec<serde_json::Value> = (0..sprite.frames.len())
                .map(|f| match sprite.grid(f, li) {
                    None => serde_json::Value::Null,
                    Some(g) => g
                        .iter()
                        .map(|&v| {
                            serde_json::json!({
                                "tile": crate::tilemap::tile_index(v),
                                "flipX": v & crate::tilemap::TILE_FLIP_X != 0,
                                "flipY": v & crate::tilemap::TILE_FLIP_Y != 0,
                                "turn": v & crate::tilemap::TILE_TURN != 0,
                            })
                        })
                        .collect(),
                })
                .collect();
            serde_json::json!({ "name": l.name, "frames": frames })
        })
        .collect();
    let (cols, rows) = sprite.grid_size().unwrap_or((0, 0));
    let durations: Vec<u32> = sprite.frames.iter().map(|f| f.duration).collect();
    let doc = serde_json::json!({
        "tileWidth": ts.w,
        "tileHeight": ts.h,
        "tileCount": ts.tiles.len(),
        "atlas": png.file_name().map(|n| n.to_string_lossy().into_owned()),
        "atlasColumns": columns,
        "gridColumns": cols,
        "gridRows": rows,
        "durations": durations,
        "layers": layers,
        "tileProperties": sprite.tileset.iter().flat_map(|t| t.props.iter()).map(|(t, p)| {
            serde_json::json!({ "tile": t, "name": p.name, "solid": p.solid })
        }).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    write_atomically(&png.with_extension("json"), text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(ts.tiles.len())
}

/// Writes the sprite as an animated GIF, with the palette animation of `palette` (per-frame recolours
/// and colour cycles) applied to each frame.
pub fn save_gif(path: &Path, sprite: &Sprite, palette: &[Rgba], scale: usize) -> Result<(), String> {
    let scale = scale.max(1);
    let dimension = |side: usize| {
        side.checked_mul(scale)
            .and_then(|n| u16::try_from(n).ok())
            .filter(|&n| n > 0)
            .ok_or("GIF dimensions must be between 1 and 65535 pixels")
    };
    let (w, h) = (dimension(sprite.w)?, dimension(sprite.h)?);
    write_image(path, |writer| {
        let mut enc = gif::Encoder::new(writer, w, h, &[]).map_err(io::Error::other)?;
        enc.set_repeat(gif::Repeat::Infinite).map_err(io::Error::other)?;
        for (f, source) in sprite.frames.iter().enumerate() {
            let mut img = sprite.exported_animated(f, palette);
            if scale > 1 {
                img = upscale(&img, scale);
            }
            let mut pixels = img.to_pixels();
            let mut frame = gif::Frame::from_rgba_speed(w, h, pixels.as_flattened_mut(), 10);
            frame.delay = (source.duration / 10).min(u16::MAX as u32) as u16;
            frame.dispose = gif::DisposalMethod::Background;
            enc.write_frame(&frame).map_err(io::Error::other)?;
        }
        // Explicitly finish the trailer so errors aren't lost when the encoder is dropped.
        enc.into_inner().map_err(io::Error::other)?;
        Ok(())
    })
}

fn upscale(img: &Image, s: usize) -> Image {
    let mut o = Image::new(img.w * s, img.h * s);
    for y in 0..o.h {
        for x in 0..o.w {
            o.set_pixel(y * o.w + x, img.pixel((y / s) * img.w + x / s));
        }
    }
    o
}

// ------------------------------------------------------------ Aseprite import

/// Reads an Aseprite `.ase` or `.aseprite` file. Layers, frames, cels (raw,
/// compressed and linked), frame durations and the palette are imported.
/// Group layers are flattened: their child layers are kept. Tilemap layers are
/// imported as their rendered pixels (the tiles, with flips and rotation, drawn
/// into normal cels). Blend modes come in, apart from the four colour-space ones, which become Normal.
pub fn load_aseprite(path: &Path) -> Result<(Sprite, Option<Vec<Rgba>>), String> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    parse_aseprite(&raw)
}

/// Bounds-checked little-endian reader over a byte slice.
struct AseReader<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> AseReader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.i.checked_add(n).filter(|&e| e <= self.b.len()).ok_or("The Aseprite file is truncated")?;
        let s = &self.b[self.i..end];
        self.i = end;
        Ok(s)
    }

    fn rest(&mut self) -> &'a [u8] {
        let s = &self.b[self.i..];
        self.i = self.b.len();
        s
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }

    fn i16(&mut self) -> Result<i16, String> {
        Ok(i16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    /// A STRING: a WORD byte count, then UTF-8 bytes.
    fn string(&mut self) -> Result<String, String> {
        let n = self.u16()? as usize;
        Ok(String::from_utf8_lossy(self.bytes(n)?).into_owned())
    }
}

/// A layer chunk, in file order (cels refer to layers by this order).
struct AseLayer {
    name: String,
    visible: bool,
    opacity: u8,
    /// How deep the layer sits in groups: 0 at the top level.
    level: u16,
    group: bool,
    background: bool,
    /// The tileset a tilemap layer draws its tiles from.
    tileset: Option<u32>,
    /// Aseprite's blend mode number.
    blend: u16,
    /// Aseprite marks reference layers with flag 64.
    reference: bool,
}

/// The pixel data of a cel, or the frame whose cel on the same layer it links to.
enum AseCelBody {
    Pixels {
        w: usize,
        h: usize,
        data: Vec<u8>,
    },
    Linked(usize),
    /// A tilemap cel: `w`×`h` cells, each naming a tile and how to turn it.
    Tiles {
        w: usize,
        h: usize,
        cells: Vec<AseTileCell>,
    },
}

/// One cell of a tilemap cel.
struct AseTileCell {
    id: usize,
    flip_x: bool,
    flip_y: bool,
    rotate: bool,
}

/// A tileset chunk: its tiles' raw pixels, tile 0 first.
struct AseTileset {
    id: u32,
    tile_w: usize,
    tile_h: usize,
    count: usize,
    pixels: Vec<u8>,
}

/// Largest decompressed tile or tilemap data the importer accepts, in bytes.
const ASE_MAX_DATA: usize = 1 << 28;

struct AseCel {
    layer: usize,
    x: i32,
    y: i32,
    opacity: u8,
    body: AseCelBody,
}

struct AseFrame {
    duration: u32,
    cels: Vec<AseCel>,
}

/// A cel's pixels as RGBA: width, height and the pixels row by row.
type AseBlock = (usize, usize, Vec<Rgba>);

/// Largest palette the importer accepts.
const ASE_MAX_PALETTE: usize = 1024;

fn parse_aseprite(raw: &[u8]) -> Result<(Sprite, Option<Vec<Rgba>>), String> {
    let mut r = AseReader { b: raw, i: 0 };
    r.u32()?; // file size
    if r.u16()? != 0xA5E0 {
        return Err("This is not an Aseprite file".into());
    }
    let frame_count = r.u16()? as usize;
    let w = r.u16()? as usize;
    let h = r.u16()? as usize;
    let depth = r.u16()?;
    let flags = r.u32()?;
    let speed = r.u16()? as u32;
    r.bytes(8)?; // two zero DWORDs
    let transparent = r.u8()?;
    r.bytes(99)?; // the rest of the 128-byte header (from byte 29), which is not needed
    if !matches!(depth, 8 | 16 | 32) {
        return Err(format!("Unsupported Aseprite colour depth {depth}"));
    }
    if w == 0 || h == 0 || w > MAX_SIDE as usize || h > MAX_SIDE as usize {
        return Err("Aseprite canvas size is out of range".into());
    }
    let bpp = (depth / 8) as usize;
    let layer_opacity_valid = flags & 1 != 0;

    let mut layers = Vec::new();
    let mut frames = Vec::new();
    let mut palette_new: Option<Vec<Rgba>> = None;
    let mut palette_old: Option<Vec<Rgba>> = None;
    let mut tilesets: Vec<AseTileset> = Vec::new();
    let mut ase_tags: Vec<(String, usize, usize, crate::doc::TagDirection)> = Vec::new();
    for _ in 0..frame_count {
        let start = r.i;
        let frame_bytes = r.u32()? as usize;
        if r.u16()? != 0xF1FA {
            return Err("Corrupt Aseprite frame".into());
        }
        let old_count = r.u16()? as u32;
        let duration = r.u16()? as u32;
        r.bytes(2)?;
        let new_count = r.u32()?;
        let count = if new_count != 0 { new_count } else { old_count };
        let mut cels = Vec::new();
        for _ in 0..count {
            let size = r.u32()? as usize;
            if size < 6 {
                return Err("Corrupt Aseprite chunk".into());
            }
            let kind = r.u16()?;
            let mut c = AseReader { b: r.bytes(size - 6)?, i: 0 };
            match kind {
                0x2004 => {
                    let layer_flags = c.u16()?;
                    let layer_type = c.u16()?;
                    let level = c.u16()?;
                    c.bytes(2 + 2)?; // default width and height
                    let blend = c.u16()?;
                    let opacity = c.u8()?;
                    c.bytes(3)?;
                    let name = c.string()?;
                    let tileset = if layer_type == 2 { Some(c.u32()?) } else { None };
                    layers.push(AseLayer {
                        name,
                        visible: layer_flags & 1 != 0,
                        opacity: if layer_opacity_valid { opacity } else { 255 },
                        level,
                        group: layer_type == 1,
                        background: layer_flags & 8 != 0,
                        tileset,
                        blend,
                        reference: layer_flags & 64 != 0,
                    });
                }
                0x2005 => cels.push(read_ase_cel(&mut c, bpp)?),
                0x2023 => tilesets.push(read_ase_tileset(&mut c, bpp)?),
                0x2018 => ase_tags.extend(read_ase_tags(&mut c)?),
                0x2019 => {
                    let mut pal = palette_new.take().unwrap_or_default();
                    read_ase_palette(&mut c, &mut pal)?;
                    palette_new = Some(pal);
                }
                0x0004 | 0x0011 if palette_new.is_none() => {
                    palette_old = Some(read_ase_old_palette(&mut c, kind == 0x0011)?);
                }
                _ => {}
            }
        }
        frames.push(AseFrame { duration, cels });
        r.i = start + frame_bytes;
        if r.i > raw.len() {
            return Err("The Aseprite file is truncated".into());
        }
    }

    // Sprixel's layers, bottom first. A group becomes a folder, after the layers inside it.
    let order = ase_stack_order(&layers);
    let mut map = vec![None; layers.len()];
    let mut out_layers = Vec::new();
    for &i in &order {
        let l = &layers[i];
        if !l.group {
            map[i] = Some(out_layers.len());
        }
        let bottom = out_layers.is_empty();
        out_layers.push(Layer {
            background: l.background && !l.group && bottom && l.level == 0,
            name: l.name.clone(),
            visible: l.visible,
            // Aseprite stores 0 for a group's opacity, and it does not apply it, so a folder is
            // always full strength; its layers keep their own opacity.
            opacity: if l.group { 255 } else { l.opacity },
            locked: false,
            mode: FrameMode::Independent,
            onion: true,
            depth: l.level.min(255) as u8,
            blend: crate::core::BlendMode::from_aseprite(l.blend),
            reference: l.reference && !l.group,
            folder: l.group,
            collapsed: false,
            tilemap: false,
            effects: Vec::new(),
        });
    }
    if out_layers.is_empty() {
        return Err("The Aseprite file has no layers to import".into());
    }

    let palette = palette_new.or(palette_old).filter(|p| !p.is_empty());
    // Converted pixels per frame and sprixel layer, kept so linked cels can copy them.
    let mut blocks: Vec<Vec<Option<AseBlock>>> = Vec::new();
    let mut out_frames = Vec::new();
    for (fi, f) in frames.iter().enumerate() {
        let mut row: Vec<Option<AseBlock>> = vec![None; out_layers.len()];
        let mut cels: Vec<Arc<Image>> = (0..out_layers.len()).map(|_| Arc::new(Image::new(w, h))).collect();
        for cel in &f.cels {
            let Some(li) = map.get(cel.layer).copied().flatten() else { continue };
            let (bw, bh, px) = match &cel.body {
                AseCelBody::Pixels { w, h, data } => {
                    let px = to_rgba(data, depth, palette.as_deref(), transparent, !layers[cel.layer].background);
                    (*w, *h, px)
                }
                AseCelBody::Linked(src) => {
                    let block = blocks.get(*src).and_then(|b| b.get(li)).and_then(|b| b.clone());
                    match block {
                        Some(block) => block,
                        None => return Err(format!("Frame {} links to a cel that is not there", fi + 1)),
                    }
                }
                AseCelBody::Tiles { w: cols, h: rows, cells } => {
                    let set = layers[cel.layer].tileset.and_then(|id| tilesets.iter().find(|t| t.id == id));
                    let Some(set) = set else {
                        return Err(format!("Frame {} has a tilemap without its tileset", fi + 1));
                    };
                    let index_transparent = !layers[cel.layer].background;
                    draw_tilemap(set, *cols, *rows, cells, depth, palette.as_deref(), transparent, index_transparent)?
                }
            };
            let target = Arc::make_mut(&mut cels[li]);
            for yy in 0..bh {
                for xx in 0..bw {
                    let mut p = px[yy * bw + xx];
                    if cel.opacity < 255 {
                        p[3] = (p[3] as u32 * cel.opacity as u32 / 255) as u8;
                    }
                    target.set(cel.x + xx as i32, cel.y + yy as i32, p);
                }
            }
            row[li] = Some((bw, bh, px));
        }
        blocks.push(row);
        out_frames.push(Frame {
            duration: if f.duration > 0 { f.duration } else { speed.max(1) },
            cels,
            hidden: Vec::new(),
            links: Vec::new(),
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        });
    }
    if out_frames.is_empty() {
        out_frames.push(Frame {
            duration: speed.max(1),
            cels: (0..out_layers.len()).map(|_| Arc::new(Image::new(w, h))).collect(),
            hidden: Vec::new(),
            links: Vec::new(),
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        });
    }
    let len = out_frames.len();
    // A tag outside the frames, or with its last frame before its first, is dropped.
    let tags: Vec<Tag> = ase_tags
        .into_iter()
        .filter(|(_, from, to, _)| from <= to && *to < len)
        .map(|(name, from, to, direction)| Tag { name, from, to, direction, colour: None })
        .collect();
    let animations = vec![Animation { name: "Animation 1".into(), len, looping: true }];
    let mut sprite = Sprite {
        w,
        h,
        layers: out_layers,
        frames: out_frames,
        animations,
        background: None,
        guides: Vec::new(),
        colour_profile: None,
        indexed: false,
        grayscale: false,
        tags,
        palette_sections: Vec::new(),
        palette_cycles: Vec::new(),
        tileset: None,
        slices: Vec::new(),
    };
    // Tilemap layers come in as the pixels their tiles draw, then become Sprixel tilemaps of their
    // tileset's tile size, so painting one copy of a tile changes the rest. A sprite has one tile size,
    // so a tilemap whose tiles are another size stays as pixels.
    for (i, l) in layers.iter().enumerate() {
        let (Some(li), Some(set)) = (map[i], l.tileset.and_then(|id| tilesets.iter().find(|t| t.id == id))) else {
            continue;
        };
        let _ = sprite.make_tilemap(li, set.tile_w, set.tile_h);
    }
    Ok((sprite, palette))
}

/// A tags chunk: each tag's name and its first and last frame, inclusive. The loop direction and
/// repeat count are not kept.
fn read_ase_tags(c: &mut AseReader) -> Result<Vec<(String, usize, usize, crate::doc::TagDirection)>, String> {
    use crate::doc::TagDirection;
    let n = c.u16()? as usize;
    c.bytes(8)?; // reserved
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let from = c.u16()? as usize;
        let to = c.u16()? as usize;
        // Aseprite: 0 forward, 1 reverse, 2 ping-pong, 3 ping-pong starting backwards (kept as ping-pong).
        let direction = match c.u8()? {
            1 => TagDirection::Reverse,
            2 | 3 => TagDirection::PingPong,
            _ => TagDirection::Forward,
        };
        c.bytes(2 + 6 + 3 + 1)?; // repeat, reserved, deprecated colour, extra byte
        let name = c.string()?;
        out.push((name, from, to, direction));
    }
    Ok(out)
}

/// A cel chunk: raw or zlib-compressed pixels, or a link to another frame.
/// The order of the Aseprite layers in a Sprixel stack, bottom first. Aseprite lists a group before
/// the layers inside it, with their child levels; Sprixel keeps a folder's layers below it, so each
/// group's layers come first and the group after them.
fn ase_stack_order(layers: &[AseLayer]) -> Vec<usize> {
    fn run(layers: &[AseLayer], mut i: usize, level: u16, out: &mut Vec<usize>) -> usize {
        while i < layers.len() && layers[i].level >= level {
            if layers[i].group {
                let group = i;
                i = run(layers, i + 1, level + 1, out);
                out.push(group);
            } else {
                out.push(i);
                i += 1;
            }
        }
        i
    }
    let mut out = Vec::with_capacity(layers.len());
    run(layers, 0, 0, &mut out);
    out
}

fn read_ase_cel(c: &mut AseReader, bpp: usize) -> Result<AseCel, String> {
    let layer = c.u16()? as usize;
    let x = c.i16()? as i32;
    let y = c.i16()? as i32;
    let opacity = c.u8()?;
    let kind = c.u16()?;
    c.i16()?; // z-index: Sprixel draws layers in their order
    c.bytes(5)?;
    let body = match kind {
        0 | 2 => {
            let w = c.u16()? as usize;
            let h = c.u16()? as usize;
            let need = w * h * bpp;
            let data = if kind == 0 {
                c.bytes(need)?.to_vec()
            } else {
                let mut out = Vec::with_capacity(need);
                flate2::read::ZlibDecoder::new(c.rest())
                    .read_to_end(&mut out)
                    .map_err(|_| "A compressed Aseprite cel is corrupt".to_string())?;
                if out.len() != need {
                    return Err("A compressed Aseprite cel has the wrong size".into());
                }
                out
            };
            AseCelBody::Pixels { w, h, data }
        }
        1 => AseCelBody::Linked(c.u16()? as usize),
        3 => {
            let w = c.u16()? as usize;
            let h = c.u16()? as usize;
            let bits = c.u16()?;
            if bits != 32 {
                return Err(format!("Aseprite tilemaps with {bits}-bit tiles are not supported"));
            }
            let id_mask = c.u32()?;
            let x_flip = c.u32()?;
            let y_flip = c.u32()?;
            let rotate = c.u32()?;
            c.bytes(10)?;
            let data = inflate(c.rest(), w * h * 4, "A compressed Aseprite tilemap is corrupt")?;
            let cells = data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&v| {
                    let v = u32::from_le_bytes(v);
                    AseTileCell {
                        id: (v & id_mask) as usize,
                        flip_x: v & x_flip != 0,
                        flip_y: v & y_flip != 0,
                        rotate: v & rotate != 0,
                    }
                })
                .collect();
            AseCelBody::Tiles { w, h, cells }
        }
        _ => return Err("Aseprite cel type is not supported".into()),
    };
    Ok(AseCel { layer, x, y, opacity, body })
}

/// Zlib-decompresses `data`, which must come out `need` bytes long.
fn inflate(data: &[u8], need: usize, corrupt: &str) -> Result<Vec<u8>, String> {
    if need > ASE_MAX_DATA {
        return Err("The Aseprite data is too large".into());
    }
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data).read_to_end(&mut out).map_err(|_| corrupt.to_string())?;
    if out.len() != need {
        return Err(corrupt.to_string());
    }
    Ok(out)
}

/// A tileset chunk. Tiles stored in another file are not supported.
fn read_ase_tileset(c: &mut AseReader, bpp: usize) -> Result<AseTileset, String> {
    let id = c.u32()?;
    let flags = c.u32()?;
    let count = c.u32()? as usize;
    let tile_w = c.u16()? as usize;
    let tile_h = c.u16()? as usize;
    c.bytes(2 + 14)?; // base index and reserved bytes
    c.string()?; // name
    if flags & 1 != 0 {
        c.bytes(8)?; // link to an external file, which is not used
    }
    if flags & 2 == 0 {
        return Err("Aseprite tilesets stored in another file are not supported".into());
    }
    if tile_w == 0 || tile_h == 0 || tile_w > MAX_SIDE as usize || tile_h > MAX_SIDE as usize {
        return Err("An Aseprite tile size is out of range".into());
    }
    let tile_bytes = tile_w * tile_h * bpp;
    let len = c.u32()? as usize;
    let pixels = inflate(c.bytes(len)?, count * tile_bytes, "A compressed Aseprite tileset is corrupt")?;
    Ok(AseTileset { id, tile_w, tile_h, count, pixels })
}

/// Draws a tilemap cel as one block of pixels: `cols`×`rows` tiles from `set`. Tile 0 and
/// tiles past the end of the tileset are empty. A cell is flipped and then rotated, as
/// Aseprite stores them; rotation swaps the tile's rows and columns, so it needs square tiles.
#[allow(clippy::too_many_arguments)]
fn draw_tilemap(
    set: &AseTileset,
    cols: usize,
    rows: usize,
    cells: &[AseTileCell],
    depth: u16,
    palette: Option<&[Rgba]>,
    transparent: u8,
    index_transparent: bool,
) -> Result<AseBlock, String> {
    let (tw, th) = (set.tile_w, set.tile_h);
    let (bw, bh) = (cols * tw, rows * th);
    if bw > MAX_SIDE as usize || bh > MAX_SIDE as usize {
        return Err("An Aseprite tilemap is too large".into());
    }
    if tw != th && cells.iter().any(|c| c.rotate) {
        return Err("Rotated Aseprite tiles must be square".into());
    }
    let tiles = to_rgba(&set.pixels, depth, palette, transparent, index_transparent);
    let mut px = vec![CLEAR; bw * bh];
    for (i, cell) in cells.iter().enumerate().take(cols * rows) {
        if cell.id == 0 || cell.id >= set.count {
            continue;
        }
        let (cx, cy) = (i % cols, i / cols);
        let tile = &tiles[cell.id * tw * th..(cell.id + 1) * tw * th];
        for dy in 0..th {
            for dx in 0..tw {
                let rx = if cell.flip_x { tw - 1 - dx } else { dx };
                let ry = if cell.flip_y { th - 1 - dy } else { dy };
                let (sx, sy) = if cell.rotate { (ry, rx) } else { (rx, ry) };
                px[(cy * th + dy) * bw + cx * tw + dx] = tile[sy * tw + sx];
            }
        }
    }
    Ok((bw, bh, px))
}

/// Converts cel pixels to RGBA. Indexed pixels use the palette; on non-background
/// layers the header's transparent index becomes fully transparent.
fn to_rgba(data: &[u8], depth: u16, palette: Option<&[Rgba]>, transparent: u8, index_transparent: bool) -> Vec<Rgba> {
    match depth {
        32 => data.as_chunks::<4>().0.to_vec(),
        16 => data.as_chunks::<2>().0.iter().map(|&[v, a]| [v, v, v, a]).collect(),
        _ => data
            .iter()
            .map(|&i| {
                if index_transparent && i == transparent {
                    return [0, 0, 0, 0];
                }
                palette.and_then(|p| p.get(i as usize).copied()).unwrap_or([i, i, i, 255])
            })
            .collect(),
    }
}

/// A palette chunk: the entries from `first` to `last` are replaced, and the palette is resized to `size`.
fn read_ase_palette(c: &mut AseReader, pal: &mut Vec<Rgba>) -> Result<(), String> {
    let size = c.u32()? as usize;
    let first = c.u32()? as usize;
    let last = c.u32()? as usize;
    c.bytes(8)?;
    if size > ASE_MAX_PALETTE {
        return Err("The Aseprite palette is too large".into());
    }
    pal.resize(size, [0, 0, 0, 255]);
    for i in first..=last {
        let flags = c.u16()?;
        let rgba = [c.u8()?, c.u8()?, c.u8()?, c.u8()?];
        if flags & 1 != 0 {
            c.string()?; // colour name
        }
        if let Some(slot) = pal.get_mut(i) {
            *slot = rgba;
        }
    }
    Ok(())
}

/// Old palette chunks (0x0004 and 0x0011): packets of RGB colours. 0x0011 stores 6-bit channels.
fn read_ase_old_palette(c: &mut AseReader, six_bit: bool) -> Result<Vec<Rgba>, String> {
    let packets = c.u16()?;
    let mut pal: Vec<Rgba> = Vec::new();
    let mut index = 0usize;
    for _ in 0..packets {
        index += c.u8()? as usize;
        let mut n = c.u8()? as usize;
        if n == 0 {
            n = 256;
        }
        for _ in 0..n {
            let mut rgb = [c.u8()?, c.u8()?, c.u8()?];
            if six_bit {
                for v in &mut rgb {
                    *v = (*v as u32 * 255 / 63) as u8;
                }
            }
            if pal.len() <= index {
                pal.resize(index + 1, [0, 0, 0, 255]);
            }
            pal[index] = [rgb[0], rgb[1], rgb[2], 255];
            index += 1;
        }
    }
    Ok(pal)
}

#[cfg(test)]
mod ase_tests {
    use super::*;

    fn chunk(kind: u16, data: &[u8]) -> Vec<u8> {
        let mut v = ((data.len() + 6) as u32).to_le_bytes().to_vec();
        v.extend_from_slice(&kind.to_le_bytes());
        v.extend_from_slice(data);
        v
    }

    fn layer(name: &str) -> Vec<u8> {
        let mut d = 1u16.to_le_bytes().to_vec(); // visible
        d.extend_from_slice(&0u16.to_le_bytes()); // normal layer
        d.extend_from_slice(&[0u8; 8]); // child level, default size, blend mode
        d.push(255); // opacity
        d.extend_from_slice(&[0u8; 3]);
        d.extend_from_slice(&(name.len() as u16).to_le_bytes());
        d.extend_from_slice(name.as_bytes());
        chunk(0x2004, &d)
    }

    fn cel(layer: u16, x: i16, y: i16, kind: u16, body: &[u8]) -> Vec<u8> {
        let mut d = layer.to_le_bytes().to_vec();
        d.extend_from_slice(&x.to_le_bytes());
        d.extend_from_slice(&y.to_le_bytes());
        d.push(255);
        d.extend_from_slice(&kind.to_le_bytes());
        d.extend_from_slice(&0i16.to_le_bytes());
        d.extend_from_slice(&[0u8; 5]);
        d.extend_from_slice(body);
        chunk(0x2005, &d)
    }

    fn frame(duration: u16, chunks: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = chunks.concat();
        let mut f = ((body.len() + 16) as u32).to_le_bytes().to_vec();
        f.extend_from_slice(&0xF1FAu16.to_le_bytes());
        f.extend_from_slice(&(chunks.len() as u16).to_le_bytes());
        f.extend_from_slice(&duration.to_le_bytes());
        f.extend_from_slice(&[0u8; 2]);
        f.extend_from_slice(&0u32.to_le_bytes()); // new chunk count 0: use the old count
        f.extend_from_slice(&body);
        f
    }

    fn file(w: u16, h: u16, depth: u16, transparent: u8, frames: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![0u8; 128];
        out[4..6].copy_from_slice(&0xA5E0u16.to_le_bytes());
        out[6..8].copy_from_slice(&(frames.len() as u16).to_le_bytes());
        out[8..10].copy_from_slice(&w.to_le_bytes());
        out[10..12].copy_from_slice(&h.to_le_bytes());
        out[12..14].copy_from_slice(&depth.to_le_bytes());
        out[14..18].copy_from_slice(&1u32.to_le_bytes());
        out[18..20].copy_from_slice(&100u16.to_le_bytes());
        out[28] = transparent;
        for f in frames {
            out.extend_from_slice(f);
        }
        let len = out.len() as u32;
        out[0..4].copy_from_slice(&len.to_le_bytes());
        out
    }

    #[test]
    fn aseprite_tags_come_in_and_bad_ones_are_dropped() {
        let mut d = 2u16.to_le_bytes().to_vec(); // two tags
        d.extend_from_slice(&[0u8; 8]);
        for (name, from, to) in [("Idle", 0u16, 1u16), ("Bad", 1, 5)] {
            d.extend_from_slice(&from.to_le_bytes());
            d.extend_from_slice(&to.to_le_bytes());
            d.push(0); // direction
            d.extend_from_slice(&0u16.to_le_bytes()); // repeat
            d.extend_from_slice(&[0u8; 6 + 3 + 1]); // reserved, deprecated colour, extra byte
            d.extend_from_slice(&(name.len() as u16).to_le_bytes());
            d.extend_from_slice(name.as_bytes());
        }
        let tags = chunk(0x2018, &d);
        let (sprite, _) =
            parse_aseprite(&file(2, 2, 32, 0, &[frame(100, &[layer("A"), tags]), frame(100, &[])])).unwrap();
        assert_eq!(
            sprite.tags,
            vec![Tag {
                name: "Idle".into(),
                from: 0,
                to: 1,
                direction: crate::doc::TagDirection::Forward,
                colour: None
            }]
        );
    }

    #[test]
    fn an_aseprite_background_layer_comes_in_as_the_background() {
        let mut bg = layer("Background");
        bg[6] |= 8; // flag 8: the background layer
        let (sprite, _) = parse_aseprite(&file(2, 2, 32, 0, &[frame(100, &[bg, layer("A")])])).unwrap();
        assert!(sprite.layers[0].background);
        assert!(!sprite.layers[1].background);
    }

    #[test]
    fn aseprite_reference_layers_come_in() {
        let mut reference = layer("R");
        reference[6] |= 64; // flag 64 in the first word after the chunk header
        let (sprite, _) = parse_aseprite(&file(2, 2, 32, 0, &[frame(100, &[layer("A"), reference])])).unwrap();
        assert!(!sprite.layers[0].reference);
        assert!(sprite.layers[1].reference);
    }

    #[test]
    fn aseprite_layer_blend_modes_come_in() {
        let mut screen = layer("S");
        screen[16] = 2; // the blend mode word, after the chunk header and five other words
        let mut hue = layer("H");
        hue[16] = 12;
        let (sprite, _) = parse_aseprite(&file(2, 2, 32, 0, &[frame(100, &[layer("N"), screen, hue])])).unwrap();
        let modes: Vec<_> = sprite.layers.iter().map(|l| l.blend).collect();
        use crate::core::BlendMode::*;
        assert_eq!(modes, [Normal, Screen, Normal], "the hue mode has no match, so it is Normal");
    }

    #[test]
    fn an_aseprite_group_with_zero_opacity_still_shows_its_layers() {
        // Aseprite writes 0 as a group's opacity; the group must not hide what is inside it.
        let mut d = 1u16.to_le_bytes().to_vec(); // visible
        d.extend_from_slice(&1u16.to_le_bytes()); // group
        d.extend_from_slice(&[0u8; 8]); // child level 0, default size, blend mode
        d.push(0); // opacity
        d.extend_from_slice(&[0u8; 3]);
        d.extend_from_slice(&1u16.to_le_bytes());
        d.push(b'G');
        let group = chunk(0x2004, &d);
        let mut d = 1u16.to_le_bytes().to_vec();
        d.extend_from_slice(&0u16.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes()); // child level 1
        d.extend_from_slice(&[0u8; 6]);
        d.push(255);
        d.extend_from_slice(&[0u8; 3]);
        d.extend_from_slice(&1u16.to_le_bytes());
        d.push(b'A');
        let child = chunk(0x2004, &d);
        let (sprite, _) = parse_aseprite(&file(2, 2, 32, 0, &[frame(100, &[group, child])])).unwrap();
        assert_eq!(sprite.layers.len(), 2);
        assert!(sprite.layers[1].folder);
        assert_eq!(sprite.layers[1].opacity, 255);
        assert_eq!(sprite.layer_opacity(0), 255);
    }

    #[test]
    fn imports_raw_and_linked_rgba_cels() {
        let raw_cel = {
            let mut b = 2u16.to_le_bytes().to_vec();
            b.extend_from_slice(&2u16.to_le_bytes());
            for _ in 0..4 {
                b.extend_from_slice(&[200, 10, 10, 255]);
            }
            b
        };
        let frames =
            [frame(250, &[layer("Ink"), cel(0, 0, 0, 0, &raw_cel)]), frame(0, &[cel(0, 1, 1, 1, &0u16.to_le_bytes())])];
        let (s, pal) = parse_aseprite(&file(3, 3, 32, 0, &frames)).unwrap();
        assert_eq!((s.w, s.h), (3, 3));
        assert_eq!(s.layers[0].name, "Ink");
        assert_eq!(s.frames[0].duration, 250);
        assert_eq!(s.frames[1].duration, 100, "a zero duration falls back to the header speed");
        assert_eq!(s.frames[0].cels[0].get(1, 1), [200, 10, 10, 255]);
        assert_eq!(s.frames[0].cels[0].get(2, 2), [0, 0, 0, 0], "outside the 2×2 cel stays empty");
        assert_eq!(s.frames[1].cels[0].get(2, 2), [200, 10, 10, 255], "the linked cel is placed at its own position");
        assert_eq!(s.frames[1].cels[0].get(0, 0), [0, 0, 0, 0]);
        assert_eq!(pal, None);
    }

    #[test]
    fn loads_an_aseprite_file_from_disk() {
        let raw_cel = {
            let mut b = 1u16.to_le_bytes().to_vec();
            b.extend_from_slice(&1u16.to_le_bytes());
            b.extend_from_slice(&[1, 2, 3, 255]);
            b
        };
        let bytes = file(1, 1, 32, 0, &[frame(120, &[layer("Dot"), cel(0, 0, 0, 0, &raw_cel)])]);
        let path = std::env::temp_dir().join(format!("sprixel-ase-{}.aseprite", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let (s, _) = load_aseprite(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(s.frames[0].cels[0].get(0, 0), [1, 2, 3, 255]);
    }

    /// A tileset chunk holding `count` tiles of `tw`×`th` RGBA pixels, zlib-compressed.
    fn tileset(id: u32, count: u32, tw: u16, th: u16, pixels: &[u8]) -> Vec<u8> {
        use flate2::{write::ZlibEncoder, Compression};
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(pixels).unwrap();
        let packed = z.finish().unwrap();
        let mut d = id.to_le_bytes().to_vec();
        d.extend_from_slice(&2u32.to_le_bytes()); // flags: the tiles are in this file
        d.extend_from_slice(&count.to_le_bytes());
        d.extend_from_slice(&tw.to_le_bytes());
        d.extend_from_slice(&th.to_le_bytes());
        d.extend_from_slice(&[0u8; 16]); // base index and reserved bytes
        d.extend_from_slice(&0u16.to_le_bytes()); // empty name
        d.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        d.extend_from_slice(&packed);
        chunk(0x2023, &d)
    }

    /// A tilemap layer (type 2) that draws its tiles from tileset `set`.
    fn tilemap_layer(name: &str, set: u32) -> Vec<u8> {
        let mut d = 1u16.to_le_bytes().to_vec();
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&[0u8; 8]);
        d.push(255);
        d.extend_from_slice(&[0u8; 3]);
        d.extend_from_slice(&(name.len() as u16).to_le_bytes());
        d.extend_from_slice(name.as_bytes());
        d.extend_from_slice(&set.to_le_bytes());
        chunk(0x2004, &d)
    }

    /// A compressed tilemap cel (type 3) of `cols`×`rows` 32-bit cells at the origin.
    fn tilemap_cel(layer: u16, cols: u16, rows: u16, cells: &[u32]) -> Vec<u8> {
        use flate2::{write::ZlibEncoder, Compression};
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        for v in cells {
            z.write_all(&v.to_le_bytes()).unwrap();
        }
        let packed = z.finish().unwrap();
        let mut body = cols.to_le_bytes().to_vec();
        body.extend_from_slice(&rows.to_le_bytes());
        body.extend_from_slice(&32u16.to_le_bytes()); // bits per tile
        body.extend_from_slice(&0x1fff_ffffu32.to_le_bytes()); // tile ID mask
        body.extend_from_slice(&0x2000_0000u32.to_le_bytes()); // X flip
        body.extend_from_slice(&0x4000_0000u32.to_le_bytes()); // Y flip
        body.extend_from_slice(&0x8000_0000u32.to_le_bytes()); // rotation
        body.extend_from_slice(&[0u8; 10]);
        body.extend_from_slice(&packed);
        cel(layer, 0, 0, 3, &body)
    }

    #[test]
    fn tilemap_cells_are_drawn_with_their_flips_and_rotation() {
        const X_FLIP: u32 = 0x2000_0000;
        const ROT: u32 = 0x8000_0000;
        let (red, green, blue) = ([255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]);
        let (white, black) = ([255, 255, 255, 255], [0, 0, 0, 255]);
        // Tile 0 is empty, tile 1 is solid red, tile 2 is the 2×2 block [green blue / white black].
        let mut pixels = vec![0u8; 4 * 4];
        pixels.extend_from_slice(&[255, 0, 0, 255].repeat(4));
        pixels.extend_from_slice(&[green, blue, white, black].concat());
        let frame = frame(
            100,
            &[
                tileset(5, 3, 2, 2, &pixels),
                tilemap_layer("Map", 5),
                tilemap_cel(0, 5, 1, &[1, 2 | X_FLIP, 2 | ROT, 0, 9]),
            ],
        );
        let (sprite, _) = parse_aseprite(&file(10, 2, 32, 0, &[frame])).unwrap();
        let cel = &sprite.frames[0].cels[0];
        // Cell 1 is flipped left to right, cell 2 is rotated (rows and columns swapped).
        assert_eq!(cel.get(0, 0), red);
        assert_eq!(cel.get(1, 1), red);
        assert_eq!([cel.get(2, 0), cel.get(3, 0), cel.get(2, 1), cel.get(3, 1)], [blue, green, black, white]);
        assert_eq!([cel.get(4, 0), cel.get(5, 0), cel.get(4, 1), cel.get(5, 1)], [green, white, blue, black]);
        // Tile 0 and a tile past the end of the tileset are empty.
        assert_eq!(cel.get(6, 0), CLEAR);
        assert_eq!(cel.get(8, 0), CLEAR);
        // The layer is a Sprixel tilemap of 2 × 2 tiles; the flipped and turned copies are tiles of
        // their own.
        assert!(sprite.layers[0].tilemap);
        let ts = sprite.tileset.as_ref().unwrap();
        assert_eq!((ts.w, ts.h, ts.tiles.len()), (2, 2, 4));
        assert_eq!(sprite.grid(0, 0), Some(&vec![1, 2, 3, 0, 0]));
    }

    #[test]
    fn a_tilemap_without_its_tileset_is_refused() {
        let frame = frame(100, &[tilemap_layer("Map", 9), tilemap_cel(0, 1, 1, &[1])]);
        assert!(parse_aseprite(&file(2, 2, 32, 0, &[frame])).is_err());
    }

    #[test]
    fn rejects_files_that_are_not_aseprite() {
        assert!(parse_aseprite(b"SPRX not an aseprite file at all, just some bytes to read past").is_err());
    }

    #[test]
    fn imports_compressed_indexed_cels_with_palette_and_transparency() {
        use flate2::write::ZlibEncoder;
        // Palette chunk: two entries, each a flags WORD (no name) then R, G, B, A.
        let mut pal_data = 2u32.to_le_bytes().to_vec(); // new palette size
        pal_data.extend_from_slice(&0u32.to_le_bytes()); // first entry
        pal_data.extend_from_slice(&1u32.to_le_bytes()); // last entry
        pal_data.extend_from_slice(&[0u8; 8]);
        pal_data.extend_from_slice(&0u16.to_le_bytes());
        pal_data.extend_from_slice(&[0, 0, 0, 255]);
        pal_data.extend_from_slice(&0u16.to_le_bytes());
        pal_data.extend_from_slice(&[255, 0, 0, 255]);

        let indices = [0u8, 1u8];
        let mut z = ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&indices).unwrap();
        let compressed = z.finish().unwrap();
        let mut body = 2u16.to_le_bytes().to_vec();
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&compressed);
        let f = frame(100, &[layer("Art"), chunk(0x2019, &pal_data), cel(0, 0, 0, 2, &body)]);
        let (s, p) = parse_aseprite(&file(2, 1, 8, 0, &[f])).unwrap();
        assert_eq!(p, Some(vec![[0, 0, 0, 255], [255, 0, 0, 255]]));
        assert_eq!(s.frames[0].cels[0].get(0, 0)[3], 0, "the transparent index is see-through");
        assert_eq!(s.frames[0].cels[0].get(1, 0), [255, 0, 0, 255]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_a_file_and_cleans_up_after_a_failed_replace() {
        let dir = std::env::temp_dir().join(format!("sprixel-atomic-write-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("project.sprixel");
        std::fs::write(&path, b"old project").unwrap();
        write_atomically(&path, b"new project").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new project");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "the temporary file was renamed away");

        let blocked = dir.join("directory");
        std::fs::create_dir(&blocked).unwrap();
        let marker = blocked.join("keep");
        std::fs::write(&marker, b"safe").unwrap();
        assert!(write_atomically(&blocked, b"replacement").is_err());
        assert_eq!(std::fs::read(&marker).unwrap(), b"safe", "a failed replacement leaves the existing target intact");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "a failed replacement removes its temporary file");
        std::fs::remove_dir_all(dir).ok();
    }

    /// Takes the folder depth, folder and collapsed bytes out of each layer of a version 13 body.
    fn without_folder_fields(body: &[u8]) -> Vec<u8> {
        let u32_at = |i: usize| u32::from_le_bytes(body[i..i + 4].try_into().unwrap()) as usize;
        let nl = u32_at(8);
        let mut out = body[..12].to_vec();
        let mut pos = 12;
        for _ in 0..nl {
            let end = pos + 2 + 4 + u32_at(pos + 2); // just past the name
            out.extend_from_slice(&body[pos..end + 3]); // the locked, mode and onion skin bytes
            pos = end + 6;
        }
        out.extend_from_slice(&body[pos..]);
        out
    }

    /// Takes the indexed flag out of a version 11 body, which versions 10 and older don't have.
    fn without_indexed_flag(body: &[u8]) -> Vec<u8> {
        [&body[..8], &body[9..]].concat()
    }

    /// Takes the layer mode byte and the linked-cel lists out of a version 8 body, which version 7 and older don't have.
    /// The test sprites have no linked cels, so each frame's list is a zero count.
    fn without_v8_fields(body: &[u8]) -> Vec<u8> {
        let u32_at = |i: usize| u32::from_le_bytes(body[i..i + 4].try_into().unwrap()) as usize;
        let (w, h, nl) = (u32_at(0), u32_at(4), u32_at(8));
        let mut out = body[..12].to_vec();
        let mut pos = 12;
        for _ in 0..nl {
            let end = pos + 2 + 4 + u32_at(pos + 2);
            out.extend_from_slice(&body[pos..end + 1]); // visibility, opacity, name, and the locked byte
            pos = end + 3; // skip the mode and onion skin bytes
        }
        let nf = u32_at(pos);
        out.extend_from_slice(&body[pos..pos + 4]);
        pos += 4;
        for _ in 0..nf {
            let cels_end = pos + 4 + nl * w * h * 4;
            let hidden_end = cels_end + 4 + 4 * u32_at(cels_end);
            assert_eq!(u32_at(hidden_end), 0, "the test sprites have no linked cels");
            out.extend_from_slice(&body[pos..hidden_end]);
            pos = hidden_end + 4;
        }
        out.extend_from_slice(&body[pos..]);
        out
    }

    /// Takes the locked byte out of each layer of a version 7 body, which versions 6 and older don't have.
    fn without_lock_bytes(body: &[u8]) -> Vec<u8> {
        let u32_at = |i: usize| u32::from_le_bytes(body[i..i + 4].try_into().unwrap()) as usize;
        let nl = u32_at(8);
        let mut out = body[..12].to_vec();
        let mut pos = 12;
        for _ in 0..nl {
            let end = pos + 2 + 4 + u32_at(pos + 2);
            out.extend_from_slice(&body[pos..end]);
            pos = end + 1;
        }
        out.extend_from_slice(&body[pos..]);
        out
    }

    #[test]
    fn layer_effects_are_saved_and_loaded() {
        use crate::effects::Filter;
        let mut s = Sprite::new(2, 2);
        s.layers[0].effects = vec![Filter::Outline([1, 2, 3, 255]), Filter::Pixelate(4), Filter::Noise(7)];
        let path = std::env::temp_dir().join(format!("sprixel-effects-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded.layers[0].effects, s.layers[0].effects);
    }

    #[test]
    fn version_26_files_load_with_no_layer_effects() {
        let mut s = Sprite::new(2, 2);
        s.insert_layer(1, Layer::new("Top"), None);
        let path = std::env::temp_dir().join(format!("sprixel-v26-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        // Rewrite it as version 26: take out the effects section, which is one count per layer at the end.
        let raw = std::fs::read(&path).unwrap();
        let mut body = Vec::new();
        flate2::read::ZlibDecoder::new(&raw[8..]).read_to_end(&mut body).unwrap();
        body.truncate(body.len() - 4 * s.layers.len());
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&26u32.to_le_bytes());
        let mut z = flate2::write::ZlibEncoder::new(bytes, flate2::Compression::default());
        z.write_all(&body).unwrap();
        std::fs::write(&path, z.finish().unwrap()).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded.layers.len(), 2);
        assert!(loaded.layers.iter().all(|l| l.effects.is_empty()));
    }

    #[test]
    fn version_8_files_load_with_every_layer_in_the_onion_skin() {
        let mut s = Sprite::new(2, 2);
        s.insert_layer(1, Layer::new("Top"), None);
        let path = std::env::temp_dir().join(format!("sprixel-v8-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        // Rewrite it as version 8: take out each layer's onion skin byte, which follows its frame mode.
        let raw = std::fs::read(&path).unwrap();
        let mut body = Vec::new();
        flate2::read::ZlibDecoder::new(&raw[8..]).read_to_end(&mut body).unwrap();
        let body = without_folder_fields(&without_indexed_flag(&body));
        let u32_at = |i: usize| u32::from_le_bytes(body[i..i + 4].try_into().unwrap()) as usize;
        let nl = u32_at(8);
        let mut out = body[..12].to_vec();
        let mut pos = 12;
        for _ in 0..nl {
            let end = pos + 2 + 4 + u32_at(pos + 2); // the locked byte is at `end`, the mode byte after it
            out.extend_from_slice(&body[pos..end + 2]);
            pos = end + 3;
        }
        out.extend_from_slice(&body[pos..]);
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&8u32.to_le_bytes());
        let mut z = flate2::write::ZlibEncoder::new(bytes, flate2::Compression::default());
        z.write_all(&out).unwrap();
        std::fs::write(&path, z.finish().unwrap()).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Layer 1", "Top"]);
        assert!(loaded.layers.iter().all(|l| l.onion), "older layers are all in the onion skin");
    }

    #[test]
    fn the_onion_skin_flag_is_saved_per_layer() {
        let mut s = Sprite::new(2, 2);
        s.layers[0].onion = false;
        let path = std::env::temp_dir().join(format!("sprixel-onion-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let loaded = load_project(&path);
        std::fs::remove_file(&path).ok();
        let (loaded, _) = loaded.unwrap();
        assert!(!loaded.layers[0].onion);
    }

    #[test]
    fn a_colour_profile_name_is_saved_in_the_file() {
        let mut sprite = Sprite::new(2, 2);
        sprite.colour_profile = Some("sRGB IEC61966-2.1".into());
        let path = std::env::temp_dir().join(format!("sprixel-profile-{}.sprixel", std::process::id()));
        save_project(&path, &sprite, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(back.colour_profile.as_deref(), Some("sRGB IEC61966-2.1"));
        assert_eq!(back, sprite);
    }

    #[test]
    fn project_round_trip() {
        let mut s = Sprite::new(3, 2);
        s.background = Some([5, 6, 7, 255]);
        s.guides = vec![Guide::Horizontal(-2), Guide::Vertical(3)];
        s.cel_mut(0, 0).set(1, 1, [10, 20, 30, 255]);
        s.insert_layer(
            1,
            Layer {
                name: "Ink ✓".into(),
                visible: false,
                opacity: 77,
                locked: true,
                mode: FrameMode::Independent,
                onion: true,
                depth: 0,
                folder: false,
                collapsed: false,
                blend: crate::core::BlendMode::Normal,
                reference: false,
                background: false,
                tilemap: false,
                effects: Vec::new(),
            },
            None,
        );
        s.frames.push(Frame {
            duration: 250,
            cels: vec![Arc::new(Image::new(3, 2)), Arc::new(Image::new(3, 2))],
            hidden: Vec::new(),
            links: Vec::new(),
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        });
        s.animations = vec![
            Animation { name: "Idle".into(), len: 1, looping: true },
            Animation { name: "Walk ✓".into(), len: 1, looping: true },
        ];
        let pal = vec![[1, 2, 3, 255]];
        let path = std::env::temp_dir().join(format!("sprixel-test-{}.sprixel", std::process::id()));
        save_project(&path, &s, &pal).unwrap();
        let (loaded, p) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded, s);
        assert_eq!(p, Some(pal));
    }

    #[test]
    fn linked_cels_and_layer_modes_are_saved() {
        let mut s = Sprite::new(2, 2);
        s.insert_layer(
            1,
            Layer {
                name: "Ink".into(),
                visible: true,
                opacity: 255,
                locked: false,
                mode: FrameMode::Linked,
                onion: true,
                depth: 0,
                folder: false,
                collapsed: false,
                blend: crate::core::BlendMode::Normal,
                reference: false,
                background: false,
                tilemap: false,
                effects: Vec::new(),
            },
            None,
        );
        s.insert_frame_after(
            0,
            Frame {
                duration: 90,
                cels: crate::doc::blank_cels(2, 2, 2),
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            },
        );
        s.insert_frame_after(
            1,
            Frame {
                duration: 90,
                cels: crate::doc::blank_cels(2, 2, 2),
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            },
        );
        s.animations[0].len = 3;
        s.continue_layer(1, 0..3);
        let path = std::env::temp_dir().join(format!("sprixel-links-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded, s);
        assert_eq!(loaded.layers[1].mode, FrameMode::Linked);
        assert_eq!(loaded.link_of(2, 1), loaded.link_of(0, 1));
    }

    #[test]
    fn layers_hidden_in_a_frame_are_saved_with_it() {
        let mut s = Sprite::new(2, 2);
        s.insert_layer(1, Layer::new("Top"), None);
        s.insert_frame_after(
            0,
            Frame {
                duration: 90,
                cels: crate::doc::blank_cels(2, 2, 2),
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            },
        );
        s.toggle_layer_in_frame(1, 1);
        let path = std::env::temp_dir().join(format!("sprixel-hidden-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded, s);
        assert!(loaded.layer_shown(0, 1));
        assert!(!loaded.layer_shown(1, 1));
    }

    #[test]
    fn version_5_files_load_with_every_layer_shown() {
        let mut s = Sprite::new(2, 2);
        s.insert_layer(1, Layer::new("Top"), None);
        s.insert_frame_after(
            0,
            Frame {
                duration: 90,
                cels: crate::doc::blank_cels(2, 2, 2),
                hidden: Vec::new(),
                links: Vec::new(),
                recolours: Vec::new(),
                grids: Vec::new(),
                cel_opacity: Vec::new(),
            },
        );
        let path = std::env::temp_dir().join(format!("sprixel-v5-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        // Rewrite it as version 5: take out the locked bytes and the (empty) hidden-layer count after each frame's cels.
        let raw = std::fs::read(&path).unwrap();
        let mut body = Vec::new();
        flate2::read::ZlibDecoder::new(&raw[8..]).read_to_end(&mut body).unwrap();
        let body = without_lock_bytes(&without_v8_fields(&without_folder_fields(&without_indexed_flag(&body))));
        let u32_at = |i: usize| u32::from_le_bytes(body[i..i + 4].try_into().unwrap()) as usize;
        let (w, h, nl) = (u32_at(0), u32_at(4), u32_at(8));
        let mut pos = 12;
        for _ in 0..nl {
            pos += 2 + 4 + u32_at(pos + 2);
        }
        let nf = u32_at(pos);
        pos += 4;
        let mut out = body[..pos].to_vec();
        for _ in 0..nf {
            let cels_end = pos + 4 + nl * w * h * 4;
            assert_eq!(u32_at(cels_end), 0, "no layers are hidden in this frame");
            out.extend_from_slice(&body[pos..cels_end]);
            pos = cels_end + 4;
        }
        out.extend_from_slice(&body[pos..]);
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&5u32.to_le_bytes());
        let mut z = flate2::write::ZlibEncoder::new(bytes, flate2::Compression::default());
        z.write_all(&out).unwrap();
        std::fs::write(&path, z.finish().unwrap()).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded.frames.len(), 2);
        assert!(loaded.frames.iter().all(|f| f.hidden.is_empty()));
        assert!(loaded.layer_shown(1, 0) && loaded.layer_shown(1, 1));
    }

    #[test]
    fn version_6_files_load_with_unlocked_layers() {
        let mut s = Sprite::new(2, 2);
        s.insert_layer(
            1,
            Layer {
                name: "Ink".into(),
                visible: true,
                opacity: 255,
                locked: true,
                mode: FrameMode::Independent,
                onion: true,
                depth: 0,
                folder: false,
                collapsed: false,
                blend: crate::core::BlendMode::Normal,
                reference: false,
                background: false,
                tilemap: false,
                effects: Vec::new(),
            },
            None,
        );
        let path = std::env::temp_dir().join(format!("sprixel-v6-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        // Rewrite it as version 6: without the locked byte after each layer's name.
        let raw = std::fs::read(&path).unwrap();
        let mut body = Vec::new();
        flate2::read::ZlibDecoder::new(&raw[8..]).read_to_end(&mut body).unwrap();
        let out = without_lock_bytes(&without_v8_fields(&without_folder_fields(&without_indexed_flag(&body))));
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&6u32.to_le_bytes());
        let mut z = flate2::write::ZlibEncoder::new(bytes, flate2::Compression::default());
        z.write_all(&out).unwrap();
        std::fs::write(&path, z.finish().unwrap()).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded.layers.len(), 2);
        assert!(loaded.layers.iter().all(|l| !l.locked));
    }

    #[test]
    fn version_4_files_load_as_one_animation() {
        let mut s = Sprite::new(2, 2);
        s.frames.push(Frame {
            duration: 90,
            cels: vec![Arc::new(Image::new(2, 2))],
            hidden: Vec::new(),
            links: Vec::new(),
            recolours: Vec::new(),
            grids: Vec::new(),
            cel_opacity: Vec::new(),
        });
        s.animations[0].len = 2;
        let path = std::env::temp_dir().join(format!("sprixel-v4-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        // Rewrite it as version 4: the same body without the animation list at the end, and without locks.
        let raw = std::fs::read(&path).unwrap();
        let mut body = Vec::new();
        flate2::read::ZlibDecoder::new(&raw[8..]).read_to_end(&mut body).unwrap();
        let mut body = without_lock_bytes(&without_v8_fields(&without_folder_fields(&without_indexed_flag(&body))));
        let trailer = 4 + 4 + "Animation 1".len() + 4;
        body.truncate(body.len() - trailer);
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&4u32.to_le_bytes());
        let mut z = flate2::write::ZlibEncoder::new(out, flate2::Compression::default());
        z.write_all(&body).unwrap();
        std::fs::write(&path, z.finish().unwrap()).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded.frames.len(), 2);
        assert_eq!(loaded.animations, vec![Animation { name: "Animation 1".into(), len: 2, looping: true }]);
    }

    #[test]
    fn cel_opacity_loop_sections_and_tag_colours_are_saved() {
        let mut s = Sprite::new(2, 2);
        s.insert_layer(1, Layer::new("Top"), None);
        s.frames[0].set_cel_alpha(1, 128, 2);
        s.animations[0].looping = false;
        s.tags.push(Tag {
            name: "Walk".into(),
            from: 0,
            to: 0,
            direction: crate::doc::TagDirection::Forward,
            colour: Some(3),
        });
        let path = std::env::temp_dir().join(format!("sprixel-v23-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded.frames[0].cel_alpha(1), 128);
        assert_eq!(loaded.frames[0].cel_alpha(0), 255, "the bottom cel is still opaque");
        assert!(!loaded.animations[0].looping);
        assert_eq!(loaded.tags[0].colour, Some(3));
    }

    #[test]
    fn version_22_files_load_with_looping_sections_and_no_tag_colours() {
        let mut s = Sprite::new(2, 2);
        s.frames.push(s.frames[0].clone());
        s.animations[0].len = 2;
        s.tags.push(Tag {
            name: "Idle".into(),
            from: 0,
            to: 1,
            direction: crate::doc::TagDirection::Forward,
            colour: Some(0),
        });
        let path = std::env::temp_dir().join(format!("sprixel-v22-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        // Rewrite it as version 22: take off the version 23 trailer, which is a zero cel-opacity count after
        // each frame, one loop byte per animation and one colour byte per tag.
        let raw = std::fs::read(&path).unwrap();
        let mut body = Vec::new();
        flate2::read::ZlibDecoder::new(&raw[8..]).read_to_end(&mut body).unwrap();
        body.truncate(body.len() - (4 * s.frames.len() + s.animations.len() + s.tags.len()));
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&22u32.to_le_bytes());
        let mut z = flate2::write::ZlibEncoder::new(out, flate2::Compression::default());
        z.write_all(&body).unwrap();
        std::fs::write(&path, z.finish().unwrap()).unwrap();
        let (loaded, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded.frames.len(), 2);
        assert!(loaded.animations.iter().all(|a| a.looping), "older sections loop, as they always did");
        assert_eq!(loaded.tags[0].colour, None, "older tags have the default colour");
        assert!(loaded.frames.iter().all(|f| f.cel_opacity.is_empty()), "older cels are all opaque");
    }

    #[test]
    fn version_3_files_load_without_guides() {
        // Version 3 is the same as version 4 but with no guide count.
        // One 1×1 layer "A" with a single opaque pixel, then no background and no palette.
        let mut body = Vec::new();
        for v in [1u32, 1, 1] {
            body.extend_from_slice(&v.to_le_bytes());
        }
        body.push(1); // visible
        body.push(255); // opacity
        body.extend_from_slice(&1u32.to_le_bytes());
        body.push(b'A');
        body.extend_from_slice(&1u32.to_le_bytes()); // one frame
        body.extend_from_slice(&100u32.to_le_bytes());
        body.extend_from_slice(&[9, 8, 7, 255]);
        body.push(0); // no background
        body.extend_from_slice(&0u32.to_le_bytes()); // no palette
        let mut raw = b"SPRX".to_vec();
        raw.extend_from_slice(&3u32.to_le_bytes());
        let mut z = flate2::write::ZlibEncoder::new(raw, flate2::Compression::default());
        z.write_all(&body).unwrap();
        let path = std::env::temp_dir().join(format!("sprixel-v3-{}.sprixel", std::process::id()));
        std::fs::write(&path, z.finish().unwrap()).unwrap();
        let (s, _) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert!(s.guides.is_empty());
    }

    #[test]
    fn loads_version_1_files() {
        // One 1×1 layer named "A", one frame, no palette.
        let mut body = Vec::new();
        for v in [1u32, 1, 1] {
            body.extend_from_slice(&v.to_le_bytes());
        }
        body.push(1);
        body.extend_from_slice(&1u32.to_le_bytes());
        body.push(b'A');
        body.extend_from_slice(&1u32.to_le_bytes());
        body.extend_from_slice(&100u32.to_le_bytes());
        body.extend_from_slice(&[9, 8, 7, 255]);
        body.extend_from_slice(&0u32.to_le_bytes());
        let mut raw = b"SPRX".to_vec();
        raw.extend_from_slice(&1u32.to_le_bytes());
        let mut z = flate2::write::ZlibEncoder::new(raw, flate2::Compression::default());
        z.write_all(&body).unwrap();
        let path = std::env::temp_dir().join(format!("sprixel-v1-{}.sprixel", std::process::id()));
        std::fs::write(&path, z.finish().unwrap()).unwrap();
        let (s, pal) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(s.layers[0].opacity, 255);
        assert_eq!(s.cel(0, 0).get(0, 0), [9, 8, 7, 255]);
        assert_eq!(pal, None);
    }

    #[test]
    fn an_indexed_sprite_round_trips_through_its_palette() {
        let palette = vec![[10, 20, 30, 255], [200, 100, 50, 255]];
        let mut s = Sprite::new(3, 2);
        s.indexed = true;
        let px = vec![[10, 20, 30, 255], CLEAR, [200, 100, 50, 255], [10, 20, 30, 255], [200, 100, 50, 255], CLEAR];
        *std::sync::Arc::make_mut(&mut s.frames[0].cels[0]) = Image::from_pixels(3, 2, px.clone());
        let path = std::env::temp_dir().join(format!("sprixel-indexed-{}.sprixel", std::process::id()));
        save_project(&path, &s, &palette).unwrap();
        let (back, pal) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(back.indexed);
        assert_eq!(pal, Some(palette));
        assert_eq!(back.frames[0].cels[0].to_pixels(), px);
    }

    #[test]
    fn an_indexed_sprite_with_no_palette_is_saved_as_rgba() {
        let mut s = Sprite::new(2, 1);
        s.indexed = true;
        *std::sync::Arc::make_mut(&mut s.frames[0].cels[0]) =
            Image::from_pixels(2, 1, vec![[1, 2, 3, 255], [4, 5, 6, 128]]);
        let path = std::env::temp_dir().join(format!("sprixel-indexed-empty-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(!back.indexed, "nothing to index with");
        assert_eq!(back.frames[0].cels[0].to_pixels(), vec![[1, 2, 3, 255], [4, 5, 6, 128]]);
    }

    #[test]
    fn palette_sections_are_saved_with_the_sprite_and_dropped_past_the_palette() {
        let mut s = Sprite::new(1, 1);
        s.palette_sections = vec![
            crate::doc::PaletteSection { name: String::new(), start: 0 },
            crate::doc::PaletteSection { name: "Skin".into(), start: 2 },
        ];
        let palette = [[1, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 255], [10, 11, 12, 255]];
        let path = std::env::temp_dir().join(format!("sprixel-sections-{}.sprixel", std::process::id()));
        save_project(&path, &s, &palette).unwrap();
        let (back, _) = load_project(&path).unwrap();
        assert_eq!(back.palette_sections, s.palette_sections);

        // A section past the end of the palette is not written, so the file still loads.
        s.palette_sections.push(crate::doc::PaletteSection { name: "Gone".into(), start: 7 });
        save_project(&path, &s, &palette).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.palette_sections.len(), 2);
    }

    #[test]
    fn palette_cycles_are_saved_with_the_sprite() {
        let mut s = Sprite::new(1, 1);
        s.palette_cycles = vec![crate::doc::PaletteCycle { from: 1, to: 3, step_ms: 250 }];
        let palette = [[1, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 255], [10, 11, 12, 255]];
        let path = std::env::temp_dir().join(format!("sprixel-cycles-{}.sprixel", std::process::id()));
        save_project(&path, &s, &palette).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.palette_cycles, s.palette_cycles);
    }

    #[test]
    fn frame_recolours_are_saved_with_their_frames() {
        let mut s = Sprite::new(1, 1);
        let f = s.frames[0].clone();
        s.insert_frame_after(0, f);
        s.frames[1].recolours = vec![(0, [9, 8, 7, 255]), (2, [1, 1, 1, 128])];
        s.frames[0].recolours = vec![(5, [0, 0, 0, 255])];
        let palette = [[1, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 255]];
        let path = std::env::temp_dir().join(format!("sprixel-recolours-{}.sprixel", std::process::id()));
        save_project(&path, &s, &palette).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(back.frames[0].recolours.is_empty(), "a recolour past the end of the palette is not saved");
        assert_eq!(back.frames[1].recolours, s.frames[1].recolours);
    }

    #[test]
    fn layer_blend_modes_are_saved_with_the_sprite() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer { blend: crate::core::BlendMode::SoftLight, ..Layer::new("Glow") }, None);
        let path = std::env::temp_dir().join(format!("sprixel-blend-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.layers[0].blend, crate::core::BlendMode::Normal);
        assert_eq!(back.layers[1].blend, crate::core::BlendMode::SoftLight);
    }

    #[test]
    fn reference_layers_are_saved_with_the_sprite() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer { reference: true, ..Layer::new("Sketch") }, None);
        let path = std::env::temp_dir().join(format!("sprixel-reference-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(!back.layers[0].reference);
        assert!(back.layers[1].reference);
    }

    #[test]
    fn the_background_layer_is_saved_with_the_sprite() {
        let mut s = Sprite::new(1, 1);
        s.make_background([0, 0, 0, 255]);
        s.insert_layer(1, Layer::new("Top"), None);
        let path = std::env::temp_dir().join(format!("sprixel-background-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(back.layers[0].background);
        assert!(!back.layers[1].background);
    }

    #[test]
    fn tilemaps_are_saved_with_the_sprite() {
        let mut s = Sprite::new(4, 2);
        s.cel_mut(0, 0).set(0, 0, [5, 6, 7, 255]);
        s.cel_mut(0, 0).set(2, 0, [5, 6, 7, 255]);
        s.insert_layer(1, Layer::new("Plain"), None);
        s.make_tilemap(0, 2, 2).unwrap();
        let path = std::env::temp_dir().join(format!("sprixel-tilemap-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.tileset, s.tileset);
        assert!(back.layers[0].tilemap && !back.layers[1].tilemap);
        assert_eq!(back.grid(0, 0), Some(&vec![1, 1]));
    }

    #[test]
    fn a_tilemap_exports_as_an_atlas_and_json() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        s.tileset.as_mut().unwrap().tiles.push(crate::doc::Image::new(2, 2));
        s.frames[0].grids[0].as_mut().unwrap()[1] = 1 | crate::tilemap::TILE_FLIP_X;
        let dir = std::env::temp_dir().join(format!("sprixel-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("sheet.png");
        assert_eq!(export_tilemaps(&png, &s), Ok(2));
        let text = std::fs::read_to_string(dir.join("sheet.json")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!((doc["tileWidth"].as_u64(), doc["tileCount"].as_u64()), (Some(2), Some(2)));
        assert_eq!(doc["atlas"], "sheet.png");
        let cells = &doc["layers"][0]["frames"][0];
        assert_eq!(cells[1], serde_json::json!({"tile": 1, "flipX": true, "flipY": false, "turn": false}));
    }

    #[test]
    fn tile_names_and_solid_flags_are_saved_with_the_sprite() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        s.tileset.as_mut().unwrap().tiles.push(crate::doc::Image::new(2, 2));
        let ground = crate::doc::TileProps { name: "Grass ✓".into(), solid: false };
        s.set_tile_props(1, ground.clone()).unwrap();
        let path = std::env::temp_dir().join(format!("sprixel-props-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.tileset.unwrap().props.get(&1), Some(&ground));
    }

    #[test]
    fn slices_are_saved_with_the_sprite() {
        use crate::core::IRect;
        let mut s = Sprite::new(8, 8);
        s.add_slice(IRect::new(1, 2, 4, 3)).unwrap();
        s.set_slice(0, IRect::new(1, 2, 4, 3), Some((0, 3)), Some((2, 1))).unwrap();
        s.add_slice(IRect::new(0, 0, 8, 8)).unwrap();
        s.rename_slice(1, "frame").unwrap();
        let path = std::env::temp_dir().join(format!("sprixel-slices-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.slices, s.slices);
    }

    #[test]
    fn version_25_files_load_without_slices() {
        let s = Sprite::new(4, 2);
        let path = std::env::temp_dir().join(format!("sprixel-v25-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        // A version 25 file ends after the tile properties: the slice count written by version 26 is not there.
        let mut raw = std::fs::read(&path).unwrap();
        raw[4..8].copy_from_slice(&25u32.to_le_bytes());
        std::fs::write(&path, &raw).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(back.slices.is_empty());
    }

    #[test]
    fn slices_export_and_import_as_json() {
        use crate::core::IRect;
        use crate::doc::Slice;
        let list = vec![
            Slice { name: "body".into(), rect: IRect::new(0, 0, 4, 4), pivot: Some((2, 4)), centre: None },
            Slice { name: "eye".into(), rect: IRect::new(2, 1, 2, 1), pivot: None, centre: Some((1, 0)) },
        ];
        let text = slices_json(&list);
        assert_eq!(slices_from_json(&text, 8, 8).unwrap(), list);
        // A slice off a smaller sprite, a missing name, an empty size and a pivot outside are each refused,
        // and the message names the slice.
        let off = slices_from_json(&text, 3, 3).unwrap_err();
        assert!(off.contains("Slice 1 is outside the sprite"), "{off}");
        let bad = |t: &str| slices_from_json(t, 8, 8).unwrap_err();
        assert!(bad(r#"{"slices":[{"name":"","x":0,"y":0,"w":2,"h":2}]}"#).contains("no name"));
        assert!(bad(r#"{"slices":[{"name":"a","x":0,"y":0,"w":0,"h":2}]}"#).contains("width and a height"));
        assert!(bad(r#"{"slices":[{"name":"a","x":0,"y":0,"w":2,"h":2,"pivot":{"x":5,"y":0}}]}"#).contains("pivot"));
        assert!(bad("not json").contains("Not a slice file"));
        assert!(bad("{}").contains("no \"slices\" list"));
    }

    #[test]
    fn version_24_files_load_without_tile_properties() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        let path = std::env::temp_dir().join(format!("sprixel-v24-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        // A version 24 file has no property records; the version 25 count after the tag colours is ignored.
        let mut raw = std::fs::read(&path).unwrap();
        raw[4..8].copy_from_slice(&24u32.to_le_bytes());
        std::fs::write(&path, &raw).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.tileset, s.tileset);
    }

    #[test]
    fn turned_and_flipped_cells_are_saved_with_the_sprite() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        // A second, blank tile, so that the flipped and turned cell has a tile to show.
        s.tileset.as_mut().unwrap().tiles.push(crate::doc::Image::new(2, 2));
        s.frames[0].grids[0].as_mut().unwrap()[1] = 1 | crate::tilemap::TILE_FLIP_X | crate::tilemap::TILE_TURN;
        let path = std::env::temp_dir().join(format!("sprixel-turn-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.frames[0].grids, s.frames[0].grids);
    }

    #[test]
    fn version_23_files_load_with_their_tilemaps() {
        let mut s = Sprite::new(4, 2);
        s.make_tilemap(0, 2, 2).unwrap();
        let path = std::env::temp_dir().join(format!("sprixel-v23-tiles-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        // The body of a version 24 file with no turned cells is the same as a version 23 one: only the
        // version in the header differs.
        let mut raw = std::fs::read(&path).unwrap();
        raw[4..8].copy_from_slice(&23u32.to_le_bytes());
        std::fs::write(&path, &raw).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.frames[0].grids, s.frames[0].grids);
        assert_eq!(back.tileset, s.tileset);
    }

    #[test]
    fn frame_tags_are_saved_with_the_sprite() {
        let mut s = Sprite::new(1, 1);
        let f = s.frames[0].clone();
        s.insert_frame_after(0, f.clone());
        s.insert_frame_after(1, f);
        s.add_tag(0..3);
        s.add_tag(1..2);
        s.tags[1].name = "Down".into();
        s.tags[1].direction = crate::doc::TagDirection::PingPong;
        let path = std::env::temp_dir().join(format!("sprixel-tags-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.tags, s.tags);
        assert_eq!(
            back.tags[1],
            Tag { name: "Down".into(), from: 1, to: 1, direction: crate::doc::TagDirection::PingPong, colour: None }
        );
    }

    #[test]
    fn grayscale_mode_is_saved_with_the_sprite() {
        let mut s = Sprite::new(1, 1);
        s.grayscale = true;
        let path = std::env::temp_dir().join(format!("sprixel-grey-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(back.grayscale);
        assert!(!Sprite::new(1, 1).grayscale);
    }

    #[test]
    fn folders_are_saved_with_the_sprite() {
        let mut s = Sprite::new(1, 1);
        s.insert_layer(1, Layer::folder("Folder"), None);
        s.layers[0].depth = 1;
        s.layers[1].collapsed = true;
        let path = std::env::temp_dir().join(format!("sprixel-folders-{}.sprixel", std::process::id()));
        save_project(&path, &s, &[]).unwrap();
        let (back, _) = load_project(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.layers[0].depth, 1);
        assert!(back.layers[1].folder && back.layers[1].collapsed);
        assert!(!back.layers[0].folder);
    }

    #[test]
    fn aseprite_groups_come_after_the_layers_inside_them() {
        let layer = |level: u16, group: bool| AseLayer {
            name: String::new(),
            visible: true,
            opacity: 255,
            level,
            group,
            background: false,
            tileset: None,
            blend: 0,
            reference: false,
        };
        // A group, its two layers, then a top-level layer: the group goes after its layers.
        let layers = vec![layer(0, true), layer(1, false), layer(1, false), layer(0, false)];
        assert_eq!(ase_stack_order(&layers), vec![1, 2, 0, 3]);
    }
}

#[cfg(test)]
mod still_image_tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sprixel-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A 5 × 3 picture with a run of equal pixels, bytes that look like PCX run markers, and opaque colours.
    fn picture() -> Image {
        let px = (0..15)
            .map(|i| match i % 7 {
                0..=2 => [200, 30, 10, 255],
                3 => [0xC3, 0xC0, 0xFF, 255],
                _ => [(i * 13) as u8, (i * 29) as u8, (i * 7) as u8, 255],
            })
            .collect();
        Image::from_pixels(5, 3, px)
    }

    #[test]
    fn lossless_formats_round_trip_every_pixel() {
        let dir = temp_dir("lossless");
        let img = picture();
        for ext in ["png", "bmp", "tga", "pcx"] {
            let path = dir.join(format!("round.{ext}"));
            save_image(&path, &img).unwrap();
            let back = load_image(&path).unwrap();
            assert_eq!((back.w, back.h), (img.w, img.h), "{ext} keeps the size");
            assert_eq!(back.to_pixels(), img.to_pixels(), "{ext} keeps every pixel");
        }
    }

    #[test]
    fn jpeg_keeps_the_colours_close_and_writes_clear_pixels_white() {
        let dir = temp_dir("jpeg");
        let img = picture();
        let path = dir.join("picture.jpg");
        save_image(&path, &img).unwrap();
        let back = load_image(&path).unwrap();
        for (a, b) in img.pixels().zip(&back.to_pixels()) {
            for c in 0..3 {
                assert!((a[c] as i32 - b[c] as i32).abs() <= 24, "{a:?} came back as {b:?}");
            }
        }
        let mut clear = Image::new(2, 2);
        clear.set_pixel(0, [0, 0, 0, 255]);
        let path = dir.join("clear.jpeg");
        save_image(&path, &clear).unwrap();
        let back = load_image(&path).unwrap();
        assert!(back.pixel(1)[0] > 240, "a clear pixel is written white, not black");
    }

    #[test]
    fn an_unknown_extension_is_written_as_png() {
        let dir = temp_dir("unknown-ext");
        let img = picture();
        let path = dir.join("picture.xyz");
        save_image(&path, &img).unwrap();
        assert_eq!(&std::fs::read(&path).unwrap()[1..4], b"PNG");
    }

    #[test]
    fn a_pcx_file_with_a_palette_decodes_its_indexes() {
        // A 3 × 1 picture, one plane of 8-bit indexes (line length 4), uncompressed.
        let mut d = vec![0u8; 128];
        d[0] = 0x0A;
        d[1] = 5;
        d[2] = 0; // not run-length encoded
        d[3] = 8;
        d[8..10].copy_from_slice(&2u16.to_le_bytes());
        d[65] = 1;
        d[66..68].copy_from_slice(&4u16.to_le_bytes());
        d.extend_from_slice(&[0, 1, 2, 0]);
        d.push(0x0C);
        let mut palette = vec![0u8; 768];
        palette[0..3].copy_from_slice(&[10, 20, 30]);
        palette[3..6].copy_from_slice(&[40, 50, 60]);
        palette[6..9].copy_from_slice(&[70, 80, 90]);
        d.extend_from_slice(&palette);
        let img = decode_pcx(&d).unwrap();
        assert_eq!((img.w, img.h), (3, 1));
        assert_eq!(img.to_pixels(), vec![[10, 20, 30, 255], [40, 50, 60, 255], [70, 80, 90, 255]]);
    }

    #[test]
    fn a_pcx_file_at_an_unsupported_depth_or_cut_short_fails_with_a_message() {
        let mut d = vec![0u8; 128];
        d[0] = 0x0A;
        d[3] = 1; // one bit per pixel
        d[65] = 1;
        d[66..68].copy_from_slice(&2u16.to_le_bytes());
        d[8] = 0;
        assert!(decode_pcx(&d).unwrap_err().contains("not supported"));
        assert!(decode_pcx(&[1, 2, 3]).unwrap_err().contains("not a PCX"));
        let mut cut = picture_pcx();
        cut.truncate(140);
        assert!(decode_pcx(&cut).is_err());
    }

    /// A 24-bit PCX of `picture()`, for the failure tests.
    fn picture_pcx() -> Vec<u8> {
        encode_pcx(&picture()).unwrap()
    }

    /// A 2 × 2 GIF: an all-red frame shown for 50 ms that is then cleared to transparent, and a frame with one
    /// blue pixel and no delay (shown as 100 ms).
    fn write_two_frame_gif(path: &Path) {
        let file = std::fs::File::create(path).unwrap();
        let mut enc = gif::Encoder::new(file, 2, 2, &[]).unwrap();
        let mut red_px = [255, 0, 0, 255].repeat(4);
        let mut red = gif::Frame::from_rgba_speed(2, 2, &mut red_px, 10);
        red.delay = 5;
        red.dispose = gif::DisposalMethod::Background;
        enc.write_frame(&red).unwrap();
        let mut blue_px = [0; 16];
        blue_px[0..4].copy_from_slice(&[0, 0, 255, 255]);
        let mut blue = gif::Frame::from_rgba_speed(2, 2, &mut blue_px, 10);
        blue.delay = 0;
        enc.write_frame(&blue).unwrap();
    }

    #[test]
    fn an_animated_gif_imports_as_frames_with_their_delays_and_disposal() {
        let dir = temp_dir("gif-import");
        let path = dir.join("anim.gif");
        write_two_frame_gif(&path);
        let sprite = load_gif(&path).unwrap();
        assert_eq!(sprite.frames.len(), 2);
        assert_eq!(sprite.frames[0].duration, 50);
        assert_eq!(sprite.frames[1].duration, 100, "a zero delay is shown as 100 ms");
        let first = &sprite.frames[0].cels[0].to_pixels();
        assert!(first[0][0] > 240 && first[0][2] < 16, "the first frame is red: {:?}", first[0]);
        let second = &sprite.frames[1].cels[0].to_pixels();
        assert!(second[0][2] > 240 && second[0][3] == 255, "the second frame's pixel is blue");
        assert_eq!(second[1], CLEAR, "the first frame was cleared, so the rest of the screen is empty");
    }

    #[test]
    fn a_gif_converts_to_one_numbered_image_per_frame() {
        let dir = temp_dir("gif-convert");
        let input = dir.join("anim.gif");
        write_two_frame_gif(&input);
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        assert_eq!(convert_file(&input, "png", Some(&out)).unwrap(), 2);
        assert!(out.join("anim-0001.png").exists());
        assert!(out.join("anim-0002.png").exists());
        assert_eq!(convert_file(&input, "gif", Some(&out)).unwrap(), 1, "an animated GIF is written as one file");
        assert!(convert_file(&input, "gif", None).is_err(), "writing over the input is refused");
        let roundabout = dir.join(".").join("anim.gif");
        assert!(convert_file(&roundabout, "gif", None).is_err(), "the same file by another path is refused too");
    }

    #[test]
    fn a_sequence_writes_numbered_files_beside_the_chosen_name() {
        let dir = temp_dir("sequence");
        let frames = vec![picture(), Image::new(5, 3)];
        let n = save_sequence(&dir.join("walk.bmp"), &frames).unwrap();
        assert_eq!(n, 2);
        assert!(dir.join("walk-0001.bmp").exists());
        assert!(dir.join("walk-0002.bmp").exists());
        assert_eq!(load_image(&dir.join("walk-0001.bmp")).unwrap().to_pixels(), picture().to_pixels());
    }
}

#[cfg(test)]
mod project_safety_tests {
    use super::*;
    use crate::core::CLEAR;
    use crate::doc::Sprite;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sprixel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_truncated_or_damaged_project_fails_with_a_message_and_never_panics() {
        let dir = scratch("damaged");
        let path = dir.join("art.sprixel");
        let sprite = Sprite::new(4, 4);
        let palette = vec![[0, 0, 0, 255], [9, 9, 9, 255]];
        let bytes = encode_project(&sprite, &palette).unwrap();
        for n in 0..bytes.len() {
            std::fs::write(&path, &bytes[..n]).unwrap();
            assert!(load_project(&path).is_err(), "a file cut to {n} of {} bytes must not load", bytes.len());
        }
        // Flipping any single byte may give a different valid file, but must never crash.
        for i in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[i] ^= 0xFF;
            std::fs::write(&path, &damaged).unwrap();
            let _ = load_project(&path);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_save_keeps_the_previous_version_only_when_the_contents_changed() {
        let dir = scratch("backup");
        let path = dir.join("art.sprixel");
        let bak = dir.join("art.sprixel.bak");
        let mut sprite = Sprite::new(4, 4);
        let palette = vec![[0, 0, 0, 255]];
        save_project_with_backup(&path, &sprite, &palette).unwrap();
        assert!(!bak.exists(), "the first save has nothing to back up");
        save_project_with_backup(&path, &sprite, &palette).unwrap();
        assert!(!bak.exists(), "a save with no changes makes no backup");
        sprite.cel_mut(0, 0).set(1, 1, [9, 9, 9, 255]);
        save_project_with_backup(&path, &sprite, &palette).unwrap();
        let (before, _) = load_project(&bak).unwrap();
        assert_eq!(before.cel(0, 0).get(1, 1), CLEAR, "the backup is the version before the change");
        let (now, _) = load_project(&path).unwrap();
        assert_eq!(now.cel(0, 0).get(1, 1), [9, 9, 9, 255], "the project has the change");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_save_does_not_overwrite_a_file_that_is_not_a_project() {
        let dir = scratch("not-project");
        let path = dir.join("notes.sprixel");
        std::fs::write(&path, b"just some notes").unwrap();
        let sprite = Sprite::new(4, 4);
        let err = save_project_with_backup(&path, &sprite, &[[0, 0, 0, 255]]).unwrap_err();
        assert!(err.contains("not a Sprixel project"), "{err}");
        assert_eq!(std::fs::read(&path).unwrap(), b"just some notes", "the file is left as it was");
        std::fs::remove_dir_all(&dir).ok();
    }
}
