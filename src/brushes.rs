//! Brushes: brush shapes and sizes, mirroring, and applying strokes
//! (including pixel-perfect mode) to the current cel.

use crate::app::{App, Tiling};
use crate::core::Rgba;
use crate::doc::Image;
use crate::tools::Tool;
use std::collections::HashSet;

/// Offsets (relative to the brush centre) covered by a brush of `size`
/// pixels: square for sizes 1–2, round from 3 up (3 is a plus shape).
pub fn brush_offsets(size: i32) -> Vec<(i32, i32)> {
    let n = size.clamp(1, 64);
    let c = (n - 1) as f32 / 2.0;
    let limit = (n as f32 / 2.0).powi(2) - 0.5;
    let lo = -((n - 1) / 2);
    let mut v = Vec::with_capacity((n * n) as usize);
    for j in 0..n {
        for i in 0..n {
            let (fx, fy) = (i as f32 - c, j as f32 - c);
            if n <= 2 || fx * fx + fy * fy <= limit {
                v.push((lo + i, lo + j));
            }
        }
    }
    v
}

/// Largest side of a custom brush tip, in pixels.
pub const TIP_MAX: usize = 64;

/// A custom brush tip: the alpha of an image. The Brush tool stamps it in place of the flat nib.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushTip {
    pub w: usize,
    pub h: usize,
    /// `w * h` alpha values, row by row.
    pub alpha: Vec<u8>,
}

/// Copies each point into every cell of a `cw` × `ch` grid across a `w` × `h` sprite, at the same place in its cell.
fn repeat_in_cells(points: &[(i32, i32)], cw: i32, ch: i32, w: i32, h: i32) -> Vec<(i32, i32)> {
    let mut out: HashSet<(i32, i32)> = HashSet::new();
    for &(x, y) in points {
        let (x0, y0) = (x.rem_euclid(cw), y.rem_euclid(ch));
        let mut yy = y0;
        while yy < h {
            let mut xx = x0;
            while xx < w {
                out.insert((xx, yy));
                xx += cw;
            }
            yy += ch;
        }
    }
    out.into_iter().collect()
}

impl BrushTip {
    /// The tip's pixels that paint, relative to its centre, with how much each paints (0 to 1).
    pub fn offsets(&self) -> Vec<(i32, i32, f32)> {
        let (ox, oy) = ((self.w / 2) as i32, (self.h / 2) as i32);
        let mut v = Vec::new();
        for y in 0..self.h {
            for x in 0..self.w {
                let a = self.alpha.get(y * self.w + x).copied().unwrap_or(0);
                if a > 0 {
                    v.push((x as i32 - ox, y as i32 - oy, a as f32 / 255.0));
                }
            }
        }
        v
    }

    /// The alpha of a PNG file, as a tip. Tips larger than `TIP_MAX` on a side are refused.
    pub fn load_png(path: &std::path::Path) -> Result<BrushTip, String> {
        let img = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
        let (w, h) = (img.width() as usize, img.height() as usize);
        if w == 0 || h == 0 || w > TIP_MAX || h > TIP_MAX {
            return Err(format!("brush tips are at most {TIP_MAX} × {TIP_MAX} pixels"));
        }
        Ok(BrushTip { w, h, alpha: img.pixels().map(|p| p.0[3]).collect() })
    }
}

/// A custom dithering pattern: a tile of grey levels (0 dark, 255 light). Darker cells take the
/// primary colour first, as the Bayer matrix does.
#[derive(Clone, Debug, PartialEq)]
pub struct DitherPattern {
    pub w: usize,
    pub h: usize,
    /// `w * h` grey levels, row by row.
    pub levels: Vec<u8>,
}

impl DitherPattern {
    /// The PNG's grey levels as a pattern. Patterns larger than `TIP_MAX` on a side are refused.
    pub fn load_png(path: &std::path::Path) -> Result<DitherPattern, String> {
        let img = image::open(path).map_err(|e| e.to_string())?.to_luma8();
        let (w, h) = (img.width() as usize, img.height() as usize);
        if w == 0 || h == 0 || w > TIP_MAX || h > TIP_MAX {
            return Err(format!("dither patterns are at most {TIP_MAX} × {TIP_MAX} pixels"));
        }
        Ok(DitherPattern { w, h, levels: img.pixels().map(|p| p.0[0]).collect() })
    }

