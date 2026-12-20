//! Colour profile conversion for imported PNG files, to sRGB.
//!
//! Handles RGB profiles that describe their colours with three colorants and three tone curves,
//! which covers sRGB, Display P3, Adobe RGB and most other camera and display profiles. Profiles
//! that use lookup tables, grey or other colour spaces are not converted: their pixels are kept as
//! they are.

use crate::core::Rgba;

/// Linear sRGB to CIE XYZ under D50, the white point ICC profiles use to connect colour spaces.
const SRGB_TO_XYZ_D50: [[f64; 3]; 3] =
    [[0.4360747, 0.3850649, 0.1430804], [0.2225045, 0.7168786, 0.0606169], [0.0139322, 0.0971045, 0.7141733]];

/// A tone curve from device values to linear light.
enum Curve {
    /// Samples spread evenly over 0 to 1.
    Table(Vec<f64>),
    /// A parametric curve of the given ICC function type (0 to 4).
    Para { kind: u16, p: Vec<f64> },
}

impl Curve {
    fn eval(&self, x: f64) -> f64 {
        let y = match self {
            Curve::Table(t) => {
                let pos = x.clamp(0.0, 1.0) * (t.len() - 1) as f64;
                let i = pos.floor() as usize;
                let j = (i + 1).min(t.len() - 1);
                let f = pos - i as f64;
                t[i] * (1.0 - f) + t[j] * f
            }
            Curve::Para { kind, p } => para(*kind, p, x),
        };
        y.clamp(0.0, 1.0)
    }
}

fn para(kind: u16, p: &[f64], x: f64) -> f64 {
    let g = p[0];
    let lin = |a: f64, b: f64, x: f64| (a * x + b).max(0.0).powf(g);
    match kind {
        0 => x.max(0.0).powf(g),
        1 => {
            let (a, b) = (p[1], p[2]);
            if x >= -b / a {
                lin(a, b, x)
            } else {
                0.0
            }
        }
        2 => {
            let (a, b, c) = (p[1], p[2], p[3]);
            if x >= -b / a {
                lin(a, b, x) + c
            } else {
                c
            }
        }
        3 => {
            let (a, b, c, d) = (p[1], p[2], p[3], p[4]);
            if x >= d {
                lin(a, b, x)
            } else {
                c * x
            }
        }
        _ => {
            let (a, b, c, d, e, f) = (p[1], p[2], p[3], p[4], p[5], p[6]);
            if x >= d {
                lin(a, b, x) + e
            } else {
                c * x + f
            }
        }
    }
}

/// An RGB profile: the colorants as columns of a matrix into XYZ (D50), and one curve per channel.
pub struct RgbProfile {
    matrix: [[f64; 3]; 3],
    curves: [Curve; 3],
}

fn be32(p: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(p.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn s15(p: &[u8], at: usize) -> Option<f64> {
    Some(be32(p, at)? as i32 as f64 / 65536.0)
}

/// The data of the tag with signature `sig`, found through the profile's tag table.
fn tag<'a>(p: &'a [u8], sig: &[u8]) -> Option<&'a [u8]> {
    let count = be32(p, 128)? as usize;
    for i in 0..count {
        let e = 132 + i * 12;
        if p.get(e..e + 4)? != sig {
            continue;
        }
        let (off, len) = (be32(p, e + 4)? as usize, be32(p, e + 8)? as usize);
        return p.get(off..off.checked_add(len)?);
    }
    None
}

fn xyz(p: &[u8]) -> Option<[f64; 3]> {
    if p.get(0..4)? != b"XYZ " {
        return None;
    }
    Some([s15(p, 8)?, s15(p, 12)?, s15(p, 16)?])
}

