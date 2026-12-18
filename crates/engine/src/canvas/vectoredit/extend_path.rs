//! Extend Path (ported from VectorCraft's path precision tools): carry an open path's end on the way
//! it runs there, or back along itself to shorten it. Three ways to carry on: a straight line, the
//! last curve stretched, or an arc of the circle the end curves along. Pure functions on a
//! [`VectorNetwork`]; the tool in `pointer.rs` previews a drag with them.

use std::f64::consts::{FRAC_PI_2, PI};

use figcraft_doc::{Segment, VectorNetwork, Vertex};
use figcraft_geom::kurbo::{CubicBez, ParamCurve, ParamCurveArclen, ParamCurveNearest, Point, Vec2};

use super::ops::remove_segments;

const ACCURACY: f64 = 1e-6;
const TINY: f64 = 1e-9;
/// The least length shortening leaves of a path.
const MIN_LEFT: f64 = 1e-3;
/// An end straighter than this radius carries on in a straight line in [`ExtendMode::Arc`].
const MAX_RADIUS: f64 = 1e6;
/// The farthest (in its parameter) [`ExtendMode::Bezier`] stretches a segment.
const MAX_STRETCH: f64 = 1024.0;

/// How an end carries on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExtendMode {
    /// In a straight line along the end's direction.
    #[default]
    Straight,
    /// By stretching the last segment's curve on past its end.
    Bezier,
    /// Along the circle that matches the end's curvature, at most half way round.
    Arc,
}

impl ExtendMode {
    pub const ALL: [Self; 3] = [Self::Straight, Self::Bezier, Self::Arc];

    pub fn id(self) -> &'static str {
        match self {
            Self::Straight => "straight",
            Self::Bezier => "bezier",
            Self::Arc => "arc",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == s)
    }

    /// The next way, for the E key.
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|m| *m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

/// The open chain that ends at point `vi`, from its far end to `vi`: the segments, the points (one
/// more than the segments) and the curves, each running far end → `vi`. None when `vi` is not the end
/// of an open chain (a branch, a loop, a filled outline).
pub struct Chain {
    pub segs: Vec<usize>,
    pub verts: Vec<usize>,
    pub cubics: Vec<CubicBez>,
}

pub fn chain_to(net: &VectorNetwork, vi: usize) -> Option<Chain> {
    if net.incident(vi).len() != 1 {
        return None;
    }
    let (mut segs, mut verts) = (vec![], vec![vi]);
    let (mut cur, mut prev) = (vi, usize::MAX);
    for _ in 0..=net.segments.len() {
        let inc = net.incident(cur);
        let (si, at_start) = inc.iter().copied().find(|(s, _)| *s != prev)?;
        let s = net.segments.get(si)?;
        let next = if at_start { s.b } else { s.a };
        if next == cur || verts.contains(&next) {
            return None;
        }
        segs.push(si);
        verts.push(next);
        if net.incident(next).len() != 2 {
            break;
        }
        (cur, prev) = (next, si);
    }
    segs.reverse();
    verts.reverse();
    if net.regions.iter().any(|r| r.loops.iter().flatten().any(|s| segs.contains(s))) {
        return None;
    }
    let mut cubics = Vec::with_capacity(segs.len());
    for (k, si) in segs.iter().enumerate() {
        let c = net.cubic(*si)?;
        let forward = net.segments.get(*si).is_some_and(|s| s.a == verts[k]);
        cubics.push(if forward { c } else { CubicBez::new(c.p3, c.p2, c.p1, c.p0) });
    }
    (!cubics.is_empty()).then_some(Chain { segs, verts, cubics })
}

fn is_line(c: &CubicBez) -> bool {
    c.p1 == c.p0 && c.p2 == c.p3
}

fn line(a: Point, b: Point) -> CubicBez {
    CubicBez::new(a, a, b, b)
}

fn length(chain: &[CubicBez]) -> f64 {
    chain.iter().map(|c| c.arclen(ACCURACY)).sum()
}

/// The direction a curve leaves its end in (unit).
fn end_tangent(c: &CubicBez) -> Vec2 {
    for d in [c.p3 - c.p2, c.p3 - c.p1, c.p3 - c.p0] {
        if d.hypot() > TINY {
            return d / d.hypot();
        }
    }
    Vec2::new(1.0, 0.0)
}

fn finite(chain: &[CubicBez]) -> bool {
    chain.iter().all(|c| [c.p0, c.p1, c.p2, c.p3].iter().all(|p| p.x.is_finite() && p.y.is_finite()))
}

/// `chain` lengthened by `len` at its end the way `mode` says, or shortened along itself by a
/// negative `len`. None when it is not finite or shortening would leave nothing of it.
pub fn extended(chain: &[CubicBez], len: f64, mode: ExtendMode) -> Option<Vec<CubicBez>> {
    if chain.is_empty() || !len.is_finite() || !finite(chain) {
        return None;
    }
    if len < 0.0 {
        return trim_end(chain, -len);
    }
    if len == 0.0 {
        return Some(chain.to_vec());
    }
    match mode {
        ExtendMode::Straight => straight_end(chain, len),
        ExtendMode::Bezier => bezier_end(chain, len),
        ExtendMode::Arc => arc_end(chain, len),
    }
}

