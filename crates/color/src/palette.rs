//! Palette maths for the swatch panel and the tools that grow from it: harmonies from a base colour (the
//! rules of a colour wheel), regenerating a palette while some of its colours stay locked, extracting a
//! palette from the pixels of a picture, and sorting. It is plain maths on [`Color`]: no document, no
//! panel, so a harmony generator, an image extractor, a theme builder or a script can all call it.
//!
//! The harmony rules and the extraction follow TraceDraw's Palette Generator
//! (tracedraw/tracedraw, MIT OR Apache-2.0): eight rules, locked colours kept through a regenerate, a
//! palette from a picture in 2 to 64 colours.

use std::collections::HashMap;

use crate::{Color, Hsb, Oklch};

/// The most colours a harmony or a regenerated palette has.
pub const MAX_COLORS: usize = 12;
/// The most colours an extraction returns.
pub const MAX_EXTRACTED: usize = 64;
/// The most pixels an extraction looks at (a larger picture is sampled evenly).
const MAX_SAMPLES: usize = 200_000;

/// The rule that picks the hues of a palette from a base colour's hue on a colour wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Harmony {
    /// One hue, lighter and darker.
    Monochromatic,
    /// The hue and its two neighbours, 30 degrees either side.
    #[default]
    Analogous,
    /// The hue and the one opposite it.
    Complementary,
    /// The hue and the two beside its opposite.
    SplitComplementary,
    /// Three hues, a third of the wheel apart.
    Triadic,
    /// Two pairs of opposites, 60 degrees apart (a rectangle on the wheel).
    TetradicRectangle,
    /// Two pairs of opposites, 90 degrees apart (a square on the wheel).
    TetradicSquare,
    /// Two neighbours and their opposites.
    DoubleComplementary,
}

impl Harmony {
    /// Every rule, in the order a panel lists them.
    pub const ALL: [Harmony; 8] = [
        Harmony::Monochromatic,
        Harmony::Analogous,
        Harmony::Complementary,
        Harmony::SplitComplementary,
        Harmony::Triadic,
        Harmony::TetradicRectangle,
        Harmony::TetradicSquare,
        Harmony::DoubleComplementary,
    ];

    /// The name shown for the rule.
    pub fn label(self) -> &'static str {
        match self {
            Harmony::Monochromatic => "Monochromatic",
            Harmony::Analogous => "Analogous",
            Harmony::Complementary => "Complementary",
            Harmony::SplitComplementary => "Split complementary",
            Harmony::Triadic => "Triadic",
            Harmony::TetradicRectangle => "Tetradic rectangle",
            Harmony::TetradicSquare => "Tetradic square",
            Harmony::DoubleComplementary => "Double complementary",
        }
    }

    /// The name the rule goes by in commands.
    pub fn id(self) -> &'static str {
        match self {
            Harmony::Monochromatic => "monochromatic",
            Harmony::Analogous => "analogous",
            Harmony::Complementary => "complementary",
            Harmony::SplitComplementary => "split-complementary",
            Harmony::Triadic => "triadic",
            Harmony::TetradicRectangle => "tetradic-rectangle",
            Harmony::TetradicSquare => "tetradic-square",
            Harmony::DoubleComplementary => "double-complementary",
        }
    }

    /// The rule with that name.
    pub fn from_id(id: &str) -> Option<Harmony> {
        Harmony::ALL.into_iter().find(|h| h.id() == id)
    }

    /// The hues of the rule, in degrees from the base hue (the base first).
    pub fn offsets(self) -> &'static [f32] {
        match self {
            Harmony::Monochromatic => &[0.0],
            Harmony::Analogous => &[0.0, 30.0, -30.0],
            Harmony::Complementary => &[0.0, 180.0],
            Harmony::SplitComplementary => &[0.0, 150.0, 210.0],
            Harmony::Triadic => &[0.0, 120.0, 240.0],
            Harmony::TetradicRectangle => &[0.0, 60.0, 180.0, 240.0],
            Harmony::TetradicSquare => &[0.0, 90.0, 180.0, 270.0],
            Harmony::DoubleComplementary => &[0.0, 30.0, 180.0, 210.0],
        }
    }
}

