//! Colours from a picture: the picture is shrunk to about 200 pixels on its long side, its pixels are turned into
//! CIE LAB, and K-means++ (seeded, so the same picture and the same K always give the same colours; 10 rounds)
//! groups them into K colours (2 to 15). The groups are listed most common first, each as its centre colour.
//!
//! A mood re-weights the pixels before they are grouped: Colorful favours vivid pixels, Bright light ones, Muted
//! greyish ones, Deep rich dark ones, Dark dark ones. A mood that favours nothing in the picture is dropped, so
//! a picture always gives colours.

use crate::Color;
use crate::spaces::Lab;

pub const MIN_K: usize = 2;
pub const MAX_K: usize = 15;
/// The longest side, in pixels, a picture is shrunk to before it is read.
pub const LONG_SIDE: usize = 200;
const ROUNDS: usize = 10;
/// A pixel with less weight than this is left out of a mood's picture.
const MIN_WEIGHT: f32 = 0.04;

/// What the palette should favour in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mood {
    #[default]
    All,
    Colorful,
    Bright,
    Muted,
    Deep,
    Dark,
}

impl Mood {
    pub const ALL: [Mood; 6] = [Mood::All, Mood::Colorful, Mood::Bright, Mood::Muted, Mood::Deep, Mood::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Mood::All => "All",
            Mood::Colorful => "Colorful",
            Mood::Bright => "Bright",
            Mood::Muted => "Muted",
            Mood::Deep => "Deep",
            Mood::Dark => "Dark",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Mood::All => "all",
            Mood::Colorful => "colorful",
            Mood::Bright => "bright",
            Mood::Muted => "muted",
            Mood::Deep => "deep",
            Mood::Dark => "dark",
        }
    }

    pub fn from_id(id: &str) -> Option<Mood> {
        Mood::ALL.into_iter().find(|m| m.id() == id)
    }

    /// How much a pixel of this LAB colour counts, 0 to 1.
    fn weight(self, lab: Lab) -> f32 {
        let chroma = lab.a.hypot(lab.b);
        match self {
            Mood::All => 1.0,
            Mood::Colorful => 0.03 + (chroma / 80.0).min(1.0).powf(1.5),
            Mood::Bright => 0.03 + ((lab.l - 55.0) / 45.0).clamp(0.0, 1.0),
            Mood::Muted => 0.03 + (1.0 - chroma / 45.0).clamp(0.0, 1.0),
            Mood::Deep => 0.03 + (1.0 - (lab.l - 30.0).abs() / 40.0).clamp(0.0, 1.0) * (chroma / 60.0).min(1.0),
            Mood::Dark => 0.03 + ((55.0 - lab.l) / 55.0).clamp(0.0, 1.0),
        }
    }
}

/// `pixels` (RGBA, `width` by `height`) shrunk so the long side is at most `long_side`, each new pixel the average
/// of the block it covers (see-through pixels count for less). A picture already small enough comes back as it is.
pub fn downscale(pixels: &[[u8; 4]], width: usize, height: usize, long_side: usize) -> (Vec<[u8; 4]>, usize, usize) {
    if width == 0 || height == 0 || pixels.len() < width * height || long_side == 0 {
        return (Vec::new(), 0, 0);
    }
    let long = width.max(height);
    if long <= long_side {
        return (pixels[..width * height].to_vec(), width, height);
    }
    let scale = long_side as f64 / long as f64;
    let (nw, nh) = (((width as f64 * scale).round() as usize).max(1), ((height as f64 * scale).round() as usize).max(1));
    let mut out = Vec::with_capacity(nw * nh);
    for y in 0..nh {
        let (y0, y1) = (y * height / nh, ((y + 1) * height / nh).max(y * height / nh + 1).min(height));
        for x in 0..nw {
            let (x0, x1) = (x * width / nw, ((x + 1) * width / nw).max(x * width / nw + 1).min(width));
            let (mut sum, mut alpha, mut n) = ([0u64; 3], 0u64, 0u64);
            for yy in y0..y1 {
                for p in &pixels[yy * width + x0..yy * width + x1] {
                    let a = u64::from(p[3]);
                    for k in 0..3 {
                        sum[k] += u64::from(p[k]) * a;
                    }
                    alpha += a;
                    n += 1;
                }
            }
            out.push(if alpha == 0 || n == 0 {
                [0, 0, 0, 0]
            } else {
                [(sum[0] / alpha) as u8, (sum[1] / alpha) as u8, (sum[2] / alpha) as u8, (alpha / n) as u8]
            });
        }
    }
    (out, nw, nh)
}

