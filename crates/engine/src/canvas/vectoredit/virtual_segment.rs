//! Virtual Segment Delete (CorelDRAW's tool): the pieces of a path between its crossings become
//! segments of their own so one can be deleted. Pure functions on a [`VectorNetwork`], next to `ops`.
//! The tool itself is in `trim_crossings.rs`. Knife-style tools can reuse `split_crossings` and
//! `split_with`.

use figcraft_doc::VectorNetwork;
use figcraft_geom::kurbo::{CubicBez, ParamCurve};

use super::ops::{remove_vertex_index, split_segment};

/// Split segment `si` at the point `p` on it (not at a parameter: the pieces a split leaves are
/// parametrised afresh, and a straight segment's cubic runs faster in the middle than at its ends,
/// so a parameter read before one split is wrong after it).
fn split_at_point(net: &mut VectorNetwork, si: usize, p: figcraft_geom::Point) -> Option<usize> {
    use figcraft_geom::kurbo::ParamCurveNearest;
    let t = net.cubic(si)?.nearest(p, 1e-9).t;
    split_segment(net, si, t)
}

/// Where two cubics cross, as (t on `a`, t on `b`). Like TraceDraw: both curves are cut in halves
/// until the pieces are flat, then two straight lines are crossed (a crossing is one step, not a
/// subdivision down to a hair), and the answer is polished on the true curves.
fn cubic_crossings(a: &CubicBez, b: &CubicBez) -> Vec<(f64, f64)> {
    use figcraft_geom::kurbo::{ParamCurveDeriv, ParamCurveNearest, Point};
    const NEAR: f64 = 1e-4;
    const FLAT: f64 = 2e-3;
    fn hull(c: &CubicBez) -> [f64; 4] {
        let xs = [c.p0.x, c.p1.x, c.p2.x, c.p3.x];
        let ys = [c.p0.y, c.p1.y, c.p2.y, c.p3.y];
        [
            xs.iter().copied().fold(f64::INFINITY, f64::min),
            ys.iter().copied().fold(f64::INFINITY, f64::min),
            xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ]
    }
    fn flat(c: &CubicBez) -> bool {
        let d = c.p3 - c.p0;
        let len = d.hypot();
        let off = |p: Point| if len < 1e-12 { (p - c.p0).hypot() } else { ((p - c.p0).cross(d) / len).abs() };
        off(c.p1).max(off(c.p2)) < FLAT
    }
    // Crossing of two chords: (u on the first, v on the second).
    fn chords(p: Point, p2: Point, q: Point, q2: Point) -> Option<(f64, f64)> {
        let (r, s) = (p2 - p, q2 - q);
        let denom = r.cross(s);
        if denom.abs() <= 1e-12 * r.hypot() * s.hypot() || denom == 0.0 {
            return None;
        }
        let (u, v) = ((q - p).cross(s) / denom, (q - p).cross(r) / denom);
        let eps = 1e-3;
        ((-eps..=1.0 + eps).contains(&u) && (-eps..=1.0 + eps).contains(&v)).then_some((u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)))
    }
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut stack = vec![(0.0_f64, 1.0_f64, 0.0_f64, 1.0_f64)];
    let mut budget = 3_000;
    while let Some((a0, a1, b0, b1)) = stack.pop() {
        if budget == 0 {
            break;
        }
        budget -= 1;
        let (pa, pb) = (a.subsegment(a0..a1), b.subsegment(b0..b1));
        let (ha, hb) = (hull(&pa), hull(&pb));
        if ha[2] + NEAR < hb[0] || hb[2] + NEAR < ha[0] || ha[3] + NEAR < hb[1] || hb[3] + NEAR < ha[1] {
            continue;
        }
        let (fa, fb) = (flat(&pa), flat(&pb));
        if fa && fb {
            if let Some((u, v)) = chords(pa.p0, pa.p3, pb.p0, pb.p3) {
                // The chord's parameter is not the curve's (a straight cubic with its handles at
                // its ends runs fast in the middle): find where on each curve the point really is.
                let p = pa.p0 + (pa.p3 - pa.p0) * u;
                let q = pb.p0 + (pb.p3 - pb.p0) * v;
                let ta = (a.nearest(p, 1e-9).t).clamp(a0, a1);
                let tb = (b.nearest(q, 1e-9).t).clamp(b0, b1);
                out.push((ta, tb));
            }
            continue;
        }
        let (wa, wb) = ((ha[2] - ha[0]).max(ha[3] - ha[1]), (hb[2] - hb[0]).max(hb[3] - hb[1]));
        if !fa && (fb || wa >= wb) {
            let m = (a0 + a1) / 2.0;
            stack.push((a0, m, b0, b1));
            stack.push((m, a1, b0, b1));
        } else {
            let m = (b0 + b1) / 2.0;
            stack.push((a0, a1, b0, m));
            stack.push((a0, a1, m, b1));
        }
    }
    // Polish on the true curves: Newton steps on a(t) - b(s) = 0.
    for hit in &mut out {
        let (mut t, mut s) = *hit;
        for _ in 0..4 {
            let f = a.eval(t) - b.eval(s);
            let (da, db) = (a.deriv().eval(t).to_vec2(), b.deriv().eval(s).to_vec2());
            let det = da.x * (-db.y) - (-db.x) * da.y;
            if det.abs() < 1e-12 {
                break;
            }
            let nt = t - (f.x * (-db.y) - (-db.x) * f.y) / det;
            let ns = s - (da.x * f.y - da.y * f.x) / det;
            if !(-1e-3..=1.0 + 1e-3).contains(&nt) || !(-1e-3..=1.0 + 1e-3).contains(&ns) || (nt - t).abs() > 0.05 || (ns - s).abs() > 0.05 {
                break;
            }
            t = nt.clamp(0.0, 1.0);
            s = ns.clamp(0.0, 1.0);
        }
        *hit = (t, s);
    }
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out.dedup_by(|x, y| (x.0 - y.0).abs() < 2e-3 && (x.1 - y.1).abs() < 2e-3);
    out
}