fn curve(p: &[u8]) -> Option<Curve> {
    match p.get(0..4)? {
        b"curv" => match be32(p, 8)? {
            // An empty curve is a straight line.
            0 => Some(Curve::Para { kind: 0, p: vec![1.0] }),
            1 => {
                let g = u16::from_be_bytes(p.get(12..14)?.try_into().ok()?) as f64 / 256.0;
                Some(Curve::Para { kind: 0, p: vec![g] })
            }
            n => {
                let bytes = p.get(12..12usize.checked_add(2 * n as usize)?)?;
                let table = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c) as f64 / 65535.0);
                Some(Curve::Table(table.collect()))
            }
        },
        b"para" => {
            let kind = u16::from_be_bytes(p.get(8..10)?.try_into().ok()?);
            let n = match kind {
                0 => 1,
                1 => 3,
                2 => 4,
                3 => 5,
                4 => 7,
                _ => return None,
            };
            let params = (0..n).map(|i| s15(p, 12 + 4 * i)).collect::<Option<Vec<f64>>>()?;
            Some(Curve::Para { kind, p: params })
        }
        _ => None,
    }
}

/// Reads an RGB matrix/TRC profile. Returns None for any other kind of profile.
pub fn parse(p: &[u8]) -> Option<RgbProfile> {
    if p.get(16..20)? != b"RGB " || p.get(20..24)? != b"XYZ " {
        return None;
    }
    let r = xyz(tag(p, b"rXYZ")?)?;
    let g = xyz(tag(p, b"gXYZ")?)?;
    let b = xyz(tag(p, b"bXYZ")?)?;
    let matrix = [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]];
    let curves = [curve(tag(p, b"rTRC")?)?, curve(tag(p, b"gTRC")?)?, curve(tag(p, b"bTRC")?)?];
    Some(RgbProfile { matrix, curves })
}