/// The length that brings the end of `chain` nearest `to`: positive along the way `mode` carries the
/// end on, negative back along the path (never all of it).
pub fn length_to(chain: &[CubicBez], to: Point, mode: ExtendMode) -> Option<f64> {
    if !(to.x.is_finite() && to.y.is_finite()) {
        return None;
    }
    let total = length(chain);
    let end = chain.last()?.p3;
    let probe = (to.distance(end) * 2.0).max(1.0);
    let ext = extended(chain, probe, mode)?;
    let (seg, t) = ext
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let n = c.nearest(to, ACCURACY);
            (i, n.t, n.distance_sq)
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(i, t, _)| (i, t))?;
    let before: f64 = ext.iter().take(seg).map(|c| c.arclen(ACCURACY)).sum();
    let along = before + ext.get(seg)?.subsegment(0.0..t).arclen(ACCURACY);
    Some((along - total).max(MIN_LEFT - total))
}

fn trim_end(chain: &[CubicBez], cut: f64) -> Option<Vec<CubicBez>> {
    if cut >= length(chain) - MIN_LEFT {
        return None;
    }
    let mut s = chain.to_vec();
    let mut left = cut;
    while left > 0.0 {
        let c = *s.last()?;
        let len = c.arclen(ACCURACY);
        if left >= len {
            s.pop();
            left -= len;
            continue;
        }
        let part = c.subsegment(0.0..c.inv_arclen(len - left, ACCURACY));
        *s.last_mut()? = if is_line(&c) { line(part.p0, part.p3) } else { part };
        break;
    }
    (!s.is_empty()).then_some(s)
}

fn straight_end(chain: &[CubicBez], len: f64) -> Option<Vec<CubicBez>> {
    let c = chain.last()?;
    let mut s = chain.to_vec();
    s.push(line(c.p3, c.p3 + end_tangent(c) * len));
    Some(s)
}

fn bezier_end(chain: &[CubicBez], len: f64) -> Option<Vec<CubicBez>> {
    let c = *chain.last()?;
    let mut s = chain.to_vec();
    if is_line(&c) {
        *s.last_mut()? = line(c.p0, c.p3 + end_tangent(&c) * len);
        return Some(s);
    }
    let target = c.arclen(ACCURACY) + len;
    let reach = |t: f64| c.subsegment(0.0..t).arclen(ACCURACY);
    let mut hi = 2.0;
    while reach(hi) < target && hi < MAX_STRETCH {
        hi *= 2.0;
    }
    let mut lo = 1.0;
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if reach(mid) < target { lo = mid } else { hi = mid }
    }
    *s.last_mut()? = c.subsegment(0.0..hi);
    Some(s)
}

/// The signed radius of the circle through three points; None when they lie in a line.
fn signed_radius(a: Point, b: Point, c: Point) -> Option<f64> {
    let cross = (b - a).cross(c - b);
    let r = (b - a).hypot() * (c - b).hypot() * (c - a).hypot() / (2.0 * cross.abs());
    (cross.abs() > TINY && r.is_finite()).then(|| r.copysign(cross))
}

