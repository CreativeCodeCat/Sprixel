//! Palettes: the default palette, colour conversion (hex, HSV), the colour
//! picker model, and palette files.
//!
//! Palette formats:
//! - `.gpl` (GIMP palette): `GIMP Palette` header, optional `Name:`/`Columns:`
//!   lines and `#` comments, then one `R G B [name]` line per colour.
//! - `.hex` (Lospec): one `RRGGBB` (or `RRGGBBAA`) per line, `#` optional.
//! - `.png` (import only): the image's distinct opaque colours, in reading order.

use crate::core::{Rgba, CLEAR};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// HSV with hue in degrees (0..360) and saturation/value in 0..=1.
pub fn rgb_to_hsv(c: Rgba) -> (f32, f32, f32) {
    let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

/// How Palette > Sort orders the colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SortBy {
    /// By hue around the colour wheel, then from dark to light. Greys come after the coloured entries.
    Hue,
    /// From dark to light, then by hue.
    Lightness,
}

/// Sorts `colours` by `by`. The sort is stable, so equal colours keep their order, and each colour
/// keeps its alpha.
pub fn sort_colours(colours: &mut [Rgba], by: SortBy) {
    let key = |c: &Rgba| {
        let (h, s, _) = rgb_to_hsv(*c);
        let (_, _, l) = rgb_to_hsl(*c);
        match by {
            // Greys have no hue, so they sort after the coloured entries, dark to light.
            SortBy::Hue if s < 0.01 => (1, 0.0, l),
            SortBy::Hue => (0, h, l),
            SortBy::Lightness => (0, l, h),
        }
    };
    colours.sort_by(|a, b| {
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1)).then(ka.2.total_cmp(&kb.2))
    });
}

/// A set of colours that go well with a base colour, found by turning its hue on the colour wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Harmony {
    /// The opposite hue.
    Complementary,
    /// The hues either side of the base, 30 degrees away.
    Analogous,
    /// Two hues, 120 degrees away on each side.
    Triadic,
}

/// `steps` colours from `a` to `b`, both ends included, each channel (alpha too) mixed evenly in RGBA.
/// A ramp of fewer than two steps is just `a`.
pub fn ramp(a: Rgba, b: Rgba, steps: usize) -> Vec<Rgba> {
    if steps < 2 {
        return vec![a].into_iter().take(steps).collect();
    }
    (0..steps)
        .map(|i| {
            let t = i as f32 / (steps - 1) as f32;
            let mut c = [0u8; 4];
            for (k, v) in c.iter_mut().enumerate() {
                *v = (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8;
            }
            c
        })
        .collect()
}

/// The colours of a harmony for `c`, keeping its saturation, value and alpha. The base colour itself
/// is not included.
/// For palette animation: the colour each recoloured swatch's pixels show on a frame with `recolours`.
pub fn recolour_map(palette: &[Rgba], recolours: &[(usize, Rgba)]) -> std::collections::HashMap<Rgba, Rgba> {
    let mut map = std::collections::HashMap::new();
    for &(i, c) in recolours {
        if let Some(&from) = palette.get(i) {
            if from != c {
                map.entry(from).or_insert(c);
            }
        }
    }
    map
}

/// For palette cycling at `t_ms`: the colour each cycled swatch's pixels show instead. Each step, every
/// colour moves on one swatch along its cycle, and the last wraps round to the first.
pub fn cycle_map(
    palette: &[Rgba],
    cycles: &[crate::doc::PaletteCycle],
    t_ms: f64,
) -> std::collections::HashMap<Rgba, Rgba> {
    let mut map = std::collections::HashMap::new();
    for c in cycles {
        if c.from >= c.to || c.to >= palette.len() || c.step_ms == 0 {
            continue;
        }
        let n = c.to - c.from + 1;
        let shift = (t_ms.max(0.0) / c.step_ms as f64) as usize % n;
        if shift == 0 {
            continue;
        }
        for k in 0..n {
            map.entry(palette[c.from + k]).or_insert(palette[c.from + (k + n - shift) % n]);
        }
    }
    map
}

pub fn harmony(c: Rgba, kind: Harmony) -> Vec<Rgba> {
    let (h, s, v) = rgb_to_hsv(c);
    let turns: &[f32] = match kind {
        Harmony::Complementary => &[180.0],
        Harmony::Analogous => &[-30.0, 30.0],
        Harmony::Triadic => &[120.0, 240.0],
    };
    turns.iter().map(|&d| hsv_to_rgb(h + d, s, v, c[3])).collect()
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32, a: u8) -> Rgba {
    let c = v * s;
    from_chroma(h, c, v - c, a)
}

/// The colour with hue `h` (degrees), chroma `c` and lightness offset `m`, where the largest
/// channel is `c + m` and the smallest is `m`.
fn from_chroma(h: f32, c: f32, m: f32, a: u8) -> Rgba {
    let h = h.rem_euclid(360.0);
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [to(r), to(g), to(b), a]
}

/// Hue in degrees, saturation and lightness 0..=1, from a colour.
pub fn rgb_to_hsl(c: Rgba) -> (f32, f32, f32) {
    let (h, _, v) = rgb_to_hsv(c);
    let min = c[0].min(c[1]).min(c[2]) as f32 / 255.0;
    let l = (v + min) / 2.0;
    let d = v - min;
    let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    (h, s, l)
}

/// The colour with hue `h` (degrees), saturation and lightness 0..=1.
pub fn hsl_to_rgb(h: f32, s: f32, l: f32, a: u8) -> Rgba {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    from_chroma(h, c, l - c / 2.0, a)
}

const MAX_COLORS: usize = 256;

pub fn load_palette(path: &Path) -> Result<Vec<Rgba>, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let colors = if ext == "png" {
        let img = crate::formats::load_image(path)?;
        let mut v: Vec<Rgba> = Vec::new();
        for p in img.pixels() {
            if p[3] > 0 && !v.contains(&p) {
                v.push(p);
                if v.len() > MAX_COLORS {
                    return Err(format!("The image has more than {MAX_COLORS} colours"));
                }
            }
        }
        v
    } else {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        if ext == "gpl" || text.starts_with("GIMP Palette") {
            parse_gpl(&text)?
        } else {
            parse_hex_list(&text)?
        }
    };
    if colors.is_empty() {
        return Err("No colours found".into());
    }
    Ok(colors.into_iter().take(MAX_COLORS).collect())
}