    /// The density (0 to 100) at which the cell at (x, y) switches to the second colour.
    pub fn threshold(&self, x: i32, y: i32) -> f32 {
        let px = x.rem_euclid(self.w as i32) as usize;
        let py = y.rem_euclid(self.h as i32) as usize;
        (self.levels[py * self.w + px] as f32 + 0.5) / 256.0 * 100.0
    }
}

/// A named set of Brush tool settings, with its custom tip if it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushPreset {
    pub name: String,
    pub size: i32,
    pub hardness: i32,
    pub opacity: i32,
    pub spacing: i32,
    pub angle: i32,
    pub rotation: i32,
    pub tip: Option<BrushTip>,
}

const LIBRARY_FORMAT: &str = "sprixel-brushes";

/// The presets as a brush library file: `format`, `version` and the `presets` list.
pub fn presets_to_json(presets: &[BrushPreset]) -> String {
    let list: Vec<serde_json::Value> = presets
        .iter()
        .map(|p| {
            serde_json::json!({
                "name": p.name,
                "size": p.size,
                "hardness": p.hardness,
                "opacity": p.opacity,
                "spacing": p.spacing,
                "angle": p.angle,
                "rotation": p.rotation,
                "tip": p.tip.as_ref().map(|t| serde_json::json!({"w": t.w, "h": t.h, "alpha": t.alpha})),
            })
        })
        .collect();
    serde_json::json!({"format": LIBRARY_FORMAT, "version": 1, "presets": list}).to_string()
}

/// The presets in a brush library file, and how many entries were skipped as invalid.
/// Settings are clamped to their ranges. Text that is not a brush library is an error.
pub fn presets_from_json(text: &str) -> Result<(Vec<BrushPreset>, usize), String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if v["format"].as_str() != Some(LIBRARY_FORMAT) {
        return Err("not a Sprixel brush file".to_string());
    }
    let list = v["presets"].as_array().ok_or("the file has no list of presets")?;
    let mut presets = Vec::new();
    let mut skipped = 0;
    for item in list {
        match preset_from_json(item) {
            Some(p) => presets.push(p),
            None => skipped += 1,
        }
    }
    Ok((presets, skipped))
}

fn preset_from_json(v: &serde_json::Value) -> Option<BrushPreset> {
    let num = |key: &str, lo: i64, hi: i64| v[key].as_i64().map(|n| n.clamp(lo, hi) as i32);
    let name: String = v["name"].as_str()?.chars().take(40).collect();
    let tip = match &v["tip"] {
        serde_json::Value::Null => None,
        t => {
            let w = t["w"].as_u64()? as usize;
            let h = t["h"].as_u64()? as usize;
            let alpha = t["alpha"]
                .as_array()?
                .iter()
                .map(|a| a.as_u64().map(|n| n.min(255) as u8))
                .collect::<Option<Vec<u8>>>()?;
            if w == 0 || h == 0 || w > TIP_MAX || h > TIP_MAX || alpha.len() != w * h {
                return None;
            }
            Some(BrushTip { w, h, alpha })
        }
    };
    Some(BrushPreset {
        name,
        size: num("size", 1, 64)?,
        hardness: num("hardness", 0, 100)?,
        opacity: num("opacity", 1, 100)?,
        spacing: num("spacing", 5, 200)?,
        angle: num("angle", 0, 180)?,
        rotation: num("rotation", 0, 100)?,
        tip,
    })
}

/// The brush library: the presets saved from the Brush tool, in `brushes.json` in the state folder.
pub fn library_path() -> Option<std::path::PathBuf> {
    crate::settings::state_dir().map(|d| d.join("brushes.json"))
}

/// The saved presets. A missing or unreadable file gives none.
pub fn load_library() -> Vec<BrushPreset> {
    let Some(path) = library_path() else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    presets_from_json(&text).map(|(list, _)| list).unwrap_or_default()
}

/// Writes the presets to the brush library.
pub fn save_library(presets: &[BrushPreset]) -> Result<(), String> {
    let path = library_path().ok_or("No state directory")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::formats::write_atomically(&path, presets_to_json(presets).as_bytes()).map_err(|e| e.to_string())
}