/// Make every crossing of the network's segments a point (a new point on each crossing segment, the
/// two merged), so the pieces between crossings are segments of their own. This is what lets
/// "virtual segments" be told apart: the part of a path between two crossings. Returns how many
/// crossings were made.
pub fn split_crossings(net: &mut VectorNetwork) -> usize {
    const EDGE: f64 = 2e-3;
    let n = net.segments.len();
    let cubics: Vec<Option<CubicBez>> = (0..n).map(|i| net.cubic(i)).collect();
    let ends: Vec<(usize, usize)> = net.segments.iter().map(|s| (s.a, s.b)).collect();
    // (segment, t, crossing, side)
    let mut cuts: Vec<(usize, f64, usize, usize, figcraft_geom::Point)> = Vec::new();
    // What each side of a crossing is: an existing end point, or (later) a new point.
    let mut sides: Vec<[Option<usize>; 2]> = Vec::new();
    for i in 0..n {
        for j in (i + 1)..n {
            let (Some(ci), Some(cj)) = (cubics[i].as_ref(), cubics[j].as_ref()) else { continue };
            for (ti, tj) in cubic_crossings(ci, cj) {
                let at = |s: usize, t: f64| -> Option<usize> {
                    if t < EDGE {
                        ends.get(s).map(|e| e.0)
                    } else if t > 1.0 - EDGE {
                        ends.get(s).map(|e| e.1)
                    } else {
                        None
                    }
                };
                let (ei, ej) = (at(i, ti), at(j, tj));
                if ei.is_some() && ei == ej {
                    continue;
                }
                let c = sides.len();
                sides.push([ei, ej]);
                if ei.is_none() {
                    cuts.push((i, ti, c, 0, ci.eval(ti)));
                }
                if ej.is_none() {
                    cuts.push((j, tj, c, 1, cj.eval(tj)));
                }
            }
        }
    }
    if sides.is_empty() {
        return 0;
    }
    // Cut each segment from its last crossing back, as the Cut tool does.
    let mut by_seg: std::collections::BTreeMap<usize, Vec<(f64, usize, usize, figcraft_geom::Point)>> = Default::default();
    for (s, t, c, side, p) in cuts {
        by_seg.entry(s).or_default().push((t, c, side, p));
    }
    for (si, mut list) in by_seg {
        list.sort_by(|x, y| y.0.total_cmp(&x.0));
        let mut end = 1.0;
        for (t, c, side, p) in list {
            if (end - t).abs() < EDGE {
                continue;
            }
            if let Some(mid) = split_at_point(net, si, p)
                && let Some(slot) = sides.get_mut(c).and_then(|x| x.get_mut(side))
            {
                *slot = Some(mid);
            }
            end = t;
        }
    }
    // The two points of a crossing become one.
    let mut root: Vec<usize> = (0..net.vertices.len()).collect();
    fn find(root: &mut [usize], mut x: usize) -> usize {
        while root.get(x).is_some_and(|r| *r != x) {
            x = root[x];
        }
        x
    }
    let mut made = 0;
    for [a, b] in sides {
        if let (Some(a), Some(b)) = (a, b) {
            let (ra, rb) = (find(&mut root, a), find(&mut root, b));
            if ra != rb {
                let (lo, hi) = (ra.min(rb), ra.max(rb));
                root[hi] = lo;
                made += 1;
            }
        }
    }
    let map: Vec<usize> = (0..root.len()).map(|v| find(&mut root, v)).collect();
    for s in &mut net.segments {
        s.a = map[s.a];
        s.b = map[s.b];
    }
    let gone: Vec<usize> = (0..map.len()).filter(|v| map[*v] != *v).collect();
    for &v in gone.iter().rev() {
        remove_vertex_index(net, v);
    }
    // Merged points have no mirrored handles: four ways meet there.
    for v in 0..net.vertices.len() {
        if net.incident(v).len() > 2
            && let Some(x) = net.vertices.get_mut(v)
        {
            x.mirror = None;
        }
    }
    made
}

