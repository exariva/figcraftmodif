//! Lens blur: every pixel becomes the average of the pixels in a flat disc round it, the look of an
//! out-of-focus lens (bokeh), where a Gaussian would give a soft bell. A boost makes bright spots
//! weigh more than dim ones, so highlights bloom into discs the way they do through a lens.
//!
//! Made exact and without a kernel buffer: each row gets a running sum (per channel, and one for the
//! weights), so the part of a disc on one row is two reads, and a pixel is `2r + 1` row reads. That
//! costs a little over `2r + 1` row reads per pixel, so the radius is held to [`MAX_DISC`] pixels
//! (a bigger lens is drawn at that size), and only the box that has anything in it, grown by the
//! radius, is worked on. Rows run in parallel through `fx::rows_mut`.
//!
//! Pixmaps hold premultiplied RGBA8, so a weighted average of pixels (colour and alpha alike) is a
//! valid pixel. Past the pixmap's edge counts as transparent, like the Gaussian.

use tiny_skia::Pixmap;

use super::sampling::to_u8;

/// The widest disc radius drawn, in pixels.
const MAX_DISC: usize = 40;
/// How much a fully bright pixel weighs against a dark one, at a boost of 100 percent (it weighs
/// `1 + BOOST_GAIN`).
const BOOST_GAIN: f32 = 8.0;

/// Blur `p` by a disc of `radius` pixels, bright spots weighing more by `boost` percent (0..=100).
pub(super) fn apply(p: &mut Pixmap, radius: f64, boost: f64) {
    if !(radius.is_finite() && boost.is_finite()) {
        return;
    }
    let r = radius.round().clamp(0.0, MAX_DISC as f64) as usize;
    let (w, h) = (p.width() as usize, p.height() as usize);
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let k = (boost / 100.0).clamp(0.0, 1.0) as f32 * BOOST_GAIN;
    // Where there is anything to spread: its box, so the work skips the empty rest.
    let Some((bx0, by0, bx1, by1)) = content_box(p.data(), w, h) else { return };
    // Half the disc's width on each row of it, from `r` above the pixel to `r` below it.
    let reach = r as f64 + 0.5;
    let half: Vec<usize> = (0..=2 * r)
        .map(|i| {
            let dy = i as f64 - r as f64;
            (reach * reach - dy * dy).max(0.0).sqrt().floor() as usize
        })
        .collect();
    let disc: usize = half.iter().map(|hw| 2 * hw + 1).sum();
    let pre = running_sums(p.data(), w, k);
    let stride = (w + 1) * 5;
    let (x_lo, x_hi) = (bx0.saturating_sub(r), (bx1 + r).min(w - 1));
    let (y_lo, y_hi) = (by0.saturating_sub(r), (by1 + r).min(h - 1));
    crate::fx::rows_mut(p.data_mut(), w, |first, rows| {
        for (ry, row) in rows.chunks_mut(w * 4).enumerate() {
            let y = first + ry;
            if y < y_lo || y > y_hi {
                continue;
            }
            for x in x_lo..=x_hi {
                let mut acc = [0f32; 5];
                let mut inside = 0usize;
                for (i, hw) in half.iter().enumerate() {
                    let Some(sy) = (y + i).checked_sub(r).filter(|sy| *sy < h) else { continue };
                    let (x0, x1) = (x.saturating_sub(*hw), (x + hw + 1).min(w));
                    inside += x1 - x0;
                    let base = sy * stride;
                    let (Some(hi), Some(lo)) = (pre.get(base + x1 * 5..base + x1 * 5 + 5), pre.get(base + x0 * 5..base + x0 * 5 + 5)) else {
                        continue;
                    };
                    for ((a, hi), lo) in acc.iter_mut().zip(hi).zip(lo) {
                        *a += hi - lo;
                    }
                }
                // The disc's weight: what lies on the pixmap, and one for each transparent pixel past it.
                let total = acc[4] + (disc - inside) as f32;
                let Some(px) = row.get_mut(x * 4..x * 4 + 4) else { continue };
                if total > 0.0 {
                    for (d, c) in px.iter_mut().zip(acc) {
                        *d = to_u8(c / total);
                    }
                }
            }
        }
    });
}

/// The box (inclusive) of the pixels that are not fully transparent, `None` if there are none.
fn content_box(data: &[u8], w: usize, h: usize) -> Option<(usize, usize, usize, usize)> {
    let mut found: Option<(usize, usize, usize, usize)> = None;
    for (y, row) in data.chunks_exact(w * 4).enumerate().take(h) {
        for (x, px) in row.chunks_exact(4).enumerate() {
            if px.iter().any(|v| *v != 0) {
                found = Some(match found {
                    Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                    None => (x, y, x, y),
                });
            }
        }
    }
    found
}

/// Per row, the running sum from the left of each channel times its pixel's weight, and of the
/// weights: row `y`, entry `x` (0..=w) is at `(y * (w + 1) + x) * 5`, holding the sums of pixels
/// `0..x`. A pixel weighs `1 + k` times its brightness squared.
fn running_sums(data: &[u8], w: usize, k: f32) -> Vec<f32> {
    let rows = data.len() / (w * 4).max(1);
    let mut pre = vec![0f32; (w + 1) * rows * 5];
    for (row, out) in data.chunks_exact(w * 4).zip(pre.chunks_exact_mut((w + 1) * 5)) {
        let mut acc = [0f32; 5];
        for (x, px) in row.chunks_exact(4).enumerate() {
            let &[r, g, b, a] = px else { continue };
            let c = [f32::from(r), f32::from(g), f32::from(b), f32::from(a)];
            let lum = (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) / 255.0;
            let wgt = 1.0 + k * lum * lum;
            for (s, v) in acc.iter_mut().zip(c) {
                *s += wgt * v;
            }
            acc[4] += wgt;
            if let Some(dst) = out.get_mut((x + 1) * 5..(x + 2) * 5) {
                dst.copy_from_slice(&acc);
            }
        }
    }
    pre
}