impl App {
    /// Sets the Brush tool to the settings of preset `i`.
    pub(crate) fn apply_brush_preset(&mut self, i: usize) {
        let Some(p) = self.brush_presets.get(i).cloned() else { return };
        self.brush = p.size;
        self.brush_hardness = p.hardness;
        self.brush_opacity = p.opacity;
        self.brush_spacing = p.spacing;
        self.brush_angle = p.angle;
        self.brush_rotation = p.rotation;
        self.brush_tip = p.tip;
        self.set_status(format!("Brush preset: {}", p.name));
    }

    /// Chooses a PNG as the dithering pattern, in place of the Bayer matrix.
    pub(crate) fn import_dither_pattern(&mut self) {
        let filters: &[(&str, &[&str])] = &[("PNG image", &["png"])];
        self.ask_file(crate::app::DialogFor::ImportDither, || {
            crate::platform::open_file_dialog("Import dither pattern", filters)
        });
    }

    pub(crate) fn import_dither_pattern_from(&mut self, path: &std::path::Path) {
        match DitherPattern::load_png(path) {
            Ok(p) => {
                let (w, h) = (p.w, p.h);
                self.dither_pattern = Some(p);
                self.set_status(format!("Dither pattern {w} × {h} loaded"));
            }
            Err(e) => self.set_status(format!("Could not load dither pattern: {e}")),
        }
    }

    /// Saves the Brush tool's current settings and tip as a new preset.
    pub(crate) fn save_brush_preset(&mut self) {
        let name = format!("Brush {}", self.brush_presets.len() + 1);
        self.brush_presets.push(BrushPreset {
            name: name.clone(),
            size: self.brush,
            hardness: self.brush_hardness,
            opacity: self.brush_opacity,
            spacing: self.brush_spacing,
            angle: self.brush_angle,
            rotation: self.brush_rotation,
            tip: self.brush_tip.clone(),
        });
        let r = save_library(&self.brush_presets);
        self.brush_library_saved(r, format!("Saved preset {name}"));
    }

    /// Deletes the last preset.
    pub(crate) fn delete_brush_preset(&mut self) {
        if self.brush_presets.pop().is_some() {
            let r = save_library(&self.brush_presets);
            self.brush_library_saved(r, "Deleted the last brush preset".to_string());
        }
    }

    fn brush_library_saved(&mut self, r: Result<(), String>, done: String) {
        match r {
            Ok(()) => self.set_status(done),
            Err(e) => self.set_status(format!("Could not save brush presets: {e}")),
        }
    }

    /// Chooses a PNG as the Brush tool's tip, in place of the flat nib.
    pub(crate) fn import_brush_tip(&mut self) {
        let filters: &[(&str, &[&str])] = &[("PNG image", &["png"])];
        self.ask_file(crate::app::DialogFor::ImportBrushTip, || {
            crate::platform::open_file_dialog("Import brush tip", filters)
        });
    }

    pub(crate) fn import_brush_tip_from(&mut self, path: &std::path::Path) {
        match BrushTip::load_png(path) {
            Ok(tip) => {
                let (w, h) = (tip.w, tip.h);
                self.brush_tip = Some(tip);
                self.set_status(format!("Brush tip {w} × {h} loaded"));
            }
            Err(e) => self.set_status(format!("Could not load brush tip: {e}")),
        }
    }

    /// Writes every preset to a `.json` file the user picks.
    pub(crate) fn export_brush_presets(&mut self) {
        if self.brush_presets.is_empty() {
            self.set_status("There are no brush presets to export");
            return;
        }
        let filters: &[(&str, &[&str])] = &[("Brush presets", &["json"])];
        self.ask_file(crate::app::DialogFor::ExportBrushPresets, || {
            crate::platform::save_file_dialog("Export brush presets", filters, "brushes.json")
        });
    }

    pub(crate) fn export_brush_presets_to(&mut self, path: &std::path::Path) {
        match crate::formats::write_atomically(path, presets_to_json(&self.brush_presets).as_bytes()) {
            Ok(()) => self.set_status(format!("Exported {} brush presets", self.brush_presets.len())),
            Err(e) => self.set_status(format!("Could not export brush presets: {e}")),
        }
    }

