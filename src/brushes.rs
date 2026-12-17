//! Brushes: brush shapes and sizes, mirroring, and applying strokes
//! (including pixel-perfect mode) to the current cel.

use crate::app::App;
use crate::core::Rgba;
use crate::doc::Image;
use crate::tools::Tool;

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
        (self.brush as f64 * self.brush_spacing as f64 / 100.0).max(1.0)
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

    /// One dab of the Brush tool centred on `p`: the nib's footprint, with its soft edge and
    /// opacity, blended over what is there (and mirrored like other tools).
    pub(crate) fn brush_dab(&mut self, p: (i32, i32), color: Rgba, seed: &mut u32) {
        let angle = dab_angle(self.brush_angle as f32, self.brush_rotation, crate::tools::next_rand(seed));
        let hardness = self.brush_hardness as f32 / 100.0;
        let opacity = self.brush_opacity as f32 / 100.0;
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        for (dx, dy, cov) in nib_offsets(self.brush, angle, hardness) {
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
        if self.selection.is_none_or(|s| s.contains(x, y)) {
            self.cel_mut().set(x, y, c);
        }
    }

    /// (x, y) plus its reflections across the active mirror axes.
    pub fn mirrored(&self, x: i32, y: i32) -> Vec<(i32, i32)> {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let mut v = vec![(x, y)];
        if self.mirror_x {
            v.push((w - 1 - x, y));
        }
        if self.mirror_y {
            v.push((x, h - 1 - y));
        }
        if self.mirror_x && self.mirror_y {
            v.push((w - 1 - x, h - 1 - y));
        }
        v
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
            | Tool::Polygon => brush_offsets(self.brush),
            Tool::Brush => nib_offsets(self.brush, self.brush_angle as f32, self.brush_hardness as f32 / 100.0)
                .into_iter()
                .map(|(x, y, _)| (x, y))
                .collect(),
            _ => vec![(0, 0)],
        };
        offsets.iter().flat_map(|&(dx, dy)| self.mirrored(p.0 + dx, p.1 + dy)).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brush_shapes() {
        assert_eq!(brush_offsets(1), vec![(0, 0)]);
        assert_eq!(brush_offsets(2).len(), 4);
        // Size 3 is a plus, size 4 a 12-pixel disc.
        assert_eq!(brush_offsets(3).len(), 5);
        assert!(!brush_offsets(3).contains(&(-1, -1)));
        assert_eq!(brush_offsets(4).len(), 12);
    }
}
