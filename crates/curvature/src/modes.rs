//! The Curvature tool's curve modes. Ported from the Super Curvature Editor reference (itself
//! after Aurimas Gasiulis's splines, MIT, https://github.com/aurimasg/splines, and John Hobby's
//! METAFONT spline). Each mode turns the clicked points into cubic Bézier spans; corners cut the
//! path into chains that are solved on their own (two corners in a row are a straight line).
//!
//! * `CubicG2`: one true cubic per span, curvature continuous at every smooth point (G2).
//! * `Hobby`: the classic hand-drawn METAFONT look, tension 1, curl 1 at open ends (G1).
//! * `Arc`: circle-arc handles through the points (VectorCraft's own, G1).
//!
//! The solvers keep no history: the same points always give the same curve, so switching modes
//! and back changes nothing. Angles use the reference's y-up convention (`atan2(-dy, dx)`).

use std::f64::consts::{PI, TAU};

use figcraft_geom::{BezPath, Point};

use super::spline::{CurvePoint, curvature_anchors};

/// How the curve runs between the points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CurveMode {
    #[default]
    CubicG2,
    Hobby,
    Arc,
}

impl CurveMode {
    pub fn from_index(i: u8) -> Self {
        match i {
            1 => Self::Hobby,
            2 => Self::Arc,
            _ => Self::CubicG2,
        }
    }
    pub fn index(self) -> u8 {
        match self {
            Self::CubicG2 => 0,
            Self::Hobby => 1,
            Self::Arc => 2,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::CubicG2 => "Cubic G2",
            Self::Hobby => "Hobby",
            Self::Arc => "Arcs",
        }
    }
}

/// One cubic of the curve: the index of the point it starts at and its four control points.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub from: usize,
    pub c: [Point; 4],
}

fn norm(a: f64) -> f64 {
    a - TAU * (a / TAU).round()
}

