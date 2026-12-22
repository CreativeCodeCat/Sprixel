//! Image filters that look at neighbouring pixels: sharpen, blur and pixelate. Each one takes a whole
//! image and returns a new one, so the editor can apply it to a selection and undo it in one step.
//! Colour adjustments that work pixel by pixel live in `adjust.rs`.

use crate::core::Rgba;
use crate::doc::Image;

/// A 3 by 3 convolution kernel and the divisor that scales its sum back to full strength.
pub type Kernel = ([[f32; 3]; 3], f32);

/// Sharpens edges by boosting each pixel against its four neighbours.
pub const SHARPEN: Kernel = ([[0.0, -1.0, 0.0], [-1.0, 5.0, -1.0], [0.0, -1.0, 0.0]], 1.0);

/// A soft blur: the centre counts for a quarter of the result, the edges and corners for less.
pub const BLUR: Kernel = ([[1.0, 2.0, 1.0], [2.0, 4.0, 2.0], [1.0, 2.0, 1.0]], 16.0);

/// Convolves `img` with `kernel`. Colours are weighted by alpha, so transparent pixels do not
/// darken their opaque neighbours; the alpha is the kernel's weighted sum of alpha, scaled by the
/// divisor. Pixels past the edge repeat the nearest edge pixel.
pub fn convolve(img: &Image, (kernel, divisor): &Kernel) -> Image {
    let mut out = Image::new(img.w, img.h);
    for y in 0..img.h {
        for x in 0..img.w {
            let centre = img.get(x as i32, y as i32);
            let mut weight = 0.0f32; // sum of k * alpha
            let mut alpha = 0.0f32; // sum of k * alpha, from 0 to 1 before the divisor
            let mut rgb = [0.0f32; 3];
            for (dy, row) in kernel.iter().enumerate() {
                for (dx, &k) in row.iter().enumerate() {
                    if k == 0.0 {
                        continue;
                    }
                    let sx = (x as i32 + dx as i32 - 1).clamp(0, img.w as i32 - 1);
                    let sy = (y as i32 + dy as i32 - 1).clamp(0, img.h as i32 - 1);
                    let p = img.get(sx, sy);
                    let a = p[3] as f32 / 255.0;
                    weight += k * a;
                    alpha += k * a;
                    for ch in 0..3 {
                        rgb[ch] += k * a * p[ch] as f32;
                    }
                }
            }
            let colour = if weight.abs() > 1e-6 {
                [to_u8(rgb[0] / weight), to_u8(rgb[1] / weight), to_u8(rgb[2] / weight)]
            } else {
                [centre[0], centre[1], centre[2]]
            };
            out.set(x as i32, y as i32, [colour[0], colour[1], colour[2], to_u8(alpha * 255.0 / divisor)]);
        }
    }
    out
}

/// Replaces each `block` by `block` square of pixels with their average. Blocks start at the
/// top-left corner of the image, and the ones at the right and bottom edges may be smaller.
/// The average colour is weighted by alpha, and the alpha is the mean alpha of the block.
pub fn pixelate(img: &Image, block: usize) -> Image {
    let block = block.max(1);
    let mut out = Image::new(img.w, img.h);
    for by in (0..img.h).step_by(block) {
        for bx in (0..img.w).step_by(block) {
            let x_end = (bx + block).min(img.w);
            let y_end = (by + block).min(img.h);
            let count = ((x_end - bx) * (y_end - by)) as f32;
            let mut alpha_sum = 0.0f32;
            let mut rgb = [0.0f32; 3];
            for y in by..y_end {
                for x in bx..x_end {
                    let p = img.get(x as i32, y as i32);
                    let a = p[3] as f32 / 255.0;
                    alpha_sum += a;
                    for ch in 0..3 {
                        rgb[ch] += a * p[ch] as f32;
                    }
                }
            }
            let colour = if alpha_sum > 0.0 {
                [to_u8(rgb[0] / alpha_sum), to_u8(rgb[1] / alpha_sum), to_u8(rgb[2] / alpha_sum)]
            } else {
                [0, 0, 0]
            };
            let c: Rgba = [colour[0], colour[1], colour[2], to_u8(alpha_sum * 255.0 / count)];
            for y in by..y_end {
                for x in bx..x_end {
                    out.set(x as i32, y as i32, c);
                }
            }
        }
    }
    out
}

/// A filter with its settings: one step of the effect pipeline. The pipeline runs its steps in order.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter {
    Sharpen,
    Blur,
    Outline(Rgba),
    DropShadow,
    Glow(Rgba),
    GradientMap(Rgba, Rgba),
    Noise(i32),
    Dither(i32),
    Pixelate(usize),
}

