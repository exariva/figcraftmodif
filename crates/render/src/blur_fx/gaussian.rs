//! Gaussian Blur FX: one radius everywhere, or a radius that ramps over the object: along a line,
//! round a point (a circle or a diamond), by the angle round a point, either side of a line, or
//! between freeform pins; with easing and a sharp share.
//!
//! The ramp blurs the pixels at a few radii between its smallest and largest, spaced geometrically,
//! and blends each pixel between the two levels around its own radius. Each level is one Gaussian
//! made by `fx::blur` (three box passes, linear in the pixel count whatever the radius, parallel for
//! large pixmaps), so the cost is a handful of uniform blurs, and it does not depend on the shape:
//! a shape only decides which radius a pixel wants ([`Ramp::sigma`], [`field`]).
//!
//! Uniform, Linear, Radial and Tilt-shift are not made here: they call the Layer blur's own code
//! (`crate::blur`), so they give the same pixels as the Effects blur. The shapes it lacks (Angular,
//! Diamond, Freeform) are made here on the same plan.
//!
//! To add a ramp shape: a variant of [`Shape`], its arm in [`Ramp::sigma`], and its mode in
//! `figcraft_doc::blur_fx::RampMode` with the mapping in [`apply`].

use std::f64::consts::PI;

use figcraft_doc::BlurEase;
use figcraft_doc::blur_fx::{BlurFx, RampEase, RampMode};
use figcraft_geom::Point;
use tiny_skia::{IntRect, Pixmap};

use super::Frame;
use crate::fx;

/// Most blur levels a ramp draws.
const MAX_LEVELS: usize = 8;
/// Ratio between neighbouring levels' radii (above one pixel).
const LEVEL_RATIO: f64 = 1.5;

pub(super) fn apply(p: &mut Pixmap, b: &BlurFx, f: &Frame) {
    // The radius is about two standard deviations.
    let sigma = |r: f64| (r / 2.0 * f.scale).clamp(0.0, fx::MAX_SIGMA);
    let end = sigma(b.radius);
    let shape = match b.ramp {
        RampMode::Uniform => {
            fx::blur(p, end);
            return;
        }
        RampMode::Freeform => {
            // With no pins there is nothing to interpolate: the plain radius, everywhere.
            if f.pins.is_empty() {
                fx::blur(p, end);
            } else {
                let pins: Vec<(Point, f64)> = f.pins.iter().map(|(at, r)| (*at, sigma(*r))).collect();
                field(p, &pins);
            }
            return;
        }
        RampMode::Linear | RampMode::Radial | RampMode::Tilt => {
            // The Layer blur's own ramp: the same pixels as the Effects blur.
            let shape = match b.ramp {
                RampMode::Radial => crate::blur::Shape::Round,
                RampMode::Tilt => crate::blur::Shape::Band,
                _ => crate::blur::Shape::Line,
            };
            let look = crate::blur::Look { shape, ease: effect_ease(b.ease), focus: b.focus };
            crate::blur::progressive_shaped(p, sigma(b.start_radius), end, f.start, f.end, look);
            return;
        }
        RampMode::Angular => Shape::Angle,
        RampMode::Diamond => Shape::Diamond,
    };
    ramp(p, sigma(b.start_radius), end, f.start, f.end, Look { shape, ease: b.ease, focus: b.focus });
}

/// The Layer blur's name for one of the easings.
fn effect_ease(e: RampEase) -> BlurEase {
    match e {
        RampEase::Linear => BlurEase::Linear,
        RampEase::EaseIn => BlurEase::EaseIn,
        RampEase::EaseOut => BlurEase::EaseOut,
        RampEase::EaseInOut => BlurEase::EaseInOut,
    }
}

/// What the radius follows from the start point (the shapes the Layer blur does not have).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Shape {
    /// The angle round the start point from the line's direction: 0 along it, 1 straight behind.
    Angle,
    /// The distance from the start point as a diamond whose corners lie on the line and across it.
    Diamond,
}

/// How a ramp looks: its shape, easing and sharp share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Look {
    pub shape: Shape,
    pub ease: RampEase,
    pub focus: f64,
}

