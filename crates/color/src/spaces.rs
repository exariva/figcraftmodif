//! Colour spaces and measures beyond the ones in the crate root: CMYK, CIE LAB (D50), the CIEDE2000 colour
//! difference, a colour from a temperature in kelvin, and the nearest design name of a colour. Plain maths on
//! [`Color`], used by the palette panel's inspector, its extraction and its contrast fix.
//!
//! CMYK here is the plain conversion from RGB (no printer profile), as every screen colour picker has it.

use std::sync::OnceLock;

use crate::{Color, Oklch};

/// A colour in CMYK, each channel 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cmyk {
    pub c: f32,
    pub m: f32,
    pub y: f32,
    pub k: f32,
}

impl Cmyk {
    pub fn from_color(c: Color) -> Self {
        let k = 1.0 - c.r.max(c.g).max(c.b);
        if k >= 1.0 - 1e-6 {
            return Cmyk { c: 0.0, m: 0.0, y: 0.0, k: 1.0 };
        }
        let d = 1.0 - k;
        Cmyk { c: (1.0 - c.r - k) / d, m: (1.0 - c.g - k) / d, y: (1.0 - c.b - k) / d, k }
    }

    pub fn to_color(self) -> Color {
        let k = 1.0 - self.k.clamp(0.0, 1.0);
        let ch = |v: f32| (1.0 - v.clamp(0.0, 1.0)) * k;
        Color::new(ch(self.c), ch(self.m), ch(self.y), 1.0)
    }
}

/// A colour in CIE LAB with the D50 white (lightness 0 to 100).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

const WHITE_D50: [f64; 3] = [0.96422, 1.0, 0.82521];
const EPS: f64 = 216.0 / 24389.0;
const KAPPA: f64 = 24389.0 / 27.0;

