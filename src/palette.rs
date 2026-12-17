//! Palettes: the default palette, colour conversion (hex, HSV), the colour
//! picker model, and palette files.
//!
//! Palette formats:
//! - `.gpl` (GIMP palette): `GIMP Palette` header, optional `Name:`/`Columns:`
//!   lines and `#` comments, then one `R G B [name]` line per colour.
//! - `.hex` (Lospec): one `RRGGBB` (or `RRGGBBAA`) per line, `#` optional.
//! - `.png` (import only): the image's distinct opaque colours, in reading order.

use crate::core::Rgba;
use std::path::Path;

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

pub fn hsv_to_rgb(h: f32, s: f32, v: f32, a: u8) -> Rgba {
    let h = h.rem_euclid(360.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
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

const MAX_COLORS: usize = 256;

pub fn load_palette(path: &Path) -> Result<Vec<Rgba>, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let colors = if ext == "png" {
        let img = crate::formats::load_png(path)?;
        let mut v: Vec<Rgba> = Vec::new();
        for &p in &img.px {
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
    std::fs::write(path, text).map_err(|e| e.to_string())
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
            v.push([r, g, b, 255]);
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

/// A built-in palette offered from the palette menu. The colours are original
/// choices made for Sprixel.
pub struct Preset {
    pub name: &'static str,
    pub colours: &'static [Rgba],
}

pub const PRESETS: [Preset; 5] = [
    Preset {
        name: "Greyscale",
        colours: &[
            [0x11, 0x11, 0x11, 255],
            [0x33, 0x33, 0x33, 255],
            [0x55, 0x55, 0x55, 255],
            [0x77, 0x77, 0x77, 255],
            [0x99, 0x99, 0x99, 255],
            [0xbb, 0xbb, 0xbb, 255],
            [0xdd, 0xdd, 0xdd, 255],
            [0xff, 0xff, 0xff, 255],
        ],
    },
    Preset {
        name: "Warm",
        colours: &[
            [0x3b, 0x1f, 0x2b, 255],
            [0x7a, 0x2e, 0x3a, 255],
            [0xb8, 0x47, 0x3a, 255],
            [0xe0, 0x7a, 0x3f, 255],
            [0xf2, 0xb8, 0x4b, 255],
            [0xf7, 0xe7, 0xb4, 255],
            [0x8c, 0x5e, 0x3c, 255],
            [0x4d, 0x3a, 0x2e, 255],
        ],
    },
    Preset {
        name: "Cool",
        colours: &[
            [0x13, 0x23, 0x2f, 255],
            [0x1e, 0x46, 0x58, 255],
            [0x2a, 0x6f, 0x80, 255],
            [0x47, 0xa3, 0xa8, 255],
            [0x8c, 0xcf, 0xc4, 255],
            [0xd5, 0xf0, 0xec, 255],
            [0x5a, 0x6b, 0x9c, 255],
            [0x2b, 0x2f, 0x4a, 255],
        ],
    },
    Preset {
        name: "Pastel",
        colours: &[
            [0xff, 0xd6, 0xe0, 255],
            [0xff, 0xef, 0xb5, 255],
            [0xc9, 0xf2, 0xc7, 255],
            [0xb5, 0xe3, 0xff, 255],
            [0xd9, 0xc6, 0xff, 255],
            [0xff, 0xc8, 0xa2, 255],
            [0xe8, 0xe8, 0xe8, 255],
            [0x9a, 0xa5, 0xb1, 255],
        ],
    },
    Preset {
        name: "Earth",
        colours: &[
            [0x2b, 0x21, 0x18, 255],
            [0x5c, 0x43, 0x30, 255],
            [0x8a, 0x66, 0x42, 255],
            [0xb5, 0x8f, 0x5c, 255],
            [0xd4, 0xb4, 0x83, 255],
            [0x6b, 0x7a, 0x46, 255],
            [0x3f, 0x52, 0x33, 255],
            [0xa7, 0xb5, 0x8a, 255],
        ],
    },
];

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

/// Colour picker state: hue in degrees, saturation/value 0..=1.
#[derive(Clone, Copy, Debug)]
pub struct Picker {
    pub h: f32,
    pub s: f32,
    pub v: f32,
    pub a: u8,
    pub original: Rgba,
    /// Control being dragged: 0 none, 1 saturation/value, 2 hue, 3 alpha.
    pub drag: u8,
}

impl Picker {
    pub fn new(c: Rgba) -> Self {
        let (h, s, v) = rgb_to_hsv(c);
        Self { h, s, v, a: c[3], original: c, drag: 0 }
    }

    pub fn rgba(&self) -> Rgba {
        hsv_to_rgb(self.h, self.s, self.v, self.a)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        for c in [[1, 2, 3, 255], [255, 0, 128, 64]] {
            assert_eq!(parse_hex(&hex(c)), Some(c));
        }
        assert_eq!(parse_hex("#12345"), None);
    }

    #[test]
    fn hsv_round_trip() {
        for c in [[255, 0, 0, 255], [12, 200, 99, 255], [0, 0, 0, 255], [255, 255, 255, 128], [91, 63, 168, 255]] {
            let (h, s, v) = rgb_to_hsv(c);
            assert_eq!(hsv_to_rgb(h, s, v, c[3]), c);
        }
    }

    #[test]
    fn presets_are_named_and_not_empty() {
        let mut names: Vec<&str> = PRESETS.iter().map(|p| p.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), PRESETS.len(), "preset names are unique");
        for p in &PRESETS {
            assert!((2..=16).contains(&p.colours.len()), "{} has a sensible size", p.name);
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
}