/// The colour wheel a harmony turns round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Wheel {
    /// The classic wheel of the colour picker's hue slider (HSB): red opposite cyan.
    #[default]
    Classic,
    /// A wheel of even steps to the eye (OKLCH): the colours of a harmony match in lightness and chroma.
    Perceptual,
}

impl Wheel {
    /// Both wheels, in the order a panel lists them.
    pub const ALL: [Wheel; 2] = [Wheel::Classic, Wheel::Perceptual];

    /// The name shown for the wheel.
    pub fn label(self) -> &'static str {
        match self {
            Wheel::Classic => "Classic",
            Wheel::Perceptual => "Perceptual",
        }
    }

    /// The name the wheel goes by in commands.
    pub fn id(self) -> &'static str {
        match self {
            Wheel::Classic => "classic",
            Wheel::Perceptual => "perceptual",
        }
    }

    /// The wheel with that name.
    pub fn from_id(id: &str) -> Option<Wheel> {
        Wheel::ALL.into_iter().find(|w| w.id() == id)
    }

    /// `c` with its hue turned by `degrees`.
    fn rotate(self, c: Color, degrees: f32) -> Color {
        match self {
            Wheel::Classic => {
                let mut h = Hsb::from_color(c);
                h.h = (h.h + degrees).rem_euclid(360.0);
                h.to_color()
            }
            Wheel::Perceptual => {
                let mut o = Oklch::from_color(c);
                o.h = (o.h + degrees).rem_euclid(360.0);
                o.to_color()
            }
        }
    }

    /// `c` made lighter or darker, a little more with each `level`: 1 lighter, 2 darker, 3 lighter still,
    /// and so on, so a harmony of more colours than it has hues stays in order of nearness to the base.
    fn shade(self, c: Color, level: usize) -> Color {
        if level == 0 {
            return c;
        }
        let step = level.div_ceil(2) as f32;
        let sign = if level % 2 == 1 { 1.0 } else { -1.0 };
        match self {
            Wheel::Classic => {
                let mut h = Hsb::from_color(c);
                h.b = (h.b + sign * 0.12 * step).clamp(0.15, 1.0);
                h.s = (h.s - sign * 0.08 * step).clamp(0.05, 1.0);
                h.to_color()
            }
            Wheel::Perceptual => {
                let mut o = Oklch::from_color(c);
                o.l = (o.l + sign * 0.1 * step).clamp(0.1, 0.97);
                o.c = (o.c * (1.0 - sign * 0.06 * step)).max(0.0);
                o.to_color()
            }
        }
    }
}

/// `count` (1 to [`MAX_COLORS`]) colours from `base` by `rule` on `wheel`. The base comes first, then the
/// other hues of the rule at the base's lightness; when there are more colours than hues, lighter and
/// darker versions of the hues follow, nearest the base first. Monochromatic comes back from light to dark.
pub fn harmony(base: Color, rule: Harmony, count: usize, wheel: Wheel) -> Vec<Color> {
    let count = count.clamp(1, MAX_COLORS);
    let base = base.sanitized().with_alpha(1.0);
    let offsets = rule.offsets();
    let mut out: Vec<Color> = (0..count)
        .map(|i| {
            let hue = offsets[i % offsets.len()];
            let level = i / offsets.len();
            wheel.shade(wheel.rotate(base, hue), level)
        })
        .collect();
    if rule == Harmony::Monochromatic {
        out.sort_by(|a, b| b.luminance().total_cmp(&a.luminance()));
    }
    out
}

/// A small, fast, repeatable random number source (xorshift).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        // A seed of 0 would stay 0.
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

    /// A number in `lo..hi`.
    fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

/// A pleasant colour from a seed (not too dark, not too pale, not grey), so a first Generate with nothing
/// locked is worth looking at.
pub fn random_base(seed: u64) -> Color {
    let mut rng = Rng::new(seed);
    Oklch { l: rng.between(0.55, 0.82), c: rng.between(0.07, 0.17), h: rng.between(0.0, 360.0) }.to_color()
}