fn to_linear(c: f32) -> f64 {
    let c = f64::from(c);
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(v: f64) -> f32 {
    let v = v.clamp(0.0, 1.0);
    (if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) as f32
}

impl Lab {
    pub fn from_color(c: Color) -> Self {
        let (r, g, b) = (to_linear(c.r), to_linear(c.g), to_linear(c.b));
        // sRGB (D65) to XYZ, then Bradford to the D50 white.
        let x = 0.4124564 * r + 0.3575761 * g + 0.1804375 * b;
        let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
        let z = 0.0193339 * r + 0.1191920 * g + 0.9503041 * b;
        let xd = 1.0478112 * x + 0.0228866 * y - 0.0501270 * z;
        let yd = 0.0295424 * x + 0.9904844 * y - 0.0170491 * z;
        let zd = -0.0092345 * x + 0.0150436 * y + 0.7521316 * z;
        let f = |t: f64| if t > EPS { t.cbrt() } else { (KAPPA * t + 16.0) / 116.0 };
        let (fx, fy, fz) = (f(xd / WHITE_D50[0]), f(yd / WHITE_D50[1]), f(zd / WHITE_D50[2]));
        Lab { l: (116.0 * fy - 16.0) as f32, a: (500.0 * (fx - fy)) as f32, b: (200.0 * (fy - fz)) as f32 }
    }

    /// The sRGB colour of this LAB colour (channels held to 0..1: see [`Lab::in_gamut`]).
    pub fn to_color(self) -> Color {
        let [r, g, b] = self.linear_rgb();
        Color::new(from_linear(r), from_linear(g), from_linear(b), 1.0)
    }

    /// Whether the colour can be shown in sRGB without being clipped.
    pub fn in_gamut(self) -> bool {
        self.linear_rgb().iter().all(|v| (-0.0005..=1.0005).contains(v))
    }

    fn linear_rgb(self) -> [f64; 3] {
        let fy = (f64::from(self.l) + 16.0) / 116.0;
        let fx = fy + f64::from(self.a) / 500.0;
        let fz = fy - f64::from(self.b) / 200.0;
        let inv = |t: f64| {
            let t3 = t * t * t;
            if t3 > EPS { t3 } else { (116.0 * t - 16.0) / KAPPA }
        };
        let yr = if f64::from(self.l) > KAPPA * EPS { fy * fy * fy } else { f64::from(self.l) / KAPPA };
        let (xd, yd, zd) = (inv(fx) * WHITE_D50[0], yr * WHITE_D50[1], inv(fz) * WHITE_D50[2]);
        // Back from D50 to D65, then XYZ to linear sRGB.
        let x = 0.9555766 * xd - 0.0230393 * yd + 0.0631636 * zd;
        let y = -0.0282895 * xd + 1.0099416 * yd + 0.0210077 * zd;
        let z = 0.0122982 * xd - 0.0204830 * yd + 1.3299098 * zd;
        [3.2404542 * x - 1.5371385 * y - 0.4985314 * z, -0.9692660 * x + 1.8760108 * y + 0.0415560 * z, 0.0556434 * x - 0.2040259 * y + 1.0572252 * z]
    }
}

/// The CIEDE2000 difference between two colours: 0 for the same colour, about 1 for a difference the eye barely
/// sees, 2 to 10 for colours that look close, above 50 for opposites.
pub fn delta_e2000(a: Lab, b: Lab) -> f32 {
    let (l1, a1, b1) = (f64::from(a.l), f64::from(a.a), f64::from(a.b));
    let (l2, a2, b2) = (f64::from(b.l), f64::from(b.a), f64::from(b.b));
    let (c1, c2) = (a1.hypot(b1), a2.hypot(b2));
    let cbar7 = ((c1 + c2) / 2.0).powi(7);
    let g = 0.5 * (1.0 - (cbar7 / (cbar7 + 25f64.powi(7))).sqrt());
    let (a1p, a2p) = ((1.0 + g) * a1, (1.0 + g) * a2);
    let (c1p, c2p) = (a1p.hypot(b1), a2p.hypot(b2));
    let hue = |b: f64, a: f64| if b == 0.0 && a == 0.0 { 0.0 } else { b.atan2(a).to_degrees().rem_euclid(360.0) };
    let (h1p, h2p) = (hue(b1, a1p), hue(b2, a2p));
    let dl = l2 - l1;
    let dc = c2p - c1p;
    let dh = if c1p * c2p == 0.0 {
        0.0
    } else {
        let d = h2p - h1p;
        if d.abs() <= 180.0 {
            d
        } else if d > 180.0 {
            d - 360.0
        } else {
            d + 360.0
        }
    };
    let dhp = 2.0 * (c1p * c2p).sqrt() * (dh.to_radians() / 2.0).sin();
    let lbar = (l1 + l2) / 2.0;
    let cbarp = (c1p + c2p) / 2.0;
    let hbarp = if c1p * c2p == 0.0 {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        (h1p + h2p) / 2.0
    } else if h1p + h2p < 360.0 {
        (h1p + h2p + 360.0) / 2.0
    } else {
        (h1p + h2p - 360.0) / 2.0
    };
    let t = 1.0 - 0.17 * (hbarp - 30.0).to_radians().cos() + 0.24 * (2.0 * hbarp).to_radians().cos() + 0.32 * (3.0 * hbarp + 6.0).to_radians().cos()
        - 0.20 * (4.0 * hbarp - 63.0).to_radians().cos();
    let dtheta = 30.0 * (-((hbarp - 275.0) / 25.0).powi(2)).exp();
    let rc = 2.0 * (cbarp.powi(7) / (cbarp.powi(7) + 25f64.powi(7))).sqrt();
    let sl = 1.0 + 0.015 * (lbar - 50.0).powi(2) / (20.0 + (lbar - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * cbarp;
    let sh = 1.0 + 0.015 * cbarp * t;
    let rt = -(2.0 * dtheta).to_radians().sin() * rc;
    let (x, y, z) = (dl / sl, dc / sc, dhp / sh);
    (x * x + y * y + z * z + rt * y * z).max(0.0).sqrt() as f32
}

/// The CIEDE2000 difference between two colours.
pub fn color_difference(a: Color, b: Color) -> f32 {
    delta_e2000(Lab::from_color(a), Lab::from_color(b))
}

/// The colour of a black body at `kelvin` (1000 to 40000; held to that), as it looks on a screen: 2000 is a candle
/// flame, 6500 is daylight white, 10000 is a blue sky.
pub fn kelvin_to_color(kelvin: f32) -> Color {
    let t = f64::from(kelvin.clamp(1000.0, 40000.0)) / 100.0;
    let r = if t <= 66.0 { 255.0 } else { 329.698727446 * (t - 60.0).powf(-0.1332047592) };
    let g = if t <= 66.0 { 99.4708025861 * t.ln() - 161.1195681661 } else { 288.1221695283 * (t - 60.0).powf(-0.0755148492) };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.5177312231 * (t - 10.0).ln() - 305.0447927307
    };
    let ch = |v: f64| (v.clamp(0.0, 255.0) / 255.0) as f32;
    Color::new(ch(r), ch(g), ch(b), 1.0)
}

/// An OKLCH colour as an sRGB colour, and whether it had to be pulled into the sRGB gamut (its chroma reduced,
/// never its lightness or hue) to fit.
pub fn oklch_to_color_flagged(o: Oklch) -> (Color, bool) {
    let c = o.to_color();
    let back = Oklch::from_color(c);
    (c, back.c < o.c - 0.002)
}

/// The names `nearest_name` chooses from: common design names with a typical value each.
const NAMES: &[(&str, u32)] = &[
    ("Black", 0x000000),
    ("Charcoal", 0x36454F),
    ("Graphite", 0x383838),
    ("Slate", 0x708090),
    ("Gray", 0x808080),
    ("Silver", 0xC0C0C0),
    ("Ash", 0xB2BEB5),
    ("Fog", 0xD6DBDF),
    ("Snow", 0xFFFAFA),
    ("White", 0xFFFFFF),
    ("Ivory", 0xFFFFF0),
    ("Cream", 0xFFFDD0),
    ("Beige", 0xF5F5DC),
    ("Sand", 0xC2B280),
    ("Tan", 0xD2B48C),
    ("Khaki", 0xC3B091),
    ("Camel", 0xC19A6B),
    ("Brown", 0x964B00),
    ("Chocolate", 0x7B3F00),
    ("Coffee", 0x6F4E37),
    ("Chestnut", 0x954535),
    ("Rust", 0xB7410E),
    ("Terracotta", 0xE2725B),
    ("Copper", 0xB87333),
    ("Bronze", 0xCD7F32),
    ("Gold", 0xFFD700),
    ("Mustard", 0xE1AD01),
    ("Amber", 0xFFBF00),
    ("Yellow", 0xFFFF00),
    ("Lemon", 0xFFF44F),
    ("Butter", 0xFFF8A8),
    ("Orange", 0xFFA500),
    ("Tangerine", 0xF28500),
    ("Pumpkin", 0xFF7518),
    ("Peach", 0xFFCBA4),
    ("Apricot", 0xFBCEB1),
    ("Coral", 0xFF7F50),
    ("Salmon", 0xFA8072),
    ("Flame", 0xE25822),
    ("Red", 0xFF0000),
    ("Scarlet", 0xFF2400),
    ("Crimson", 0xDC143C),
    ("Ruby", 0x9B111E),
    ("Brick", 0xB22222),
    ("Burgundy", 0x800020),
    ("Maroon", 0x800000),
    ("Wine", 0x722F37),
    ("Pink", 0xFFC0CB),
    ("Blush", 0xDE5D83),
    ("Rose", 0xE8548A),
    ("Hot pink", 0xFF69B4),
    ("Magenta", 0xFF00FF),
    ("Fuchsia", 0xC154C1),
    ("Orchid", 0xDA70D6),
    ("Mauve", 0xE0B0FF),
    ("Lilac", 0xC8A2C8),
    ("Lavender", 0xB57EDC),
    ("Amethyst", 0x9966CC),
    ("Violet", 0x8F00FF),
    ("Purple", 0x800080),
    ("Grape", 0x6F2DA8),
    ("Plum", 0x8E4585),
    ("Indigo", 0x4B0082),
    ("Midnight", 0x191970),
    ("Navy", 0x000080),
    ("Royal blue", 0x4169E1),
    ("Cobalt", 0x0047AB),
    ("Denim", 0x1560BD),
    ("Blue", 0x0000FF),
    ("Azure", 0x007FFF),
    ("Steel blue", 0x4682B4),
    ("Cerulean", 0x007BA7),
    ("Sky blue", 0x87CEEB),
    ("Baby blue", 0x89CFF0),
    ("Powder blue", 0xB0E0E6),
    ("Ice", 0xD6F0FF),
    ("Cyan", 0x00B7EB),
    ("Aqua", 0x00FFFF),
    ("Turquoise", 0x40E0D0),
    ("Teal", 0x008080),
    ("Petrol", 0x005F6A),
    ("Seafoam", 0x93E9BE),
    ("Mint", 0x3EB489),
    ("Jade", 0x00A86B),
    ("Emerald", 0x50C878),
    ("Green", 0x008000),
    ("Forest", 0x228B22),
    ("Hunter", 0x355E3B),
    ("Pine", 0x01796F),
    ("Fern", 0x4F7942),
    ("Sage", 0x9CAF88),
    ("Moss", 0x8A9A5B),
    ("Olive", 0x808000),
    ("Avocado", 0x568203),
    ("Pistachio", 0x93C572),
    ("Lime", 0x32CD32),
    ("Chartreuse", 0x7FFF00),
    ("Neon green", 0x39FF14),
    ("Neon yellow", 0xF0FF00),
    ("Neon pink", 0xFF10F0),
];

fn names_lab() -> &'static [(&'static str, Lab)] {
    static LABS: OnceLock<Vec<(&'static str, Lab)>> = OnceLock::new();
    LABS.get_or_init(|| {
        NAMES.iter().map(|(n, hex)| (*n, Lab::from_color(Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, *hex as u8, 255)))).collect()
    })
}