/// The blur's standard deviation over the pixmap (pixels): `s0` at the start and before it, `s1` at
/// the end and past it.
struct Ramp {
    look: Look,
    a: Point,
    len: f64,
    /// The line's unit direction.
    ex: f64,
    ey: f64,
    s0: f64,
    s1: f64,
}

impl Ramp {
    fn new(s0: f64, s1: f64, a: Point, b: Point, look: Look) -> Option<Ramp> {
        let d = b - a;
        let len2 = d.hypot2();
        if !(len2.is_finite() && len2 > 1e-12 && a.x.is_finite() && a.y.is_finite()) {
            return None;
        }
        let len = len2.sqrt();
        Some(Ramp { look, a, len, ex: d.x / len, ey: d.y / len, s0, s1 })
    }

    fn sigma(&self, x: f64, y: f64) -> f64 {
        let (dx, dy) = (x + 0.5 - self.a.x, y + 0.5 - self.a.y);
        let (along, across) = (dx * self.ex + dy * self.ey, dy * self.ex - dx * self.ey);
        let v = match self.look.shape {
            Shape::Angle => across.atan2(along).abs() / PI,
            Shape::Diamond => (along.abs() + across.abs()) / self.len,
        };
        let focus = self.look.focus.clamp(0.0, 0.95);
        let t = self.look.ease.apply((v - focus) / (1.0 - focus));
        self.s0 + (self.s1 - self.s0) * t
    }
}

/// The radii blurred for a ramp from `lo` to `hi` (pixels): `lo`, then geometric steps from one
/// pixel (or `lo`) up to `hi`, at most [`MAX_LEVELS`].
pub(super) fn levels(lo: f64, hi: f64) -> Vec<f64> {
    let mut out = Vec::with_capacity(MAX_LEVELS);
    let base = lo.max(1.0);
    if lo < base {
        out.push(lo);
    }
    if hi <= base {
        if hi > lo || out.is_empty() {
            out.push(hi);
        }
        return out;
    }
    let steps = ((hi / base).ln() / LEVEL_RATIO.ln()).ceil().clamp(1.0, (MAX_LEVELS - 2) as f64) as usize;
    out.extend((0..steps).map(|k| base * (hi / base).powf(k as f64 / steps as f64)));
    out.push(hi);
    out
}

