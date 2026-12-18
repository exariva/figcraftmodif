//! Slide Anchor Along Path, the pure part: a point that sits between exactly two segments is moved
//! along the outline it is on, and the two segments beside it are refitted so the outline stays
//! (Astute Graphics' Reposition Point, VectorCraft's `addon.pathtools.slideAnchor`). The tool itself
//! is `canvas/tools/slide_anchor.rs`.
//!
//! Where VectorCraft splits a segment and removes the old point, this keeps the network's shape:
//! the same points and the same segments in the same order (so a region's loops stay valid), only
//! the point's place and the handles of its two segments change. The segment the point slides onto
//! keeps its curve exactly (it is cut at the new place); the other one is fitted to the stretch of
//! outline it now has to cover. A slide is a signed number `t`: positive is the curve parameter along
//! the grip's first leg, negative the parameter along its second.
//!
//! The tangent-stop search is ported from VectorCraft (MIT OR Apache-2.0), as are the names.

use figcraft_doc::{HandleMirroring, VectorNetwork};
use figcraft_geom::kurbo::{CubicBez, ParamCurve, ParamCurveDeriv, ParamCurveNearest};
use figcraft_geom::{Affine, Point, Vec2};

/// How far along a neighbouring segment a point can slide: stopping short of its far end keeps a
/// segment between them.
pub const MAX_SLIDE: f64 = 0.98;
/// Steps of the search for the places on a curve with a given tangent angle or coordinate.
const SAMPLES: usize = 64;
/// Bisection steps that pin one of those places down.
const BISECT_STEPS: usize = 40;
/// A place this close to the point is the point itself.
const MIN_STOP: f64 = 1e-6;
/// Accuracy of nearest-point searches (local or page units).
const ACCURACY: f64 = 1e-6;
/// A cubic whose handles are this close to its chord is a straight line.
const FLAT: f64 = 1e-6;
/// Points taken from each of the two pieces the fit has to follow.
const FIT_SAMPLES: usize = 24;
/// Rounds of "solve the handle lengths, then re-place the samples on the curve".
const FIT_PASSES: usize = 8;

/// One of the two segments of a grip, and which end of it the point is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Leg {
    seg: usize,
    /// The point is the segment's `a` end (the segment runs away from it as stored).
    from_start: bool,
}

/// A point that can slide: it has exactly two different segments. `legs[0]` is the first, `legs[1]`
/// the second; a positive slide runs along the first, a negative one along the second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub vertex: usize,
    legs: [Leg; 2],
}

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn reversed(c: &CubicBez) -> CubicBez {
    CubicBez::new(c.p3, c.p2, c.p1, c.p0)
}

fn unit(v: Vec2) -> Option<Vec2> {
    let n = v.hypot();
    (n > 1e-9 && n.is_finite()).then(|| v / n)
}

/// The direction a curve leaves its start in (a handle on top of its point is skipped).
fn start_dir(c: &CubicBez) -> Option<Vec2> {
    [c.p1 - c.p0, c.p2 - c.p0, c.p3 - c.p0].into_iter().find_map(unit)
}

/// The direction a curve arrives at its end in.
fn end_dir(c: &CubicBez) -> Option<Vec2> {
    [c.p3 - c.p2, c.p3 - c.p1, c.p3 - c.p0].into_iter().find_map(unit)
}

/// Whether the cubic is a straight line: both handles on the chord.
fn is_flat(c: &CubicBez, tol: f64) -> bool {
    let d = c.p3 - c.p0;
    let len = d.hypot();
    let off = |p: Point| if len < 1e-12 { (p - c.p0).hypot() } else { ((p - c.p0).cross(d) / len).abs() };
    off(c.p1).max(off(c.p2)) <= tol
}

/// The leg as a curve running away from the point.
fn away(net: &VectorNetwork, leg: Leg) -> Option<CubicBez> {
    let c = net.cubic(leg.seg)?;
    [c.p0, c.p1, c.p2, c.p3].into_iter().all(finite).then(|| if leg.from_start { c } else { reversed(&c) })
}

