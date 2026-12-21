//! Colour adjustments for pixels: invert, desaturate, brightness, contrast, hue, saturation, gamma and
//! posterize. Each one changes the red, green and blue of a pixel and keeps its alpha. The amounts come
//! from the dialogs, and the picked pixels are blended back by their selection weight elsewhere.

use crate::core::Rgba;
use crate::palette::{hsv_to_rgb, rgb_to_hsv};

/// Which adjustment a dialog sets up, and the amount it takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Brightness,
    Contrast,
    Hue,
    Saturation,
    Gamma,
    Posterize,
}

impl Kind {
    /// The amount's range: brightness, contrast and saturation -100 to 100, hue -180 to 180, gamma 10 to 300
    /// (percent), and posterize 2 to 256 levels.
    pub fn range(self) -> (i32, i32) {
        match self {
            Kind::Brightness | Kind::Contrast | Kind::Saturation => (-100, 100),
            Kind::Hue => (-180, 180),
            Kind::Gamma => (10, 300),
            Kind::Posterize => (2, 256),
        }
    }

    /// The amount a dialog starts with: no change.
    pub fn neutral(self) -> i32 {
        match self {
            Kind::Gamma => 100,
            Kind::Posterize => 256,
            _ => 0,
        }
    }

    pub fn apply(self, amount: i32, c: Rgba) -> Rgba {
        match self {
            Kind::Brightness => brightness(c, amount),
            Kind::Contrast => contrast(c, amount),
            Kind::Hue => hue(c, amount as f32),
            Kind::Saturation => saturation(c, amount),
            Kind::Gamma => gamma(c, amount),
            Kind::Posterize => posterize(c, amount),
        }
    }
}

/// Applies `f` to the colour, leaving the alpha and fully transparent pixels as they are.
fn on_rgb(c: Rgba, f: impl Fn([u8; 3]) -> [u8; 3]) -> Rgba {
    if c[3] == 0 {
        return c;
    }
    let [r, g, b] = f([c[0], c[1], c[2]]);
    [r, g, b, c[3]]
}

fn clamp8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

pub fn invert(c: Rgba) -> Rgba {
    on_rgb(c, |[r, g, b]| [255 - r, 255 - g, 255 - b])
}

/// Replaces each colour by its brightness (Rec. 601 luma), so it turns grey.
pub fn desaturate(c: Rgba) -> Rgba {
    on_rgb(c, |[r, g, b]| {
        let y = clamp8(0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32);
        [y, y, y]
    })
}

/// Adds `amount` percent of the full range to every channel.
pub fn brightness(c: Rgba, amount: i32) -> Rgba {
    let d = amount as f32 * 2.55;
    on_rgb(c, |rgb| rgb.map(|v| clamp8(v as f32 + d)))
}

/// Stretches the channels away from (or towards) mid grey by `amount` percent.
pub fn contrast(c: Rgba, amount: i32) -> Rgba {
    // The classic contrast curve: 0 leaves the picture alone, 100 is the steepest.
    let a = (amount as f32 * 2.55).clamp(-255.0, 255.0);
    let f = 259.0 * (a + 255.0) / (255.0 * (259.0 - a));
    on_rgb(c, |rgb| rgb.map(|v| clamp8(f * (v as f32 - 128.0) + 128.0)))
}

/// Turns the hue by `degrees`, keeping saturation and value.
pub fn hue(c: Rgba, degrees: f32) -> Rgba {
    on_rgb(c, |[r, g, b]| {
        let (h, s, v) = rgb_to_hsv([r, g, b, 255]);
        let [r, g, b, _] = hsv_to_rgb(h + degrees, s, v, 255);
        [r, g, b]
    })
}

/// Changes the saturation by `amount` percent: -100 greys the colour, +100 doubles its chroma.
pub fn saturation(c: Rgba, amount: i32) -> Rgba {
    let k = (1.0 + amount as f32 / 100.0).max(0.0);
    on_rgb(c, |[r, g, b]| {
        let (h, s, v) = rgb_to_hsv([r, g, b, 255]);
        let [r, g, b, _] = hsv_to_rgb(h, (s * k).clamp(0.0, 1.0), v, 255);
        [r, g, b]
    })
}

/// Gamma correction with `percent` / 100: above 100 lifts the midtones, below 100 darkens them.
pub fn gamma(c: Rgba, percent: i32) -> Rgba {
    let exponent = 100.0 / percent.max(1) as f32;
    on_rgb(c, |rgb| rgb.map(|v| clamp8(255.0 * (v as f32 / 255.0).powf(exponent))))
}

/// Adds an offset to each channel: red, green and blue, each from -100 to 100 (255 is 100).
pub fn balance(c: Rgba, offsets: [i32; 3]) -> Rgba {
    on_rgb(c, |rgb| std::array::from_fn(|i| clamp8(rgb[i] as f32 + offsets[i] as f32 * 2.55)))
}