    /// Adds the presets in a `.json` file the user picks to the library.
    pub(crate) fn import_brush_presets(&mut self) {
        let filters: &[(&str, &[&str])] = &[("Brush presets", &["json"])];
        self.ask_file(crate::app::DialogFor::ImportBrushPresets, || {
            crate::platform::open_file_dialog("Import brush presets", filters)
        });
    }

    pub(crate) fn import_brush_presets_from(&mut self, path: &std::path::Path) {
        let read = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| presets_from_json(&t));
        match read {
            Ok((list, skipped)) => {
                let mut msg = format!("Imported {} brush presets", list.len());
                if skipped > 0 {
                    msg += &format!(" ({skipped} skipped)");
                }
                self.brush_presets.extend(list);
                let r = save_library(&self.brush_presets);
                self.brush_library_saved(r, msg);
            }
            Err(e) => self.set_status(format!("Could not import brush presets: {e}")),
        }
    }
}

#[cfg(test)]
mod library_tests {
    use super::*;

    fn sample() -> Vec<BrushPreset> {
        vec![
            BrushPreset {
                name: "Soft".into(),
                size: 5,
                hardness: 0,
                opacity: 70,
                spacing: 25,
                angle: 30,
                rotation: 10,
                tip: None,
            },
            BrushPreset {
                name: "Star".into(),
                size: 1,
                hardness: 100,
                opacity: 100,
                spacing: 50,
                angle: 0,
                rotation: 0,
                tip: Some(BrushTip { w: 2, h: 1, alpha: vec![255, 128] }),
            },
        ]
    }

    #[test]
    fn presets_survive_a_round_trip_through_json() {
        let v = sample();
        let (back, skipped) = presets_from_json(&presets_to_json(&v)).unwrap();
        assert_eq!(back, v);
        assert_eq!(skipped, 0);
    }

    #[test]
    fn text_that_is_not_a_brush_library_is_refused() {
        assert!(presets_from_json("{\"presets\":[]}").is_err());
        assert!(presets_from_json("not json").is_err());
    }

    #[test]
    fn a_png_gives_its_grey_levels_as_a_dither_pattern() {
        let path = std::env::temp_dir().join(format!("sprixel-pattern-test-{}.png", std::process::id()));
        image::GrayImage::from_raw(2, 1, vec![0, 255]).unwrap().save(&path).unwrap();
        let pattern = DitherPattern::load_png(&path);
        std::fs::remove_file(&path).ok();
        let pattern = pattern.unwrap();
        assert_eq!((pattern.w, pattern.h), (2, 1));
        assert_eq!(pattern.levels, vec![0, 255]);
        assert!(pattern.threshold(0, 0) < pattern.threshold(1, 0), "dark cells switch first");
    }

    #[test]
    fn invalid_presets_are_skipped_and_the_rest_kept() {
        let text = r#"{"format":"sprixel-brushes","version":1,"presets":[
            {"name":"Bad","size":1,"hardness":100,"opacity":100,"spacing":25,"angle":0,"rotation":0,
             "tip":{"w":2,"h":2,"alpha":[1]}},
            {"name":"Fine","size":3,"hardness":50,"opacity":100,"spacing":25,"angle":0,"rotation":0,"tip":null}]}"#;
        let (list, skipped) = presets_from_json(text).unwrap();
        assert_eq!(skipped, 1);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Fine");
    }

    #[test]
    fn out_of_range_settings_are_clamped() {
        let text = r#"{"format":"sprixel-brushes","version":1,"presets":[
            {"name":"Wild","size":500,"hardness":-5,"opacity":0,"spacing":1000,"angle":900,"rotation":300,"tip":null}]}"#;
        let (list, _) = presets_from_json(text).unwrap();
        let p = &list[0];
        assert_eq!((p.size, p.hardness, p.opacity), (64, 0, 1));
        assert_eq!((p.spacing, p.angle, p.rotation), (200, 180, 100));
    }

    #[test]
    fn a_tip_is_offset_from_its_centre() {
        let tip = BrushTip { w: 3, h: 3, alpha: vec![0, 0, 0, 0, 255, 0, 0, 0, 0] };
        assert_eq!(tip.offsets(), vec![(0, 0, 1.0)]);
    }

    #[test]
    fn a_png_gives_its_alpha_as_a_tip() {
        let path = std::env::temp_dir().join(format!("sprixel-tip-test-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(3, 2, image::Rgba([0, 0, 0, 200])).save(&path).unwrap();
        let tip = BrushTip::load_png(&path);
        std::fs::remove_file(&path).ok();
        let tip = tip.unwrap();
        assert_eq!((tip.w, tip.h), (3, 2));
        assert!(tip.alpha.iter().all(|&a| a == 200));
    }

    #[test]
    fn a_turn_of_full_rotation_is_up_to_ninety_degrees() {
        assert_eq!(dab_angle(30.0, 0, 12345), 30.0, "no rotation leaves the nib alone");
        assert_eq!(dab_angle(0.0, 100, 0), -90.0);
        assert_eq!(dab_angle(0.0, 100, u32::MAX), 90.0);
    }
}

/// Which brush setting a stepper changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrushField {
    Hardness,
    Opacity,
    Spacing,
    Angle,
    Rotation,
}