/// Vertex `vertex` as a grip, or `None` when it cannot slide: an open end, a junction of three or
/// more segments, a segment that loops back onto the point, or a missing or non-finite vertex.
pub fn grip(net: &VectorNetwork, vertex: usize) -> Option<Grip> {
    let v = net.vertices.get(vertex)?;
    if !(v.x.is_finite() && v.y.is_finite()) {
        return None;
    }
    let inc = net.incident(vertex);
    let [(s0, a0), (s1, a1)] = inc.as_slice() else { return None };
    if s0 == s1 {
        return None;
    }
    let legs = [Leg { seg: *s0, from_start: *a0 }, Leg { seg: *s1, from_start: *a1 }];
    legs.iter().all(|l| away(net, *l).is_some()).then_some(Grip { vertex, legs })
}

impl Grip {
    /// The two legs as curves running away from the point, in the space `world` maps the network
    /// into (the page, for the pointer and the snap targets). A parameter is the same in both.
    pub fn legs(&self, net: &VectorNetwork, world: Affine) -> Option<[CubicBez; 2]> {
        Some([world * away(net, self.legs[0])?, world * away(net, self.legs[1])?])
    }

    /// Whether the segments at `net` are all still there (a grip outlives a document change only
    /// if the network is the one it was made from).
    pub fn fits(&self, net: &VectorNetwork) -> bool {
        grip(net, self.vertex) == Some(*self)
    }
}

/// The point at slide `t` on the legs.
pub fn point_at(legs: &[CubicBez; 2], t: f64) -> Point {
    if t >= 0.0 { legs[0].eval(t.min(1.0)) } else { legs[1].eval((-t).min(1.0)) }
}

/// The slide that brings the point nearest to `p`, held to [`MAX_SLIDE`].
pub fn t_at(legs: &[CubicBez; 2], p: Point) -> f64 {
    let (a, b) = (legs[0].nearest(p, ACCURACY), legs[1].nearest(p, ACCURACY));
    let t = if b.distance_sq < a.distance_sq { -b.t } else { a.t };
    t.clamp(-MAX_SLIDE, MAX_SLIDE)
}

/// Like [`t_at`] but not held to [`MAX_SLIDE`]: up to 1 or -1, the neighbouring point itself.
pub fn t_at_unclamped(legs: &[CubicBez; 2], p: Point) -> f64 {
    let (a, b) = (legs[0].nearest(p, ACCURACY), legs[1].nearest(p, ACCURACY));
    if b.distance_sq < a.distance_sq { -b.t } else { a.t }
}

/// Whether slide `t` (from [`t_at_unclamped`]) puts the point within `reach` of the far end of its leg,
/// the neighbouring point: past halfway along it, so a short leg is not taken at the first move.
pub fn at_neighbour(legs: &[CubicBez; 2], t: f64, reach: f64) -> bool {
    let (leg, u) = if t >= 0.0 { (&legs[0], t) } else { (&legs[1], -t) };
    u > 0.5 && (leg.eval(u.min(1.0)) - leg.p3).hypot() <= reach
}

/// The slides, in order, that land where the outline's tangent is at a multiple of `step_deg` from
/// `base_deg`. A straight segment has none: its tangent never reaches one or never leaves.
pub fn stops(legs: &[CubicBez; 2], base_deg: f64, step_deg: f64) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for (k, leg) in legs.iter().enumerate() {
        let sign = if k == 0 { 1.0 } else { -1.0 };
        out.extend(tangent_stops(leg, base_deg, step_deg).into_iter().filter(|u| (MIN_STOP..=MAX_SLIDE).contains(u)).map(|u| sign * u));
    }
    out.sort_by(|a, b| a.total_cmp(b));
    out
}