fn rot(v: Vec2, a: f64) -> Vec2 {
    let (s, c) = a.sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

fn arc_end(chain: &[CubicBez], len: f64) -> Option<Vec<CubicBez>> {
    let c = *chain.last()?;
    let dir = end_tangent(&c);
    let Some(r) = signed_radius(c.eval(0.96), c.eval(0.98), c.p3).filter(|r| r.abs() <= MAX_RADIUS) else { return straight_end(chain, len) };
    let radius = r.abs();
    let turn = (len / radius).min(PI).copysign(r);
    let normal = Vec2::new(-dir.y, dir.x) * r.signum();
    let p = c.p3;
    let centre = p + normal * radius;
    let pieces = (turn.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = turn / pieces as f64;
    let h = 4.0 / 3.0 * (step.abs() / 4.0).tan() * radius;
    let at = |phi: f64| (centre + rot(p - centre, phi), rot(dir, phi));
    let mut s = chain.to_vec();
    let mut prev = at(0.0);
    for j in 1..=pieces {
        let q = at(step * j as f64);
        s.push(CubicBez::new(prev.0, prev.0 + prev.1 * h, q.0 - q.1 * h, q.0));
        prev = q;
    }
    Some(s)
}

/// Make the network's chain end at `vi` (`old`) into `new`: the curves they share are left alone, the
/// rest is replaced. Returns the point the path now ends at.
fn write_back(net: &mut VectorNetwork, old: &Chain, new: &[CubicBez]) -> Option<usize> {
    let same = |a: &CubicBez, b: &CubicBez| {
        let d = |p: Point, q: Point| (p - q).hypot() < 1e-9;
        d(a.p0, b.p0) && d(a.p1, b.p1) && d(a.p2, b.p2) && d(a.p3, b.p3)
    };
    let common = old.cubics.iter().zip(new).take_while(|(a, b)| same(a, b)).count();
    // New pieces first, so the point they start from keeps a segment when the old tail goes.
    let mut from = *old.verts.get(common)?;
    for c in new.iter().skip(common) {
        net.vertices.push(Vertex::new(c.p3.x, c.p3.y));
        let to = net.vertices.len() - 1;
        let tan = |a: Point, b: Point| if a == b { (0.0, 0.0) } else { (b.x - a.x, b.y - a.y) };
        net.segments.push(Segment { a: from, b: to, ta: tan(c.p0, c.p1), tb: tan(c.p3, c.p2) });
        from = to;
    }
    let end = from;
    let gone: Vec<usize> = old.segs.iter().skip(common).copied().collect();
    let at = net.vertices.get(end)?.point();
    remove_segments(net, &gone);
    // Indices may have shifted: find the end again by where it is.
    net.vertices
        .iter()
        .enumerate()
        .filter(|(i, _)| net.incident(*i).len() == 1)
        .map(|(i, v)| (i, (v.point() - at).hypot()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Lengthen (or, negative, shorten) the open path ending at point `vi` by `len`; returns the point it
/// now ends at. None when `vi` is not the end of an open path or nothing can be done.
pub fn extend_by(net: &mut VectorNetwork, vi: usize, len: f64, mode: ExtendMode) -> Option<usize> {
    let chain = chain_to(net, vi)?;
    let new = extended(&chain.cubics, len, mode)?;
    write_back(net, &chain, &new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_net() -> VectorNetwork {
        VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0)], false)
    }

    fn end_x(net: &VectorNetwork, vi: usize) -> f64 {
        net.vertices[vi].point().x
    }

    #[test]
    fn straight_extends_in_the_direction_and_back() {
        let mut n = line_net();
        let e = extend_by(&mut n, 1, 50.0, ExtendMode::Straight).unwrap();
        assert!((end_x(&n, e) - 150.0).abs() < 1e-9);
        assert_eq!(n.segments.len(), 2);
        let start = extend_by(&mut n, 0, 10.0, ExtendMode::Straight).unwrap();
        assert!((end_x(&n, start) + 10.0).abs() < 1e-9);
        // Back along itself: 30 off the right end.
        let right = (0..n.vertices.len()).find(|i| (end_x(&n, *i) - 150.0).abs() < 1e-9).unwrap();
        let e = extend_by(&mut n, right, -30.0, ExtendMode::Straight).unwrap();
        assert!((end_x(&n, e) - 120.0).abs() < 1e-6, "{:?}", n.vertices);
        // A point in the middle has nothing to extend; shortening never takes all of it.
        let mid = (0..n.vertices.len()).find(|i| n.incident(*i).len() == 2).unwrap();
        assert!(extend_by(&mut n, mid, 5.0, ExtendMode::Straight).is_none());
        let end = (0..n.vertices.len()).find(|i| n.incident(*i).len() == 1).unwrap();
        assert!(extend_by(&mut n, end, -1e9, ExtendMode::Straight).is_none());
    }

    #[test]
    fn bezier_stretches_the_last_curve_without_adding_a_point() {
        let mut n = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0)], false);
        n.segments[0].ta = (30.0, 40.0);
        n.segments[0].tb = (-30.0, 40.0);
        let before = n.vertices.len();
        let e = extend_by(&mut n, 1, 20.0, ExtendMode::Bezier).unwrap();
        assert_eq!(n.vertices.len(), before);
        assert_eq!(n.segments.len(), 1);
        assert!(n.vertices[e].point().x != 100.0);
    }

    #[test]
    fn arc_follows_the_ends_curvature_and_is_straight_on_a_line() {
        let mut n = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0)], false);
        n.segments[0].ta = (30.0, 40.0);
        n.segments[0].tb = (-30.0, 40.0);
        let e = extend_by(&mut n, 1, 80.0, ExtendMode::Arc).unwrap();
        assert!(n.segments.len() >= 2);
        // It curved: the end is not straight on from the old end's direction.
        let p = n.vertices[e].point();
        assert!(p.y.abs() > 1.0, "{p:?}");
        let mut line = line_net();
        let e = extend_by(&mut line, 1, 80.0, ExtendMode::Arc).unwrap();
        assert!((end_x(&line, e) - 180.0).abs() < 1e-6);
    }

    #[test]
    fn length_to_reads_a_drag() {
        let n = line_net();
        let c = chain_to(&n, 1).unwrap();
        let l = length_to(&c.cubics, Point::new(140.0, 3.0), ExtendMode::Straight).unwrap();
        assert!((l - 40.0).abs() < 1e-3, "{l}");
        let l = length_to(&c.cubics, Point::new(60.0, 0.0), ExtendMode::Straight).unwrap();
        assert!((l + 40.0).abs() < 1e-3, "{l}");
        assert_eq!(ExtendMode::Straight.next(), ExtendMode::Bezier);
        assert_eq!(ExtendMode::Arc.next(), ExtendMode::Straight);
    }

    #[test]
    fn a_loop_or_a_branch_has_no_end_to_extend() {
        let mut sq = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 10.0)], true);
        assert!((0..3).all(|v| extend_by(&mut sq, v, 5.0, ExtendMode::Straight).is_none()));
    }
}
