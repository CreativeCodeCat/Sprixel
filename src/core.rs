//! Shared types used across the crate: colours, rectangles and pixel maths.

pub type Rgba = [u8; 4];

pub const CLEAR: Rgba = [0, 0, 0, 0];

/// Straight-alpha "source over destination".
pub fn over(d: Rgba, s: Rgba) -> Rgba {
    let sa = s[3] as u32;
    if sa == 255 || d[3] == 0 {
        return s;
    }
    if sa == 0 {
        return d;
    }
    let da = d[3] as u32 * (255 - sa) / 255;
    let oa = sa + da;
    let ch = |i: usize| ((s[i] as u32 * sa + d[i] as u32 * da) / oa) as u8;
    [ch(0), ch(1), ch(2), oa as u8]
}

/// How a layer's colours mix with the layers under it. The modes other than Normal use the usual
/// separable formulas, worked on each colour channel from 0 to 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColourDodge,
    ColourBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Addition,
    Subtract,
    Divide,
}

impl BlendMode {
    /// Every mode, in menu and file order.
    pub const ALL: [BlendMode; 15] = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::ColourDodge,
        BlendMode::ColourBurn,
        BlendMode::HardLight,
        BlendMode::SoftLight,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Addition,
        BlendMode::Subtract,
        BlendMode::Divide,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BlendMode::Normal => "Normal",
            BlendMode::Multiply => "Multiply",
            BlendMode::Screen => "Screen",
            BlendMode::Overlay => "Overlay",
            BlendMode::Darken => "Darken",
            BlendMode::Lighten => "Lighten",
            BlendMode::ColourDodge => "Colour Dodge",
            BlendMode::ColourBurn => "Colour Burn",
            BlendMode::HardLight => "Hard Light",
            BlendMode::SoftLight => "Soft Light",
            BlendMode::Difference => "Difference",
            BlendMode::Exclusion => "Exclusion",
            BlendMode::Addition => "Addition",
            BlendMode::Subtract => "Subtract",
            BlendMode::Divide => "Divide",
        }
    }

    /// The mode stored as `v` in a `.sprixel` file.
    pub fn from_u8(v: u8) -> Option<BlendMode> {
        Self::ALL.get(v as usize).copied()
    }

    /// The mode for an Aseprite layer's blend mode number. Aseprite's hue, saturation, colour and
    /// luminosity modes (12 to 15) have no match here, so they come in as Normal.
    pub fn from_aseprite(v: u16) -> BlendMode {
        match v {
            1..=11 => Self::ALL[v as usize],
            16 => BlendMode::Addition,
            17 => BlendMode::Subtract,
            18 => BlendMode::Divide,
            _ => BlendMode::Normal,
        }
    }

    /// The blended value of one channel: `b` the colour underneath, `s` the layer's, both 0 to 1.
    fn channel(self, b: f32, s: f32) -> f32 {
        let multiply = |b: f32, s: f32| b * s;
        let screen = |b: f32, s: f32| b + s - b * s;
        let hard_light = |b: f32, s: f32| if s <= 0.5 { multiply(b, 2.0 * s) } else { screen(b, 2.0 * s - 1.0) };
        match self {
            BlendMode::Normal => s,
            BlendMode::Multiply => multiply(b, s),
            BlendMode::Screen => screen(b, s),
            BlendMode::Overlay => hard_light(s, b),
            BlendMode::Darken => b.min(s),
            BlendMode::Lighten => b.max(s),
            BlendMode::ColourDodge => {
                if b <= 0.0 {
                    0.0
                } else if s >= 1.0 {
                    1.0
                } else {
                    (b / (1.0 - s)).min(1.0)
                }
            }
            BlendMode::ColourBurn => {
                if b >= 1.0 {
                    1.0
                } else if s <= 0.0 {
                    0.0
                } else {
                    1.0 - ((1.0 - b) / s).min(1.0)
                }
            }
            BlendMode::HardLight => hard_light(b, s),
            BlendMode::SoftLight => {
                if s <= 0.5 {
                    b - (1.0 - 2.0 * s) * b * (1.0 - b)
                } else {
                    let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                    b + (2.0 * s - 1.0) * (d - b)
                }
            }
            BlendMode::Difference => (b - s).abs(),
            BlendMode::Exclusion => b + s - 2.0 * b * s,
            BlendMode::Addition => (b + s).min(1.0),
            BlendMode::Subtract => (b - s).max(0.0),
            BlendMode::Divide => {
                if s <= 0.0 {
                    if b > 0.0 {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    (b / s).min(1.0)
                }
            }
        }
    }
}