/// The parameters of `c` inside 0..1 where its tangent is at a multiple of `step_deg` from
/// `base_deg`, in order.
fn tangent_stops(c: &CubicBez, base_deg: f64, step_deg: f64) -> Vec<f64> {
    if is_flat(c, FLAT) || !(step_deg > 0.0 && step_deg.is_finite()) {
        return Vec::new();
    }
    let d = c.deriv();
    let base = base_deg.to_radians();
    let factor = 180.0 / step_deg;
    // Zero at each multiple, and it doesn't jump where the angle wraps round or the curve reverses.
    let f = |t: f64| {
        let v = d.eval(t).to_vec2();
        (v.hypot() > 1e-9).then(|| ((v.y.atan2(v.x) - base) * factor).sin())
    };
    let mut out = Vec::new();
    for k in 0..SAMPLES {
        let (mut a, mut b) = (k as f64 / SAMPLES as f64, (k + 1) as f64 / SAMPLES as f64);
        let (Some(fa), Some(fb)) = (f(a), f(b)) else { continue };
        if (fa < 0.0) == (fb < 0.0) {
            continue;
        }
        for _ in 0..BISECT_STEPS {
            let m = (a + b) / 2.0;
            match f(m) {
                Some(fm) if (fm < 0.0) == (fa < 0.0) => a = m,
                _ => b = m,
            }
        }
        out.push(b);
    }
    out
}

/// The slides, in order, where the point's x (`x_axis`) or y equals `value`: where the outline
/// crosses a guide, a grid line or the line through a snap target.
pub fn axis_hits(legs: &[CubicBez; 2], x_axis: bool, value: f64) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for (k, leg) in legs.iter().enumerate() {
        let sign = if k == 0 { 1.0 } else { -1.0 };
        let f = |u: f64| {
            let p = leg.eval(u);
            (if x_axis { p.x } else { p.y }) - value
        };
        for i in 0..SAMPLES {
            let (mut a, mut b) = (i as f64 / SAMPLES as f64, (i + 1) as f64 / SAMPLES as f64);
            let fa = f(a);
            if (fa < 0.0) == (f(b) < 0.0) {
                continue;
            }
            for _ in 0..BISECT_STEPS {
                let m = (a + b) / 2.0;
                if (f(m) < 0.0) == (fa < 0.0) {
                    a = m;
                } else {
                    b = m;
                }
            }
            if (MIN_STOP..=MAX_SLIDE).contains(&b) {
                out.push(sign * b);
            }
        }
    }
    out.sort_by(|a, b| a.total_cmp(b));
    out
}