/// The pixels of the Brush tool's nib at `size` with its long side turned by `angle` degrees,
/// each with how much paint it takes (0 to 1). The nib is a flat oval: its long side is `size`
/// and its short side half of that. `hardness` 1 gives a hard edge; below 1 the paint fades
/// from the centre out to the edge.
pub fn nib_offsets(size: i32, angle: f32, hardness: f32) -> Vec<(i32, i32, f32)> {
    let a = size.max(1) as f32 / 2.0;
    let b = (a * 0.5).max(0.5);
    let (sin, cos) = angle.to_radians().sin_cos();
    let h = hardness.clamp(0.0, 1.0);
    let r = a.ceil() as i32 + 1;
    let mut v = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            let (x, y) = (dx as f32, dy as f32);
            // Positions along the nib's own axes.
            let (u, w) = (x * cos + y * sin, -x * sin + y * cos);
            let d = ((u / a).powi(2) + (w / b).powi(2)).sqrt();
            if d > 1.0 {
                continue;
            }
            let cov = if h >= 1.0 || d <= h { 1.0 } else { (1.0 - d) / (1.0 - h) };
            v.push((dx, dy, cov));
        }
    }
    v
}

/// The angle of one dab: `base` turned by up to `rotation` percent of 90 degrees either way.
/// `rnd` is any random number, so the turn is random from dab to dab.
pub fn dab_angle(base: f32, rotation: i32, rnd: u32) -> f32 {
    let unit = rnd as f32 / u32::MAX as f32 * 2.0 - 1.0;
    base + unit * rotation as f32 / 100.0 * 90.0
}

impl App {
    /// How far the pen travels between dabs of the Brush tool, in pixels.
    pub(crate) fn brush_interval(&self) -> f64 {
        let size = self.brush_tip.as_ref().map_or(self.brush_size_now(), |t| t.w.max(t.h) as i32);
        (size as f64 * self.brush_spacing as f64 / 100.0).max(1.0)
    }

    /// The nib's angle for the next dab, in degrees: the set angle, or the pen's when it sets it.
    pub(crate) fn nib_angle(&self) -> f32 {
        self.pen_nib.unwrap_or(self.brush_angle as f32)
    }

    /// The Brush's opacity for the next dab, in percent: the set opacity, or with pen pressure setting
    /// it too, that opacity times the pressure (never below 1%).
    pub(crate) fn brush_opacity_now(&self) -> i32 {
        if self.pressure_size {
            ((self.brush_opacity as f32 * self.pen_pressure).round() as i32).clamp(1, 100)
        } else {
            self.brush_opacity
        }
    }

    /// The Brush's size for the next dab: the set size, or with pen pressure setting the size, that
    /// size times the pressure (never below 1 pixel).
    pub(crate) fn brush_size_now(&self) -> i32 {
        if self.pressure_size {
            ((self.brush as f32 * self.pen_pressure).round() as i32).max(1)
        } else {
            self.brush
        }
    }