/// The level below `s` and the weight (0..=255) of the level above it.
fn bracket(levels: &[f64], s: f64) -> (u8, u8) {
    let n = levels.len();
    if n < 2 {
        return (0, 0);
    }
    let k = levels.partition_point(|v| *v <= s).saturating_sub(1).min(n - 2);
    let (Some(lo), Some(hi)) = (levels.get(k), levels.get(k + 1)) else { return (0, 0) };
    let f = if hi > lo { ((s - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
    (k as u8, (f * 255.0).round() as u8)
}

/// A ramped blur of `p`: standard deviation `s0` at pixel point `a` (and before it) to `s1` at `b`
/// (and past it). A degenerate line, or equal ends, blurs with `s1` everywhere.
pub(super) fn ramp(p: &mut Pixmap, s0: f64, s1: f64, a: Point, b: Point, look: Look) {
    let cap = |s: f64| if s.is_finite() { s.clamp(0.0, fx::MAX_SIGMA) } else { 0.0 };
    let (s0, s1) = (cap(s0), cap(s1));
    let Some(r) = Ramp::new(s0, s1, a, b, look).filter(|_| (s1 - s0).abs() >= 0.05) else {
        fx::blur(p, s1);
        return;
    };
    render(p, s0.min(s1), s0.max(s1), |x, y| r.sigma(x, y));
}

/// A blur whose standard deviation is interpolated between pins: each is a pixel point and the
/// standard deviation there. Inverse-distance weighted (squared), so a pixel takes the value of the
/// pin it is on and a blend of the near ones elsewhere. Nothing happens without pins.
pub(super) fn field(p: &mut Pixmap, pins: &[(Point, f64)]) {
    let cap = |s: f64| if s.is_finite() { s.clamp(0.0, fx::MAX_SIGMA) } else { 0.0 };
    let pins: Vec<(f64, f64, f64)> =
        pins.iter().filter(|(at, _)| at.x.is_finite() && at.y.is_finite()).map(|(at, s)| (at.x, at.y, cap(*s))).collect();
    if pins.is_empty() {
        return;
    }
    let (lo, hi) = pins.iter().fold((f64::MAX, 0.0f64), |(lo, hi), (_, _, s)| (lo.min(*s), hi.max(*s)));
    if hi - lo < 0.05 {
        fx::blur(p, hi);
        return;
    }
    render(p, lo, hi, |x, y| {
        let (px, py) = (x + 0.5, y + 0.5);
        let (mut num, mut den) = (0.0, 0.0);
        for &(qx, qy, s) in &pins {
            let d2 = (px - qx) * (px - qx) + (py - qy) * (py - qy);
            if d2 < 1e-6 {
                return s;
            }
            let w = 1.0 / d2;
            num += w * s;
            den += w;
        }
        num / den
    });
}

/// Blur `p` with a standard deviation (pixels) of `at(x, y)` at each pixel, which lies in `lo..=hi`.
fn render(p: &mut Pixmap, lo: f64, hi: f64, at: impl Fn(f64, f64) -> f64) {
    let (w, h) = (p.width(), p.height());
    // The levels span the whole ramp, not just the part on this pixmap, so a layer cut into bands
    // blends the same levels as the whole layer would.
    let lv = levels(lo, hi);
    // Each level's pixels: the box they lie in (inclusive), where it is used at all.
    let mut used: [Option<[u32; 4]>; MAX_LEVELS] = [None; MAX_LEVELS];
    let mut mark = |k: usize, x: u32, y: u32| {
        if let Some(u) = used.get_mut(k) {
            *u = Some(match *u {
                Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
                None => [x, y, x, y],
            });
        }
    };
    let mut sel: Vec<(u8, u8)> = Vec::with_capacity(w as usize * h as usize);
    for y in 0..h {
        for x in 0..w {
            let (k, f) = bracket(&lv, at(f64::from(x), f64::from(y)));
            mark(usize::from(k), x, y);
            if f > 0 {
                mark(usize::from(k) + 1, x, y);
            }
            sel.push((k, f));
        }
    }
    // Each pixel: sum of weight times level value, the weights of its two levels summing to 255.
    let mut acc = vec![0u16; p.data().len()];
    for (k, s) in lv.iter().enumerate() {
        let Some(Some([x0, y0, x1, y1])) = used.get(k).copied() else { continue };
        // A level is blurred only round the pixels that use it: a blur reads at most 3 sigma + 3
        // pixels away, so the result is exact.
        let reach = (s * 3.0).ceil() as u32 + 3;
        let (cx, cy) = (x0.saturating_sub(reach), y0.saturating_sub(reach));
        let (cw, ch) = ((x1 + reach + 1).min(w) - cx, (y1 + reach + 1).min(h) - cy);
        let Some(mut level) = IntRect::from_xywh(cx as i32, cy as i32, cw, ch).and_then(|rect| p.clone_rect(rect)) else { continue };
        fx::blur(&mut level, *s);
        let ld = level.data();
        let row = cw as usize * 4;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let i = (y * w + x) as usize;
                let Some(&(j, f)) = sel.get(i) else { continue };
                let j = usize::from(j);
                let wgt = if j == k {
                    255 - u16::from(f)
                } else if j + 1 == k {
                    u16::from(f)
                } else {
                    continue;
                };
                let li = (y - cy) as usize * row + (x - cx) as usize * 4;
                if let (Some(px), Some(out)) = (ld.get(li..li + 4), acc.get_mut(i * 4..i * 4 + 4)) {
                    for (o, c) in out.iter_mut().zip(px) {
                        *o += wgt * u16::from(*c);
                    }
                }
            }
        }
    }
    for (d, a) in p.data_mut().iter_mut().zip(&acc) {
        *d = ((u32::from(*a) + 127) / 255) as u8;
    }
}