/// The nearest design name for a colour (by LAB distance): "Terracotta", "Teal", "Midnight".
pub fn nearest_name(c: Color) -> &'static str {
    let lab = Lab::from_color(c);
    let d2 = |o: &Lab| (lab.l - o.l).powi(2) + (lab.a - o.a).powi(2) + (lab.b - o.b).powi(2);
    names_lab().iter().min_by(|x, y| d2(&x.1).total_cmp(&d2(&y.1))).map_or("Color", |(n, _)| n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lab(l: f32, a: f32, b: f32) -> Lab {
        Lab { l, a, b }
    }

    /// Sharma, Wu and Dalal's published test pairs for CIEDE2000.
    #[test]
    fn delta_e_matches_the_published_pairs() {
        let base = lab(50.0, 0.0, -82.7485);
        for (other, expected) in [(lab(50.0, 2.6772, -79.7751), 2.0425), (lab(50.0, 3.1571, -77.2803), 2.8615), (lab(50.0, 2.8361, -74.0200), 3.4412)]
        {
            let d = delta_e2000(other, base);
            assert!((d - expected).abs() < 0.001, "{d} vs {expected}");
            assert!((delta_e2000(base, other) - d).abs() < 1e-4, "symmetric");
        }
        let d = delta_e2000(lab(50.0, -1.0, 2.0), lab(50.0, 0.0, 0.0));
        assert!((d - 2.3669).abs() < 0.001, "{d}");
        assert_eq!(delta_e2000(base, base), 0.0);
    }

    #[test]
    fn lab_knows_white_red_and_comes_back() {
        let white = Lab::from_color(Color::WHITE);
        assert!((white.l - 100.0).abs() < 0.1 && white.a.abs() < 0.3 && white.b.abs() < 0.3, "{white:?}");
        let red = Lab::from_color(Color::from_rgba8(255, 0, 0, 255));
        assert!((red.l - 54.29).abs() < 0.3 && (red.a - 80.80).abs() < 0.5 && (red.b - 69.89).abs() < 0.5, "{red:?}");
        for (r, g, b) in [(12u8, 200u8, 90u8), (250, 250, 5), (3, 3, 3), (128, 64, 200)] {
            let c = Color::from_rgba8(r, g, b, 255);
            assert_eq!(Lab::from_color(c).to_color().to_rgba8(), c.to_rgba8());
            assert!(Lab::from_color(c).in_gamut());
        }
        assert!(!lab(50.0, 120.0, 90.0).in_gamut(), "a colour sRGB cannot show");
    }

    #[test]
    fn cmyk_round_trips_and_has_its_corners() {
        let k = Cmyk::from_color(Color::BLACK);
        assert_eq!((k.c, k.m, k.y, k.k), (0.0, 0.0, 0.0, 1.0));
        let w = Cmyk::from_color(Color::WHITE);
        assert_eq!((w.c, w.m, w.y, w.k), (0.0, 0.0, 0.0, 0.0));
        let red = Cmyk::from_color(Color::from_rgba8(255, 0, 0, 255));
        assert_eq!((red.c, red.m, red.y, red.k), (0.0, 1.0, 1.0, 0.0));
        for (r, g, b) in [(12u8, 200u8, 90u8), (250, 250, 5), (128, 64, 200)] {
            let c = Color::from_rgba8(r, g, b, 255);
            assert_eq!(Cmyk::from_color(c).to_color().to_rgba8(), c.to_rgba8());
        }
    }

    #[test]
    fn kelvin_runs_from_orange_through_white_to_blue() {
        let [r, g, b, _] = kelvin_to_color(2000.0).to_rgba8();
        assert!(r == 255 && g < 170 && b < 60, "{r} {g} {b}");
        let [r, g, b, _] = kelvin_to_color(6600.0).to_rgba8();
        assert!(r > 250 && g > 245 && b > 245, "daylight is white: {r} {g} {b}");
        let [r, _, b, _] = kelvin_to_color(12000.0).to_rgba8();
        assert!(b == 255 && r < 215, "{r} {b}");
        assert_eq!(kelvin_to_color(-5.0).to_rgba8(), kelvin_to_color(1000.0).to_rgba8(), "held to the range");
    }

    #[test]
    fn every_name_is_its_own_nearest_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for (name, hex) in NAMES {
            assert!(seen.insert(*name), "{name} twice");
            let c = Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, *hex as u8, 255);
            assert_eq!(nearest_name(c), *name);
        }
        assert_eq!(nearest_name(Color::from_rgba8(250, 10, 10, 255)), "Red");
        assert_eq!(nearest_name(Color::from_rgba8(10, 10, 12, 255)), "Black");
    }

    #[test]
    fn an_oklch_colour_outside_srgb_is_flagged() {
        let (c, flagged) = oklch_to_color_flagged(Oklch { l: 0.7, c: 0.04, h: 200.0 });
        assert!(!flagged && c.r.is_finite());
        let (_, flagged) = oklch_to_color_flagged(Oklch { l: 0.6, c: 0.35, h: 140.0 });
        assert!(flagged, "a very vivid green does not fit");
    }
}
