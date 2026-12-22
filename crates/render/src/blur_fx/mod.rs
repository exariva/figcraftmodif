//! Blur FX: the pixels of the dedicated Blur tool (task T30), a second blur next to `crate::blur`
//! (the Layer / Background blur effects), which this module never calls or changes.
//!
//! [`apply`] blurs one layer pixmap by one [`BlurFx`]; [`reach`] says how far past its box the
//! blur spreads, so a caller can grow the layer by that much first. One file per family:
//!
//! - `gaussian.rs`: Gaussian, uniform or ramped (linear, radial, tilt-shift, angular, diamond or
//!   between freeform pins, with easing)
//! - `lens.rs`: Lens blur (a flat disc, with boosted highlights)
//! - `streak.rs`: Motion, Spin, Zoom
//! - `edge.rs`: Smart blur, Directional smooth, Jagged edges
//! - `soft.rs`: Low pass, Soften, Smooth
//! - `sampling.rs`: the shared pixel reads, parallel row map and box average
//!
//! To add a kind: a variant in `figcraft_doc::blur_fx::BlurKind`, a function in the file of its
//! family, one arm in [`apply`] (and in `BlurFx::reach` if it spreads past the box).

mod edge;
mod gaussian;
mod lens;
mod sampling;
mod soft;
mod streak;
#[cfg(test)]
mod tests;

use figcraft_doc::blur_fx::{BlurFx, BlurKind};
use figcraft_geom::{Affine, Point};
use tiny_skia::Pixmap;

use crate::fx;

/// The blur's points in the pixmap's pixels, and the scale from units to pixels.
struct Frame {
    scale: f64,
    center: Point,
    start: Point,
    end: Point,
    /// A Freeform ramp's pins: each pin's point in pixels and its radius (units). Empty otherwise.
    pins: Vec<(Point, f64)>,
}

/// Blur `p` with `b`. `size` is the layer's box (local units, for the unit-box points), `xf` maps
/// local units to `p`'s pixels and `scale` is device pixels per unit. A hidden blur, or one that
/// would change nothing, leaves `p` as it is.
pub fn apply(p: &mut Pixmap, b: &BlurFx, size: (f64, f64), xf: Affine, scale: f64) {
    if b.is_noop() {
        return;
    }
    let b = b.sanitized();
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let at = |u: (f64, f64)| xf * Point::new(u.0 * size.0, u.1 * size.1);
    let pins = if b.kind.uses_ramp() && b.ramp.uses_pins() { b.pins.iter().map(|p| (at((p.x, p.y)), p.radius)).collect() } else { Vec::new() };
    let frame = Frame { scale, center: at(b.center), start: at(b.start), end: at(b.end), pins };
    // A standard deviation is about half the radius.
    let sigma = (b.radius / 2.0 * scale).clamp(0.0, fx::MAX_SIGMA);
    let amount = b.amount;
    match b.kind {
        BlurKind::Gaussian => gaussian::apply(p, &b, &frame),
        BlurKind::Lens => lens::apply(p, b.radius * scale, b.boost),
        BlurKind::Motion => streak::motion(p, (b.distance * scale) as f32, pixel_angle(xf, b.angle) as f32),
        BlurKind::Spin => streak::spin(p, frame.center, amount as f32),
        BlurKind::Zoom => streak::zoom(p, frame.center, amount as f32),
        BlurKind::Smart => edge::smart(p, amount as f32, scale as f32),
        BlurKind::Directional => edge::directional(p, amount as f32, scale as f32),
        BlurKind::LowPass => soft::low_pass(p, sigma, amount),
        BlurKind::Soften => soft::soften(p, scale, amount),
        BlurKind::Smooth => soft::smooth(p, amount, scale),
        BlurKind::Jagged => edge::jagged(p, (b.width * scale).round().clamp(1.0, 40.0) as usize, (b.height * scale).round().clamp(1.0, 40.0) as usize),
    }
}

/// How far (device pixels, rounded up) `b` spreads a layer's pixels past its box at `scale`.
pub fn reach(b: &BlurFx, scale: f64) -> f64 {
    if b.is_noop() {
        return 0.0;
    }
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    (b.reach() * scale).ceil()
}

/// A direction in degrees (0 = right, counter-clockwise, as the panel shows it) turned by `xf`
/// (rotation, flip) into the pixmap's pixels, so a motion streak turns with its object.
fn pixel_angle(xf: Affine, deg: f64) -> f64 {
    let [a, b, c, d, _, _] = xf.as_coeffs();
    let (dx, dy) = (deg.to_radians().cos(), -deg.to_radians().sin());
    let (vx, vy) = (a * dx + c * dy, b * dx + d * dy);
    if vx == 0.0 && vy == 0.0 || !(vx.is_finite() && vy.is_finite()) {
        return deg;
    }
    (-vy).atan2(vx).to_degrees()
}