pub fn save_palette(path: &Path, colors: &[Rgba]) -> Result<(), String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let text = if ext == "hex" { format_hex_list(colors) } else { format_gpl(colors, "Sprixel") };
    crate::formats::write_atomically(path, text.as_bytes()).map_err(|e| e.to_string())
}

fn parse_gpl(text: &str) -> Result<Vec<Rgba>, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("GIMP Palette") {
        return Err("Missing \"GIMP Palette\" header".into());
    }
    let mut v = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.contains(':') && !line.starts_with(|c: char| c.is_ascii_digit())
        {
            continue;
        }
        let nums: Vec<u8> = line.split_whitespace().take(3).filter_map(|t| t.parse().ok()).collect();
        if let [r, g, b] = nums[..] {
            // The hex column after the colour keeps alpha (see `format_gpl`); the GIMP format has none of its own.
            let alpha = line
                .split('\t')
                .nth(1)
                .and_then(|t| parse_hex(t.trim()))
                .filter(|c| c[..3] == [r, g, b])
                .map_or(255, |c| c[3]);
            v.push([r, g, b, alpha]);
        }
    }
    Ok(v)
}

fn format_gpl(colors: &[Rgba], name: &str) -> String {
    let mut s = format!("GIMP Palette\nName: {name}\nColumns: 7\n#\n");
    for c in colors {
        s.push_str(&format!("{:3} {:3} {:3}\t{}\n", c[0], c[1], c[2], hex(*c)));
    }
    s
}

fn parse_hex_list(text: &str) -> Result<Vec<Rgba>, String> {
    let mut v = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        match parse_hex(line) {
            Some(c) => v.push(c),
            None => return Err(format!("Line {}: \"{line}\" is not a hex colour", n + 1)),
        }
    }
    Ok(v)
}

fn format_hex_list(colors: &[Rgba]) -> String {
    colors.iter().map(|c| hex(*c).trim_start_matches('#').to_lowercase() + "\n").collect()
}

pub const DEFAULT_PALETTE: [Rgba; 14] = [
    [0x2d, 0x1b, 0x69, 255],
    [0x5b, 0x3f, 0xa8, 255],
    [0x9b, 0x6b, 0xdf, 255],
    [0x3a, 0x4f, 0xd8, 255],
    [0x4f, 0xb3, 0xf0, 255],
    [0xf2, 0xc1, 0x4e, 255],
    [0xec, 0x6b, 0x3c, 255],
    [0x4a, 0x2a, 0x20, 255],
    [0xf4, 0xc9, 0xa8, 255],
    [0xe8, 0x6a, 0x92, 255],
    [0x4c, 0xaf, 0x50, 255],
    [0x1f, 0x51, 0x30, 255],
    [0x6b, 0x72, 0x80, 255],
    [0xe5, 0xe7, 0xeb, 255],
];

/// A named palette, read from a palette file in one of the presets folders.
#[derive(Clone, Debug, PartialEq)]
pub struct PalettePreset {
    pub name: String,
    pub colours: Vec<Rgba>,
    /// The file it was read from, or None for a built-in palette.
    pub path: Option<PathBuf>,
}

/// The folders palette presets are read from, in order. The user's own folder comes first,
/// so its files win when two share a name; then the system install, then the `data/palettes`
/// folder of a build from source.
pub fn preset_folders() -> Vec<PathBuf> {
    preset_folders_beside(std::env::current_exe().ok().as_deref())
}

/// The folders for `exe`, the running program: a Windows folder keeps `palettes` beside the program,
/// an AppImage keeps them in `usr/share` next to `usr/bin`, and a build from source runs from
/// `target/release`, so its repository is the fourth ancestor.
fn preset_folders_beside(exe: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = crate::settings::data_dir() {
        dirs.push(d.join("palettes"));
    }
    dirs.push(PathBuf::from("/usr/local/share/sprixel/palettes"));
    dirs.push(PathBuf::from("/usr/share/sprixel/palettes"));
    if let Some(bin) = exe.and_then(Path::parent) {
        dirs.push(bin.join("palettes"));
        dirs.push(bin.join("../share/sprixel/palettes"));
    }
    if let Some(repo) = exe.and_then(|e| e.ancestors().nth(3)) {
        dirs.push(repo.join("data/palettes"));
    }
    dirs
}

/// The presets in every palette file in the presets folders.
pub fn load_presets() -> Vec<PalettePreset> {
    let mut presets = load_presets_from(&preset_folders());
    if presets.is_empty() {
        presets = embedded_presets();
    }
    sort_by_name(&mut presets);
    presets
}

/// The trimmed name, if it is usable for a palette file and no other palette has it.
fn check_preset_name<'a>(name: &'a str, existing: &[PalettePreset]) -> Result<&'a str, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the palette a name".into());
    }
    if name.chars().count() > 40 {
        return Err("Palette names are at most 40 characters".into());
    }
    if !name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')) {
        return Err("Palette names can use letters, numbers, spaces, dashes and underscores".into());
    }
    if existing.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
        return Err(format!("A palette called \"{name}\" already exists"));
    }
    Ok(name)
}