impl Filter {
    /// Applies this filter to `img`, with the settings it was made with.
    pub fn apply(self, img: &Image) -> Image {
        match self {
            Filter::Sharpen => convolve(img, &SHARPEN),
            Filter::Blur => convolve(img, &BLUR),
            Filter::Outline(c) => outline(img, c),
            Filter::DropShadow => drop_shadow(img, 1, 1),
            Filter::Glow(c) => glow(img, 2, c),
            Filter::GradientMap(dark, light) => gradient_map(img, dark, light),
            Filter::Noise(amount) => noise(img, amount),
            Filter::Dither(levels) => dither(img, levels),
            Filter::Pixelate(block) => pixelate(img, block),
        }
    }

    /// The name shown in the pipeline's list, with its settings.
    pub fn name(self) -> String {
        match self {
            Filter::Sharpen => "Sharpen".into(),
            Filter::Blur => "Blur".into(),
            Filter::Outline(_) => "Outline".into(),
            Filter::DropShadow => "Drop shadow".into(),
            Filter::Glow(_) => "Glow".into(),
            Filter::GradientMap(..) => "Gradient map".into(),
            Filter::Noise(amount) => format!("Noise, amount {amount}"),
            Filter::Dither(levels) => format!("Dither, {levels} levels"),
            Filter::Pixelate(block) => format!("Pixelate, {block} pixel blocks"),
        }
    }
}

/// Runs `steps` in order on `img`. With no steps the picture is returned unchanged.
pub fn run_pipeline(steps: &[Filter], img: &Image) -> Image {
    steps.iter().fold(img.clone(), |acc, step| step.apply(&acc))
}

/// Applies `f` to every pixel of `img`, keeping its size.
pub fn map_pixels(img: &Image, f: impl Fn(Rgba) -> Rgba) -> Image {
    let mut out = img.clone();
    out.map_pixels(f);
    out
}

/// Adds grain to each opaque pixel: every channel moves by up to `amount` either way (1 to 100).
/// The grain depends only on the position, so the same picture always gets the same grain.
pub fn noise(img: &Image, amount: i32) -> Image {
    let mut out = img.clone();
    let span = 2 * amount.clamp(0, 100) as u32 + 1;
    for y in 0..img.h {
        for x in 0..img.w {
            let p = img.get(x as i32, y as i32);
            if p[3] == 0 {
                continue;
            }
            let delta = (hash(x as u32, y as u32) % span) as i32 - amount;
            let shift = |v: u8| (v as i32 + delta).clamp(0, 255) as u8;
            out.set(x as i32, y as i32, [shift(p[0]), shift(p[1]), shift(p[2]), p[3]]);
        }
    }
    out
}

/// Fills the clear pixels that touch the artwork (up, down, left or right) with `colour`.
pub fn outline(img: &Image, colour: Rgba) -> Image {
    let mut out = img.clone();
    for y in 0..img.h as i32 {
        for x in 0..img.w as i32 {
            if img.get(x, y)[3] != 0 {
                continue;
            }
            let touches = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| img.get(x + dx, y + dy)[3] != 0);
            if touches {
                out.set(x, y, colour);
            }
        }
    }
    out
}

/// Puts a semi-transparent black shadow on the clear pixels where the artwork would fall when it is
/// moved by `(dx, dy)`. The artwork itself is not moved, and the shadow never covers it.
pub fn drop_shadow(img: &Image, dx: i32, dy: i32) -> Image {
    let shadow: Rgba = [0, 0, 0, 128];
    let mut out = img.clone();
    for y in 0..img.h as i32 {
        for x in 0..img.w as i32 {
            if img.get(x, y)[3] == 0 && img.get(x - dx, y - dy)[3] != 0 {
                out.set(x, y, shadow);
            }
        }
    }
    out
}

/// Fades a glow of `colour` out over `radius` clear pixels around the artwork. A pixel `d` steps
/// from the nearest artwork gets `(radius + 1 - d) / (radius + 1)` of the colour's alpha.
pub fn glow(img: &Image, radius: i32, colour: Rgba) -> Image {
    let mut out = img.clone();
    for y in 0..img.h as i32 {
        for x in 0..img.w as i32 {
            if img.get(x, y)[3] != 0 {
                continue;
            }
            let nearest = (1..=radius).find(|&d| (-d..=d).any(|dy| (-d..=d).any(|dx| img.get(x + dx, y + dy)[3] != 0)));
            if let Some(d) = nearest {
                let alpha = colour[3] as i32 * (radius + 1 - d) / (radius + 1);
                out.set(x, y, [colour[0], colour[1], colour[2], alpha as u8]);
            }
        }
    }
    out
}

