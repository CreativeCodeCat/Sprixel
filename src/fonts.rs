//! Fonts for the text tool. Finds the TrueType and OpenType fonts installed on this machine, and the BDF
//! bitmap fonts, plus the fonts imported into Sprixel's own font folder, and loads them when they are first
//! used: outline fonts with `fontdue`, bitmap fonts with the BDF reader below. Sprixel bundles no font.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Most font files listed in the Font menu.
const MAX_FONTS: usize = 80;
/// Deepest folder level searched below each font folder.
const MAX_DEPTH: usize = 6;
/// Most files looked at while searching, so a huge folder cannot stall the start-up.
const MAX_SEEN: usize = 5000;
/// Largest BDF file read, and the limits on what it may hold, so a broken file cannot use up memory.
const MAX_BDF_BYTES: u64 = 8 << 20;
const MAX_GLYPHS: usize = 65536;
const MAX_GLYPH_SIDE: i32 = 256;

/// The installed outline fonts, and the ones already loaded.
#[derive(Default)]
pub struct Library {
    /// Font files found, sorted by name.
    pub files: Vec<PathBuf>,
    loaded: HashMap<PathBuf, Rc<fontdue::Font>>,
    bitmaps: HashMap<PathBuf, Rc<BitmapFont>>,
}

impl Library {
    /// Looks for font files in the usual system and per-user folders.
    pub fn discover() -> Library {
        let mut roots = vec![PathBuf::from("/usr/share/fonts"), PathBuf::from("/usr/local/share/fonts")];
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            roots.push(home.join(".local/share/fonts"));
            roots.push(home.join(".fonts"));
        }
        if let Some(dir) = imported_dir() {
            roots.push(dir);
        }
        let mut files = Vec::new();
        for root in &roots {
            walk(root, 0, &mut files);
        }
        files.sort();
        files.dedup();
        files.truncate(MAX_FONTS);
        files.sort_by_key(|p| label(p).to_lowercase());
        Library { files, ..Library::default() }
    }

    /// The font in the file at `path`, loaded on first use. None if the file cannot be read as a font.
    pub fn get(&mut self, path: &Path) -> Option<Rc<fontdue::Font>> {
        if let Some(font) = self.loaded.get(path) {
            return Some(font.clone());
        }
        let bytes = std::fs::read(path).ok()?;
        let font = Rc::new(fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()?);
        self.loaded.insert(path.to_path_buf(), font.clone());
        Some(font)
    }

    /// The bitmap font in the BDF file at `path`, loaded on first use. None if it cannot be read as one.
    pub fn get_bitmap(&mut self, path: &Path) -> Option<Rc<BitmapFont>> {
        if let Some(font) = self.bitmaps.get(path) {
            return Some(font.clone());
        }
        let font = Rc::new(read_bdf(path).ok()?);
        self.bitmaps.insert(path.to_path_buf(), font.clone());
        Some(font)
    }

    /// Copies the font file at `src` into `dir` (Sprixel's font folder), adds it to the list and returns its new
    /// path. The file must be a font Sprixel can draw with. A font of the same name already there is kept if it
    /// is the same file, and refused otherwise, so nothing is overwritten.
    pub fn import(&mut self, src: &Path, dir: &Path) -> Result<PathBuf, String> {
        if !is_font_file(src) {
            return Err("Choose a TrueType (.ttf), OpenType (.otf) or BDF (.bdf) font".into());
        }
        let bytes = std::fs::read(src).map_err(|e| format!("Could not read the font: {e}"))?;
        if is_bitmap(src) {
            parse_bdf(&String::from_utf8_lossy(&bytes))?;
        } else if fontdue::Font::from_bytes(bytes.as_slice(), fontdue::FontSettings::default()).is_err() {
            return Err("The file is not a font Sprixel can read".into());
        }
        let name = src.file_name().ok_or("The font has no file name")?;
        let dest = dir.join(name);
        match std::fs::read(&dest) {
            Ok(existing) if existing == bytes => {}
            Ok(_) => return Err(format!("A different font called {} is already imported", label(src))),
            Err(_) => {
                std::fs::create_dir_all(dir).map_err(|e| format!("Could not make the font folder: {e}"))?;
                std::fs::write(&dest, &bytes).map_err(|e| format!("Could not copy the font: {e}"))?;
            }
        }
        if !self.files.contains(&dest) {
            self.files.push(dest.clone());
            self.files.sort_by_key(|p| label(p).to_lowercase());
        }
        Ok(dest)
    }
}