/// `s` composited onto `d` with blend `mode`. Where `d` is clear there is nothing to blend with, so the
/// layer's own colour shows; Normal is `over`.
pub fn blend(d: Rgba, s: Rgba, mode: BlendMode) -> Rgba {
    if mode == BlendMode::Normal || d[3] == 0 || s[3] == 0 {
        return over(d, s);
    }
    let a_s = s[3] as f32 / 255.0;
    let a_b = d[3] as f32 / 255.0;
    let a_o = a_s + a_b * (1.0 - a_s);
    let mut out = [0u8; 4];
    for i in 0..3 {
        let (cs, cb) = (s[i] as f32 / 255.0, d[i] as f32 / 255.0);
        let mixed = (1.0 - a_b) * cs + a_b * mode.channel(cb, cs).clamp(0.0, 1.0);
        let co = a_s * mixed + a_b * cb * (1.0 - a_s);
        out[i] = (co / a_o * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    out[3] = (a_o * 255.0).round() as u8;
    out
}

/// Integer rectangle in document coordinates.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct IRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl IRect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    /// Inclusive rectangle spanning two corner points.
    pub fn from_points(a: (i32, i32), b: (i32, i32)) -> Self {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        Self::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1)
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn intersect(&self, o: &IRect) -> IRect {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = (self.x + self.w).min(o.x + o.w);
        let y1 = (self.y + self.h).min(o.y + o.h);
        IRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.right() && py < self.bottom()
    }
    pub fn inset(&self, d: i32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - 2 * d).max(0), (self.h - 2 * d).max(0))
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
}

/// Linear mix of two 0xRRGGBB colours; `a` is the weight of `src` (0..=255).
#[inline]
pub fn mix(dst: u32, src: u32, a: u32) -> u32 {
    if a == 0 {
        return dst;
    }
    if a >= 255 {
        return src;
    }
    let ia = 255 - a;
    let r = (((src >> 16) & 255) * a + ((dst >> 16) & 255) * ia) / 255;
    let g = (((src >> 8) & 255) * a + ((dst >> 8) & 255) * ia) / 255;
    let b = ((src & 255) * a + (dst & 255) * ia) / 255;
    (r << 16) | (g << 8) | b
}

pub fn rgba_to_u32(c: [u8; 4]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32
}

#[cfg(test)]
mod blend_tests {
    use super::*;

    const RED: Rgba = [200, 40, 40, 255];

    #[test]
    fn normal_blending_is_over() {
        for s in [[10, 20, 30, 128], [10, 20, 30, 255], [0, 0, 0, 0]] {
            assert_eq!(blend(RED, s, BlendMode::Normal), over(RED, s));
        }
    }

    #[test]
    fn the_modes_mix_as_expected_over_an_opaque_colour() {
        assert_eq!(blend(RED, [255, 255, 255, 255], BlendMode::Multiply), RED, "multiplying by white keeps it");
        assert_eq!(blend(RED, [0, 0, 0, 255], BlendMode::Screen), RED, "screening black keeps it");
        assert_eq!(blend(RED, [0, 0, 0, 255], BlendMode::Multiply), [0, 0, 0, 255]);
        assert_eq!(blend(RED, RED, BlendMode::Difference), [0, 0, 0, 255]);
        assert_eq!(blend(RED, [100, 100, 100, 255], BlendMode::Darken), [100, 40, 40, 255]);
        assert_eq!(blend(RED, [100, 100, 100, 255], BlendMode::Lighten), [200, 100, 100, 255]);
        assert_eq!(blend(RED, [100, 100, 100, 255], BlendMode::Addition), [255, 140, 140, 255]);
        assert_eq!(blend(RED, [100, 100, 100, 255], BlendMode::Subtract), [100, 0, 0, 255]);
    }

    #[test]
    fn a_blended_layer_over_nothing_shows_its_own_colour_and_half_opacity_mixes_halfway() {
        let s = [0, 0, 0, 255];
        assert_eq!(blend([0, 0, 0, 0], s, BlendMode::Screen), s);
        let half = blend([200, 200, 200, 255], [0, 0, 0, 128], BlendMode::Multiply);
        assert!((99..=101).contains(&half[0]), "{half:?}");
        assert_eq!(half[3], 255);
    }

    #[test]
    fn blend_modes_round_trip_their_file_numbers_and_map_from_aseprite() {
        for (i, m) in BlendMode::ALL.iter().enumerate() {
            assert_eq!(BlendMode::from_u8(i as u8), Some(*m));
            assert_eq!(*m as u8, i as u8);
        }
        assert_eq!(BlendMode::from_u8(99), None);
        assert_eq!(BlendMode::from_aseprite(1), BlendMode::Multiply);
        assert_eq!(BlendMode::from_aseprite(11), BlendMode::Exclusion);
        assert_eq!(BlendMode::from_aseprite(13), BlendMode::Normal, "the colour-space modes have no match");
        assert_eq!(BlendMode::from_aseprite(18), BlendMode::Divide);
    }
}