/// Maps each pixel's brightness onto a ramp from `dark` (black) to `light` (white). Alpha is kept.
pub fn gradient_map(img: &Image, dark: Rgba, light: Rgba) -> Image {
    let mut out = img.clone();
    out.map_pixels(|p| {
        let t = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0;
        let mix = |a: u8, b: u8| to_u8(a as f32 + (b as f32 - a as f32) * t);
        [mix(dark[0], light[0]), mix(dark[1], light[1]), mix(dark[2], light[2]), p[3]]
    });
    out
}

/// Reduces each channel of the opaque pixels to `levels` steps (2 to 16), choosing the step for
/// each pixel by a 4 by 4 ordered (Bayer) pattern, so flat areas become a fine mix of two steps.
pub fn dither(img: &Image, levels: i32) -> Image {
    const BAYER: [[f32; 4]; 4] =
        [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];
    let levels = levels.clamp(2, 16) as f32;
    let step = 255.0 / (levels - 1.0);
    let mut out = img.clone();
    for y in 0..img.h {
        for x in 0..img.w {
            let p = img.get(x as i32, y as i32);
            if p[3] == 0 {
                continue;
            }
            let t = (BAYER[y % 4][x % 4] + 0.5) / 16.0;
            let q = |v: u8| to_u8((v as f32 / step + t).floor() * step);
            out.set(x as i32, y as i32, [q(p[0]), q(p[1]), q(p[2]), p[3]]);
        }
    }
    out
}

/// A small hash of a position, used for grain that looks random but repeats.
fn hash(x: u32, y: u32) -> u32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 12)
}