/// A small, repeatable random number source (xorshift).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        ((x >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

/// Up to `k` (2 to 15) colours of the picture, most common first. `pixels` should be shrunk first
/// ([`downscale`]); see the module docs for the mood and the seed.
pub fn extract(pixels: &[[u8; 4]], k: usize, mood: Mood, seed: u64) -> Vec<Color> {
    let k = k.clamp(MIN_K, MAX_K);
    let all: Vec<([f32; 3], f32)> = pixels
        .iter()
        .filter(|p| p[3] >= 128)
        .map(|p| {
            let lab = Lab::from_color(Color::from_rgba8(p[0], p[1], p[2], 255));
            ([lab.l, lab.a, lab.b], mood.weight(lab))
        })
        .collect();
    let mut points: Vec<([f32; 3], f32)> = all.iter().copied().filter(|(_, w)| *w >= MIN_WEIGHT).collect();
    if points.is_empty() {
        points = all.iter().map(|(c, _)| (*c, 1.0)).collect();
    }
    if points.is_empty() {
        return Vec::new();
    }
    let mut rng = Rng::new(seed);
    // K-means++: the first centre by weight, each next one far from the ones chosen (chance by weight times distance squared).
    let total: f32 = points.iter().map(|(_, w)| *w).sum();
    let pick = |rng: &mut Rng, weights: &[f32]| -> Option<usize> {
        let sum: f32 = weights.iter().sum();
        if sum <= 0.0 {
            return None;
        }
        let mut t = rng.next() * sum;
        for (i, w) in weights.iter().enumerate() {
            t -= w;
            if t <= 0.0 {
                return Some(i);
            }
        }
        Some(weights.len() - 1)
    };
    let weights0: Vec<f32> = points.iter().map(|(_, w)| *w / total).collect();
    let Some(first) = pick(&mut rng, &weights0) else { return Vec::new() };
    let mut centres = vec![points[first].0];
    while centres.len() < k {
        let weights: Vec<f32> = points.iter().map(|(c, w)| w * centres.iter().map(|m| dist2(*c, *m)).fold(f32::MAX, f32::min)).collect();
        let Some(next) = pick(&mut rng, &weights) else { break };
        centres.push(points[next].0);
    }
    // Lloyd's rounds, weighted.
    let mut owner = vec![0usize; points.len()];
    for _ in 0..ROUNDS {
        for (i, (c, _)) in points.iter().enumerate() {
            owner[i] = (0..centres.len()).min_by(|a, b| dist2(*c, centres[*a]).total_cmp(&dist2(*c, centres[*b]))).unwrap_or(0);
        }
        let mut sums = vec![([0.0f32; 3], 0.0f32); centres.len()];
        for (i, (c, w)) in points.iter().enumerate() {
            let s = &mut sums[owner[i]];
            for j in 0..3 {
                s.0[j] += c[j] * w;
            }
            s.1 += w;
        }
        for (centre, (sum, w)) in centres.iter_mut().zip(sums) {
            if w > 0.0 {
                *centre = [sum[0] / w, sum[1] / w, sum[2] / w];
            }
        }
    }
    let mut mass = vec![0.0f32; centres.len()];
    for (i, (_, w)) in points.iter().enumerate() {
        mass[owner[i]] += w;
    }
    let mut order: Vec<usize> = (0..centres.len()).filter(|i| mass[*i] > 0.0).collect();
    order.sort_by(|a, b| mass[*b].total_cmp(&mass[*a]).then(a.cmp(b)));
    let mut out: Vec<Color> = Vec::new();
    for i in order {
        let c = Lab { l: centres[i][0], a: centres[i][1], b: centres[i][2] }.to_color();
        if !out.iter().any(|o| o.to_hex() == c.to_hex()) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spaces::color_difference;

    fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color::from_rgba8(r, g, b, 255)
    }

    fn solid(n: usize, c: [u8; 3]) -> Vec<[u8; 4]> {
        vec![[c[0], c[1], c[2], 255]; n]
    }

    #[test]
    fn two_colours_come_back_most_common_first() {
        let mut px = solid(600, [220, 20, 20]);
        px.extend(solid(400, [20, 30, 210]));
        px.extend(vec![[0, 255, 0, 0]; 3000]);
        let got = extract(&px, 2, Mood::All, 7);
        assert_eq!(got.len(), 2);
        assert!(color_difference(got[0], rgb(220, 20, 20)) < 3.0, "{:?}", got[0].to_rgba8());
        assert!(color_difference(got[1], rgb(20, 30, 210)) < 3.0, "{:?}", got[1].to_rgba8());
    }

    #[test]
    fn the_same_picture_and_k_give_the_same_colours() {
        let px: Vec<[u8; 4]> = (0..4000u32).map(|i| [(i * 7 % 256) as u8, (i * 13 % 256) as u8, (i * 29 % 256) as u8, 255]).collect();
        for k in [2, 5, 15] {
            let a = extract(&px, k, Mood::All, 3);
            let b = extract(&px, k, Mood::All, 3);
            assert_eq!(a.iter().map(|c| c.to_rgba8()).collect::<Vec<_>>(), b.iter().map(|c| c.to_rgba8()).collect::<Vec<_>>());
            assert!(!a.is_empty() && a.len() <= k);
        }
        assert!(extract(&px, 1000, Mood::All, 1).len() <= MAX_K);
    }

    #[test]
    fn fewer_colours_than_asked_for_give_fewer() {
        let mut px = solid(100, [255, 0, 0]);
        px.extend(solid(100, [0, 255, 0]));
        px.extend(solid(100, [0, 0, 255]));
        let got = extract(&px, 12, Mood::All, 1);
        assert_eq!(got.len(), 3, "{:?}", got.iter().map(|c| c.to_rgba8()).collect::<Vec<_>>());
        assert!(extract(&[[1, 2, 3, 0]; 50], 4, Mood::All, 1).is_empty());
        assert!(extract(&[], 4, Mood::All, 1).is_empty());
    }

    #[test]
    fn a_mood_changes_what_comes_first() {
        let mut px = solid(700, [128, 128, 128]);
        px.extend(solid(200, [230, 20, 40]));
        px.extend(solid(100, [10, 15, 60]));
        let first = |mood| extract(&px, 3, mood, 5)[0];
        assert!(color_difference(first(Mood::All), rgb(128, 128, 128)) < 3.0, "all: the grey");
        assert!(color_difference(first(Mood::Colorful), rgb(230, 20, 40)) < 3.0, "colorful: the red");
        assert!(color_difference(first(Mood::Muted), rgb(128, 128, 128)) < 3.0, "muted: the grey");
        assert!(color_difference(first(Mood::Dark), rgb(10, 15, 60)) < 3.0, "dark: the navy");
        // A picture with nothing a mood likes still gives colours.
        assert!(!extract(&solid(50, [128, 128, 128]), 3, Mood::Colorful, 1).is_empty());
    }

    #[test]
    fn a_big_picture_is_shrunk_and_a_small_one_is_not() {
        let big = vec![[40u8, 90, 160, 255]; 1000 * 500];
        let (px, w, h) = downscale(&big, 1000, 500, LONG_SIDE);
        assert_eq!((w, h), (200, 100));
        assert_eq!(px.len(), 200 * 100);
        assert!(px.iter().all(|p| *p == [40, 90, 160, 255]));
        let (px, w, h) = downscale(&[[1, 2, 3, 255]; 12], 4, 3, LONG_SIDE);
        assert_eq!((w, h, px.len()), (4, 3, 12));
        // A see-through half does not tint the colours of the other half.
        let mut half = vec![[200u8, 0, 0, 255]; 500];
        half.extend(vec![[0u8, 0, 255, 0]; 500]);
        let (px, _, _) = downscale(&half, 10, 100, 50);
        assert!(px.iter().any(|p| p[3] == 255 && p[0] == 200 && p[2] == 0));
        assert_eq!(downscale(&[], 0, 0, 10).1, 0);
    }

    #[test]
    fn names_round_trip() {
        for m in Mood::ALL {
            assert_eq!(Mood::from_id(m.id()), Some(m));
        }
    }
}