/// The folder where palettes the user saved are kept.
pub fn user_palette_dir() -> Option<PathBuf> {
    crate::settings::data_dir().map(|d| d.join("palettes"))
}

/// Whether `p` is a file in the palette folder `dir`: only those can be renamed or deleted.
pub fn is_in_dir(p: &PalettePreset, dir: &Path) -> bool {
    p.path.as_ref().is_some_and(|f| f.starts_with(dir))
}

/// Renames a palette the user saved in `dir`, to `new_name`, writing it under the new name. `others` are
/// the other palettes, whose names it must not take. Returns the new file.
pub fn rename_preset_in(
    dir: &Path,
    p: &PalettePreset,
    new_name: &str,
    others: &[PalettePreset],
) -> Result<PathBuf, String> {
    if !is_in_dir(p, dir) {
        return Err("Only palettes you saved can be renamed".into());
    }
    let name = check_preset_name(new_name, others)?;
    let old = p.path.clone().ok_or("The palette has no file")?;
    let new = dir.join(format!("{name}.gpl"));
    if new != old && new.exists() {
        return Err(format!("A file named \"{name}.gpl\" already exists"));
    }
    crate::formats::write_atomically(&new, format_gpl(&p.colours, name).as_bytes()).map_err(|e| e.to_string())?;
    if new != old {
        std::fs::remove_file(&old).map_err(|e| e.to_string())?;
    }
    Ok(new)
}

/// Deletes the file of a palette the user saved in `dir`.
pub fn delete_preset_in(dir: &Path, p: &PalettePreset) -> Result<(), String> {
    if !is_in_dir(p, dir) {
        return Err("Only palettes you saved can be deleted".into());
    }
    let path = p.path.as_ref().ok_or("The palette has no file")?;
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

/// Saves `colours` as a new palette preset called `name`: a `.gpl` file in `dir`, named after it. Refuses
/// a name that is empty, too long or has characters other than letters, digits, spaces, dashes and
/// underscores, and a name that a preset already has, so no file is ever overwritten.
pub fn save_preset_in(dir: &Path, name: &str, colours: &[Rgba], existing: &[PalettePreset]) -> Result<PathBuf, String> {
    let name = check_preset_name(name, existing)?;
    let path = dir.join(format!("{name}.gpl"));
    if path.exists() {
        return Err(format!("A file named \"{name}.gpl\" already exists"));
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::formats::write_atomically(&path, format_gpl(colours, name).as_bytes()).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Orders palettes alphabetically by name, ignoring case, so the palette menu reads A to Z.
pub fn sort_by_name(presets: &mut [PalettePreset]) {
    presets.sort_by_key(|p| (p.name.to_lowercase(), p.name.clone()));
}

include!(concat!(env!("OUT_DIR"), "/embedded_palettes.rs"));

/// The palettes built into the program, used when no palette folder is found (a lone
/// executable). Named as the folder files are.
pub fn embedded_presets() -> Vec<PalettePreset> {
    EMBEDDED_PALETTES
        .iter()
        .filter_map(|(file, text)| {
            let colours = parse_gpl(text).ok()?;
            let stem = Path::new(file).file_stem().map(|s| s.to_string_lossy().into_owned());
            let name = gpl_name(text).or(stem).unwrap_or_else(|| "Palette".to_string());
            Some(PalettePreset { name, colours, path: None })
        })
        .collect()
}

/// Reads every palette file (`.gpl` or `.hex`) in `dirs`, in order, by file name within each
/// folder. Files that do not read as a palette are reported and skipped, and a name already
/// taken is skipped too.
pub fn load_presets_from(dirs: &[PathBuf]) -> Vec<PalettePreset> {
    let mut presets: Vec<PalettePreset> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut paths: Vec<PathBuf> =
            entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| is_preset_file(p)).collect();
        paths.sort();
        for path in paths {
            match read_preset(&path) {
                Ok(p) => {
                    if !presets.iter().any(|q| q.name == p.name) {
                        presets.push(p);
                    }
                }
                Err(e) => eprintln!("sprixel: palette {}: {e}", path.display()),
            }
        }
    }
    presets
}

fn is_preset_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gpl") || e.eq_ignore_ascii_case("hex"))
}

/// Reads one palette file as a preset. A `.gpl` file is named by its `Name:` line, and any
/// file by its file name when it has no name.
pub fn read_preset(path: &Path) -> Result<PalettePreset, String> {
    let colours = load_palette(path)?;
    let from_text = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gpl")) {
        std::fs::read_to_string(path).ok().and_then(|t| gpl_name(&t))
    } else {
        None
    };
    let from_file = path.file_stem().map(|s| s.to_string_lossy().into_owned());
    let name = from_text.or(from_file).unwrap_or_else(|| "Palette".to_string());
    Ok(PalettePreset { name, colours, path: Some(path.to_path_buf()) })
}

/// The `Name:` line of a GIMP palette, if it has one.
fn gpl_name(text: &str) -> Option<String> {
    text.lines().find_map(|l| l.trim().strip_prefix("Name:")).map(|n| n.trim().to_string()).filter(|n| !n.is_empty())
}

pub fn hex(c: Rgba) -> String {
    if c[3] == 255 {
        format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", c[0], c[1], c[2], c[3])
    }
}

pub fn parse_hex(s: &str) -> Option<Rgba> {
    let s = s.trim().trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(s.get(i..i + 2)?, 16).ok();
    match s.len() {
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        _ => None,
    }
}

