//! Low pass, Soften and Smooth: a light blur mixed back with the original (ported from TraceDraw's
//! `fx/blur.rs`).

use tiny_skia::Pixmap;

use super::sampling::{box_average, mix_with};
use crate::fx;

/// Standard deviation Soften blurs with (pixels at scale 1).
const SOFTEN_SIGMA: f64 = 0.7;

/// A Gaussian of `sigma` pixels mixed in by `amount` percent.
pub(super) fn low_pass(p: &mut Pixmap, sigma: f64, amount: f64) {
    mixed_gaussian(p, sigma, amount);
}

/// A very light Gaussian mixed in by `amount` percent.
pub(super) fn soften(p: &mut Pixmap, scale: f64, amount: f64) {
    mixed_gaussian(p, SOFTEN_SIGMA * scale.max(1.0), amount);
}

/// A 3 by 3 box mixed in by `amount` percent.
pub(super) fn smooth(p: &mut Pixmap, amount: f64, scale: f64) {
    let r = super::edge::step(scale as f32) as usize;
    let boxed = box_average(p, r, r);
    mix_with(p, &boxed, (amount / 100.0) as f32);
}

fn mixed_gaussian(p: &mut Pixmap, sigma: f64, amount: f64) {
    if !(sigma.is_finite() && amount.is_finite()) || sigma <= 0.0 {
        return;
    }
    let mut blurred = p.clone();
    fx::blur(&mut blurred, sigma.min(fx::MAX_SIGMA));
    mix_with(p, blurred.data(), (amount / 100.0) as f32);
}