    /// Moves one Brush setting by `steps` notches, within its range.
    pub(crate) fn adjust_brush(&mut self, field: BrushField, steps: i32) {
        match field {
            BrushField::Hardness => self.brush_hardness = (self.brush_hardness + 10 * steps).clamp(0, 100),
            BrushField::Opacity => self.brush_opacity = (self.brush_opacity + 10 * steps).clamp(1, 100),
            BrushField::Spacing => self.brush_spacing = (self.brush_spacing + 5 * steps).clamp(5, 200),
            BrushField::Angle => self.brush_angle = (self.brush_angle + 15 * steps).clamp(0, 180),
            BrushField::Rotation => self.brush_rotation = (self.brush_rotation + 10 * steps).clamp(0, 100),
        }
    }

    /// The pixels a Brush dab covers, relative to its centre, with how much paint each takes:
    /// the custom tip when there is one, otherwise the flat nib turned by `angle`.
    pub fn brush_shape(&self, angle: f32) -> Vec<(i32, i32, f32)> {
        match &self.brush_tip {
            Some(t) => t.offsets(),
            None => nib_offsets(self.brush_size_now(), angle, self.brush_hardness as f32 / 100.0),
        }
    }

    /// Paints the brush footprint at `p` with a 4 × 4 ordered (Bayer) pattern: `first` where the
    /// pattern falls under the density, `second` elsewhere. The pattern is fixed to the picture,
    /// so strokes over the same place agree.
    pub(crate) fn dither_at(&mut self, p: (i32, i32), first: Rgba, second: Rgba) {
        const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
        let density = self.dither as f32;
        for (dx, dy) in brush_offsets(self.brush) {
            let (x, y) = (p.0 + dx, p.1 + dy);
            let level = match &self.dither_pattern {
                Some(pattern) => pattern.threshold(x, y),
                None => (BAYER[y.rem_euclid(4) as usize][x.rem_euclid(4) as usize] as f32 + 0.5) / 16.0 * 100.0,
            };
            let c = if density > level { first } else { second };
            self.put(x, y, c);
        }
    }

    /// One dab of the Brush tool centred on `p`: the nib's footprint, with its soft edge and
    /// opacity, blended over what is there (and mirrored like other tools).
    pub(crate) fn brush_dab(&mut self, p: (i32, i32), color: Rgba, seed: &mut u32) {
        let shape = self.brush_shape(dab_angle(self.nib_angle(), self.brush_rotation, crate::tools::next_rand(seed)));
        let opacity = self.brush_opacity_now() as f32 / 100.0;
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        for (dx, dy, cov) in shape {
            let a = (color[3] as f32 * cov * opacity).round() as u8;
            if a == 0 {
                continue;
            }
            let src = [color[0], color[1], color[2], a];
            for (x, y) in self.mirrored(p.0 + dx, p.1 + dy) {
                if x < 0 || y < 0 || x >= w || y >= h {
                    continue;
                }
                let out = crate::core::over(self.cel().get(x, y), src);
                self.plot(x, y, out);
            }
        }
    }

    pub(crate) fn plot(&mut self, x: i32, y: i32, c: Rgba) {
        if !self.selection_allows(x, y) {
            return;
        }
        let w = self.selection_weight(x, y) as u32;
        if w == 255 {
            self.cel_mut().set(x, y, c);
        } else {
            // A feathered edge: mix the colour with what is there, by the weight.
            let old = self.cel().get(x, y);
            let mut mixed = [0u8; 4];
            for (i, m) in mixed.iter_mut().enumerate() {
                *m = ((old[i] as u32 * (255 - w) + c[i] as u32 * w + 127) / 255) as u8;
            }
            self.cel_mut().set(x, y, mixed);
        }
    }

    /// The column sum for the vertical mirror line: a pixel at x mirrors to `sum - x`. The line
    /// is at half the sum. Without a custom axis it is the sprite's centre.
    pub fn mirror_sum_x(&self) -> i32 {
        self.mirror_axis_x.unwrap_or(self.doc.w as i32 - 1)
    }

    /// The row sum for the horizontal mirror line (see `mirror_sum_x`).
    pub fn mirror_sum_y(&self) -> i32 {
        self.mirror_axis_y.unwrap_or(self.doc.h as i32 - 1)
    }

