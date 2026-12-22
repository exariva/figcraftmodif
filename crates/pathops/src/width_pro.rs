//! Width Pro's geometry: no document, no UI, no serialization (see `plan/T34.md` and
//! `plan/spec-width-pro.md`).
//!
//! The idea (after IllustKit's Brush Width Tool): a stroke is drawn by an elliptical **nib** with a
//! size, a roundness (1 = circle, 0 = flat nib) and an angle. A [`Ring`] sets those three at one place
//! along the path, and they are interpolated between rings. A circle gives a constant width; a flat
//! or oval nib gives real calligraphy, because the width then depends on how the path runs against
//! the nib.
//!
//! The renderer (`width.rs`) knows widths and the turn of the cross-section, not nibs, so [`bake`]
//! turns the rings into an ordinary [`WidthProfile`] (width scale and turn per place) that the existing
//! outline code draws. Nothing in `width.rs` or in the old width tool changes.
//!
//! The envelope of an ellipse moving along a path: for a path direction `d` and normal `n`, the edge on
//! the `+n` side is the point of the ellipse whose own normal is `n`. If `h` is the support of the
//! ellipse in direction `n` and `s` how far that point lies along `d`, the edge is
//! `p + h*n + s*d`, which is the stroke model's `p + H*(n*cos a - d*sin a)` with `H = hypot(h, s)` and
//! `a = atan2(-s, h)`. So any nib bakes exactly into a (width, turn) pair at each place.

use figcraft_doc::{WidthPoint, WidthProfile};
use figcraft_geom::kurbo::{self, BezPath, PathEl, Point, Vec2};

/// The most the baked cross-section turns (degrees), as the stroke model allows.
const MAX_TURN: f64 = 89.0;
/// Baking: a baked place is dropped when the width (in stroke weights) and the turn (degrees) of the
/// profile through the kept places stay within these of it.
const SCALE_TOL: f64 = 0.02;
const ANGLE_TOL: f64 = 1.5;
/// Flattening accuracy of the path (path units).
const FLATTEN: f64 = 0.05;

/// One control ring: an elliptical nib at position `t` (0..1 along the path).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub t: f64,
    /// Full length of the nib's long axis, in stroke weights (1 = the stroke's weight).
    pub size: f64,
    /// Short axis over long axis: 1 is a circle (constant width), 0 a flat nib.
    pub round: f64,
    /// Turn of the long axis in degrees. See `fixed`.
    pub angle: f64,
    /// True: `angle` is from the x axis (a calligraphy nib that keeps its angle whatever way the path
    /// runs). False: from the path's normal (positive = clockwise on screen), so the nib follows the path.
    pub fixed: bool,
}

impl Ring {
    /// A circle of `size` stroke weights at `t`: it changes nothing but the width.
    pub const fn new(t: f64, size: f64) -> Ring {
        Ring { t, size, round: 1.0, angle: 0.0, fixed: false }
    }
}

fn unit(v: Vec2) -> Option<Vec2> {
    let n = v.hypot();
    (n > 1e-12 && n.is_finite()).then(|| v / n)
}

/// The width scale (full width over the stroke weight) and the turn of the cross-section in degrees
/// that a nib with these settings gives where the path runs along `dir`. A nib lying along the path
/// has no width: `(0, 0)`.
pub fn nib_at(size: f64, round: f64, angle_deg: f64, fixed: bool, dir: Vec2) -> (f64, f64) {
    let d = unit(dir).unwrap_or(Vec2::new(1.0, 0.0));
    let n = d.turn_90();
    let a = size.max(0.0) / 2.0;
    let b = a * round.clamp(0.0, 1.0);
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    // The long axis: from the page's x axis, or the normal turned clockwise by the angle.
    let u = if fixed { Vec2::new(cos, sin) } else { n * cos - d * sin };
    let w = u.turn_90();
    let (nu, nw) = (n.dot(u), n.dot(w));
    let h = ((a * nu).powi(2) + (b * nw).powi(2)).sqrt();
    if h < 1e-12 {
        return (0.0, 0.0);
    }
    // The point of the ellipse whose normal is `n`.
    let c = (u * (a * a * nu) + w * (b * b * nw)) / h;
    let (hn, s) = (c.dot(n), c.dot(d));
    (2.0 * hn.hypot(s), (-s).atan2(hn).to_degrees())
}

