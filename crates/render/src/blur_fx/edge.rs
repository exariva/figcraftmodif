//! Edge-aware kinds: Smart blur, Directional smooth and Jagged edges (ported from TraceDraw's
//! `fx/blur.rs`), on premultiplied pixels.

use tiny_skia::Pixmap;

use super::sampling::{Src, box_average, map_pixels, pack, to_u8};

/// Largest Smart blur window radius (pixels): the window grows with the view's scale, not past this.
const MAX_SMART_RADIUS: i32 = 6;

fn luma(c: [f32; 4]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// Smart blur: each pixel becomes the mean of the pixels within `1 + amount / 25` (scaled by the
/// view, at most six) pixels whose every channel is within 80 % of `amount` levels of its own, so
/// flat areas smooth and edges stay.
pub(super) fn smart(p: &mut Pixmap, amount: f32, scale: f32) {
    if !amount.is_finite() {
        return;
    }
    let amount = amount.clamp(1.0, 100.0);
    let scale = if scale.is_finite() { scale.max(0.0) } else { 1.0 };
    let r = (((1.0 + amount / 25.0) * scale).round() as i32).clamp(1, MAX_SMART_RADIUS);
    let limit = amount * 0.8;
    map_pixels(p, move |src, x, y| {
        let (x, y) = (i64::from(x), i64::from(y));
        let Some(c) = src.at(x, y) else { return [0; 4] };
        let mut acc = [0f32; 4];
        let mut n = 0.0f32;
        for dy in -r..=r {
            for dx in -r..=r {
                let Some(q) = src.at(x + i64::from(dx), y + i64::from(dy)) else { continue };
                if q.iter().zip(&c).all(|(a, b)| (a - b).abs() <= limit) {
                    for (s, v) in acc.iter_mut().zip(q) {
                        *s += v;
                    }
                    n += 1.0;
                }
            }
        }
        if n == 0.0 { pack(c, 1.0) } else { pack(acc, 1.0 / n) }
    });
}

/// Directional smooth: of four directions, the one along which the two neighbours differ least in
/// brightness; the pixel moves `amount` percent towards the mean of those two and itself.
pub(super) fn directional(p: &mut Pixmap, amount: f32, scale: f32) {
    if !amount.is_finite() {
        return;
    }
    let t = amount.clamp(1.0, 100.0) / 100.0;
    // The neighbours sit one unit away (a pixel at scale 1), so the look holds at any zoom.
    let s = step(scale);
    let dirs: [(i64, i64); 4] = [(s, 0), (0, s), (s, s), (s, -s)];
    map_pixels(p, move |src: &Src, x, y| {
        let (x, y) = (i64::from(x), i64::from(y));
        let q = src.clamped(x, y);
        let mut best = (f32::MAX, q);
        for (dx, dy) in dirs {
            let a = src.clamped(x + dx, y + dy);
            let b = src.clamped(x - dx, y - dy);
            let d = (luma(a) - luma(b)).abs();
            if d < best.0 {
                best = (d, std::array::from_fn(|i| (a[i] + b[i] + q[i]) / 3.0));
            }
        }
        pack(std::array::from_fn(|i| q[i] + (best.1[i] - q[i]) * t), 1.0)
    });
}

/// A one-unit step in pixels at `scale`: 1 to 8.
pub(super) fn step(scale: f32) -> i64 {
    if scale.is_finite() { (scale.round() as i64).clamp(1, 8) } else { 1 }
}

/// Jagged edges: a box average (window radius `rx` by `ry` pixels) blended in by how far each pixel
/// is in brightness from it (at least 20 %, at most 100 %), which softens stair steps and leaves
/// flat areas alone.
pub(super) fn jagged(p: &mut Pixmap, rx: usize, ry: usize) {
    let avg = box_average(p, rx.max(1), ry.max(1));
    let w = p.width() as usize;
    if w == 0 || avg.len() != p.data().len() {
        return;
    }
    crate::fx::rows_mut(p.data_mut(), w, |first, rows| {
        let start = first * w * 4;
        for (i, px) in rows.chunks_exact_mut(4).enumerate() {
            let at = start + i * 4;
            let Some(a) = avg.get(at..at + 4) else { continue };
            let q = [f32::from(px[0]), f32::from(px[1]), f32::from(px[2]), f32::from(px[3])];
            let m = [f32::from(a[0]), f32::from(a[1]), f32::from(a[2]), f32::from(a[3])];
            let diff = (luma(q) - luma(m)).abs() / 255.0;
            let t = (diff * 3.0).min(1.0) * 0.8 + 0.2;
            for (d, (qc, mc)) in px.iter_mut().zip(q.iter().zip(&m)) {
                *d = to_u8(qc + (mc - qc) * t);
            }
        }
    });
}