    /// (x, y) plus its reflections across the active mirror axes.
    pub fn mirrored(&self, x: i32, y: i32) -> Vec<(i32, i32)> {
        let (sx, sy) = (self.mirror_sum_x(), self.mirror_sum_y());
        let mut v = vec![(x, y)];
        if self.mirror_x {
            v.push((sx - x, y));
        }
        if self.mirror_y {
            v.push((x, sy - y));
        }
        if self.mirror_x && self.mirror_y {
            v.push((sx - x, sy - y));
        }
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        if let Some((cw, ch)) = self.repeat_cell {
            v = repeat_in_cells(&v, cw, ch, w, h);
        }
        if self.tiling == Tiling::Off {
            return v;
        }
        // Tiled drawing: a point off the sprite comes back in at the other side, as it would in the repeated picture.
        let mut out: Vec<(i32, i32)> = Vec::with_capacity(v.len());
        for (px, py) in v {
            let px = if self.tiling.wraps_x() { px.rem_euclid(w) } else { px };
            let py = if self.tiling.wraps_y() { py.rem_euclid(h) } else { py };
            if !out.contains(&(px, py)) {
                out.push((px, py));
            }
        }
        out
    }

    /// One pixel, mirrored.
    pub(crate) fn put(&mut self, x: i32, y: i32, c: Rgba) {
        for (mx, my) in self.mirrored(x, y) {
            self.plot(mx, my, c);
        }
    }

    /// The brush centred on (x, y), mirrored.
    pub(crate) fn stamp(&mut self, x: i32, y: i32, c: Rgba) {
        for (dx, dy) in brush_offsets(self.brush) {
            self.put(x + dx, y + dy, c);
        }
    }

    /// Pixels the current tool would touch at `p` (hover preview).
    pub fn footprint(&self, p: (i32, i32)) -> Vec<(i32, i32)> {
        let offsets = match self.tool {
            Tool::Pencil
            | Tool::Eraser
            | Tool::Line
            | Tool::Rectangle
            | Tool::Ellipse
            | Tool::FilledRectangle
            | Tool::FilledEllipse
            | Tool::Freehand
            | Tool::Polygon
            | Tool::Dither => brush_offsets(self.brush),
            Tool::Brush => self.brush_shape(self.nib_angle()).into_iter().map(|(x, y, _)| (x, y)).collect(),
            _ => vec![(0, 0)],
        };
        // Fill works on the region under the click only, so its preview is not mirrored.
        let mirror = self.tool != Tool::Fill;
        offsets
            .iter()
            .flat_map(|&(dx, dy)| {
                let q = (p.0 + dx, p.1 + dy);
                if mirror {
                    self.mirrored(q.0, q.1)
                } else {
                    vec![q]
                }
            })
            .collect()
    }

    /// Paints already-interpolated stroke points. With `base` (pixel-perfect
    /// mode) a point that would make an L-shaped corner is removed again.
    pub(crate) fn paint_points(
        &mut self,
        pts: &[(i32, i32)],
        c: Rgba,
        trail: &mut Vec<(i32, i32)>,
        base: Option<&Image>,
    ) {
        for &p in pts {
            let Some(base) = base else {
                self.stamp(p.0, p.1, c);
                continue;
            };
            if trail.last() == Some(&p) {
                continue;
            }
            if let [.., a, b] = trail[..] {
                let diagonal = (p.0 - a.0).abs() == 1 && (p.1 - a.1).abs() == 1;
                if diagonal && (b == (a.0, p.1) || b == (p.0, a.1)) {
                    for (x, y) in self.mirrored(b.0, b.1) {
                        let original = base.get(x, y);
                        self.cel_mut().set(x, y, original);
                    }
                    trail.pop();
                }
            }
            trail.push(p);
            self.put(p.0, p.1, c);
        }
    }
}