/// A palette made again from `slots` (each colour with whether it is locked): the locked colours stay, the
/// others are replaced by the colours of `rule`, worked out from the first locked colour (or from a colour of
/// `seed` when none is locked) and nudged a little by `seed`, so pressing Generate again gives another
/// palette that still keeps to the rule. The same seed gives the same palette. The result has as many
/// colours as `slots` (at most [`MAX_COLORS`]; more are left as they are).
pub fn regenerate(slots: &[(Color, bool)], rule: Harmony, wheel: Wheel, seed: u64) -> Vec<Color> {
    let n = slots.len().min(MAX_COLORS);
    let mut out: Vec<Color> = slots.iter().map(|(c, _)| *c).collect();
    if n == 0 {
        return out;
    }
    let locked_base = slots.iter().take(n).find(|(_, locked)| *locked).map(|(c, _)| *c);
    let base = locked_base.unwrap_or_else(|| random_base(seed));
    let mut rng = Rng::new(seed ^ 0xA5A5_5A5A);
    let mut made = harmony(base, rule, n, wheel).into_iter();
    // A locked base is already in the palette: its own place in the rule is not used again.
    if locked_base.is_some() {
        made.next();
    }
    for (i, (_, locked)) in slots.iter().take(n).enumerate() {
        if *locked {
            continue;
        }
        let Some(c) = made.next() else { break };
        out[i] = nudge(c, wheel, &mut rng);
    }
    out
}

/// A colour moved a few degrees round the wheel and a touch lighter or darker.
fn nudge(c: Color, wheel: Wheel, rng: &mut Rng) -> Color {
    let turned = wheel.rotate(c, rng.between(-6.0, 6.0));
    match wheel {
        Wheel::Classic => {
            let mut h = Hsb::from_color(turned);
            h.b = (h.b + rng.between(-0.06, 0.06)).clamp(0.15, 1.0);
            h.s = (h.s + rng.between(-0.06, 0.06)).clamp(0.0, 1.0);
            h.to_color()
        }
        Wheel::Perceptual => {
            let mut o = Oklch::from_color(turned);
            o.l = (o.l + rng.between(-0.04, 0.04)).clamp(0.1, 0.97);
            o.c = (o.c + rng.between(-0.02, 0.02)).max(0.0);
            o.to_color()
        }
    }
}

/// A colour in the OKLab model (lightness, then the two colour axes), for measuring distance and averaging.
type Lab = [f32; 3];

fn to_lab(c: Color) -> Lab {
    let o = Oklch::from_color(c);
    let (sin, cos) = o.h.to_radians().sin_cos();
    [o.l, o.c * cos, o.c * sin]
}

fn from_lab(l: Lab) -> Color {
    let c = l[1].hypot(l[2]);
    let h = if c < 1e-6 { 0.0 } else { l[2].atan2(l[1]).to_degrees().rem_euclid(360.0) };
    Oklch { l: l[0], c, h }.to_color()
}