/// Keeps `levels` evenly spaced steps of each channel (2 to 256), so 256 leaves the picture alone.
pub fn posterize(c: Rgba, levels: i32) -> Rgba {
    let steps = (levels.clamp(2, 256) - 1) as f32;
    on_rgb(c, |rgb| rgb.map(|v| clamp8((v as f32 / 255.0 * steps).round() / steps * 255.0)))
}

/// Blends `new` over `old` by `weight` (0 keeps `old`, 255 is all `new`), for feathered edges.
pub fn blend(old: Rgba, new: Rgba, weight: u8) -> Rgba {
    if weight == 255 {
        return new;
    }
    let w = weight as f32 / 255.0;
    let mix = |a: u8, b: u8| clamp8(a as f32 + (b as f32 - a as f32) * w);
    [mix(old[0], new[0]), mix(old[1], new[1]), mix(old[2], new[2]), old[3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invert_flips_the_colour_and_keeps_alpha() {
        assert_eq!(invert([10, 200, 0, 128]), [245, 55, 255, 128]);
    }

    #[test]
    fn transparent_pixels_are_left_alone() {
        assert_eq!(invert([10, 20, 30, 0]), [10, 20, 30, 0]);
        assert_eq!(brightness([10, 20, 30, 0], 50), [10, 20, 30, 0]);
    }

    #[test]
    fn desaturate_makes_grey_from_brightness() {
        let g = desaturate([255, 0, 0, 255]);
        assert_eq!(g, [76, 76, 76, 255]);
        let w = desaturate([255, 255, 255, 255]);
        assert_eq!(w, [255, 255, 255, 255]);
    }

    #[test]
    fn brightness_moves_every_channel_and_clamps() {
        // Ten percent of the range is 25.5, which rounds up.
        assert_eq!(brightness([100, 100, 100, 255], 10), [126, 126, 126, 255]);
        assert_eq!(brightness([250, 5, 100, 255], 100), [255, 255, 255, 255]);
        assert_eq!(brightness([250, 5, 100, 255], -100), [0, 0, 0, 255]);
    }

    #[test]
    fn contrast_zero_changes_nothing_and_positive_spreads_out() {
        assert_eq!(contrast([60, 128, 200, 255], 0), [60, 128, 200, 255]);
        let c = contrast([100, 128, 160, 255], 100);
        assert!(c[0] < 100 && c[2] > 160, "got {c:?}");
        assert_eq!(c[1], 128, "mid grey stays put");
    }

    #[test]
    fn hue_zero_changes_nothing_and_a_third_turn_moves_red_to_green() {
        assert_eq!(hue([200, 40, 90, 255], 0.0), [200, 40, 90, 255]);
        let g = hue([255, 0, 0, 255], 120.0);
        assert_eq!(g, [0, 255, 0, 255]);
    }

    #[test]
    fn saturation_minus_one_hundred_greys_and_zero_keeps_colour() {
        assert_eq!(saturation([200, 40, 90, 255], 0), [200, 40, 90, 255]);
        let grey = saturation([200, 40, 90, 255], -100);
        assert_eq!(grey[0], grey[1]);
        assert_eq!(grey[1], grey[2]);
    }

    #[test]
    fn gamma_one_hundred_changes_nothing_and_above_lifts_midtones() {
        assert_eq!(gamma([0, 128, 255, 255], 100), [0, 128, 255, 255]);
        let lifted = gamma([0, 128, 255, 255], 200);
        assert!(lifted[1] > 128);
        assert_eq!(lifted[0], 0);
        assert_eq!(lifted[2], 255);
    }

    #[test]
    fn blend_keeps_old_at_zero_and_new_at_full_weight() {
        let old = [0, 0, 0, 255];
        let new = [200, 100, 50, 255];
        assert_eq!(blend(old, new, 0), old);
        assert_eq!(blend(old, new, 255), new);
        assert_eq!(blend(old, new, 128)[0], 100);
    }

    #[test]
    fn kind_apply_matches_the_functions() {
        let c = [10, 20, 30, 255];
        assert_eq!(Kind::Brightness.apply(20, c), brightness(c, 20));
        assert_eq!(Kind::Hue.apply(30, c), hue(c, 30.0));
        assert_eq!(Kind::Gamma.apply(100, c), c);
    }

    #[test]
    fn balance_adds_each_channel_offset_and_keeps_alpha() {
        assert_eq!(balance([100, 100, 100, 80], [100, -100, 0]), [255, 0, 100, 80]);
        assert_eq!(balance([10, 20, 30, 255], [0, 0, 0]), [10, 20, 30, 255]);
    }

    #[test]
    fn posterize_snaps_channels_to_levels_and_keeps_alpha() {
        // Two levels per channel: values snap to 0 or 255.
        assert_eq!(posterize([128, 127, 255, 90], 2), [255, 0, 255, 90]);
        // 256 levels is the identity.
        let c = [12, 200, 77, 130];
        assert_eq!(posterize(c, 256), c);
        assert_eq!(Kind::Posterize.apply(Kind::Posterize.neutral(), c), c);
    }
}
