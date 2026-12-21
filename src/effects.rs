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

fn to_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(w: usize, h: usize, c: Rgba) -> Image {
        let mut img = Image::new(w, h);
        img.px.iter_mut().for_each(|p| *p = c);
        img
    }

    #[test]
    fn sharpen_keeps_a_uniform_opaque_image_unchanged() {
        let img = filled(4, 3, [40, 80, 120, 255]);
        assert_eq!(convolve(&img, &SHARPEN).px, img.px);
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
    fn pixelate_handles_blocks_at_the_right_and_bottom_edges() {
        let mut img = filled(3, 3, [10, 20, 30, 255]);
        img.set(2, 2, [250, 250, 250, 255]);
        let out = pixelate(&img, 2);
        assert_eq!(out.get(2, 2), [250, 250, 250, 255], "a lone pixel in the corner block is its own average");
        assert_eq!(out.get(0, 0), [10, 20, 30, 255]);
    }
}