/// A palette of up to `count` colours (1 to [`MAX_EXTRACTED`]) from RGBA pixels, most common first: the
/// colours the picture has, grouped by median cut in OKLab so the groups are even to the eye. Pixels that
/// are mostly see-through are skipped, and a picture of fewer colours than asked for gives fewer. The same
/// pixels always give the same palette.
pub fn extract_palette(pixels: &[[u8; 4]], count: usize) -> Vec<Color> {
    let count = count.clamp(1, MAX_EXTRACTED);
    // Count the colours, five bits a channel, over an even sample of the picture.
    let stride = (pixels.len() / MAX_SAMPLES).max(1);
    let mut buckets: HashMap<u16, (u32, [u64; 3])> = HashMap::new();
    for p in pixels.iter().step_by(stride) {
        if p[3] < 128 {
            continue;
        }
        let key = (u16::from(p[0] >> 3) << 10) | (u16::from(p[1] >> 3) << 5) | u16::from(p[2] >> 3);
        let e = buckets.entry(key).or_insert((0, [0; 3]));
        e.0 += 1;
        for k in 0..3 {
            e.1[k] += u64::from(p[k]);
        }
    }
    // One entry per bucket: its mean colour and how many pixels it holds. Sorted by key so that the
    // result does not depend on the hash map's order.
    let mut keys: Vec<u16> = buckets.keys().copied().collect();
    keys.sort_unstable();
    let mut entries: Vec<(Lab, f32)> = keys
        .iter()
        .map(|k| {
            let (n, sum) = buckets[k];
            let mean = |i: usize| (sum[i] / u64::from(n)) as u8;
            (to_lab(Color::from_rgba8(mean(0), mean(1), mean(2), 255)), n as f32)
        })
        .collect();
    if entries.is_empty() {
        return Vec::new();
    }
    // Median cut: split the box with the most weight and the widest spread, at its weighted middle.
    let mut boxes: Vec<Vec<(Lab, f32)>> = vec![std::mem::take(&mut entries)];
    while boxes.len() < count {
        let spread = |b: &[(Lab, f32)]| -> (usize, f32) {
            let mut best = (0, 0.0_f32);
            for axis in 0..3 {
                let (lo, hi) = b.iter().fold((f32::MAX, f32::MIN), |(lo, hi), (c, _)| (lo.min(c[axis]), hi.max(c[axis])));
                if hi - lo > best.1 {
                    best = (axis, hi - lo);
                }
            }
            best
        };
        let weight = |b: &[(Lab, f32)]| b.iter().map(|(_, w)| *w).sum::<f32>();
        let pick = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1 && spread(b).1 > 1e-4)
            .max_by(|(_, a), (_, b)| (weight(a) * spread(a).1).total_cmp(&(weight(b) * spread(b).1)))
            .map(|(i, _)| i);
        let Some(i) = pick else { break };
        let mut b = boxes.swap_remove(i);
        let axis = spread(&b).0;
        b.sort_by(|x, y| x.0[axis].total_cmp(&y.0[axis]));
        let half = weight(&b) / 2.0;
        let mut acc = 0.0;
        let mut cut = b.len() / 2;
        for (k, (_, w)) in b.iter().enumerate() {
            acc += w;
            if acc >= half {
                cut = (k + 1).clamp(1, b.len() - 1);
                break;
            }
        }
        let right = b.split_off(cut);
        boxes.push(b);
        boxes.push(right);
    }
    // Each box's colour is the weighted mean of what it holds; the heaviest boxes come first.
    let mut made: Vec<(f32, Color)> = boxes
        .iter()
        .map(|b| {
            let total: f32 = b.iter().map(|(_, w)| *w).sum();
            let mut m = [0.0_f32; 3];
            for (c, w) in b {
                for k in 0..3 {
                    m[k] += c[k] * w / total;
                }
            }
            (total, from_lab(m))
        })
        .collect();
    made.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.to_hex().cmp(&b.1.to_hex())));
    let mut out: Vec<Color> = Vec::new();
    for (_, c) in made {
        if !out.iter().any(|o| o.to_hex() == c.to_hex()) {
            out.push(c);
        }
    }
    out
}

/// How a palette can be ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteSort {
    /// Round the colour wheel; greys (little colour) come first, from dark to light.
    Hue,
    /// From light to dark.
    Lightness,
    /// From the most vivid to the greyest.
    Chroma,
}

impl PaletteSort {
    /// Every order, in the order a panel lists them.
    pub const ALL: [PaletteSort; 3] = [PaletteSort::Hue, PaletteSort::Lightness, PaletteSort::Chroma];