/// One cubic from the start of `a` to the end of `b` (they join) that follows both: it leaves in
/// direction `d0`, arrives from direction `e` (pointing back into the curve), and only its two
/// handle lengths are free. Least squares over samples of the pieces, the samples re-placed on the
/// curve between rounds (Schneider's fit). `None` when the pieces are not finite or have no length.
fn fit_cubic(a: &CubicBez, b: &CubicBez, d0: Vec2, e: Vec2) -> Option<CubicBez> {
    let mut q: Vec<Point> = Vec::with_capacity(2 * FIT_SAMPLES + 1);
    for c in [a, b] {
        let skip = usize::from(!q.is_empty());
        q.extend((skip..=FIT_SAMPLES).map(|i| c.eval(i as f64 / FIT_SAMPLES as f64)));
    }
    if !q.iter().copied().all(finite) {
        return None;
    }
    let mut u: Vec<f64> = vec![0.0];
    for w in q.windows(2) {
        let last = u.last().copied().unwrap_or(0.0);
        u.push(last + (w[1] - w[0]).hypot());
    }
    let total = u.last().copied().unwrap_or(0.0);
    if !total.is_finite() || total <= 1e-9 {
        return None;
    }
    for s in &mut u {
        *s /= total;
    }
    let (p0, p3) = (a.p0, b.p3);
    let chord = (p3 - p0).hypot();
    let third = chord / 3.0;
    let cap = 3.0 * total;
    let eps = 1e-6 * chord.max(1e-9);
    let (mut a1, mut a2) = (third, third);
    let mut result = CubicBez::new(p0, p0 + d0 * a1, p3 + e * a2, p3);
    for _ in 0..FIT_PASSES {
        let (mut c00, mut c01, mut c11, mut x0, mut x1) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        for (pt, &s) in q.iter().zip(&u) {
            let m = 1.0 - s;
            let (b0, b1, b2, b3) = (m * m * m, 3.0 * s * m * m, 3.0 * s * s * m, s * s * s);
            let (r1, r2) = (d0 * b1, e * b2);
            let tmp = pt.to_vec2() - (p0.to_vec2() * (b0 + b1) + p3.to_vec2() * (b2 + b3));
            c00 += r1.dot(r1);
            c01 += r1.dot(r2);
            c11 += r2.dot(r2);
            x0 += r1.dot(tmp);
            x1 += r2.dot(tmp);
        }
        let det = c00 * c11 - c01 * c01;
        // Handles on one line (a straight run) make this singular: the plain third of the chord then.
        if det.abs() > 1e-9 * c00 * c11 {
            a1 = (x0 * c11 - x1 * c01) / det;
            a2 = (c00 * x1 - c01 * x0) / det;
        }
        // A handle that came out negative, tiny or huge: the plain third of the chord.
        if !(a1 > eps && a2 > eps && a1 <= cap && a2 <= cap) {
            (a1, a2) = (third, third);
        }
        result = CubicBez::new(p0, p0 + d0 * a1, p3 + e * a2, p3);
        let (d1, d2) = (result.deriv(), result.deriv().deriv());
        for (pt, s) in q.iter().zip(u.iter_mut()) {
            let diff = result.eval(*s) - *pt;
            let (v1, v2) = (d1.eval(*s).to_vec2(), d2.eval(*s).to_vec2());
            let den = v1.dot(v1) + diff.dot(v2);
            if den.abs() > 1e-12 {
                *s = (*s - diff.dot(v1) / den).clamp(0.0, 1.0);
            }
        }
        if let Some(first) = u.first_mut() {
            *first = 0.0;
        }
        if let Some(last) = u.last_mut() {
            *last = 1.0;
        }
    }
    [result.p1, result.p2].into_iter().all(finite).then_some(result)
}

/// Write `c`, a curve running away from the leg's point, into the leg's segment as handles
/// (relative to their own end points); `straight` stores no handles at all.
fn put(net: &mut VectorNetwork, leg: Leg, c: &CubicBez, straight: bool) {
    let Some(s) = net.segments.get_mut(leg.seg) else { return };
    let rel = |v: Vec2| if straight { (0.0, 0.0) } else { (v.x, v.y) };
    let (at_point, at_far) = (rel(c.p1 - c.p0), rel(c.p2 - c.p3));
    if leg.from_start {
        s.ta = at_point;
        s.tb = at_far;
    } else {
        s.tb = at_point;
        s.ta = at_far;
    }
}

/// The network with the grip's point slid by `t` (see the module note), and how far the refitted
/// segment strays from the outline it replaced (network units). The segment slid onto keeps its
/// curve exactly; segments that were straight stay straight where the outline allows it. `None`
/// when `t` is not a number or is past [`MAX_SLIDE`], or a segment cannot be fitted.
pub fn slide(net: &VectorNetwork, grip: &Grip, t: f64) -> Option<(VectorNetwork, f64)> {
    if !t.is_finite() || t.abs() > MAX_SLIDE {
        return None;
    }
    if t.abs() < MIN_STOP {
        return Some((net.clone(), 0.0));
    }
    let (k, j) = if t > 0.0 { (0, 1) } else { (1, 0) };
    let u = t.abs();
    let (lk, lj) = (away(net, grip.legs[k])?, away(net, grip.legs[j])?);
    let q = lk.eval(u);
    let kept = lk.subsegment(u..1.0);
    // The stretch the other segment now covers: from its far end back to the old place, then on to
    // the new one.
    let back = reversed(&lj);
    let head = lk.subsegment(0.0..u);
    let d0 = start_dir(&back)?;
    let into_q = unit(lk.deriv().eval(u).to_vec2()).or_else(|| end_dir(&head))?;
    let fit = fit_cubic(&back, &head, d0, -into_q)?;
    let stray = [&back, &head]
        .into_iter()
        .flat_map(|c| (0..=FIT_SAMPLES).map(move |i| c.eval(i as f64 / FIT_SAMPLES as f64)))
        .map(|p| fit.nearest(p, ACCURACY).distance_sq.sqrt())
        .fold(0.0_f64, f64::max);
    let straight = |l: Leg| net.segments.get(l.seg).is_some_and(|s| s.is_straight());
    // Two straight segments whose outline is still one straight line stay straight.
    let kept_straight = straight(grip.legs[k]);
    let fit_straight = kept_straight && straight(grip.legs[j]) && is_flat(&fit, FLAT);
    let mut out = net.clone();
    put(&mut out, grip.legs[k], &kept, kept_straight);
    put(&mut out, grip.legs[j], &reversed(&fit), fit_straight);
    if let Some(v) = out.vertices.get_mut(grip.vertex) {
        v.x = q.x;
        v.y = q.y;
        // Its handles are on one line again, but no longer the same length.
        if v.mirror == Some(HandleMirroring::AngleAndLength) {
            v.mirror = Some(HandleMirroring::Angle);
        }
    }
    Some((out, stray))
}