fn to_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::CLEAR;

    fn filled(w: usize, h: usize, c: Rgba) -> Image {
        let mut img = Image::new(w, h);
        img.map_pixels(|_| c);
        img
    }

    #[test]
    fn sharpen_keeps_a_uniform_opaque_image_unchanged() {
        let img = filled(4, 3, [40, 80, 120, 255]);
        assert_eq!(convolve(&img, &SHARPEN).to_pixels(), img.to_pixels());
    }

    #[test]
    fn blur_spreads_a_single_bright_pixel_to_its_neighbours() {
        let mut img = filled(3, 3, [0, 0, 0, 255]);
        img.set(1, 1, [255, 255, 255, 255]);
        let out = convolve(&img, &BLUR);
        // The centre keeps 4 of the 16 parts of the white.
        assert_eq!(out.get(1, 1), [64, 64, 64, 255]);
        // An edge pixel next to it gets 2 parts.
        assert_eq!(out.get(1, 0)[0], 32);
        assert_eq!(out.get(0, 0)[0], 16);
    }

    #[test]
    fn transparent_pixels_do_not_darken_their_opaque_neighbours() {
        let mut img = filled(3, 1, [200, 100, 50, 255]);
        img.set(0, 0, [0, 0, 0, 0]);
        let out = convolve(&img, &BLUR);
        assert_eq!(out.get(1, 0)[..3], [200, 100, 50], "colour is weighted by alpha, not pulled to black");
    }

    #[test]
    fn pixelate_averages_each_block() {
        let mut img = Image::new(4, 4);
        img.set(0, 0, [0, 0, 0, 255]);
        img.set(1, 0, [100, 0, 0, 255]);
        img.set(0, 1, [0, 100, 0, 255]);
        img.set(1, 1, [0, 0, 200, 255]);
        let out = pixelate(&img, 2);
        for y in 0..2 {
            for x in 0..2 {
                assert_eq!(out.get(x, y), [25, 25, 50, 255]);
            }
        }
        assert_eq!(out.get(2, 2), [0, 0, 0, 0], "an empty block stays empty");
    }

    #[test]
    fn noise_is_deterministic_and_keeps_alpha_and_clear_pixels() {
        let img = filled(4, 4, [100, 100, 100, 255]);
        let a = noise(&img, 20);
        assert_eq!(a.to_pixels(), noise(&img, 20).to_pixels(), "the same picture gets the same grain");
        assert!(a.pixels().all(|p| p[3] == 255 && p[0] == p[1] && p[1] == p[2] && p[0].abs_diff(100) <= 20));
        assert_ne!(a.to_pixels(), img.to_pixels(), "some pixels change");
        let clear = filled(2, 2, CLEAR);
        assert_eq!(noise(&clear, 50).to_pixels(), clear.to_pixels(), "clear pixels are left alone");
    }

    #[test]
    fn outline_marks_only_clear_pixels_next_to_artwork() {
        let mut img = Image::new(3, 3);
        img.set(1, 1, [9, 9, 9, 255]);
        let out = outline(&img, [255, 0, 0, 255]);
        assert_eq!(out.get(1, 0), [255, 0, 0, 255]);
        assert_eq!(out.get(0, 0), CLEAR, "a diagonal neighbour is not outlined");
        assert_eq!(out.get(1, 1), [9, 9, 9, 255], "artwork is kept");
    }

    #[test]
    fn drop_shadow_falls_down_and_right_behind_the_artwork() {
        let mut img = Image::new(3, 3);
        img.set(0, 0, [9, 9, 9, 255]);
        let out = drop_shadow(&img, 1, 1);
        assert_eq!(out.get(1, 1), [0, 0, 0, 128]);
        assert_eq!(out.get(0, 0), [9, 9, 9, 255], "the artwork is not covered");
        assert_eq!(out.get(2, 2), CLEAR, "only one step away");
    }

    #[test]
    fn glow_fades_with_distance_from_the_artwork() {
        let mut img = Image::new(5, 1);
        img.set(0, 0, [9, 9, 9, 255]);
        let out = glow(&img, 2, [255, 255, 0, 240]);
        assert_eq!(out.get(1, 0), [255, 255, 0, 160], "one step out gets two thirds of the alpha");
        assert_eq!(out.get(2, 0), [255, 255, 0, 80], "two steps out gets a third");
        assert_eq!(out.get(3, 0), CLEAR, "past the radius there is no glow");
    }

    #[test]
    fn gradient_map_runs_from_dark_to_light_and_keeps_alpha() {
        let dark = [10, 0, 0, 255];
        let light = [250, 200, 100, 255];
        let mut img = Image::new(3, 1);
        img.set(0, 0, [0, 0, 0, 128]);
        img.set(1, 0, [0, 0, 0, 255]);
        img.set(2, 0, [255, 255, 255, 255]);
        let out = gradient_map(&img, dark, light);
        assert_eq!(out.get(1, 0), dark);
        assert_eq!(out.get(2, 0), light);
        assert_eq!(out.get(0, 0)[3], 128, "alpha is kept");
    }

    #[test]
    fn dither_to_two_levels_mixes_flat_grey_half_and_half() {
        let flat = filled(4, 4, [128, 128, 128, 255]);
        let out = dither(&flat, 2);
        let whites = out.pixels().filter(|p| p[0] == 255).count();
        assert_eq!(whites, 8, "a half-grey block becomes half white");
        assert!(out.pixels().all(|p| p[0] == 0 || p[0] == 255));
        let black = filled(2, 2, [0, 0, 0, 255]);
        let white = filled(2, 2, [255, 255, 255, 255]);
        assert_eq!(dither(&black, 2).to_pixels(), black.to_pixels());
        assert_eq!(dither(&white, 2).to_pixels(), white.to_pixels());
    }

    #[test]
    fn an_identity_kernel_changes_nothing_and_a_box_kernel_averages() {
        let mut img = filled(3, 3, [10, 20, 30, 255]);
        img.set(1, 1, [200, 100, 50, 255]);
        let identity: Kernel = ([[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]], 1.0);
        assert_eq!(convolve(&img, &identity).to_pixels(), img.to_pixels());
        // The 3 by 3 box average of the centre: (8 * 10 + 200) / 9 = 31.1, so 31.
        let box_kernel: Kernel = ([[1.0; 3]; 3], 9.0);
        assert_eq!(convolve(&img, &box_kernel).get(1, 1)[0], 31);
    }

    #[test]
    fn a_pipeline_runs_its_steps_in_order() {
        let mut img = Image::new(5, 5);
        img.set(2, 2, [9, 9, 9, 255]);
        let red = [255, 0, 0, 255];
        let outline_then_shadow = run_pipeline(&[Filter::Outline(red), Filter::DropShadow], &img);
        assert_eq!(outline_then_shadow.to_pixels(), drop_shadow(&outline(&img, red), 1, 1).to_pixels());
        let shadow_then_outline = run_pipeline(&[Filter::DropShadow, Filter::Outline(red)], &img);
        assert_ne!(outline_then_shadow.to_pixels(), shadow_then_outline.to_pixels(), "the order changes the result");
    }

    #[test]
    fn an_empty_pipeline_changes_nothing_and_steps_have_names() {
        let img = filled(2, 2, [1, 2, 3, 255]);
        assert_eq!(run_pipeline(&[], &img).to_pixels(), img.to_pixels());
        assert_eq!(Filter::Noise(20).name(), "Noise, amount 20");
        assert_eq!(Filter::Dither(4).name(), "Dither, 4 levels");
        assert_eq!(Filter::Pixelate(8).name(), "Pixelate, 8 pixel blocks");
    }

    #[test]
    fn pixelate_handles_blocks_at_the_right_and_bottom_edges() {
        let mut img = filled(3, 3, [10, 20, 30, 255]);
        img.set(2, 2, [250, 250, 250, 255]);
        let out = pixelate(&img, 2);
        assert_eq!(out.get(2, 2), [250, 250, 250, 255], "a lone pixel in the corner block is its own average");
        assert_eq!(out.get(0, 0), [10, 20, 30, 255]);
    }
}