    /// The name shown for the order.
    pub fn label(self) -> &'static str {
        match self {
            PaletteSort::Hue => "Hue",
            PaletteSort::Lightness => "Lightness",
            PaletteSort::Chroma => "Chroma",
        }
    }

    /// The name the order goes by in commands.
    pub fn id(self) -> &'static str {
        match self {
            PaletteSort::Hue => "hue",
            PaletteSort::Lightness => "lightness",
            PaletteSort::Chroma => "chroma",
        }
    }

    /// The order with that name.
    pub fn from_id(id: &str) -> Option<PaletteSort> {
        PaletteSort::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// The order `colors` would be put in, as indices from first to last. The sort is stable: colours that tie
/// keep their order. (Swatches are reordered with this, so each keeps its name.)
pub fn sort_order(colors: &[Color], by: PaletteSort) -> Vec<usize> {
    let keys: Vec<Oklch> = colors.iter().map(|c| Oklch::from_color(*c)).collect();
    let mut order: Vec<usize> = (0..colors.len()).collect();
    match by {
        PaletteSort::Hue => order.sort_by(|&a, &b| {
            let (a, b) = (&keys[a], &keys[b]);
            let grey = |o: &Oklch| o.c < 0.02;
            match (grey(a), grey(b)) {
                (true, true) => a.l.total_cmp(&b.l),
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                (false, false) => a.h.total_cmp(&b.h),
            }
        }),
        PaletteSort::Lightness => order.sort_by(|&a, &b| keys[b].l.total_cmp(&keys[a].l)),
        PaletteSort::Chroma => order.sort_by(|&a, &b| keys[b].c.total_cmp(&keys[a].c)),
    }
    order
}

/// `colors` put in order (see [`sort_order`]).
pub fn sort_colors(colors: &mut [Color], by: PaletteSort) {
    let sorted: Vec<Color> = sort_order(colors, by).into_iter().map(|i| colors[i]).collect();
    colors.copy_from_slice(&sorted);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red() -> Color {
        Color::from_rgba8(255, 0, 0, 255)
    }

    fn hue_of(c: Color) -> f32 {
        Hsb::from_color(c).h
    }

    /// The angle between two hues, 0 to 180.
    fn apart(a: f32, b: f32) -> f32 {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    }

    #[test]
    fn complementary_of_red_is_cyan_on_the_classic_wheel() {
        let p = harmony(red(), Harmony::Complementary, 2, Wheel::Classic);
        assert_eq!(p[0].to_rgba8(), [255, 0, 0, 255]);
        assert_eq!(p[1].to_rgba8(), [0, 255, 255, 255]);
    }

    #[test]
    fn the_rules_keep_their_angles() {
        let base = Color::from_rgba8(200, 60, 80, 255);
        let h0 = hue_of(base);
        for rule in Harmony::ALL {
            let k = rule.offsets().len();
            let p = harmony(base, rule, k, Wheel::Classic);
            if rule == Harmony::Monochromatic {
                continue;
            }
            for (c, off) in p.iter().zip(rule.offsets()) {
                assert!(apart(hue_of(*c), h0 + off) < 2.0, "{rule:?}: a hue is {} not {}", hue_of(*c), h0 + off);
            }
        }
    }

    #[test]
    fn every_rule_and_count_gives_that_many_finite_colours() {
        let base = Color::from_rgba8(30, 140, 200, 255);
        for rule in Harmony::ALL {
            for wheel in Wheel::ALL {
                for n in 1..=MAX_COLORS + 3 {
                    let p = harmony(base, rule, n, wheel);
                    assert_eq!(p.len(), n.clamp(1, MAX_COLORS), "{rule:?} {wheel:?} {n}");
                    assert!(p.iter().all(|c| [c.r, c.g, c.b, c.a].iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v))));
                    if rule != Harmony::Monochromatic {
                        assert_eq!(p[0].to_hex(), base.to_hex(), "the base comes first");
                    }
                }
            }
        }
    }

    #[test]
    fn monochromatic_keeps_one_hue_and_runs_from_light_to_dark() {
        let base = Color::from_rgba8(40, 120, 220, 255);
        let p = harmony(base, Harmony::Monochromatic, 6, Wheel::Classic);
        assert!(p.windows(2).all(|w| w[0].luminance() >= w[1].luminance()));
        assert!(p.iter().all(|c| apart(hue_of(*c), hue_of(base)) < 3.0));
    }

    #[test]
    fn regenerate_keeps_the_locked_colours_and_is_repeatable() {
        let slots: Vec<(Color, bool)> = vec![
            (Color::from_rgba8(10, 20, 30, 255), false),
            (Color::from_rgba8(200, 80, 40, 255), true),
            (Color::from_rgba8(1, 2, 3, 255), false),
            (Color::from_rgba8(90, 90, 200, 255), true),
            (Color::from_rgba8(5, 6, 7, 255), false),
        ];
        let a = regenerate(&slots, Harmony::Triadic, Wheel::Classic, 7);
        let b = regenerate(&slots, Harmony::Triadic, Wheel::Classic, 7);
        let c = regenerate(&slots, Harmony::Triadic, Wheel::Classic, 8);
        assert_eq!(a.len(), 5);
        assert_eq!(a.iter().map(|c| c.to_hex()).collect::<Vec<_>>(), b.iter().map(|c| c.to_hex()).collect::<Vec<_>>());
        assert_ne!(a.iter().map(|c| c.to_hex()).collect::<Vec<_>>(), c.iter().map(|c| c.to_hex()).collect::<Vec<_>>());
        for i in [1, 3] {
            assert_eq!(a[i].to_hex(), slots[i].0.to_hex());
            assert_eq!(c[i].to_hex(), slots[i].0.to_hex());
        }
        assert!(regenerate(&[], Harmony::Triadic, Wheel::Classic, 1).is_empty());
        let all_locked: Vec<(Color, bool)> = slots.iter().map(|(c, _)| (*c, true)).collect();
        let kept = regenerate(&all_locked, Harmony::Triadic, Wheel::Perceptual, 3);
        assert_eq!(kept.iter().map(|c| c.to_hex()).collect::<Vec<_>>(), slots.iter().map(|(c, _)| c.to_hex()).collect::<Vec<_>>());
    }

    #[test]
    fn extraction_finds_the_colours_most_common_first() {
        let mut px = vec![[220u8, 20, 20, 255]; 600];
        px.extend(vec![[20u8, 30, 210, 255]; 400]);
        px.extend(vec![[0u8, 255, 0, 0]; 5000]); // see-through: skipped
        let p = extract_palette(&px, 2);
        assert_eq!(p.len(), 2);
        let near = |c: Color, rgb: [u8; 3]| {
            let v = c.to_rgba8();
            (0..3).all(|i| (i32::from(v[i]) - i32::from(rgb[i])).abs() < 12)
        };
        assert!(near(p[0], [220, 20, 20]), "the red first: {:?}", p[0].to_rgba8());
        assert!(near(p[1], [20, 30, 210]), "then the blue: {:?}", p[1].to_rgba8());
        // More colours asked for than the picture has: only what it has.
        assert!(extract_palette(&px, 10).len() <= 2);
        assert!(extract_palette(&[[1, 2, 3, 0]; 10], 4).is_empty());
        assert!(extract_palette(&[], 4).is_empty());
    }

    #[test]
    fn extraction_is_repeatable_and_bounded() {
        let px: Vec<[u8; 4]> = (0..5000u32).map(|i| [(i * 7 % 256) as u8, (i * 13 % 256) as u8, (i * 29 % 256) as u8, 255]).collect();
        let a = extract_palette(&px, 8);
        let b = extract_palette(&px, 8);
        assert_eq!(a.iter().map(|c| c.to_hex()).collect::<Vec<_>>(), b.iter().map(|c| c.to_hex()).collect::<Vec<_>>());
        assert!(!a.is_empty() && a.len() <= 8);
        assert!(extract_palette(&px, 1000).len() <= MAX_EXTRACTED);
    }

    #[test]
    fn sorting_orders_by_the_key() {
        let mut p = vec![
            Color::from_rgba8(0, 0, 255, 255),
            Color::from_rgba8(128, 128, 128, 255),
            Color::from_rgba8(255, 0, 0, 255),
            Color::from_rgba8(20, 20, 20, 255),
        ];
        sort_colors(&mut p, PaletteSort::Lightness);
        assert!(p.windows(2).all(|w| Oklch::from_color(w[0]).l >= Oklch::from_color(w[1]).l));
        sort_colors(&mut p, PaletteSort::Hue);
        assert_eq!(p[0].to_rgba8(), [20, 20, 20, 255], "greys first, dark to light");
        assert_eq!(p[1].to_rgba8(), [128, 128, 128, 255]);
        sort_colors(&mut p, PaletteSort::Chroma);
        assert!(p.windows(2).all(|w| Oklch::from_color(w[0]).c >= Oklch::from_color(w[1]).c));
    }

    #[test]
    fn names_round_trip() {
        for h in Harmony::ALL {
            assert_eq!(Harmony::from_id(h.id()), Some(h));
        }
        for w in Wheel::ALL {
            assert_eq!(Wheel::from_id(w.id()), Some(w));
        }
        assert_eq!(Harmony::from_id("nonsense"), None);
    }
}