/// Which two axes the picker's square shows: saturation and value, or saturation and lightness.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Model {
    #[default]
    Hsv,
    Hsl,
    /// A disc: the angle is the hue and the distance from the centre is the saturation. The
    /// value is the picker's own, so the disc shows the colours at that brightness.
    Wheel,
}

/// Colour picker state: hue in degrees, saturation/value 0..=1.
#[derive(Clone, Copy, Debug)]
pub struct Picker {
    pub h: f32,
    pub s: f32,
    pub v: f32,
    pub a: u8,
    pub original: Rgba,
    /// Control being dragged: 0 none, 1 the square, 2 hue, 3 alpha.
    pub drag: u8,
    /// The square's axes. The state above is always HSV; this only changes what the square shows.
    pub model: Model,
}

impl Picker {
    pub fn new(c: Rgba) -> Self {
        let (h, s, v) = rgb_to_hsv(c);
        Self { h, s, v, a: c[3], original: c, drag: 0, model: Model::Hsv }
    }

    /// The square's position as (across, up) in 0..=1: saturation and then value, or saturation
    /// and lightness, depending on the model.
    pub fn square_axes(&self) -> (f32, f32) {
        match self.model {
            Model::Hsv => (self.s, self.v),
            Model::Hsl => {
                let (_, s, l) = rgb_to_hsl(self.rgba());
                (s, l)
            }
            Model::Wheel => {
                let a = self.h.to_radians();
                ((1.0 + self.s * a.cos()) / 2.0, (1.0 + self.s * a.sin()) / 2.0)
            }
        }
    }

    /// Moves the square's marker to (across, up), each 0..=1, keeping the hue.
    pub fn set_square(&mut self, across: f32, up: f32) {
        match self.model {
            Model::Hsv => {
                self.s = across;
                self.v = up;
            }
            Model::Hsl => self.set(hsl_to_rgb(self.h, across, up, self.a)),
            Model::Wheel => {
                let (dx, dy) = (2.0 * across - 1.0, 2.0 * up - 1.0);
                let r = (dx * dx + dy * dy).sqrt();
                // The centre is grey and has no hue, so the hue is kept there.
                if r > 0.0 {
                    self.h = dy.atan2(dx).to_degrees().rem_euclid(360.0);
                }
                self.s = r.min(1.0);
            }
        }
    }

    pub fn rgba(&self) -> Rgba {
        hsv_to_rgb(self.h, self.s, self.v, self.a)
    }

    /// Sets one channel (0 red, 1 green, 2 blue) to `v`, keeping the others.
    pub fn set_channel(&mut self, k: usize, v: u8) {
        let mut c = self.rgba();
        c[k] = v;
        self.set(c);
    }

    /// Sets one of the seven sliders from a position `t` in 0..=1 along its bar: red, green and blue as
    /// 0–255, hue as 0–359.9 degrees, saturation and value as 0–1, and alpha as 0–255.
    pub fn set_slider(&mut self, k: usize, t: f32) {
        match k {
            0..=2 => self.set_channel(k, (t * 255.0).round() as u8),
            3 => self.h = t * 359.9,
            4 => self.s = t,
            5 => self.v = t,
            _ => self.a = (t * 255.0).round() as u8,
        }
    }

    /// Follows a colour typed into the hex field, keeping the hue for greys.
    pub fn set(&mut self, c: Rgba) {
        if c == self.rgba() {
            return;
        }
        let (h, s, v) = rgb_to_hsv(c);
        if s > 0.0 && v > 0.0 {
            self.h = h;
        }
        self.s = s;
        self.v = v;
        self.a = c[3];
    }
}

/// How many recently painted-with colours are remembered.
pub const RECENT_MAX: usize = 16;

/// Records `c` as the most recent colour: it moves to the front, with no duplicates, and the
/// oldest colours drop off past `RECENT_MAX`.
pub fn remember(recent: &mut Vec<Rgba>, c: Rgba) {
    remember_within(recent, c, RECENT_MAX);
}

/// How many primary colours the colour history keeps.
pub const HISTORY_MAX: usize = 24;

/// Like `remember`, keeping at most `max` colours.
pub fn remember_within(list: &mut Vec<Rgba>, c: Rgba, max: usize) {
    list.retain(|&q| q != c);
    list.insert(0, c);
    list.truncate(max);
}

/// Reduces `colours`, each with how many pixels use it, to at most `n` colours by median cut. The colours
/// are split into boxes, each across the channel where it varies most, until there are `n` boxes. A box
/// gives the average of its colours, weighted by use. Each colour is opaque in the result.
pub fn median_cut(colours: &[(Rgba, usize)], n: usize) -> Vec<Rgba> {
    let mut boxes: Vec<Vec<(Rgba, usize)>> = vec![colours.to_vec()];
    while boxes.len() < n {
        // The box, and the channel within it, with the widest spread of values.
        let widest = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .map(|(i, b)| {
                let spread = |ch: usize| {
                    let lo = b.iter().map(|(c, _)| c[ch]).min().unwrap_or(0);
                    let hi = b.iter().map(|(c, _)| c[ch]).max().unwrap_or(0);
                    (hi - lo, ch)
                };
                let (range, ch) = (0..3).map(spread).max().unwrap_or((0, 0));
                (range, i, ch)
            })
            .max();
        let Some((_, bi, ch)) = widest else { break };
        let mut b = boxes.swap_remove(bi);
        b.sort_by_key(|(c, _)| c[ch]);
        let total: usize = b.iter().map(|(_, w)| w).sum();
        // Cut where half the uses lie below, keeping at least one colour on each side.
        let mut acc = 0;
        let mut cut = 1;
        for (i, (_, w)) in b.iter().enumerate() {
            acc += w;
            if acc * 2 >= total {
                cut = (i + 1).clamp(1, b.len() - 1);
                break;
            }
        }
        let high = b.split_off(cut);
        boxes.push(b);
        boxes.push(high);
    }
    let mut out: Vec<Rgba> = Vec::new();
    for b in &boxes {
        let total = b.iter().map(|(_, w)| w).sum::<usize>().max(1);
        let mut sum = [0usize; 3];
        for (c, w) in b {
            for k in 0..3 {
                sum[k] += c[k] as usize * w;
            }
        }
        let avg = [(sum[0] / total) as u8, (sum[1] / total) as u8, (sum[2] / total) as u8, 255];
        if !out.contains(&avg) {
            out.push(avg);
        }
    }
    out
}