/// A smooth curve through `(ts, vs)` that never overshoots them (a monotone cubic), held flat
/// outside; `ts` rising.
fn pchip(ts: &[f64], vs: &[f64], t: f64) -> f64 {
    let n = ts.len().min(vs.len());
    if n == 0 {
        return 0.0;
    }
    if n == 1 || t <= ts[0] {
        return vs[0];
    }
    if t >= ts[n - 1] {
        return vs[n - 1];
    }
    let k = ts[..n].partition_point(|x| *x <= t).saturating_sub(1).min(n - 2);
    let h = ts[k + 1] - ts[k];
    if h <= 1e-12 {
        return vs[k + 1];
    }
    let slope = |i: usize| (vs[i + 1] - vs[i]) / (ts[i + 1] - ts[i]).max(1e-12);
    let tangent = |i: usize| -> f64 {
        if i == 0 {
            return slope(0);
        }
        if i == n - 1 {
            return slope(n - 2);
        }
        let (s0, s1) = (slope(i - 1), slope(i));
        if s0 * s1 <= 0.0 { 0.0 } else { 2.0 * s0 * s1 / (s0 + s1) }
    };
    let u = (t - ts[k]) / h;
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * vs[k] + (u3 - 2.0 * u2 + u) * h * tangent(k) + (3.0 * u2 - 2.0 * u3) * vs[k + 1] + (u3 - u2) * h * tangent(k + 1)
}

/// The nib at `t` between `rings` (by `t`): `(size, round, angle, fixed)`. No rings: a circle of 1.
pub fn ring_at(rings: &[Ring], t: f64) -> (f64, f64, f64, bool) {
    if rings.is_empty() {
        return (1.0, 1.0, 0.0, false);
    }
    let ts: Vec<f64> = rings.iter().map(|r| r.t).collect();
    let pick = |f: fn(&Ring) -> f64| pchip(&ts, &rings.iter().map(f).collect::<Vec<f64>>(), t);
    let fixed = rings.iter().rev().find(|r| r.t <= t).or(rings.first()).is_some_and(|r| r.fixed);
    (pick(|r| r.size).max(0.0), pick(|r| r.round).clamp(0.0, 1.0), pick(|r| r.angle), fixed)
}

/// Samples of one path: position along it (0..1 by length) and the direction there.
#[derive(Clone, Debug, PartialEq)]
pub struct Samples {
    pub ts: Vec<f64>,
    pub dirs: Vec<Vec2>,
    pub length: f64,
    pub closed: bool,
}

/// The point `s` along the polyline `pts` (`lens`: the length at each point), held to its ends.
fn point_at(pts: &[Point], lens: &[f64], s: f64) -> Point {
    let k = lens.partition_point(|l| *l < s).clamp(1, pts.len().saturating_sub(1).max(1));
    let (a, b) = (pts[k - 1], pts[k]);
    let (la, lb) = (lens[k - 1], lens[k]);
    a.lerp(b, if lb - la > 1e-12 { ((s - la) / (lb - la)).clamp(0.0, 1.0) } else { 0.0 })
}