/// Sprixel's own font folder, where imported fonts are copied: `fonts` in the data folder.
pub fn imported_dir() -> Option<PathBuf> {
    crate::settings::data_dir().map(|d| d.join("fonts"))
}

/// One character of a bitmap font: its pixels, where they sit against the pen, and how far it moves the pen.
pub struct Glyph {
    /// Pixels the pen moves right after this character.
    pub advance: i32,
    pub w: i32,
    pub h: i32,
    /// Offset of the pixels' bottom-left corner from the pen on the baseline; up is positive.
    pub xoff: i32,
    pub yoff: i32,
    /// The pixels, row by row from the top, `w` to a row.
    pub bits: Vec<bool>,
}

/// A bitmap font read from a BDF file.
pub struct BitmapFont {
    /// Pixels from the top of a line down to the baseline, and from the baseline down to the bottom.
    pub ascent: i32,
    pub descent: i32,
    /// How far the pen moves for a character the font lacks.
    default_advance: i32,
    glyphs: HashMap<char, Glyph>,
}

impl BitmapFont {
    /// The glyph for `ch`, or the font's question mark when it has no such character.
    pub fn glyph(&self, ch: char) -> Option<&Glyph> {
        self.glyphs.get(&ch).or_else(|| self.glyphs.get(&'?'))
    }

    /// How far the pen moves for `ch`.
    pub fn advance(&self, ch: char) -> i32 {
        self.glyph(ch).map_or(self.default_advance, |g| g.advance)
    }
}

/// Whether `path` is a BDF bitmap font, by its extension.
pub fn is_bitmap(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("bdf"))
}

