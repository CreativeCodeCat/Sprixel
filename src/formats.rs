//! File formats: the native `.sprixel` project format plus PNG, sprite
//! sheet and animated GIF export.
//!
//! `.sprixel` layout: the magic `SPRX`, a little-endian u32 version, then a
//! zlib stream holding: width, height, layer count, each layer (visible u8,
//! opacity u8 [version 2+], name length u32, UTF-8 name), frame count, each
//! frame (duration u32 then one raw RGBA cel per layer, bottom first),
//! background flag u8 and, if set, its RGBA colour [version 3+], guide count
//! u32 and each guide (kind u8: 0 horizontal, 1 vertical; position i32)
//! [version 4+], palette length and colours. Older files still load: version 1
//! has no opacity, version 2 no background, version 3 no guides.

use crate::core::Rgba;
use crate::doc::{Frame, Guide, Image, Layer, Sprite};
use std::io::{Read, Write};
use std::path::Path;

const MAGIC: &[u8; 4] = b"SPRX";
const VERSION: u32 = 4;
const MAX_SIDE: u32 = 8192;
/// Guides past this count in a file are ignored.
const MAX_GUIDES: u32 = 4096;

pub fn save_project(path: &Path, sprite: &Sprite, palette: &[Rgba]) -> Result<(), String> {
    let mut body = Vec::new();
    let put = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
    put(&mut body, sprite.w as u32);
    put(&mut body, sprite.h as u32);
    put(&mut body, sprite.layers.len() as u32);
    for l in &sprite.layers {
        body.push(l.visible as u8);
        body.push(l.opacity);
        put(&mut body, l.name.len() as u32);
        body.extend_from_slice(l.name.as_bytes());
    }
    put(&mut body, sprite.frames.len() as u32);
    for f in &sprite.frames {
        put(&mut body, f.duration);
        for cel in &f.cels {
            for p in &cel.px {
                body.extend_from_slice(p);
            }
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

    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    let mut z = flate2::write::ZlibEncoder::new(out, flate2::Compression::default());
    z.write_all(&body).map_err(|e| e.to_string())?;
    let out = z.finish().map_err(|e| e.to_string())?;
    std::fs::write(path, out).map_err(|e| e.to_string())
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
        layers.push(Layer { name, visible, opacity });
    }
    let nf = r.u32()? as usize;
    if nf == 0 || nf > 100_000 {
        return Err("Invalid frame count".into());
    }
    let (w, h) = (w as usize, h as usize);
    let mut frames = Vec::with_capacity(nf.min(1024));
    for _ in 0..nf {
        let duration = r.u32()?.clamp(1, 60_000);
        let mut cels = Vec::with_capacity(nl);
        for _ in 0..nl {
            let data = r.bytes(w * h * 4)?;
            let px = data.as_chunks::<4>().0.to_vec();
            cels.push(Image { w, h, px });
        }
        frames.push(Frame { duration, cels });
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
    Ok((Sprite { w, h, layers, frames, background, guides }, palette))
}

pub fn load_png(path: &Path) -> Result<Image, String> {
    let img = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = img.dimensions();
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(format!("Image is too large ({w} × {h})"));
    }
    let px = img.pixels().map(|p| p.0).collect();
    Ok(Image { w: w as usize, h: h as usize, px })
}

fn to_rgba_image(img: &Image) -> image::RgbaImage {
    let raw: Vec<u8> = img.px.iter().flatten().copied().collect();
    image::RgbaImage::from_raw(img.w as u32, img.h as u32, raw).expect("buffer size matches")
}

pub fn save_png(path: &Path, img: &Image) -> Result<(), String> {
    to_rgba_image(img).save_with_format(path, image::ImageFormat::Png).map_err(|e| e.to_string())
}

/// All frames side by side, left to right.
pub fn sprite_sheet(sprite: &Sprite) -> Image {
    let n = sprite.frames.len();
    let mut sheet = Image::new(sprite.w * n, sprite.h);
    for f in 0..n {
        sheet.stamp(&sprite.exported(f), (f * sprite.w) as i32, 0);
    }
    sheet
}

pub fn save_gif(path: &Path, sprite: &Sprite, scale: usize) -> Result<(), String> {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame as GifFrame};
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = GifEncoder::new_with_speed(file, 10);
    enc.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
    for f in 0..sprite.frames.len() {
        let mut img = sprite.exported(f);
        if scale > 1 {
            img = upscale(&img, scale);
        }
        let delay = Delay::from_numer_denom_ms(sprite.frames[f].duration, 1);
        enc.encode_frame(GifFrame::from_parts(to_rgba_image(&img), 0, 0, delay)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn upscale(img: &Image, s: usize) -> Image {
    let mut o = Image::new(img.w * s, img.h * s);
    for y in 0..o.h {
        for x in 0..o.w {
            o.px[y * o.w + x] = img.px[(y / s) * img.w + x / s];
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_round_trip() {
        let mut s = Sprite::new(3, 2);
        s.background = Some([5, 6, 7, 255]);
        s.guides = vec![Guide::Horizontal(-2), Guide::Vertical(3)];
        s.cel_mut(0, 0).set(1, 1, [10, 20, 30, 255]);
        s.insert_layer(1, Layer { name: "Ink ✓".into(), visible: false, opacity: 77 }, None);
        s.frames.push(Frame { duration: 250, cels: vec![Image::new(3, 2), Image::new(3, 2)] });
        let pal = vec![[1, 2, 3, 255]];
        let path = std::env::temp_dir().join(format!("sprixel-test-{}.sprixel", std::process::id()));
        save_project(&path, &s, &pal).unwrap();
        let (loaded, p) = load_project(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(loaded, s);
        assert_eq!(p, Some(pal));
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
}