/// The index of the palette colour nearest to `c`, by RGB distance. An exact match wins.
/// `palette` must not be empty.
pub fn nearest_index(c: Rgba, palette: &[Rgba]) -> usize {
    let dist = |q: &Rgba| (0..3).map(|i| (q[i] as i32 - c[i] as i32).pow(2)).sum::<i32>();
    palette.iter().enumerate().min_by_key(|(_, q)| dist(q)).map(|(i, _)| i).unwrap_or(0)
}

/// Snaps `px` to `palette` for an indexed sprite: semi-transparent pixels become clear, and every
/// other pixel becomes the nearest opaque palette colour. Does nothing with an empty palette.
pub fn snap_to_palette(px: &mut [Rgba], palette: &[Rgba]) {
    if palette.is_empty() {
        return;
    }
    let mut seen: HashMap<Rgba, Rgba> = HashMap::new();
    for p in px.iter_mut() {
        *p = *seen.entry(*p).or_insert_with(|| {
            if p[3] < 128 {
                CLEAR
            } else {
                let q = palette[nearest_index(*p, palette)];
                [q[0], q[1], q[2], 255]
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::CLEAR;

    #[test]
    fn median_cut_keeps_the_clusters_apart() {
        let list = [([0, 0, 0, 255], 5), ([10, 10, 10, 255], 5), ([240, 240, 240, 255], 5), ([250, 250, 250, 255], 5)];
        let out = median_cut(&list, 2);
        assert_eq!(out.len(), 2);
        assert!(out.iter().any(|c| c[0] < 20), "{out:?}");
        assert!(out.iter().any(|c| c[0] > 230), "{out:?}");
        // With room for every colour, each comes back unchanged.
        assert_eq!(median_cut(&list, 4).len(), 4);
    }

    #[test]
    fn hsl_known_colours() {
        assert_eq!(rgb_to_hsl([255, 0, 0, 255]), (0.0, 1.0, 0.5));
        assert_eq!(hsl_to_rgb(120.0, 1.0, 0.5, 255), [0, 255, 0, 255]);
        assert_eq!(hsl_to_rgb(0.0, 0.0, 1.0, 255), [255, 255, 255, 255]);
        assert_eq!(hsl_to_rgb(0.0, 0.0, 0.0, 255), [0, 0, 0, 255]);
        let (_, s, l) = rgb_to_hsl([128, 128, 128, 255]);
        assert_eq!(s, 0.0);
        assert!((l - 128.0 / 255.0).abs() < 0.01, "{l}");
    }

    #[test]
    fn hsl_round_trips_within_a_unit() {
        for c in [[200, 80, 40, 255], [10, 200, 90, 255], [255, 255, 0, 255], [1, 2, 3, 255]] {
            let (h, s, l) = rgb_to_hsl(c);
            let back = hsl_to_rgb(h, s, l, 255);
            for k in 0..3 {
                assert!((back[k] as i32 - c[k] as i32).abs() <= 1, "{c:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn hsl_square_keeps_the_hue_and_moves_the_marker() {
        let mut pk = Picker::new([200, 80, 40, 255]);
        pk.model = Model::Hsl;
        pk.set_square(0.3, 0.6);
        let (a, u) = pk.square_axes();
        assert!((a - 0.3).abs() < 0.01 && (u - 0.6).abs() < 0.01, "{a} {u}");
        assert_eq!(pk.rgba(), hsl_to_rgb(pk.h, 0.3, 0.6, 255));
        // Greys have no hue, so the hue is kept when the square goes grey.
        let h = pk.h;
        pk.set_square(0.0, 0.5);
        assert_eq!(pk.h, h);
    }

    #[test]
    fn wheel_marker_sits_at_the_hue_and_saturation() {
        let mut pk = Picker::new([255, 0, 0, 255]);
        pk.model = Model::Wheel;
        let (a, u) = pk.square_axes();
        assert!((a - 1.0).abs() < 0.01 && (u - 0.5).abs() < 0.01, "{a} {u}");
        // Hue 120° at half saturation.
        pk.set_square(0.375, 0.5 + 0.25 * 0.866);
        assert!((pk.h - 120.0).abs() < 1.0, "{}", pk.h);
        assert!((pk.s - 0.5).abs() < 0.01, "{}", pk.s);
    }

    #[test]
    fn wheel_clamps_saturation_at_the_rim_and_keeps_hue_at_the_centre() {
        let mut pk = Picker::new([200, 80, 40, 255]);
        pk.model = Model::Wheel;
        pk.set_square(1.0, 1.0);
        assert_eq!(pk.s, 1.0);
        assert!((pk.h - 45.0).abs() < 0.5, "{}", pk.h);
        let h = pk.h;
        pk.set_square(0.5, 0.5);
        assert_eq!(pk.s, 0.0);
        assert_eq!(pk.h, h);
    }

    #[test]
    fn every_slider_sets_its_own_value() {
        let mut pk = Picker::new([255, 0, 0, 255]);
        pk.set_slider(4, 0.0); // saturation to zero: white
        assert_eq!(pk.rgba(), [255, 255, 255, 255]);
        pk.set_slider(5, 0.0); // value to zero: black
        assert_eq!(pk.rgba(), [0, 0, 0, 255]);
        pk.set_slider(5, 1.0);
        pk.set_slider(4, 1.0);
        pk.set_slider(3, 1.0 / 3.0); // hue a third of the way round: green
        assert_eq!(pk.rgba(), [0, 255, 0, 255]);
        pk.set_slider(6, 0.5);
        assert_eq!(pk.a, 128);
        pk.set_slider(0, 0.0);
        assert_eq!(pk.rgba()[0], 0);
    }

    #[test]
    fn set_channel_changes_one_channel() {
        let mut pk = Picker::new([200, 80, 40, 255]);
        pk.set_channel(0, 10);
        assert_eq!(pk.rgba(), [10, 80, 40, 255]);
        pk.set_channel(2, 255);
        assert_eq!(pk.rgba(), [10, 80, 255, 255]);
        assert_eq!(pk.a, 255);
    }

    #[test]
    fn hsv_square_is_saturation_and_value() {
        let mut pk = Picker::new([200, 80, 40, 255]);
        pk.set_square(0.25, 0.75);
        assert_eq!(pk.square_axes(), (0.25, 0.75));
    }

    #[test]
    fn history_is_capped_separately() {
        let mut h = Vec::new();
        for i in 0..(HISTORY_MAX as u8 + 3) {
            remember_within(&mut h, [i, 0, 0, 255], HISTORY_MAX);
        }
        assert_eq!(h.len(), HISTORY_MAX);
        assert_eq!(h[0][0], HISTORY_MAX as u8 + 2);
    }

    #[test]
    fn remember_moves_to_front_without_duplicates() {
        let mut r = Vec::new();
        remember(&mut r, [1, 0, 0, 255]);
        remember(&mut r, [2, 0, 0, 255]);
        remember(&mut r, [1, 0, 0, 255]);
        assert_eq!(r, vec![[1, 0, 0, 255], [2, 0, 0, 255]]);
    }

    #[test]
    fn remember_keeps_only_the_latest() {
        let mut r = Vec::new();
        for i in 0..(RECENT_MAX as u8 + 5) {
            remember(&mut r, [i, 0, 0, 255]);
        }
        assert_eq!(r.len(), RECENT_MAX);
        assert_eq!(r[0], [RECENT_MAX as u8 + 4, 0, 0, 255]);
        assert_eq!(r[RECENT_MAX - 1], [5, 0, 0, 255]);
    }

    #[test]
    fn hex_round_trip() {
        for c in [[1, 2, 3, 255], [255, 0, 128, 64]] {
            assert_eq!(parse_hex(&hex(c)), Some(c));
        }
        assert_eq!(parse_hex("#12345"), None);
    }

    #[test]
    fn complementary_is_the_opposite_hue() {
        let c = [255, 0, 0, 255];
        assert_eq!(harmony(c, Harmony::Complementary), vec![[0, 255, 255, 255]]);
    }

    #[test]
    fn analogous_and_triadic_keep_saturation_value_and_alpha() {
        let base = [200, 40, 40, 128];
        let a = harmony(base, Harmony::Analogous);
        assert_eq!(a.len(), 2);
        assert!(a.iter().all(|c| c[3] == 128));
        let t = harmony(base, Harmony::Triadic);
        assert_eq!(t.len(), 2);
        assert_ne!(t[0], t[1]);
    }

    #[test]
    fn a_harmony_command_adds_its_colours_once() {
        use crate::app::{App, Cmd};
        let mut app = App::new();
        app.primary = [255, 0, 0, 255];
        let before = app.palette.len();
        app.run(Cmd::PaletteHarmony(Harmony::Triadic));
        assert_eq!(app.palette.len(), before + 2);
        for c in harmony([255, 0, 0, 255], Harmony::Triadic) {
            assert!(app.palette.contains(&c), "{c:?} was not added");
        }
        app.run(Cmd::PaletteHarmony(Harmony::Triadic));
        assert_eq!(app.palette.len(), before + 2, "running it again adds nothing new");
    }

    #[test]
    fn a_grey_base_gives_greys() {
        let g = harmony([90, 90, 90, 255], Harmony::Triadic);
        assert!(g.iter().all(|c| c[0] == c[1] && c[1] == c[2]));
    }

    #[test]
    fn hsv_round_trip() {
        for c in [[255, 0, 0, 255], [12, 200, 99, 255], [0, 0, 0, 255], [255, 255, 255, 128], [91, 63, 168, 255]] {
            let (h, s, v) = rgb_to_hsv(c);
            assert_eq!(hsv_to_rgb(h, s, v, c[3]), c);
        }
    }

    #[test]
    fn gpl_palettes_keep_each_swatch_alpha() {
        let colours = vec![[10, 20, 30, 255], [200, 100, 50, 128], [0, 0, 0, 0]];
        let path = std::env::temp_dir().join(format!("sprixel-alpha-{}.gpl", std::process::id()));
        save_palette(&path, &colours).unwrap();
        let back = load_palette(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back, colours);
    }

    #[test]
    fn palettes_sort_alphabetically_ignoring_case() {
        let preset = |name: &str| PalettePreset { name: name.to_string(), colours: vec![[0, 0, 0, 255]], path: None };
        let mut presets = vec![preset("pico-8"), preset("Arctic"), preset("candy"), preset("Blue")];
        sort_by_name(&mut presets);
        let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Arctic", "Blue", "candy", "pico-8"]);
    }

    #[test]
    fn presets_are_named_and_not_empty() {
        let dir = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data/palettes"));
        let presets = load_presets_from(&[dir]);
        let mut names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), presets.len(), "preset names are unique");
        for p in &presets {
            assert!((2..=MAX_COLORS).contains(&p.colours.len()), "{} has a sensible size", p.name);
            assert!(p.colours.iter().all(|c| c[3] == 255), "{} is opaque", p.name);
        }
    }

    #[test]
    fn palette_files_round_trip() {
        let colors = vec![[1, 2, 3, 255], [250, 128, 0, 255]];
        let dir = std::env::temp_dir();
        for ext in ["gpl", "hex"] {
            let p = dir.join(format!("sprixel-pal-{}.{ext}", std::process::id()));
            save_palette(&p, &colors).unwrap();
            assert_eq!(load_palette(&p).unwrap(), colors);
            std::fs::remove_file(p).ok();
        }
    }

    #[test]
    fn gpl_skips_metadata() {
        let text = "GIMP Palette\nName: Test\nColumns: 4\n# comment\n255   0   0\tRed\n  0 255   0\n";
        assert_eq!(parse_gpl(text).unwrap(), vec![[255, 0, 0, 255], [0, 255, 0, 255]]);
    }

    #[test]
    fn snapping_picks_the_nearest_palette_colour() {
        let pal = [[0, 0, 0, 255], [255, 255, 255, 255], [255, 0, 0, 255]];
        let mut px = vec![[250, 10, 10, 255], [120, 120, 120, 255], [9, 9, 9, 0], [200, 200, 200, 100]];
        snap_to_palette(&mut px, &pal);
        // Semi-transparent pixels (alpha under 128) become clear, and the rest become opaque palette colours.
        assert_eq!(px, vec![[255, 0, 0, 255], [0, 0, 0, 255], CLEAR, CLEAR]);
    }

    #[test]
    fn an_exact_palette_colour_stays_itself() {
        let pal = [[10, 20, 30, 255], [11, 20, 30, 255]];
        assert_eq!(nearest_index([11, 20, 30, 255], &pal), 1);
        assert_eq!(nearest_index([10, 20, 30, 255], &pal), 0);
    }

    #[test]
    fn an_empty_palette_leaves_pixels_alone() {
        let mut px = vec![[1, 2, 3, 200]];
        snap_to_palette(&mut px, &[]);
        assert_eq!(px, vec![[1, 2, 3, 200]]);
    }

    #[test]
    fn a_frame_recolour_maps_its_swatch_colour() {
        let pal = vec![[1, 0, 0, 255], [2, 0, 0, 255]];
        let m = recolour_map(&pal, &[(1, [9, 9, 9, 255]), (5, [7, 7, 7, 255]), (0, [1, 0, 0, 255])]);
        assert_eq!(m.len(), 1, "a swatch past the end, or set to its own colour, maps nothing");
        assert_eq!(m[&[2, 0, 0, 255]], [9, 9, 9, 255]);
    }

    #[test]
    fn a_cycle_moves_each_colour_along_its_range_and_wraps() {
        let pal = vec![[1, 0, 0, 255], [2, 0, 0, 255], [3, 0, 0, 255], [9, 9, 9, 255]];
        let cyc = [crate::doc::PaletteCycle { from: 0, to: 2, step_ms: 100 }];
        assert!(cycle_map(&pal, &cyc, 50.0).is_empty(), "nothing moves before the first step");
        let m = cycle_map(&pal, &cyc, 150.0);
        assert_eq!(m[&[2, 0, 0, 255]], [1, 0, 0, 255], "the first colour has moved on to the second swatch");
        assert_eq!(m[&[1, 0, 0, 255]], [3, 0, 0, 255], "the last colour wraps round to the first swatch");
        assert!(!m.contains_key(&[9, 9, 9, 255]), "swatches outside the cycle stay as they are");
        assert!(cycle_map(&pal, &cyc, 300.0).is_empty(), "after a full turn the colours are back");
    }

    #[test]
    fn a_ramp_runs_from_one_colour_to_the_other_in_even_steps() {
        assert_eq!(
            ramp([0, 0, 0, 255], [255, 255, 255, 255], 3),
            vec![[0, 0, 0, 255], [128, 128, 128, 255], [255, 255, 255, 255]]
        );
        assert_eq!(ramp([0, 0, 0, 0], [0, 0, 0, 255], 2), vec![[0, 0, 0, 0], [0, 0, 0, 255]]);
        assert_eq!(ramp([9, 9, 9, 255], [1, 2, 3, 255], 1), vec![[9, 9, 9, 255]]);
        assert!(ramp([9, 9, 9, 255], [1, 2, 3, 255], 0).is_empty());
    }

    #[test]
    fn a_palette_saved_as_a_preset_is_read_back_and_never_overwritten() {
        let dir = std::env::temp_dir().join(format!("sprixel-preset-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let colours = vec![[1, 2, 3, 255], [250, 0, 128, 255]];
        let existing = vec![PalettePreset { name: "Taken".into(), colours: vec![[0, 0, 0, 255]], path: None }];
        assert!(save_preset_in(&dir, "  ", &colours, &existing).is_err());
        assert!(save_preset_in(&dir, &"x".repeat(41), &colours, &existing).is_err());
        assert!(save_preset_in(&dir, "a/b", &colours, &existing).is_err());
        assert!(save_preset_in(&dir, "taken", &colours, &existing).is_err());
        let path = save_preset_in(&dir, "My Palette", &colours, &existing).expect("the preset is saved");
        assert_eq!(path, dir.join("My Palette.gpl"));
        let back = load_presets_from(std::slice::from_ref(&dir));
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].name, "My Palette");
        assert_eq!(back[0].colours, colours);
        assert!(save_preset_in(&dir, "My Palette", &colours, &[]).is_err(), "an existing file is not overwritten");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_palette_can_be_renamed_and_deleted_but_no_other_palette_can() {
        let dir = std::env::temp_dir().join(format!("sprixel-rename-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let colours = vec![[1, 2, 3, 255], [4, 5, 6, 255]];
        save_preset_in(&dir, "Keep", &colours, &[]).expect("saved");
        save_preset_in(&dir, "Other", &colours, &[]).expect("saved");
        let found = load_presets_from(std::slice::from_ref(&dir));
        let keep = found.iter().find(|p| p.name == "Keep").expect("listed").clone();
        let others: Vec<PalettePreset> = found.iter().filter(|p| p.name != "Keep").cloned().collect();

        assert!(rename_preset_in(&dir, &keep, "Other", &others).is_err(), "a name in use is refused");
        assert!(rename_preset_in(&dir, &keep, "a/b", &others).is_err());
        let built_in = PalettePreset { name: "Built in".into(), colours: colours.clone(), path: None };
        assert!(rename_preset_in(&dir, &built_in, "Mine", &others).is_err(), "built-in palettes stay as they are");
        assert!(delete_preset_in(&dir, &built_in).is_err());

        let renamed = rename_preset_in(&dir, &keep, "Renamed", &others).expect("renamed");
        assert_eq!(renamed, dir.join("Renamed.gpl"));
        assert!(!dir.join("Keep.gpl").exists(), "the old file is removed");
        let after = load_presets_from(std::slice::from_ref(&dir));
        let r = after.iter().find(|p| p.name == "Renamed").expect("listed under the new name");
        assert_eq!(r.colours, colours);

        delete_preset_in(&dir, r).expect("deleted");
        assert!(!renamed.exists());
        assert_eq!(load_presets_from(std::slice::from_ref(&dir)).len(), 1, "only Other is left");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod preset_tests {
    use super::{load_presets_from, sort_colours, SortBy};
    use std::path::PathBuf;

    #[test]
    fn the_bundled_palettes_are_all_read() {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data/palettes"));
        let presets = load_presets_from(&[dir]);
        assert!(presets.len() >= 25, "the bundled folder holds at least the 25 built-in palettes");
        for p in &presets {
            assert!(!p.colours.is_empty(), "{} has no colours", p.name);
        }
        assert!(presets.iter().any(|p| p.name == "Greyscale"));
    }

    #[test]
    fn a_lone_program_still_has_the_bundled_palettes() {
        let embedded = crate::palette::embedded_presets();
        assert_eq!(embedded.len(), crate::palette::EMBEDDED_PALETTES.len());
        assert!(embedded.len() >= 25, "found {}", embedded.len());
        assert!(embedded.iter().all(|p| !p.colours.is_empty() && !p.name.is_empty()));
    }

    #[test]
    fn a_packaged_program_finds_its_palettes_beside_it() {
        let dirs = super::preset_folders_beside(Some(std::path::Path::new("/opt/app/bin/sprixel")));
        assert!(dirs.contains(&PathBuf::from("/opt/app/bin/palettes")), "a Windows folder");
        assert!(dirs.contains(&PathBuf::from("/opt/app/bin/../share/sprixel/palettes")), "an AppImage");
    }

    #[test]
    fn palette_files_are_read_by_name_and_bad_ones_skipped() {
        let root = std::env::temp_dir().join(format!("sprixel-presets-test-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("hexes.hex"), "ff0000\n00ff00\n").unwrap();
        std::fs::write(a.join("broken.gpl"), "not a palette").unwrap();
        std::fs::write(a.join("notes.txt"), "ignored").unwrap();
        std::fs::write(a.join("bee.gpl"), "GIMP Palette\nName: Bee\n#\n1 2 3\n4 5 6\n").unwrap();
        std::fs::write(b.join("again.gpl"), "GIMP Palette\nName: Bee\n#\n9 9 9\n").unwrap();
        let presets: Vec<(String, Vec<[u8; 4]>)> =
            load_presets_from(&[a, b]).into_iter().map(|p| (p.name, p.colours)).collect();
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(
            presets,
            vec![
                ("Bee".to_string(), vec![[1, 2, 3, 255], [4, 5, 6, 255]]),
                ("hexes".to_string(), vec![[255, 0, 0, 255], [0, 255, 0, 255]]),
            ],
            "the broken file and the ignored file are skipped, and the second Bee is dropped"
        );
    }

    #[test]
    fn sorting_by_hue_puts_greys_last() {
        let mut c = vec![[0, 0, 255, 255], [128, 128, 128, 255], [255, 0, 0, 255], [0, 255, 0, 255]];
        sort_colours(&mut c, SortBy::Hue);
        assert_eq!(c, vec![[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [128, 128, 128, 255]]);
    }

    #[test]
    fn sorting_by_lightness_goes_dark_to_light_and_keeps_alpha() {
        let mut c = vec![[255, 255, 255, 255], [10, 10, 10, 40], [120, 120, 120, 255]];
        sort_colours(&mut c, SortBy::Lightness);
        assert_eq!(c, vec![[10, 10, 10, 40], [120, 120, 120, 255], [255, 255, 255, 255]]);
    }
}
