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

impl App {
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