fn mul(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

fn invert(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let [[a, b, c], [d, e, f], [g, h, i]] = m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    [
        [(e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det],
        [(f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det],
        [(d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det],
    ]
}

/// The sRGB transfer function, from linear light to a 0 to 255 value.
fn encode(l: f64) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let v = if l <= 0.0031308 { 12.92 * l } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0).round() as u8
}

/// Converts `px` from `profile` to sRGB in place. The alpha channel is not changed.
pub fn to_srgb(profile: &RgbProfile, px: &mut [Rgba]) {
    let lut: [[f64; 256]; 3] =
        std::array::from_fn(|c| std::array::from_fn(|v| profile.curves[c].eval(v as f64 / 255.0)));
    let back = invert(SRGB_TO_XYZ_D50);
    for p in px.iter_mut() {
        let lin = [lut[0][p[0] as usize], lut[1][p[1] as usize], lut[2][p[2] as usize]];
        let out = mul(back, mul(profile.matrix, lin));
        for (v, o) in p[..3].iter_mut().zip(out) {
            *v = encode(o);
        }
    }
}

/// Converts `px` from the profile in `icc` to sRGB. Returns false, and leaves `px` alone, when the
/// profile is one this module does not handle.
pub fn convert(icc: &[u8], px: &mut [Rgba]) -> bool {
    match parse(icc) {
        Some(profile) => {
            to_srgb(&profile, px);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sRGB primaries under D50, one column per colorant.
    const SRGB_COLORANTS: [[f64; 3]; 3] =
        [[0.4360747, 0.2225045, 0.0139322], [0.3850649, 0.7168786, 0.0971045], [0.1430804, 0.0606169, 0.7141733]];

    /// A profile with the given colorants and the same curve for each channel.
    fn profile(colorants: [[f64; 3]; 3], curve: &[u8]) -> Vec<u8> {
        let xyz_tag = |c: [f64; 3]| {
            let mut t = b"XYZ \0\0\0\0".to_vec();
            for v in c {
                t.extend(((v * 65536.0).round() as i32).to_be_bytes());
            }
            t
        };
        let mut tags: Vec<(&[u8], Vec<u8>)> = vec![
            (&b"rXYZ"[..], xyz_tag(colorants[0])),
            (&b"gXYZ"[..], xyz_tag(colorants[1])),
            (&b"bXYZ"[..], xyz_tag(colorants[2])),
        ];
        for name in [&b"rTRC"[..], b"gTRC", b"bTRC"] {
            tags.push((name, curve.to_vec()));
        }
        let mut out = vec![0u8; 128];
        out[16..20].copy_from_slice(b"RGB ");
        out[20..24].copy_from_slice(b"XYZ ");
        out.extend((tags.len() as u32).to_be_bytes());
        let mut data_at = 132 + 12 * tags.len();
        let mut data = Vec::new();
        for (sig, body) in &tags {
            out.extend_from_slice(sig);
            out.extend((data_at as u32).to_be_bytes());
            out.extend((body.len() as u32).to_be_bytes());
            data_at += body.len();
            data.extend_from_slice(body);
        }
        out.extend(data);
        out
    }

    /// The sRGB curve, as a parametric type 3 curve.
    fn srgb_curve() -> Vec<u8> {
        let mut t = b"para\0\0\0\0\0\x03\0\0".to_vec();
        for v in [2.4_f64, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045] {
            t.extend(((v * 65536.0).round() as i32).to_be_bytes());
        }
        t
    }

    /// A pure gamma curve, as a one-entry 'curv' tag.
    fn gamma_curve(g: f64) -> Vec<u8> {
        let mut t = b"curv\0\0\0\0\0\0\0\x01".to_vec();
        t.extend(((g * 256.0).round() as u16).to_be_bytes());
        t.extend([0, 0]);
        t
    }

    #[test]
    fn an_srgb_profile_leaves_colours_almost_unchanged() {
        let icc = profile(SRGB_COLORANTS, &srgb_curve());
        let mut px: Vec<Rgba> =
            (0..=255).step_by(17).flat_map(|r| (0..=255).step_by(51).map(move |g| [r, g, 128, 255])).collect();
        let before = px.clone();
        assert!(convert(&icc, &mut px));
        for (a, b) in px.iter().zip(&before) {
            for c in 0..3 {
                assert!((a[c] as i32 - b[c] as i32).abs() <= 1, "{a:?} vs {b:?}");
            }
            assert_eq!(a[3], b[3], "alpha is kept");
        }
    }

    #[test]
    fn a_gamma_22_profile_brightens_its_midtones_into_srgb() {
        // Device 128 is linear 0.2192 at gamma 2.2, which sRGB stores as 129.
        let icc = profile(SRGB_COLORANTS, &gamma_curve(2.2));
        let mut px = vec![[128, 128, 128, 255], [0, 0, 0, 255], [255, 255, 255, 255]];
        assert!(convert(&icc, &mut px));
        assert!((128..=130).contains(&px[0][0]), "{:?}", px[0]);
        assert_eq!(px[0][0], px[0][1]);
        assert_eq!(px[0][1], px[0][2], "greys stay grey");
        assert_eq!(px[1], [0, 0, 0, 255]);
        assert_eq!(px[2], [255, 255, 255, 255]);
    }

    #[test]
    fn the_srgb_curve_decodes_to_linear_light() {
        let profile = parse(&profile(SRGB_COLORANTS, &srgb_curve())).unwrap();
        // 128 / 255 is about 0.502, and sRGB decodes it to about 0.2158.
        assert!((profile.curves[0].eval(128.0 / 255.0) - 0.2158).abs() < 0.001);
    }

    #[test]
    fn profiles_this_module_does_not_handle_are_left_alone() {
        let mut grey = profile(SRGB_COLORANTS, &srgb_curve());
        grey[16..20].copy_from_slice(b"GRAY");
        let mut px = vec![[10, 20, 30, 40]];
        assert!(!convert(&grey, &mut px));
        assert!(!convert(b"not a profile at all, just some bytes", &mut px));
        assert_eq!(px, vec![[10, 20, 30, 40]]);
    }

    #[test]
    fn a_matrix_inverse_multiplies_back_to_the_identity() {
        let m = invert(SRGB_TO_XYZ_D50);
        let columns = (0..3).map(|i| -> [f64; 3] { std::array::from_fn(|r| SRGB_TO_XYZ_D50[r][i]) });
        for (i, col) in columns.enumerate() {
            for (r, v) in mul(m, col).iter().enumerate() {
                assert!((v - if r == i { 1.0 } else { 0.0 }).abs() < 1e-6);
            }
        }
    }
}