/// Reads the BDF bitmap font at `path`.
pub fn read_bdf(path: &Path) -> Result<BitmapFont, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BDF_BYTES {
        return Err("The font file is too large".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    parse_bdf(&String::from_utf8_lossy(&bytes))
}

/// Parses a font in the Glyph Bitmap Distribution Format (BDF): the font's bounding box and ascent and descent,
/// then each character's encoding, pen advance (DWIDTH), bounding box (BBX) and hex rows of pixels. Characters
/// with no Unicode encoding are skipped. Anything malformed is refused with a message.
pub fn parse_bdf(text: &str) -> Result<BitmapFont, String> {
    let bad = |what: &str| format!("The BDF font is broken: {what}");
    let nums = |rest: &str, n: usize, what: &str| -> Result<Vec<i32>, String> {
        let v: Vec<i32> =
            rest.split_whitespace().take(n).map(|t| t.parse().map_err(|_| bad(what))).collect::<Result<_, _>>()?;
        if v.len() == n {
            Ok(v)
        } else {
            Err(bad(what))
        }
    };
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if !lines.next().is_some_and(|l| l.starts_with("STARTFONT")) {
        return Err("The file is not a BDF font".into());
    }
    let (mut bbox, mut ascent, mut descent) = (None, None, None);
    let mut glyphs = HashMap::new();
    let mut ended = false;
    while let Some(line) = lines.next() {
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match key {
            "FONTBOUNDINGBOX" => bbox = Some(nums(rest, 4, "its bounding box")?),
            "FONT_ASCENT" => ascent = Some(nums(rest, 1, "its ascent")?[0]),
            "FONT_DESCENT" => descent = Some(nums(rest, 1, "its descent")?[0]),
            "STARTCHAR" => {
                let (mut code, mut advance, mut bbx) = (None, None, None);
                loop {
                    let line = lines.next().ok_or_else(|| bad("a character has no end"))?;
                    let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
                    match key {
                        "ENCODING" => code = Some(nums(rest, 1, "a character's encoding")?[0]),
                        "DWIDTH" => advance = Some(nums(rest, 1, "a character's width")?[0]),
                        "BBX" => bbx = Some(nums(rest, 4, "a character's box")?),
                        "BITMAP" => break,
                        "ENDCHAR" => return Err(bad("a character has no pixels")),
                        _ => {}
                    }
                }
                let b = bbx.ok_or_else(|| bad("a character has no box"))?;
                let (w, h) = (b[0], b[1]);
                if !(0..=MAX_GLYPH_SIDE).contains(&w) || !(0..=MAX_GLYPH_SIDE).contains(&h) {
                    return Err(bad("a character is too large"));
                }
                let mut bits = Vec::with_capacity((w * h) as usize);
                for _ in 0..h {
                    let row = lines.next().ok_or_else(|| bad("a character has too few rows"))?;
                    bits.extend(hex_row(row, w as usize).ok_or_else(|| bad("a row of pixels is not hex"))?);
                }
                if lines.next() != Some("ENDCHAR") {
                    return Err(bad("a character has too many rows"));
                }
                let ch = code.and_then(|c| u32::try_from(c).ok()).and_then(char::from_u32);
                if let Some(ch) = ch {
                    if glyphs.len() >= MAX_GLYPHS {
                        return Err(bad("it has too many characters"));
                    }
                    let advance = advance.unwrap_or(w);
                    glyphs.insert(ch, Glyph { advance, w, h, xoff: b[2], yoff: b[3], bits });
                }
            }
            "ENDFONT" => {
                ended = true;
                break;
            }
            _ => {}
        }
    }
    if !ended {
        return Err(bad("it has no end"));
    }
    let bbox = bbox.ok_or_else(|| bad("it has no bounding box"))?;
    let ascent = ascent.unwrap_or(bbox[1] + bbox[3]);
    let descent = descent.unwrap_or(-bbox[3]);
    if !(0..=MAX_GLYPH_SIDE).contains(&ascent) || !(0..=MAX_GLYPH_SIDE).contains(&descent) || glyphs.is_empty() {
        return Err(bad("its size or characters"));
    }
    Ok(BitmapFont { ascent, descent, default_advance: bbox[0].max(1), glyphs })
}

/// The first `w` pixels of a BDF row: hex digits, the leftmost pixel in the top bit of the first byte.
fn hex_row(row: &str, w: usize) -> Option<Vec<bool>> {
    let digits: Vec<u32> = row.chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
    if digits.len() * 4 < w {
        return None;
    }
    Some((0..w).map(|i| digits[i / 4] & (8 >> (i % 4)) != 0).collect())
}

/// Adds the font files under `dir` to `out`, looking at folders down to `MAX_DEPTH`.
fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH || out.len() >= MAX_SEEN {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, depth + 1, out);
        } else if is_font_file(&path) {
            out.push(path);
        }
    }
}

/// Whether `path` has a TrueType, OpenType or BDF extension.
fn is_font_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf" | "bdf"))
}