/// The network with the points `vs` removed and the outline kept: each point that has exactly two
/// different segments, whose far ends are different points, joins them with one segment fitted to the
/// stretch of outline it replaces (the same fit as a slide), and two straight segments on one line
/// stay one straight segment. Ends of open paths, junctions and points that cannot be joined stay.
/// Region loops are fixed as `ops::delete_vertices` does. Returns the network, how far the fitted
/// segments stray at the worst (network units) and how many points went; `None` when none could.
pub fn remove_keep_shape(net: &VectorNetwork, vs: &[usize]) -> Option<(VectorNetwork, f64, usize)> {
    let mut out = net.clone();
    let mut order: Vec<usize> = vs.to_vec();
    order.sort_unstable();
    order.dedup();
    let (mut worst, mut removed) = (0.0_f64, 0);
    // Highest first, so the indices of the points still to go stay right.
    for &v in order.iter().rev() {
        let Some(g) = grip(&out, v) else { continue };
        let (Some(la), Some(lb)) = (away(&out, g.legs[0]), away(&out, g.legs[1])) else { continue };
        let far = |leg: Leg| out.segments.get(leg.seg).map(|s| if leg.from_start { s.b } else { s.a });
        let (Some(fa), Some(fb)) = (far(g.legs[0]), far(g.legs[1])) else { continue };
        if fa == fb {
            continue;
        }
        let back = reversed(&la);
        let (Some(d0), Some(end)) = (start_dir(&back), end_dir(&lb)) else { continue };
        let Some(fit) = fit_cubic(&back, &lb, d0, -end) else { continue };
        let stray = [&back, &lb]
            .into_iter()
            .flat_map(|c| (0..=FIT_SAMPLES).map(move |i| c.eval(i as f64 / FIT_SAMPLES as f64)))
            .map(|p| fit.nearest(p, ACCURACY).distance_sq.sqrt())
            .fold(0.0_f64, f64::max);
        let straight = |l: Leg| out.segments.get(l.seg).is_some_and(|s| s.is_straight());
        let flat = straight(g.legs[0]) && straight(g.legs[1]) && is_flat(&fit, FLAT);
        super::ops::delete_vertices(&mut out, &[v], true);
        // The joined segment is the last one; give it the fitted handles.
        let (na, nb) = (if fa > v { fa - 1 } else { fa }, if fb > v { fb - 1 } else { fb });
        if let Some(s) = out.segments.last_mut()
            && (s.a, s.b) == (na, nb)
        {
            let rel = |v: Vec2| if flat { (0.0, 0.0) } else { (v.x, v.y) };
            s.ta = rel(fit.p1 - fit.p0);
            s.tb = rel(fit.p2 - fit.p3);
        }
        worst = worst.max(stray);
        removed += 1;
    }
    (removed > 0).then_some((out, worst, removed))
}
