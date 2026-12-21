//! What every Blur FX kind shares: a read-only snapshot of the pixels, bilinear reads, and a
//! per-pixel map that runs on rayon for large pixmaps (through `fx::rows_mut`, so a band already on
//! a pool thread does not nest).
//!
//! Pixmaps hold premultiplied RGBA8, so averaging pixel values directly is the right average for
//! colour and alpha alike: no unpremultiply step, and an average of valid pixels is valid.

use tiny_skia::Pixmap;

/// A copy of a pixmap's bytes to read from while the pixmap itself is written.
pub(super) struct Src {
    data: Vec<u8>,
    pub w: usize,
    pub h: usize,
}

impl Src {
    pub(super) fn of(p: &Pixmap) -> Src {
        Src { data: p.data().to_vec(), w: p.width() as usize, h: p.height() as usize }
    }

    /// The pixel at (`x`, `y`), or `None` off the pixmap.
    pub(super) fn at(&self, x: i64, y: i64) -> Option<[f32; 4]> {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return None;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        let px = self.data.get(i..i + 4)?;
        Some([f32::from(px[0]), f32::from(px[1]), f32::from(px[2]), f32::from(px[3])])
    }

    /// The pixel at (`x`, `y`), the nearest edge pixel past the pixmap's edge.
    pub(super) fn clamped(&self, x: i64, y: i64) -> [f32; 4] {
        let cx = x.clamp(0, (self.w as i64 - 1).max(0));
        let cy = y.clamp(0, (self.h as i64 - 1).max(0));
        self.at(cx, cy).unwrap_or([0.0; 4])
    }

    /// A bilinear read at (`x`, `y`) in pixel space, where pixel `i` is centred on `i + 0.5`.
    /// Transparent past the pixmap's edge.
    pub(super) fn bilinear(&self, x: f32, y: f32) -> [f32; 4] {
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let mut out = [0f32; 4];
        let taps: [(i64, i64, f32); 4] =
            [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)];
        for (dx, dy, w) in taps {
            if w <= 0.0 {
                continue;
            }
            if let Some(px) = self.at(x0 + dx, y0 + dy) {
                for (o, c) in out.iter_mut().zip(px) {
                    *o += w * c;
                }
            }
        }
        out
    }
}

/// A channel value rounded into a byte.
pub(super) fn to_u8(v: f32) -> u8 {
    (v + 0.5).clamp(0.0, 255.0) as u8
}

/// `acc` times `k` as a pixel.
pub(super) fn pack(acc: [f32; 4], k: f32) -> [u8; 4] {
    acc.map(|v| to_u8(v * k))
}

/// Replace every pixel of `p` by `f(source, x, y)`, where `source` is `p` as it was before.
pub(super) fn map_pixels(p: &mut Pixmap, f: impl Fn(&Src, u32, u32) -> [u8; 4] + Sync + Send) {
    let src = Src::of(p);
    let w = src.w;
    if w == 0 || src.h == 0 {
        return;
    }
    crate::fx::rows_mut(p.data_mut(), w, |first, rows| {
        for (ry, row) in rows.chunks_mut(w * 4).enumerate() {
            let y = (first + ry) as u32;
            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                px.copy_from_slice(&f(&src, x as u32, y));
            }
        }
    });
}

/// `p` moved towards `other` (same size, same layout) by `t` (0 keeps `p`, 1 is `other`).
pub(super) fn mix_with(p: &mut Pixmap, other: &[u8], t: f32) {
    let t = t.clamp(0.0, 1.0);
    let w = p.width() as usize;
    if w == 0 || t <= 0.0 || other.len() != p.data().len() {
        return;
    }
    crate::fx::rows_mut(p.data_mut(), w, |first, rows| {
        let start = first * w * 4;
        for (i, px) in rows.iter_mut().enumerate() {
            if let Some(o) = other.get(start + i) {
                *px = to_u8(f32::from(*px) + (f32::from(*o) - f32::from(*px)) * t);
            }
        }
    });
}

/// One axis of a box average: every pixel of `data` (`w` by `h`) becomes the mean of the `2r + 1`
/// pixels along its row (`horizontal`) or column, transparent past the edge (like the Gaussian).
/// Linear in the pixel count for the small windows the edge kinds use.
pub(super) fn box_axis(data: &[u8], w: usize, h: usize, r: usize, horizontal: bool) -> Vec<u8> {
    let mut out = data.to_vec();
    if w == 0 || h == 0 || r == 0 || data.len() != w * h * 4 {
        return out;
    }
    let inv = 1.0 / (2 * r + 1) as f32;
    crate::fx::rows_mut(&mut out, w, |first, rows| {
        for (ry, row) in rows.chunks_mut(w * 4).enumerate() {
            let y = first + ry;
            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                let mut acc = [0f32; 4];
                for k in 0..=2 * r {
                    // The window runs from `r` before the pixel to `r` after it.
                    let (sx, sy) = if horizontal { ((x + k).checked_sub(r), Some(y)) } else { (Some(x), (y + k).checked_sub(r)) };
                    let (Some(sx), Some(sy)) = (sx, sy) else { continue };
                    if sx >= w || sy >= h {
                        continue;
                    }
                    let i = (sy * w + sx) * 4;
                    if let Some(s) = data.get(i..i + 4) {
                        for (a, c) in acc.iter_mut().zip(s) {
                            *a += f32::from(*c);
                        }
                    }
                }
                px.copy_from_slice(&pack(acc, inv));
            }
        }
    });
    out
}

/// A box average `rx` pixels either side across and `ry` either side down (two axis passes).
pub(super) fn box_average(p: &Pixmap, rx: usize, ry: usize) -> Vec<u8> {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let across = box_axis(p.data(), w, h, rx, true);
    box_axis(&across, w, h, ry, false)
}