/// The name shown for a font file: its file name without the extension.
pub fn label(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("Font").to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn font_files_are_recognised_by_extension() {
        assert!(is_font_file(Path::new("/usr/share/fonts/Foo.TTF")));
        assert!(is_font_file(Path::new("bar.otf")));
        assert!(!is_font_file(Path::new("readme.txt")));
        assert!(!is_font_file(Path::new("noext")));
    }

    #[test]
    fn labels_drop_the_folder_and_extension() {
        assert_eq!(label(Path::new("/usr/share/fonts/truetype/DejaVuSans.ttf")), "DejaVuSans");
        assert_eq!(label(Path::new("/")), "Font");
    }

    /// A tiny BDF font with an A and a question mark, three pixels wide and five high.
    pub(crate) const TINY_BDF: &str = "STARTFONT 2.1
FONT -sprixel-test
SIZE 6 75 75
FONTBOUNDINGBOX 4 6 0 -1
STARTPROPERTIES 2
FONT_ASCENT 5
FONT_DESCENT 1
ENDPROPERTIES
CHARS 3
STARTCHAR A
ENCODING 65
DWIDTH 5 0
BBX 3 5 0 0
BITMAP
40
A0
E0
A0
A0
ENDCHAR
STARTCHAR question
ENCODING 63
DWIDTH 4 0
BBX 3 5 0 0
BITMAP
E0
20
40
00
40
ENDCHAR
STARTCHAR unencoded
ENCODING -1
DWIDTH 4 0
BBX 1 1 0 0
BITMAP
80
ENDCHAR
ENDFONT
";

    #[test]
    fn a_bdf_font_is_read_with_its_metrics_and_pixels() {
        let f = parse_bdf(TINY_BDF).unwrap();
        assert_eq!((f.ascent, f.descent), (5, 1));
        let a = f.glyph('A').unwrap();
        assert_eq!((a.advance, a.w, a.h, a.xoff, a.yoff), (5, 3, 5, 0, 0));
        assert_eq!(a.bits[..3], [false, true, false], "the top row is the A's point");
        assert_eq!(a.bits[6..9], [true, true, true], "the middle row is its bar");
        assert_eq!(f.advance('Z'), 4, "a missing character is drawn as the question mark");
        assert_eq!(f.glyphs.len(), 2, "a character with no encoding is skipped");
    }

    #[test]
    fn a_broken_bdf_font_is_refused_with_a_message() {
        assert!(parse_bdf("hello").is_err());
        assert!(parse_bdf(&TINY_BDF.replace("ENDFONT", "")).is_err(), "no end");
        assert!(parse_bdf(&TINY_BDF.replace("E0\n20", "XY\n20")).is_err(), "a row that is not hex");
        assert!(parse_bdf(&TINY_BDF.replace("BBX 3 5 0 0", "BBX 3 9000 0 0")).is_err(), "a huge character");
        assert!(parse_bdf(&TINY_BDF.replace("A0\nA0\nENDCHAR", "A0\nENDCHAR")).is_err(), "too few rows");
    }

    #[test]
    fn importing_a_font_copies_it_into_the_font_folder() {
        let tmp = std::env::temp_dir().join(format!("sprixel-font-import-{}", std::process::id()));
        let (src_dir, dest_dir) = (tmp.join("src"), tmp.join("fonts"));
        std::fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("Tiny.bdf");
        std::fs::write(&src, TINY_BDF).unwrap();
        let mut lib = Library::default();
        let dest = lib.import(&src, &dest_dir).unwrap();
        assert_eq!(dest, dest_dir.join("Tiny.bdf"));
        assert!(dest.exists() && lib.files.contains(&dest));
        assert!(lib.get_bitmap(&dest).is_some());
        assert_eq!(lib.import(&src, &dest_dir).unwrap(), dest, "the same font again is fine");
        std::fs::write(&src, TINY_BDF.replace("DWIDTH 5 0", "DWIDTH 6 0")).unwrap();
        assert!(lib.import(&src, &dest_dir).is_err(), "a different font of the same name is not overwritten");
        let not_font = src_dir.join("notes.ttf");
        std::fs::write(&not_font, "not a font").unwrap();
        assert!(lib.import(&not_font, &dest_dir).is_err());
        assert!(lib.import(&src_dir.join("readme.txt"), &dest_dir).is_err());
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn a_missing_file_is_not_a_font() {
        let mut lib = Library::default();
        assert!(lib.get(Path::new("/nonexistent/no-such-font.ttf")).is_none());
    }
}
