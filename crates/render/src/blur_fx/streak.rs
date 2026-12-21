//! Motion, Spin and Zoom: each pixel is the mean of bilinear reads along a straight line (motion),
//! an arc round the centre (spin) or a ray towards it (zoom). Ported from TraceDraw's `fx/blur.rs`
//! (same reach and sample counts), on premultiplied pixels and across rayon rows.

use figcraft_geom::Point;
use tiny_skia::Pixmap;

use super::sampling::{map_pixels, pack};

/// Most reads a motion streak takes per pixel; longer streaks space them out.
const MAX_MOTION_READS: f32 = 96.0;
/// Most reads each side of a pixel on a spin arc or a zoom ray.
const MAX_ARC_READS: i32 = 32;

/// A streak `distance` pixels long along `angle_deg` (0 = right, counter-clockwise), centred on
/// each pixel.
pub(super) fn motion(p: &mut Pixmap, distance: f32, angle_deg: f32) {
    if !(distance.is_finite() && distance >= 0.5 && angle_deg.is_finite()) {
        return;
    }
    let a = angle_deg.to_radians();
    let (dx, dy) = (a.cos(), -a.sin());
    let n = distance.ceil().clamp(1.0, MAX_MOTION_READS) as i32;
    let step = distance / n as f32;
    let half = n as f32 / 2.0;
    let k = 1.0 / (n + 1) as f32;
    map_pixels(p, move |src, x, y| {
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        let mut acc = [0f32; 4];
        for i in 0..=n {
            let t = (i as f32 - half) * step;
            let s = src.bilinear(cx + dx * t, cy + dy * t);
            for (a, c) in acc.iter_mut().zip(s) {
                *a += c;
            }
        }
        pack(acc, k)
    });
}

/// A spin round `center` (pixel space): `amount` percent, 100 spreading half a radian each side.
pub(super) fn spin(p: &mut Pixmap, center: Point, amount: f32) {
    if !(center.x.is_finite() && center.y.is_finite() && amount.is_finite()) {
        return;
    }
    let spread = amount / 100.0 * 0.5;
    let (cx, cy) = (center.x as f32, center.y as f32);
    map_pixels(p, move |src, x, y| {
        let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
        let r = (dx * dx + dy * dy).sqrt();
        let a0 = dy.atan2(dx);
        let n = ((r * spread).ceil() as i32).clamp(1, MAX_ARC_READS);
        let mut acc = [0f32; 4];
        for i in -n..=n {
            let a = a0 + spread * i as f32 / n as f32;
            let s = src.bilinear(cx + r * a.cos(), cy + r * a.sin());
            for (a, c) in acc.iter_mut().zip(s) {
                *a += c;
            }
        }
        pack(acc, 1.0 / (2 * n + 1) as f32)
    });
}

/// A zoom towards `center` (pixel space): `amount` percent, 100 reaching 30 % of the way in.
pub(super) fn zoom(p: &mut Pixmap, center: Point, amount: f32) {
    if !(center.x.is_finite() && center.y.is_finite() && amount.is_finite()) {
        return;
    }
    let reach = amount / 100.0 * 0.3;
    let (cx, cy) = (center.x as f32, center.y as f32);
    map_pixels(p, move |src, x, y| {
        let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
        let n = (((dx * dx + dy * dy).sqrt() * reach).ceil() as i32).clamp(1, MAX_ARC_READS);
        let mut acc = [0f32; 4];
        for i in 0..=n {
            let t = 1.0 - reach * i as f32 / n as f32;
            let s = src.bilinear(cx + dx * t, cy + dy * t);
            for (a, c) in acc.iter_mut().zip(s) {
                *a += c;
            }
        }
        pack(acc, 1.0 / (n + 1) as f32)
    });
}
