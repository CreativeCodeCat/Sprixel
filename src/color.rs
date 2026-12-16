//! Colour conversion and palette files.
//!
//! Palette formats:
//! - `.gpl` (GIMP palette): `GIMP Palette` header, optional `Name:`/`Columns:`
//!   lines and `#` comments, then one `R G B [name]` line per colour.
//! - `.hex` (Lospec): one `RRGGBB` (or `RRGGBBAA`) per line, `#` optional.
//! - `.png` (import only): the image's distinct opaque colours, in reading order.

use crate::doc::Rgba;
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
        let img = crate::io::load_png(path)?;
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
        s.push_str(&format!("{:3} {:3} {:3}\t{}\n", c[0], c[1], c[2], crate::app::hex(*c)));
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
        match crate::app::parse_hex(line) {
            Some(c) => v.push(c),
            None => return Err(format!("Line {}: \"{line}\" is not a hex colour", n + 1)),
        }
    }
    Ok(v)
}

fn format_hex_list(colors: &[Rgba]) -> String {
    colors.iter().map(|c| crate::app::hex(*c).trim_start_matches('#').to_lowercase() + "\n").collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trip() {
        for c in [[255, 0, 0, 255], [12, 200, 99, 255], [0, 0, 0, 255], [255, 255, 255, 128], [91, 63, 168, 255]] {
            let (h, s, v) = rgb_to_hsv(c);
            assert_eq!(hsv_to_rgb(h, s, v, c[3]), c);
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