/// `n` samples of the first subpath of `path`, evenly by length, with the direction at each (a
/// central difference, so it is smooth round the corners of the flattened curve). `None` for a path
/// with no length.
pub fn path_samples(path: &BezPath, n: usize) -> Option<Samples> {
    let mut pts: Vec<Point> = Vec::new();
    let (mut closed, mut done) = (false, false);
    kurbo::flatten(path.iter(), FLATTEN, |el| {
        if done {
            return;
        }
        match el {
            PathEl::MoveTo(p) => {
                if pts.is_empty() {
                    pts.push(p);
                } else {
                    done = true;
                }
            }
            PathEl::LineTo(p) => pts.push(p),
            PathEl::ClosePath => {
                closed = true;
                if let Some(&first) = pts.first()
                    && pts.last() != Some(&first)
                {
                    pts.push(first);
                }
                done = true;
            }
            _ => {}
        }
    });
    if pts.len() < 2 || n < 2 {
        return None;
    }
    let mut lens = vec![0.0];
    for w in pts.windows(2) {
        let last = lens.last().copied().unwrap_or(0.0);
        lens.push(last + (w[1] - w[0]).hypot());
    }
    let length = lens.last().copied().unwrap_or(0.0);
    if length <= 1e-9 || !length.is_finite() {
        return None;
    }
    let step = length / (n as f64 - 1.0);
    let delta = step.max(length * 1e-4);
    let (mut ts, mut dirs) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let s = step * i as f64;
        let (s0, s1) = ((s - delta).max(0.0), (s + delta).min(length));
        let d = point_at(&pts, &lens, s1) - point_at(&pts, &lens, s0);
        ts.push(s / length);
        dirs.push(unit(d).unwrap_or(Vec2::new(1.0, 0.0)));
    }
    Some(Samples { ts, dirs, length, closed })
}

/// The ordinary width profile of `rings` on a path (its `samples`): what the existing outline code
/// draws. Places are kept only where the width or the turn changes (see `SCALE_TOL`).
pub fn bake(rings: &[Ring], samples: &Samples) -> WidthProfile {
    if rings.is_empty() || samples.ts.len() < 2 {
        return WidthProfile::uniform();
    }
    let mut sorted: Vec<Ring> = rings.iter().copied().filter(|r| r.t.is_finite()).collect();
    sorted.sort_by(|a, b| a.t.total_cmp(&b.t));
    let dense: Vec<(f64, f64, f64)> = samples
        .ts
        .iter()
        .zip(&samples.dirs)
        .map(|(t, d)| {
            let (size, round, angle, fixed) = ring_at(&sorted, *t);
            let (scale, turn) = nib_at(size, round, angle, fixed, *d);
            (*t, scale, turn.clamp(-MAX_TURN, MAX_TURN))
        })
        .collect();
    simplify(&dense)
}

/// Keep the places of `dense` `(t, scale, turn)` that a line through the kept ones would miss by more
/// than the tolerances (Ramer-Douglas-Peucker); the two ends always stay.
fn simplify(dense: &[(f64, f64, f64)]) -> WidthProfile {
    let n = dense.len();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0, n - 1)];
    while let Some((lo, hi)) = stack.pop() {
        if hi <= lo + 1 {
            continue;
        }
        let (a, b) = (dense[lo], dense[hi]);
        let span = (b.0 - a.0).max(1e-12);
        let mut worst = (0.0_f64, lo);
        for (i, p) in dense.iter().enumerate().take(hi).skip(lo + 1) {
            let f = (p.0 - a.0) / span;
            let es = (p.1 - (a.1 + (b.1 - a.1) * f)).abs() / SCALE_TOL;
            let ea = (p.2 - (a.2 + (b.2 - a.2) * f)).abs() / ANGLE_TOL;
            if es.max(ea) > worst.0 {
                worst = (es.max(ea), i);
            }
        }
        if worst.0 > 1.0 {
            keep[worst.1] = true;
            stack.push((lo, worst.1));
            stack.push((worst.1, hi));
        }
    }
    let points = dense
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(p, _)| {
            let mut q = WidthPoint::new(p.0, p.1);
            q.angle = p.2;
            q
        })
        .collect();
    WidthProfile { points }
}