fn dist(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// The spans of the curve through `points` in `mode` (empty for fewer than two points). A closed
/// path needs three points; with two it is open.
pub fn solve(points: &[CurvePoint], closed: bool, mode: CurveMode) -> Vec<Span> {
    let n = points.len();
    if n < 2 {
        return vec![];
    }
    let closed = closed && n >= 3;
    if mode == CurveMode::Arc {
        return arc_spans(points, closed);
    }
    let mut spans = Vec::new();
    for (idx, cyc) in chains(points, closed) {
        // Drop a point that sits on the one before it.
        let mut g: Vec<usize> = Vec::with_capacity(idx.len());
        for &i in &idx {
            if g.last().is_none_or(|&l| dist(points[l].p, points[i].p) > 1e-6) {
                g.push(i);
            }
        }
        if cyc && g.len() > 1 && dist(points[g[0]].p, points[g[g.len() - 1]].p) <= 1e-6 {
            g.pop();
        }
        let m = g.len();
        let cyc = cyc && m >= 3;
        if m < 2 {
            continue;
        }
        let pts: Vec<Point> = g.iter().map(|&i| points[i].p).collect();
        let segs = match mode {
            CurveMode::Hobby => hobby_chain(&pts, cyc, 1.0),
            _ => cg_chain(&pts, cyc),
        };
        // A chain the solver cannot do: the whole path falls back to arcs, never a broken curve.
        let Some(segs) = segs else {
            return super::hybrid::hybrid_spans(points, closed).unwrap_or_else(|| arc_spans(points, closed));
        };
        for (i, c) in segs.into_iter().enumerate() {
            spans.push(Span { from: g[i], c });
        }
    }
    spans
}

/// The path through `spans`.
pub fn spans_path(spans: &[Span], closed: bool) -> BezPath {
    let mut path = BezPath::new();
    let Some(first) = spans.first() else { return path };
    path.move_to(first.c[0]);
    for s in spans {
        path.curve_to(s.c[1], s.c[2], s.c[3]);
    }
    if closed {
        path.close_path();
    }
    path
}

/// The point on the curve nearest `p`: the index of the point its span starts at, its distance and
/// the point itself (for adding a point by clicking on the curve).
pub fn nearest_on_curve(spans: &[Span], p: Point) -> Option<(usize, f64, Point)> {
    let mut best: Option<(usize, f64, Point)> = None;
    for s in spans {
        for k in 0..=24 {
            let q = cubic(&s.c, k as f64 / 24.0);
            let d = dist(p, q);
            if best.is_none_or(|b| d < b.1) {
                best = Some((s.from, d, q));
            }
        }
    }
    best
}

fn cubic(c: &[Point; 4], t: f64) -> Point {
    let u = 1.0 - t;
    let (a, b, d, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point::new(a * c[0].x + b * c[1].x + d * c[2].x + e * c[3].x, a * c[0].y + b * c[1].y + d * c[2].y + e * c[3].y)
}

fn arc_spans(points: &[CurvePoint], closed: bool) -> Vec<Span> {
    let a = curvature_anchors(points, closed);
    let n = a.len();
    let ns = if closed { n } else { n.saturating_sub(1) };
    (0..ns)
        .map(|i| {
            let (p, q) = (&a[i], &a[(i + 1) % n]);
            Span { from: i, c: [p.p, p.h_out, q.h_in, q.p] }
        })
        .collect()
}

/// Cuts the points at corners: each chain is the list of point indices it runs through and
/// whether it is cyclic (a closed path without corners).
fn chains(points: &[CurvePoint], closed: bool) -> Vec<(Vec<usize>, bool)> {
    let n = points.len();
    let mut out = Vec::new();
    if !closed {
        let mut b = vec![0];
        for i in 1..n.saturating_sub(1) {
            if points[i].corner {
                b.push(i);
            }
        }
        b.push(n - 1);
        for w in b.windows(2) {
            out.push(((w[0]..=w[1]).collect(), false));
        }
    } else {
        let k: Vec<usize> = (0..n).filter(|&i| points[i].corner).collect();
        if k.is_empty() {
            out.push(((0..n).collect(), true));
        } else {
            for (j, &a) in k.iter().enumerate() {
                let b = k[(j + 1) % k.len()];
                let mut idx = vec![a];
                let mut i = (a + 1) % n;
                while i != b {
                    idx.push(i);
                    i = (i + 1) % n;
                }
                idx.push(b);
                out.push((idx, false));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Cubic G2
// ---------------------------------------------------------------------------------------------

fn cg_limit(b: f64) -> f64 {
    0.3 * (2.0 * b - 0.4 * (2.0 * b).sin()).sin()
}

/// A handle's length as a fraction of its chord, for end angles `a` (this end) and `b` (the other).
fn cg_arm(a: f64, b: f64) -> f64 {
    let x = a - cg_limit(b);
    let c = x.cos();
    c * (2.0 - c * c) / 3.0
}

/// The legal range `(min, max, axis)` of a knot's tangent angle between its neighbours.
fn cg_range(prev_k: f64, next_k: f64, prev_seg: f64, next_seg: f64) -> (f64, f64, f64) {
    let bl = -cg_limit(norm(prev_k - prev_seg)) + prev_seg;
    let al = cg_limit(norm(next_seg - next_k)) + next_seg;
    let axis = bl + norm(al - bl) / 2.0;
    let range = (PI - norm(bl - al).abs()) / 2.0;
    (axis - range, axis + range, axis)
}

/// Right curvature minus left curvature at a knot; zero where the two cubics match (G2).
fn cg_delta(x: f64, y: f64, z: f64, a0: f64, a1: f64, h0: f64, h1: f64) -> f64 {
    let (al0, be0, al1, be1) = (norm(x - a0), norm(a0 - y), norm(y - a1), norm(a1 - z));
    let n1 = cg_arm(be1, al1) * h1 * (al1 + be1).sin() - h1 * al1.sin();
    let d1 = (cg_arm(al1, be1) * h1).powi(2);
    let n0 = cg_arm(al0, be0) * h0 * (al0 + be0).sin() - h0 * be0.sin();
    let d0 = (cg_arm(be0, al0) * h0).powi(2);
    n1 * d0 - n0 * d1
}

/// The knot angle that makes its two sides' curvature equal: bracketed Illinois root finding
/// (bisection every fourth step). NaN when it cannot be evaluated.
fn cg_knot_solve(pk: f64, ck: f64, nk: f64, ps: f64, ns: f64, pl: f64, nl: f64) -> f64 {
    let (rmin, rmax, axis) = cg_range(pk, nk, ps, ns);
    let probe = 1e-7_f64.min(0.25 * (rmax - rmin));
    let (mut lo, mut hi) = (rmin + probe, rmax - probe);
    if hi <= lo {
        return axis;
    }
    let f = |a: f64| cg_delta(pk, a, nk, ps, ns, pl, nl);
    let (mut flo, mut fhi) = (f(lo), f(hi));
    if !flo.is_finite() || !fhi.is_finite() {
        return f64::NAN;
    }
    if (flo < 0.0) == (fhi < 0.0) {
        return 0.5 * (rmin + rmax);
    }
    let cur = (axis + norm(ck - axis)).max(lo + 1e-9).min(hi - 1e-9);
    let fc = f(cur);
    if !fc.is_finite() {
        return f64::NAN;
    }
    if (fc < 0.0) == (flo < 0.0) {
        lo = cur;
        flo = fc;
    } else {
        hi = cur;
        fhi = fc;
    }
    let mut side = 0;
    for it in 0..60 {
        if hi - lo <= 1e-12 {
            break;
        }
        let mut c = if it % 4 == 3 { 0.5 * (lo + hi) } else { (lo * fhi - hi * flo) / (fhi - flo) };
        if !(c > lo && c < hi) {
            c = 0.5 * (lo + hi);
        }
        let fv = f(c);
        if !fv.is_finite() {
            return f64::NAN;
        }
        if fv == 0.0 {
            return c;
        }
        if (fv < 0.0) == (flo < 0.0) {
            lo = c;
            flo = fv;
            if side < 0 {
                fhi *= 0.5;
            }
            side = -1;
        } else {
            hi = c;
            fhi = fv;
            if side > 0 {
                flo *= 0.5;
            }
            side = 1;
        }
    }
    0.5 * (lo + hi)
}

/// One chain of at least two distinct points as cubic spans (G2 at every interior point).
fn cg_chain(p: &[Point], cyc: bool) -> Option<Vec<[Point; 4]>> {
    let m = p.len();
    let ns = if cyc { m } else { m - 1 };
    let (mut sg, mut sl) = (Vec::with_capacity(ns), Vec::with_capacity(ns));
    for i in 0..ns {
        let (a, b) = (p[i], p[(i + 1) % m]);
        sl.push((b.x - a.x).hypot(b.y - a.y));
        sg.push((-(b.y - a.y)).atan2(b.x - a.x));
    }
    let wrap = |i: isize| -> usize { if cyc { i.rem_euclid(ns as isize) as usize } else { i as usize } };
    let seg = |i: isize| sg[wrap(i)];
    let len = |i: isize| sl[wrap(i)];
    let mut ang = vec![0.0_f64; m];
    for i in 0..m {
        if !cyc && (i == 0 || i == m - 1) {
            continue;
        }
        let (a0, a1) = (seg(i as isize - 1), seg(i as isize));
        let (l0, l1) = (len(i as isize - 1), len(i as isize));
        ang[i] = a0 + norm(a1 - a0) * l0 / (l0 + l1);
    }
    if !cyc {
        ang[0] = sg[0];
        ang[m - 1] = sg[ns - 1];
    }
    let start_rule = |ang: &mut [f64]| {
        let b = norm(sg[0] - ang[1]);
        ang[0] = sg[0] + 0.5 * (2.0 * b).sin();
    };
    let end_rule = |ang: &mut [f64]| {
        let a = norm(ang[m - 2] - sg[ns - 1]);
        ang[m - 1] = sg[ns - 1] - 0.5 * (2.0 * a).sin();
    };
    let (lo, hi) = if cyc { (0, m) } else { (1, m - 1) };
    for _ in 0..3 {
        if !cyc {
            start_rule(&mut ang);
        }
        for i in lo..hi {
            ang[i] = cg_range(ang[(i + m - 1) % m], ang[(i + 1) % m], seg(i as isize - 1), seg(i as isize)).2;
        }
        if !cyc {
            end_rule(&mut ang);
        }
    }
    for _ in 0..40 {
        let mut mx = 0.0_f64;
        if !cyc {
            start_rule(&mut ang);
        }
        for i in lo..hi {
            let sv = cg_knot_solve(
                ang[(i + m - 1) % m],
                ang[i],
                ang[(i + 1) % m],
                seg(i as isize - 1),
                seg(i as isize),
                len(i as isize - 1),
                len(i as isize),
            );
            if !sv.is_finite() {
                return None;
            }
            mx = mx.max(norm(sv - ang[i]).abs());
            ang[i] = sv;
        }
        if !cyc {
            end_rule(&mut ang);
        }
        if mx < 1e-9 {
            break;
        }
    }
    let mut out = Vec::with_capacity(ns);
    for i in 0..ns {
        let (a, b) = (p[i], p[(i + 1) % m]);
        let (phi, l) = (sg[i], sl[i]);
        let a0 = norm(ang[i] - phi);
        let a1 = norm(phi - ang[(i + 1) % m]);
        let (arm0, arm1) = (cg_arm(a0, a1), cg_arm(a1, a0));
        let (s, c) = (phi.sin(), phi.cos());
        let rot = |x: f64, y: f64| Point::new(a.x + (x * c + y * s) * l, a.y + (-x * s + y * c) * l);
        let c1 = rot(arm0 * a0.cos(), -arm0 * a0.sin());
        let c2 = rot(1.0 - arm1 * a1.cos(), -arm1 * a1.sin());
        if ![c1.x, c1.y, c2.x, c2.y].iter().all(|v| v.is_finite()) {
            return None;
        }
        out.push([a, c1, c2, b]);
    }
    Some(out)
}

// ---------------------------------------------------------------------------------------------
// Hobby
// ---------------------------------------------------------------------------------------------

fn hobby_vel(a: f64, b: f64) -> f64 {
    let (sa, sb, ca, cb, s5) = (a.sin(), b.sin(), a.cos(), b.cos(), 5.0_f64.sqrt());
    (4.0 + 8.0_f64.sqrt() * (sa - sb / 16.0) * (sb - sa / 16.0) * (ca - cb)) / (2.0 + (s5 - 1.0) * ca + (3.0 - s5) * cb)
}

/// Gaussian elimination with partial pivoting; `None` for a singular or non-finite system.
fn solve_dense(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut m: Vec<Vec<f64>> = a.iter().zip(b).map(|(r, &v)| r.iter().copied().chain(std::iter::once(v)).collect()).collect();
    for c in 0..n {
        let mut pv = c;
        for r in c + 1..n {
            if m[r][c].abs() > m[pv][c].abs() {
                pv = r;
            }
        }
        m.swap(c, pv);
        if m[c][c].abs() < 1e-300 {
            return None;
        }
        for r in c + 1..n {
            let f = m[r][c] / m[c][c];
            if f != 0.0 {
                for k in c..=n {
                    let v = m[c][k];
                    m[r][k] -= f * v;
                }
            }
        }
    }
    let mut x = vec![0.0_f64; n];
    for r in (0..n).rev() {
        let mut s = m[r][n];
        for k in r + 1..n {
            s -= m[r][k] * x[k];
        }
        x[r] = s / m[r][r];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

fn hobby_chain(k: &[Point], cyc: bool, omega: f64) -> Option<Vec<[Point; 4]>> {
    let m = k.len();
    if m < 2 {
        return Some(vec![]);
    }
    if m == 2 && !cyc {
        let (a, b) = (k[0], k[1]);
        let third = |t: f64| Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        return Some(vec![[a, third(1.0 / 3.0), third(2.0 / 3.0), b]]);
    }
    let ns = if cyc { m } else { m - 1 };
    let (mut dx, mut dy, mut dd) = (vec![], vec![], vec![]);
    for i in 0..ns {
        let j = (i + 1) % m;
        dx.push(k[j].x - k[i].x);
        dy.push(k[j].y - k[i].y);
        dd.push(dx[i].hypot(dy[i]).max(1e-9));
    }
    let turn = |i: usize, kk: usize| {
        let (s, c) = (dy[kk] / dd[kk], dx[kk] / dd[kk]);
        (-dx[i] * s + dy[i] * c).atan2(dx[i] * c + dy[i] * s)
    };
    let mut gam = vec![0.0_f64; m + 1];
    let (mut al, mut be) = (vec![], vec![]);
    if cyc {
        for i in 0..m {
            gam[i] = turn(i, (i + m - 1) % m);
        }
        let mut a = vec![vec![0.0_f64; m]; m];
        let mut d = vec![0.0_f64; m];
        for i in 0..m {
            let (j, kk) = ((i + 1) % m, (i + m - 1) % m);
            a[i][kk] += 1.0 / dd[kk];
            a[i][i] += (2.0 * dd[kk] + 2.0 * dd[i]) / (dd[kk] * dd[i]);
            a[i][j] += 1.0 / dd[i];
            d[i] = -(2.0 * gam[i] * dd[i] + gam[j] * dd[kk]) / (dd[kk] * dd[i]);
        }
        let x = solve_dense(&a, &d)?;
        al.extend(x.iter().copied());
        for i in 0..m {
            be.push(-gam[(i + 1) % m] - x[(i + 1) % m]);
        }
    } else {
        let n = ns;
        for i in 1..n {
            gam[i] = turn(i, i - 1);
        }
        gam[n] = 0.0;
        let mut a = vec![vec![0.0_f64; n + 1]; n + 1];
        let mut d = vec![0.0_f64; n + 1];
        a[0][0] = 2.0 + omega;
        a[0][1] = 2.0 * omega + 1.0;
        d[0] = -(2.0 * omega + 1.0) * gam[1];
        for i in 1..n {
            a[i][i - 1] = 1.0 / dd[i - 1];
            a[i][i] = (2.0 * dd[i - 1] + 2.0 * dd[i]) / (dd[i - 1] * dd[i]);
            a[i][i + 1] = 1.0 / dd[i];
            d[i] = -(2.0 * gam[i] * dd[i] + gam[i + 1] * dd[i - 1]) / (dd[i - 1] * dd[i]);
        }
        a[n][n - 1] = 2.0 * omega + 1.0;
        a[n][n] = 2.0 + omega;
        let x = solve_dense(&a, &d)?;
        al.extend(x.iter().copied());
        for i in 0..n - 1 {
            be.push(-gam[i + 1] - x[i + 1]);
        }
        be.push(-x[n]);
    }
    let mut out = Vec::with_capacity(ns);
    for i in 0..ns {
        let j = (i + 1) % m;
        let a = hobby_vel(al[i], be[i]) * dd[i] / 3.0;
        let b = hobby_vel(be[i], al[i]) * dd[i] / 3.0;
        let rot = |ang: f64| {
            let (c, s) = (ang.cos(), ang.sin());
            let (x, y) = (dx[i] * c - dy[i] * s, dx[i] * s + dy[i] * c);
            let l = x.hypot(y);
            let l = if l == 0.0 { 1.0 } else { l };
            (x / l, y / l)
        };
        let (u0, u1) = (rot(al[i]), rot(-be[i]));
        let c1 = Point::new(k[i].x + u0.0 * a, k[i].y + u0.1 * a);
        let c2 = Point::new(k[j].x - u1.0 * b, k[j].y - u1.1 * b);
        if ![c1.x, c1.y, c2.x, c2.y].iter().all(|v| v.is_finite()) {
            return None;
        }
        out.push([k[i], c1, c2, k[j]]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64, corner: bool) -> CurvePoint {
        CurvePoint { p: Point::new(x, y), corner }
    }

    /// `n` smooth points evenly round a circle of radius 100, closed.
    fn circle(n: usize) -> Vec<CurvePoint> {
        (0..n)
            .map(|i| {
                let t = TAU * i as f64 / n as f64;
                pt(300.0 + 100.0 * t.cos(), 300.0 + 100.0 * t.sin(), false)
            })
            .collect()
    }

    /// The worst distance from the circle's radius as a fraction of it.
    fn circle_error(mode: CurveMode, n: usize) -> f64 {
        let spans = solve(&circle(n), true, mode);
        assert_eq!(spans.len(), n, "one span per gap");
        let mut worst = 0.0_f64;
        for s in &spans {
            for k in 0..=200 {
                let q = cubic(&s.c, k as f64 / 200.0);
                worst = worst.max(((q.x - 300.0).hypot(q.y - 300.0) - 100.0).abs() / 100.0);
            }
        }
        worst
    }

    #[test]
    fn cubic_g2_circles_stay_within_the_reference_error() {
        assert!(circle_error(CurveMode::CubicG2, 3) <= 0.10);
        assert!(circle_error(CurveMode::CubicG2, 4) <= 0.025);
        assert!(circle_error(CurveMode::CubicG2, 8) <= 0.001);
    }

    #[test]
    fn hobby_circles_are_nearly_round() {
        for (n, limit) in [(3, 0.002), (4, 0.0005), (8, 0.0005)] {
            let err = circle_error(CurveMode::Hobby, n);
            assert!(err <= limit, "n = {n}: error {err}");
        }
    }

    #[test]
    fn two_corners_in_a_row_are_a_straight_line() {
        for mode in [CurveMode::CubicG2, CurveMode::Hobby] {
            let p = [pt(0.0, 0.0, false), pt(80.0, 40.0, true), pt(200.0, 10.0, true), pt(260.0, 90.0, false), pt(300.0, 20.0, false)];
            let spans = solve(&p, false, mode);
            let s = spans.iter().find(|s| s.from == 1).expect("the span between the corners");
            let (a, b) = (s.c[0], s.c[3]);
            let len = dist(a, b);
            for q in [s.c[1], s.c[2]] {
                let off = ((q.x - a.x) * (b.y - a.y) - (q.y - a.y) * (b.x - a.x)).abs() / len;
                assert!(off < 1e-6, "{mode:?}: handle {off} off the chord");
            }
        }
    }

    #[test]
    fn two_points_are_a_line_and_odd_input_gives_no_nan() {
        for mode in [CurveMode::CubicG2, CurveMode::Hobby, CurveMode::Arc] {
            assert_eq!(solve(&[], false, mode).len(), 0);
            assert_eq!(solve(&[pt(1.0, 1.0, false)], false, mode).len(), 0);
            assert_eq!(solve(&[pt(0.0, 0.0, false), pt(50.0, 20.0, false)], false, mode).len(), 1);
            // A repeated point, collinear points and a closed path of two points.
            let odd = [pt(0.0, 0.0, false), pt(0.0, 0.0, false), pt(50.0, 0.0, false), pt(100.0, 0.0, false), pt(100.0, 0.0, false)];
            for s in solve(&odd, false, mode) {
                assert!(s.c.iter().all(|q| q.x.is_finite() && q.y.is_finite()), "{mode:?}");
            }
            let two = [pt(0.0, 0.0, false), pt(50.0, 20.0, false)];
            assert_eq!(solve(&two, true, mode).len(), 1, "a closed path of two points is open");
        }
    }

    #[test]
    fn a_curve_does_not_depend_on_the_mode_it_was_in() {
        let p = circle(6);
        let first = solve(&p, true, CurveMode::CubicG2);
        let _ = solve(&p, true, CurveMode::Hobby);
        let again = solve(&p, true, CurveMode::CubicG2);
        for (a, b) in first.iter().zip(&again) {
            assert!(a.c.iter().zip(&b.c).all(|(x, y)| dist(*x, *y) < 1e-12));
        }
    }

    #[test]
    fn clicking_on_the_curve_finds_its_span() {
        let p = [pt(0.0, 0.0, false), pt(100.0, 0.0, false), pt(200.0, 0.0, false)];
        let spans = solve(&p, false, CurveMode::CubicG2);
        let (from, d, _) = nearest_on_curve(&spans, Point::new(150.0, 3.0)).expect("a span");
        assert_eq!(from, 1);
        assert!(d < 4.0);
    }
}