/// Also cut the network's segments where `foreign` curves (other layers', in this layer's space)
/// cross them. Nothing is added to the foreign curves; the cuts only make this layer's pieces.
/// Returns how many cuts were made (own crossings included).
pub fn split_with(net: &mut VectorNetwork, foreign: &[CubicBez]) -> usize {
    split_with_points(net, foreign).0
}

/// [`split_with`], and also the places (this layer's space) where the pieces end because something
/// crosses there: the new points, and the old points a foreign curve passes through. Own crossings
/// are not listed: they are the points where four ways meet.
pub fn split_with_points(net: &mut VectorNetwork, foreign: &[CubicBez]) -> (usize, Vec<figcraft_geom::Point>) {
    const EDGE: f64 = 2e-3;
    let mut made = split_crossings(net);
    let mut marks: Vec<figcraft_geom::Point> = Vec::new();
    let at = |net: &VectorNetwork, v: usize| net.vertices.get(v).map(|x| figcraft_geom::Point::new(x.x, x.y));
    let mut cuts: Vec<(usize, Vec<(f64, figcraft_geom::Point)>)> = Vec::new();
    for i in 0..net.segments.len() {
        let Some(c) = net.cubic(i) else { continue };
        let bb = figcraft_geom::kurbo::ParamCurveExtrema::bounding_box(&c).inflate(1e-3, 1e-3);
        let mut ts: Vec<f64> = Vec::new();
        for f in foreign {
            // A foreign curve whose box misses this segment's box cannot cross it.
            let fb = figcraft_geom::kurbo::ParamCurveExtrema::bounding_box(f);
            if fb.x1 < bb.x0 || fb.x0 > bb.x1 || fb.y1 < bb.y0 || fb.y0 > bb.y1 {
                continue;
            }
            ts.extend(cubic_crossings(&c, f).into_iter().map(|(t, _)| t));
        }
        let seg = net.segments[i];
        if ts.iter().any(|t| *t <= EDGE) {
            marks.extend(at(net, seg.a));
        }
        if ts.iter().any(|t| *t >= 1.0 - EDGE) {
            marks.extend(at(net, seg.b));
        }
        ts.retain(|t| *t > EDGE && *t < 1.0 - EDGE);
        ts.sort_by(|a, b| b.total_cmp(a));
        ts.dedup_by(|a, b| (*a - *b).abs() < EDGE);
        if !ts.is_empty() {
            cuts.push((i, ts.into_iter().map(|t| (t, c.eval(t))).collect()));
        }
    }
    for (si, ts) in cuts {
        for (_, p) in ts {
            if let Some(mid) = split_at_point(net, si, p) {
                made += 1;
                marks.extend(at(net, mid));
            }
        }
    }
    (made, marks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use figcraft_doc::Segment;
    use figcraft_geom::Point;

    fn cross() -> VectorNetwork {
        // A plus: one horizontal and one vertical line, crossing at (50, 50).
        let mut n = VectorNetwork::from_points(&[Point::new(0.0, 50.0), Point::new(100.0, 50.0)], false);
        let m = VectorNetwork::from_points(&[Point::new(50.0, 0.0), Point::new(50.0, 100.0)], false);
        let base = n.vertices.len();
        n.vertices.extend(m.vertices.iter().copied());
        n.segments.extend(m.segments.iter().map(|s| Segment { a: s.a + base, b: s.b + base, ..*s }));
        n
    }

    #[test]
    fn crossings_become_a_point_with_four_ways() {
        let mut n = cross();
        assert_eq!(split_crossings(&mut n), 1);
        assert_eq!(n.vertices.len(), 5);
        assert_eq!(n.segments.len(), 4);
        let hub = (0..5).find(|v| n.incident(*v).len() == 4);
        assert!(hub.is_some(), "{:?}", n.segments);
    }

    #[test]
    fn a_curve_crossing_itself_splits_into_its_loop() {
        // A figure of eight drawn as one curve.
        let mut n =
            VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 100.0), Point::new(100.0, 0.0), Point::new(0.0, 100.0)], false);
        assert_eq!(split_crossings(&mut n), 1);
        assert_eq!(n.segments.len(), 5);
    }
}