/// The nib angle a pen sets, in degrees from 0 to 180 (a flat nib is the same turned half a circle).
/// The pen's turn is used when the tablet reports one; otherwise the direction it leans. None when the
/// pen is upright and turned to neither, so the Brush keeps its own angle.
pub fn nib_angle_from_pen(tilt: (f32, f32), rotation: Option<f32>) -> Option<f32> {
    if let Some(rotation) = rotation {
        return Some(rotation.rem_euclid(180.0));
    }
    let (x, y) = tilt;
    (x.hypot(y) >= 1.0).then(|| y.atan2(x).to_degrees().rem_euclid(180.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pen_sets_the_nib_angle_from_its_turn_or_its_lean() {
        assert_eq!(nib_angle_from_pen((0.0, 0.0), None), None, "an upright pen with no turn keeps the angle");
        assert_eq!(
            nib_angle_from_pen((90.0, 0.0), Some(0.0)),
            Some(0.0),
            "a reported zero turn takes priority over tilt"
        );
        assert_eq!(nib_angle_from_pen((0.0, 0.0), Some(30.0)), Some(30.0));
        assert_eq!(
            nib_angle_from_pen((0.0, 0.0), Some(210.0)),
            Some(30.0),
            "a flat nib is the same turned half a circle"
        );
        assert_eq!(nib_angle_from_pen((10.0, 0.0), None), Some(0.0), "leaning right");
        let down = nib_angle_from_pen((0.0, 10.0), None).unwrap();
        assert!((down - 90.0).abs() < 1e-4, "leaning down");
        let left = nib_angle_from_pen((-10.0, 0.0), None).unwrap();
        assert!((left - 0.0).abs() < 1e-4 || (left - 180.0).abs() < 1e-4, "leaning left is a flat nib again");
        assert_eq!(nib_angle_from_pen((0.4, 0.2), None), None, "a slight lean is ignored");
    }

    #[test]
    fn the_brush_uses_the_pens_angle_only_while_one_is_reported() {
        let mut app = crate::app::App::new();
        app.brush_angle = 15;
        assert_eq!(app.nib_angle(), 15.0);
        app.pen_nib = Some(60.0);
        assert_eq!(app.nib_angle(), 60.0);
        app.pen_nib = None;
        assert_eq!(app.nib_angle(), 15.0);
    }

    #[test]
    fn brush_shapes() {
        assert_eq!(brush_offsets(1), vec![(0, 0)]);
        assert_eq!(brush_offsets(2).len(), 4);
        // Size 3 is a plus, size 4 a 12-pixel disc.
        assert_eq!(brush_offsets(3).len(), 5);
        assert!(!brush_offsets(3).contains(&(-1, -1)));
        assert_eq!(brush_offsets(4).len(), 12);
    }

    #[test]
    fn pen_pressure_sets_the_brush_opacity_when_it_is_switched_on() {
        let mut app = crate::app::App::new();
        app.brush = 1;
        app.brush_hardness = 100;
        app.brush_opacity = 100;
        app.pen_pressure = 0.5;
        let mut seed = 1;
        app.brush_dab((5, 5), [9, 9, 9, 255], &mut seed);
        assert_eq!(app.doc.cel(0, 0).get(5, 5)[3], 255, "pressure is ignored while the setting is off");
        app.doc.cel_mut(0, 0).set(5, 5, crate::core::CLEAR);
        app.pressure_size = true;
        assert_eq!(app.brush_opacity_now(), 50);
        app.brush_dab((5, 5), [9, 9, 9, 255], &mut seed);
        assert_eq!(app.doc.cel(0, 0).get(5, 5)[3], 128, "a half press paints half opacity");
        app.pen_pressure = 0.001;
        assert_eq!(app.brush_opacity_now(), 1, "a very light press still paints, at 1%");
    }

    #[test]
    fn pen_pressure_sets_the_brush_size_only_when_it_is_switched_on() {
        let mut app = crate::app::App::new();
        app.brush = 10;
        let full = app.brush_shape(0.0).len();
        app.pen_pressure = 0.5;
        assert_eq!(app.brush_size_now(), 10, "pressure is ignored while the setting is off");
        assert_eq!(app.brush_shape(0.0).len(), full);
        app.pressure_size = true;
        assert_eq!(app.brush_size_now(), 5);
        assert!(app.brush_shape(0.0).len() < full, "a lighter press paints a smaller footprint");
        app.pen_pressure = 0.01;
        assert_eq!(app.brush_size_now(), 1, "a very light press still paints one pixel");
        app.pen_pressure = 1.0;
        assert_eq!(app.brush_size_now(), 10);
    }
}
