//! Hybrid mode (kind `h`). Ported from the Super Curvature Editor reference (`hybridGeo`,
//! `buildGeoEase`, `solveChain`, `ruleAt`, `fitSpanHandles`): a circle rule blended with the
//! εκ-curve solver (Yan et al. 2017, "Interactive Curve Design") by how close neighbouring points
//! sit to one circle. Where points are concircular the curve is a circle; elsewhere it is the
//! free-form εκ curve, refit to one cubic per span between the points.
//!
//! The editor's per-point "ease" is not offered here (it is 0 in the reference's default); each
//! point's sharpness `e` is the reference default 0.5 and the circle snap radius is 0.5.

use figcraft_geom::Point;

use super::modes::Span;
use super::spline::CurvePoint;

const EPS: f64 = 1e-10;
/// The paper allows `a` up to 1; at exactly 1 a point between softer neighbours turns into a cusp.
const A_MAX: f64 = 0.95;
/// The reference's default sharpness of a point.
const E_DEF: f64 = 0.5;
const SNAP_R: f64 = 0.5;

fn a_of(e: f64) -> f64 {
    2.0 / 3.0 + e.clamp(0.0, 1.0) * (A_MAX - 2.0 / 3.0)
}

/// End curvature factor: `k(0) = K cross(r, s) / |r|^3`.
fn k_of(a: f64) -> f64 {
    2.0 * (1.0 - a) / (3.0 * a * a)
}

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn cub_of(c0: Point, c1: Point, c2: Point, a: f64) -> [Point; 4] {
    [c0, pt((1.0 - a) * c0.x + a * c1.x, (1.0 - a) * c0.y + a * c1.y), pt(a * c1.x + (1.0 - a) * c2.x, a * c1.y + (1.0 - a) * c2.y), c2]
}

/// Weights of c0, c1, c2 when the constrained cubic is evaluated at `t`.
fn wts(t: f64, a: f64) -> (f64, f64, f64) {
    let u = 1.0 - t;
    (u * u * u + (1.0 - a) * 3.0 * u * u * t, 3.0 * a * t * u, (1.0 - a) * 3.0 * u * t * t + t * t * t)
}

fn curv_at(c0: Point, c1: Point, c2: Point, a: f64, s: f64) -> f64 {
    let p1 = pt((1.0 - a) * c0.x + a * c1.x, (1.0 - a) * c0.y + a * c1.y);
    let p2 = pt(a * c1.x + (1.0 - a) * c2.x, a * c1.y + (1.0 - a) * c2.y);
    let u = 1.0 - s;
    let dx = 3.0 * (u * u * (p1.x - c0.x) + 2.0 * u * s * (p2.x - p1.x) + s * s * (c2.x - p2.x));
    let dy = 3.0 * (u * u * (p1.y - c0.y) + 2.0 * u * s * (p2.y - p1.y) + s * s * (c2.y - p2.y));
    let ddx = 6.0 * (u * (p2.x - 2.0 * p1.x + c0.x) + s * (c2.x - 2.0 * p2.x + p1.x));
    let ddy = 6.0 * (u * (p2.y - 2.0 * p1.y + c0.y) + s * (c2.y - 2.0 * p2.y + p1.y));
    let sp = (dx * dx + dy * dy).powf(1.5);
    if sp > 1e-12 { (dx * ddy - dy * ddx) / sp } else { 0.0 }
}

fn scan_root(g: &dyn Fn(f64) -> f64, lo: f64, hi: f64, n: usize, t_prev: f64) -> (Option<(f64, f64)>, bool) {
    let (mut p_t, mut p_g) = (lo, g(lo));
    let (mut best, mut bd, mut flat) = (None, 1e9, p_g.abs() < 1e-14);
    for j in 1..=n {
        let t = lo + (hi - lo) * j as f64 / n as f64;
        let gv = g(t);
        if gv.abs() > 1e-14 {
            flat = false;
        }
        if p_g > 0.0 && gv <= 0.0 {
            let d = ((p_t + t) / 2.0 - t_prev).abs();
            if d < bd {
                bd = d;
                best = Some((p_t, t));
            }
        }
        p_t = t;
        p_g = gv;
    }
    (best, flat)
}

/// The parameter at which the curve through `p` (middle control point solved from `c(t) = p`) has
/// its curvature maximum exactly at `t`.
fn t_solve(c0: Point, c2: Point, p: Point, a: f64, t_prev: f64) -> f64 {
    let g = |t: f64| {
        let (wa, wm, wc) = wts(t, a);
        let c1 = pt((p.x - wa * c0.x - wc * c2.x) / wm, (p.y - wa * c0.y - wc * c2.y) / wm);
        let k0 = curv_at(c0, c1, c2, a, t);
        let h = 1e-4;
        (if k0 >= 0.0 { 1.0 } else { -1.0 }) * (curv_at(c0, c1, c2, a, (t + h).min(1.0)) - curv_at(c0, c1, c2, a, (t - h).max(0.0)))
    };
    let (t0, t1) = (0.02, 0.98);
    let mut r = scan_root(&g, (t_prev - 0.12).max(t0), (t_prev + 0.12).min(t1), 24, t_prev);
    if r.0.is_none() {
        r = scan_root(&g, t0, t1, 48, t_prev);
    }
    let Some((mut lo, mut hi)) = r.0 else {
        return if r.1 {
            t_prev
        } else if g(t0) <= 0.0 {
            t0
        } else {
            t1
        };
    };
    for _ in 0..40 {
        let m = (lo + hi) / 2.0;
        if g(m) > 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    (lo + hi) / 2.0
}

/// Gaussian elimination with pivoting for two right-hand sides at once.
fn gauss(mut m: Vec<Vec<f64>>, mut bx: Vec<f64>, mut by: Vec<f64>) -> Option<(Vec<f64>, Vec<f64>)> {
    let n = m.len();
    for c in 0..n {
        let (mut p, mut mx) = (c, m[c][c].abs());
        for r in c + 1..n {
            let v = m[r][c].abs();
            if v > mx {
                mx = v;
                p = r;
            }
        }
        if mx < 1e-12 {
            return None;
        }
        if p != c {
            m.swap(c, p);
            bx.swap(c, p);
            by.swap(c, p);
        }
        for r in c + 1..n {
            let f = m[r][c] / m[c][c];
            if f == 0.0 {
                continue;
            }
            for k in c..n {
                let v = m[c][k];
                m[r][k] -= f * v;
            }
            let (vx, vy) = (bx[c], by[c]);
            bx[r] -= f * vx;
            by[r] -= f * vy;
        }
    }
    let (mut x, mut y) = (vec![0.0; n], vec![0.0; n]);
    for r in (0..n).rev() {
        let (mut sx, mut sy) = (bx[r], by[r]);
        for k in r + 1..n {
            sx -= m[r][k] * x[k];
            sy -= m[r][k] * y[k];
        }
        x[r] = sx / m[r][r];
        y[r] = sy / m[r][r];
    }
    Some((x, y))
}

struct EkChain {
    c0: Vec<Point>,
    c1: Vec<Point>,
    c2: Vec<Point>,
    t: Vec<f64>,
    a: Vec<f64>,
}

fn set_joins(c0: &mut [Point], c2: &mut [Point], c1: &[Point], lam: &[f64], closed: bool, e0: Point, e1: Point) {
    let n = c1.len();
    for i in 0..n {
        if closed || i < n - 1 {
            let ip = (i + 1) % n;
            let j = pt((1.0 - lam[i]) * c1[i].x + lam[i] * c1[ip].x, (1.0 - lam[i]) * c1[i].y + lam[i] * c1[ip].y);
            c2[i] = j;
            c0[ip] = j;
        }
    }
    if !closed {
        c0[0] = e0;
        c2[n - 1] = e1;
    }
}

/// One chain of interior points `inner` (each with sharpness `e`): cyclic when `closed`, otherwise
/// the ends `e0` and `e1` are fixed (end points or corners).
fn solve_chain(inner: &[Point], e: &[f64], e0: Point, e1: Point, closed: bool, max_it: usize) -> Option<EkChain> {
    let n = inner.len();
    let av: Vec<f64> = e.iter().map(|&q| a_of(q)).collect();
    let kf: Vec<f64> = av.iter().map(|&a| k_of(a)).collect();
    let mut c0 = vec![pt(0.0, 0.0); n];
    let mut c2 = vec![pt(0.0, 0.0); n];
    let mut c1: Vec<Point> = inner.to_vec();
    let mut lam = vec![0.5; n];
    let mut t = vec![0.5; n];
    set_joins(&mut c0, &mut c2, &c1, &lam, closed, e0, e1);
    for _ in 0..max_it {
        // Local step: lambda for a G2 join (equal end curvatures), joins, then the parameters of
        // the curvature maxima.
        for i in 0..n {
            if closed || i < n - 1 {
                let ip = (i + 1) % n;
                let (dx, dy) = (c1[ip].x - c1[i].x, c1[ip].y - c1[i].y);
                let a = kf[i] * ((c1[i].x - c0[i].x) * dy - (c1[i].y - c0[i].y) * dx).abs();
                let b = kf[ip] * (dx * (c2[ip].y - c1[ip].y) - dy * (c2[ip].x - c1[ip].x)).abs();
                let (s1, s2) = (a.sqrt() + EPS, b.sqrt() + EPS);
                lam[i] = s1 / (s1 + s2);
            }
        }
        set_joins(&mut c0, &mut c2, &c1, &lam, closed, e0, e1);
        for i in 0..n {
            t[i] = t_solve(c0[i], c2[i], inner[i], av[i], t[i]);
        }
        // Global step: p_i = c_i(t_i), linear in the middle control points.
        let mut m = vec![vec![0.0_f64; n]; n];
        let (mut bx, mut by) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..n {
            let (wa, wm, wc) = wts(t[i], av[i]);
            let (mut rx, mut ry) = (inner[i].x, inner[i].y);
            let (im, ip) = ((i + n - 1) % n, (i + 1) % n);
            if !closed && i == 0 {
                rx -= wa * e0.x;
                ry -= wa * e0.y;
            } else {
                m[i][im] += wa * (1.0 - lam[im]);
                m[i][i] += wa * lam[im];
            }
            m[i][i] += wm;
            if !closed && i == n - 1 {
                rx -= wc * e1.x;
                ry -= wc * e1.y;
            } else {
                m[i][i] += wc * (1.0 - lam[i]);
                m[i][ip] += wc * lam[i];
            }
            bx[i] = rx;
            by[i] = ry;
        }
        let Some((sx, sy)) = gauss(m, bx, by) else { break };
        let mut dmax = 0.0_f64;
        for i in 0..n {
            dmax = dmax.max((sx[i] - c1[i].x).hypot(sy[i] - c1[i].y));
            c1[i] = pt(sx[i], sy[i]);
        }
        set_joins(&mut c0, &mut c2, &c1, &lam, closed, e0, e1);
        if dmax < 1e-5 {
            break;
        }
    }
    let ok = c1.iter().chain(&c0).chain(&c2).all(|p| p.x.is_finite() && p.y.is_finite());
    ok.then_some(EkChain { c0, c1, c2, t, a: av })
}

/// A chain of the path between corners: the point it starts and ends at (unused when cyclic) and
/// the points strictly between.
pub(super) struct Chain {
    pub from: usize,
    pub to: usize,
    pub idx: Vec<usize>,
    pub cyc: bool,
}

/// Cut the points at corners (the reference's `splitChains`).
pub(super) fn split_chains(corner: &[bool], closed: bool) -> Vec<Chain> {
    let n = corner.len();
    let mut chains = Vec::new();
    if !closed {
        let mut b = vec![0];
        for i in 1..n.saturating_sub(1) {
            if corner[i] {
                b.push(i);
            }
        }
        b.push(n - 1);
        for w in b.windows(2) {
            chains.push(Chain { from: w[0], to: w[1], idx: (w[0] + 1..w[1]).collect(), cyc: false });
        }
    } else {
        let k: Vec<usize> = (0..n).filter(|&i| corner[i]).collect();
        if k.is_empty() {
            chains.push(Chain { from: 0, to: 0, idx: (0..n).collect(), cyc: true });
        } else {
            for (j, &a) in k.iter().enumerate() {
                let b = k[(j + 1) % k.len()];
                let mut idx = Vec::new();
                let mut i = (a + 1) % n;
                while i != b {
                    idx.push(i);
                    i = (i + 1) % n;
                }
                chains.push(Chain { from: a, to: b, idx, cyc: false });
            }
        }
    }
    chains
}

/// The point indices a chain runs through, in order.
pub(super) fn chain_list(ch: &Chain) -> Vec<usize> {
    if ch.cyc {
        ch.idx.clone()
    } else {
        let mut v = vec![ch.from];
        v.extend(&ch.idx);
        v.push(ch.to);
        v
    }
}

/// One εκ piece: its cubic and the parameter at which it passes through its own point.
struct Piece {
    c: [Point; 4],
    t: f64,
    /// The user point this piece passes through; `None` for the straight piece between two corners.
    pt: Option<usize>,
}

/// The εκ-curve through every point: one cubic piece per interior point of each chain, and a
/// straight piece for two corners in a row (the reference's `buildGeo`).
fn build_geo(p: &[Point], corner: &[bool], e: &[f64], closed: bool, max_it: usize) -> Option<Vec<Piece>> {
    let mut segs = Vec::new();
    for ch in split_chains(corner, closed) {
        if ch.idx.is_empty() {
            let (a, b) = (p[ch.from], p[ch.to]);
            let third = |t: f64| pt(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            segs.push(Piece { c: [a, third(1.0 / 3.0), third(2.0 / 3.0), b], t: 0.0, pt: None });
            continue;
        }
        let inner: Vec<Point> = ch.idx.iter().map(|&i| p[i]).collect();
        let ee: Vec<f64> = ch.idx.iter().map(|&i| e[i]).collect();
        let (e0, e1) = if ch.cyc { (pt(0.0, 0.0), pt(0.0, 0.0)) } else { (p[ch.from], p[ch.to]) };
        let r = solve_chain(&inner, &ee, e0, e1, ch.cyc, max_it)?;
        for j in 0..inner.len() {
            segs.push(Piece { c: cub_of(r.c0[j], r.c1[j], r.c2[j], r.a[j]), t: r.t[j], pt: Some(ch.idx[j]) });
        }
    }
    Some(segs)
}

/// [`build_geo`] with the simulator's inflection ease (`buildGeoEase`): where two neighbouring pieces
/// meet with curvature of opposite sign (an inflection at the join), the sharpness of the two points is
/// raised to at least `ease` and the curve is solved again, up to 3 rounds. `ease` 0 is off.
fn build_geo_ease(p: &[Point], corner: &[bool], e: &[f64], closed: bool, max_it: usize, ease: f64) -> Option<Vec<Piece>> {
    let mut g = build_geo(p, corner, e, closed, max_it)?;
    if !(ease > 0.0) {
        return Some(g);
    }
    let mut boost = vec![false; p.len()];
    for _ in 0..3 {
        let n = g.len();
        let lim = if closed { n } else { n.saturating_sub(1) };
        let mut added = false;
        for i in 0..lim {
            let (a, b) = (&g[i], &g[(i + 1) % n]);
            let (Some(sa), Some(sb)) = (a.pt, b.pt) else { continue };
            let (ea, eb) = (eval(&a.c, 1.0), eval(&b.c, 0.0));
            if (ea.0 - eb.0).hypot(ea.1 - eb.1) > 1e-6 {
                continue;
            }
            if ea.4 * eb.4 < 0.0 {
                for s in [sa, sb] {
                    if !boost[s] && e[s] < ease {
                        boost[s] = true;
                        added = true;
                    }
                }
            }
        }
        if !added {
            break;
        }
        let e2: Vec<f64> = e.iter().enumerate().map(|(i, &q)| if boost[i] { q.max(ease) } else { q }).collect();
        g = build_geo(p, corner, &e2, closed, max_it)?;
    }
    Some(g)
}

/// Position, first derivative and signed curvature of a cubic.
fn eval(c: &[Point; 4], t: f64) -> (f64, f64, f64, f64, f64) {
    let u = 1.0 - t;
    let x = u * u * u * c[0].x + 3.0 * u * u * t * c[1].x + 3.0 * u * t * t * c[2].x + t * t * t * c[3].x;
    let y = u * u * u * c[0].y + 3.0 * u * u * t * c[1].y + 3.0 * u * t * t * c[2].y + t * t * t * c[3].y;
    let dx = 3.0 * (u * u * (c[1].x - c[0].x) + 2.0 * u * t * (c[2].x - c[1].x) + t * t * (c[3].x - c[2].x));
    let dy = 3.0 * (u * u * (c[1].y - c[0].y) + 2.0 * u * t * (c[2].y - c[1].y) + t * t * (c[3].y - c[2].y));
    let ddx = 6.0 * (u * (c[2].x - 2.0 * c[1].x + c[0].x) + t * (c[3].x - 2.0 * c[2].x + c[1].x));
    let ddy = 6.0 * (u * (c[2].y - 2.0 * c[1].y + c[0].y) + t * (c[3].y - 2.0 * c[2].y + c[1].y));
    let sp = (dx * dx + dy * dy).powf(1.5);
    (x, y, dx, dy, if sp > 1e-12 { (dx * ddy - dy * ddx) / sp } else { 0.0 })
}

// ---- circle rule ----------------------------------------------------------------------------

/// Circle through three points `(cx, cy, r)`, or `None` when they are nearly in a line.
fn circle_through(a: Point, b: Point, c: Point) -> Option<(f64, f64, f64)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-9 {
        return None;
    }
    let (a2, b2, c2) = (a.x * a.x + a.y * a.y, b.x * b.x + b.y * b.y, c.x * c.x + c.y * c.y);
    let cx = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let cy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    Some((cx, cy, (a.x - cx).hypot(a.y - cy)))
}

/// Unit tangent of the circle at `q`, turned to agree with `refd`.
fn tangent_at(circ: (f64, f64, f64), q: Point, refd: (f64, f64)) -> (f64, f64) {
    let (rx, ry) = (q.x - circ.0, q.y - circ.1);
    let r = rx.hypot(ry);
    let r = if r == 0.0 { 1.0 } else { r };
    let (mut tx, mut ty) = (-ry / r, rx / r);
    if tx * refd.0 + ty * refd.1 < 0.0 {
        tx = -tx;
        ty = -ty;
    }
    (tx, ty)
}

/// Cubic handle length that best fits a circular arc of radius `r` over `chord`: `(4/3) tan(θ/4) r`.
fn arc_handle(chord: f64, r: f64) -> f64 {
    if !r.is_finite() || r < 1e-9 {
        return chord / 3.0;
    }
    let th = 2.0 * (chord / (2.0 * r)).min(1.0).asin();
    4.0 / 3.0 * (th / 4.0).tan() * r
}

/// Handle at `a` for the segment `a -> b`, using the circle through `a`, `b` and `c`.
fn side_handle(a: Point, b: Point, c: Option<Point>) -> Point {
    let l = (b.x - a.x).hypot(b.y - a.y);
    if l < 1e-9 {
        return a;
    }
    let refd = (b.x - a.x, b.y - a.y);
    let circ = c.and_then(|c| circle_through(a, b, c));
    let t = circ.map_or((refd.0 / l, refd.1 / l), |ci| tangent_at(ci, a, refd));
    let h = arc_handle(l, circ.map_or(f64::INFINITY, |ci| ci.2));
    pt(a.x + t.0 * h, a.y + t.1 * h)
}

/// Handles `(hi, ho)` of the circle rule at point `j` of the list `l`.
fn rule_at(l: &[Point], cyc: bool, j: usize) -> (Point, Point) {
    let m = l.len() as isize;
    let a = l[j];
    let at = |k: isize| -> Option<Point> {
        if cyc {
            Some(l[k.rem_euclid(m) as usize])
        } else if k >= 0 && k < m {
            Some(l[k as usize])
        } else {
            None
        }
    };
    let ji = j as isize;
    let (nx, pv, nx2, pv2) = (at(ji + 1), at(ji - 1), at(ji + 2), at(ji - 2));
    let same = |p: Point, q: Point| (p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9;
    let (Some(nx), Some(pv)) = (nx, pv) else {
        let ho = match nx {
            Some(n) if !same(n, a) => side_handle(a, n, nx2),
            _ => a,
        };
        let hi = match pv {
            Some(p) if !same(p, a) => side_handle(a, p, pv2),
            _ => a,
        };
        return (hi, ho);
    };
    if same(nx, a) || same(pv, a) {
        return (a, a);
    }
    let circ = circle_through(pv, a, nx);
    let refd = (nx.x - pv.x, nx.y - pv.y);
    let rl = refd.0.hypot(refd.1);
    if rl < 1e-9 {
        return (a, a);
    }
    let t = circ.map_or((refd.0 / rl, refd.1 / rl), |ci| tangent_at(ci, a, refd));
    let r = circ.map_or(f64::INFINITY, |ci| ci.2);
    let lo = arc_handle((nx.x - a.x).hypot(nx.y - a.y), r);
    let li = arc_handle((a.x - pv.x).hypot(a.y - pv.y), r);
    (pt(a.x - t.0 * li, a.y - t.1 * li), pt(a.x + t.0 * lo, a.y + t.1 * lo))
}

// ---- circle weights ---------------------------------------------------------------------------

/// Least-squares circle `(cx, cy, r)` through the points.
fn fit_circle(p: &[Point]) -> Option<(f64, f64, f64)> {
    let n = p.len();
    if n < 3 {
        return None;
    }
    let nf = n as f64;
    let (mx, my) = (p.iter().map(|q| q.x).sum::<f64>() / nf, p.iter().map(|q| q.y).sum::<f64>() / nf);
    let (mut suu, mut suv, mut svv, mut suuu, mut svvv, mut suvv, mut svuu) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for q in p {
        let (u, v) = (q.x - mx, q.y - my);
        suu += u * u;
        suv += u * v;
        svv += v * v;
        suuu += u * u * u;
        svvv += v * v * v;
        suvv += u * v * v;
        svuu += v * u * u;
    }
    let det = suu * svv - suv * suv;
    if det.abs() < 1e-9 {
        return None;
    }
    let (b1, b2) = (0.5 * (suuu + suvv), 0.5 * (svvv + svuu));
    let (uc, vc) = ((b1 * svv - b2 * suv) / det, (suu * b2 - suv * b1) / det);
    Some((mx + uc, my + vc, (uc * uc + vc * vc + (suu + svv) / nf).sqrt()))
}

fn radial_error(p: &[Point]) -> f64 {
    let Some(f) = fit_circle(p) else { return f64::INFINITY };
    if !f.2.is_finite() || f.2 < 1e-6 {
        return f64::INFINITY;
    }
    p.iter().map(|q| ((q.x - f.0).hypot(q.y - f.1) - f.2).abs()).sum::<f64>() / (p.len() as f64 * f.2)
}

fn smooth3(s: f64) -> f64 {
    let s = s.clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// 1 where a point and its neighbours sit on one circle, falling to 0 as the radial error grows
/// from `e0` to `e1`.
fn circle_weights(p: &[Point], closed: bool, e0: f64, e1: f64) -> Vec<f64> {
    let n = p.len();
    let mut wt = vec![0.0; n];
    if e1 <= e0 || n < 3 {
        return wt;
    }
    let w0 = n.min(4);
    for i in 0..n {
        let mut idx: Vec<usize> = Vec::new();
        if closed {
            if n <= 5 {
                idx.extend(0..n);
            } else {
                for d in -2_isize..=2 {
                    idx.push((i as isize + d).rem_euclid(n as isize) as usize);
                }
            }
        } else {
            let mut a = i.saturating_sub(2);
            let mut b = (i + 2).min(n - 1);
            while b - a + 1 < w0 {
                if a > 0 {
                    a -= 1;
                } else {
                    b += 1;
                }
            }
            idx.extend(a..=b);
        }
        let pts: Vec<Point> = idx.iter().map(|&j| p[j]).collect();
        wt[i] = smooth3((e1 - radial_error(&pts)) / (e1 - e0));
    }
    wt
}

// ---- refit -------------------------------------------------------------------------------------

fn bern(u: f64) -> (f64, f64, f64, f64) {
    let v = 1.0 - u;
    (v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u)
}

fn nearest_u(a: Point, c1: Point, c2: Point, b: Point, q: (f64, f64)) -> f64 {
    let at = |u: f64| {
        let (b0, b1, b2, b3) = bern(u);
        (b0 * a.x + b1 * c1.x + b2 * c2.x + b3 * b.x, b0 * a.y + b1 * c1.y + b2 * c2.y + b3 * b.y)
    };
    let d2 = |u: f64| {
        let e = at(u);
        (e.0 - q.0) * (e.0 - q.0) + (e.1 - q.1) * (e.1 - q.1)
    };
    let (mut best, mut bd) = (0.0, 1e30);
    for k in 0..=32 {
        let d = d2(k as f64 / 32.0);
        if d < bd {
            bd = d;
            best = k as f64 / 32.0;
        }
    }
    let (mut lo, mut hi) = ((best - 1.0 / 32.0).max(0.0), (best + 1.0 / 32.0).min(1.0));
    for _ in 0..14 {
        let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if d2(m1) < d2(m2) {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    (lo + hi) / 2.0
}

/// Least-squares handle lengths `(al, be)` of one cubic from `a` to `b` with fixed end directions
/// `d0` and `d1`, through samples `(x, y, u)` of another curve.
fn fit_span_handles(a: Point, b: Point, d0: (f64, f64), d1: (f64, f64), smp: &[(f64, f64, f64)]) -> (f64, f64) {
    let chord = (b.x - a.x).hypot(b.y - a.y);
    let (mut al, mut be) = (chord / 3.0, chord / 3.0);
    if smp.len() < 2 || chord < 1e-9 {
        return (al, be);
    }
    let mut q: Vec<(f64, f64, f64)> = smp.to_vec();
    for _ in 0..3 {
        let (mut a11, mut a12, mut a22, mut r1, mut r2) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for s in &q {
            let (b0, b1, b2, b3) = bern(s.2);
            let rx = s.0 - ((b0 + b1) * a.x + (b2 + b3) * b.x);
            let ry = s.1 - ((b0 + b1) * a.y + (b2 + b3) * b.y);
            let (c1x, c1y, c2x, c2y) = (b1 * d0.0, b1 * d0.1, -b2 * d1.0, -b2 * d1.1);
            a11 += c1x * c1x + c1y * c1y;
            a12 += c1x * c2x + c1y * c2y;
            a22 += c2x * c2x + c2y * c2y;
            r1 += c1x * rx + c1y * ry;
            r2 += c2x * rx + c2y * ry;
        }
        let det = a11 * a22 - a12 * a12;
        if det.abs() > 1e-12 {
            al = (r1 * a22 - r2 * a12) / det;
            be = (a11 * r2 - a12 * r1) / det;
        }
        al = al.max(0.05 * chord).min(1.5 * chord);
        be = be.max(0.05 * chord).min(1.5 * chord);
        let c1 = pt(a.x + d0.0 * al, a.y + d0.1 * al);
        let c2 = pt(b.x - d1.0 * be, b.y - d1.1 * be);
        for s in &mut q {
            s.2 = nearest_u(a, c1, c2, b, (s.0, s.1));
        }
    }
    (al, be)
}

fn dir_of(e: (f64, f64, f64, f64, f64)) -> (f64, f64) {
    let l = e.2.hypot(e.3);
    let l = if l == 0.0 { 1.0 } else { l };
    (e.2 / l, e.3 / l)
}

fn unit(x: f64, y: f64, fb: (f64, f64)) -> (f64, f64) {
    let l = x.hypot(y);
    if l > 1e-9 { (x / l, y / l) } else { fb }
}

/// The simulator's three Hybrid controls. `Default` is the smoothest curve (everything 0); `SIMULATOR` is
/// the simulator's own starting point, which the reference tests and the guide's numbers use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HybridParams {
    /// Sharpness `e` of every point, 0 to 1: how tightly the free curve bends at a point.
    pub sharpness: f64,
    /// Snap radius: how close neighbouring points must be to one circle before the curve follows
    /// that circle (0 turns the circle rule off, leaving the free curve only).
    pub snap_radius: f64,
    /// Inflection ease: where the curve changes bend direction at a point, the point's sharpness is
    /// raised to at least this value (0 is off).
    pub ease: f64,
}

impl HybridParams {
    /// The simulator's starting point: sharpness 0.5, snap radius 0.5, ease 0.
    pub const SIMULATOR: Self = Self { sharpness: E_DEF, snap_radius: SNAP_R, ease: 0.0 };
    /// The smoothest curve: no extra sharpness, no circle snap, no ease.
    pub const SMOOTH: Self = Self { sharpness: 0.0, snap_radius: 0.0, ease: 0.0 };
}

impl Default for HybridParams {
    fn default() -> Self {
        Self::SMOOTH
    }
}

/// The Hybrid curve through `points` with the simulator's default controls: one cubic per span
/// between consecutive points. `None` if the solver produces anything not finite.
pub fn hybrid_spans(points: &[CurvePoint], closed: bool) -> Option<Vec<Span>> {
    hybrid_spans_with(points, closed, HybridParams::SIMULATOR)
}

/// [`hybrid_spans`] with explicit controls.
pub fn hybrid_spans_with(points: &[CurvePoint], closed: bool, params: HybridParams) -> Option<Vec<Span>> {
    let n = points.len();
    if n < 2 {
        return Some(vec![]);
    }
    let closed = closed && n >= 3;
    let p: Vec<Point> = points.iter().map(|c| c.p).collect();
    let corner: Vec<bool> = points.iter().map(|c| c.corner).collect();
    let e = vec![params.sharpness; n];
    let eg = build_geo_ease(&p, &corner, &e, closed, if n > 40 { 60 } else { 150 }, params.ease)?;
    spans_from_pieces(&p, &corner, closed, &eg, params.snap_radius)
}

/// Everything after the εκ pieces: circle weights, circle rule, span fits and the blend. Separate from
/// `hybrid_spans` so a test can feed it the reference's own pieces and tell which stage differs.
fn spans_from_pieces(p: &[Point], corner: &[bool], closed: bool, eg: &[Piece], snap_r: f64) -> Option<Vec<Span>> {
    let e0 = 0.02;
    let e1 = if snap_r > 0.0 { e0 + 0.2 * snap_r } else { 0.0 };
    let wt = circle_weights(&p, closed, e0, e1);
    let mut spans: Vec<Span> = Vec::new();
    let mut off = 0usize;
    for ch in split_chains(&corner, closed) {
        let g = chain_list(&ch);
        let (m, q) = (g.len(), ch.idx.len());
        let l: Vec<Point> = g.iter().map(|&i| p[i]).collect();
        if q == 0 {
            let (a, b) = (p[ch.from], p[ch.to]);
            let third = |t: f64| pt(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            spans.push(Span { from: ch.from, c: [a, third(1.0 / 3.0), third(2.0 / 3.0), b] });
            off += 1;
            continue;
        }
        let piece = |k: usize| &eg[off + k];
        let d_ek: Vec<(f64, f64)> = (0..m)
            .map(|j| {
                let pc = if ch.cyc {
                    Some(piece(j))
                } else if j >= 1 && j <= q {
                    Some(piece(j - 1))
                } else {
                    None
                };
                match pc {
                    Some(pc) => dir_of(eval(&pc.c, pc.t)),
                    None if j == 0 => dir_of(eval(&piece(0).c, 0.0)),
                    None => dir_of(eval(&piece(q - 1).c, 1.0)),
                }
            })
            .collect();
        let rules: Vec<(Point, Point)> = (0..m).map(|j| rule_at(&l, ch.cyc, j)).collect();
        let nsp = if ch.cyc { m } else { m - 1 };
        // The pieces of the εκ curve that run between point j and point j + 1.
        let subs = |j: usize| -> Vec<(&Piece, f64, f64)> {
            if ch.cyc {
                let k2 = (j + 1) % q;
                vec![(piece(j), piece(j).t, 1.0), (piece(k2), 0.0, piece(k2).t)]
            } else if j == 0 {
                vec![(piece(0), 0.0, piece(0).t)]
            } else if j == q {
                vec![(piece(q - 1), piece(q - 1).t, 1.0)]
            } else {
                vec![(piece(j - 1), piece(j - 1).t, 1.0), (piece(j), 0.0, piece(j).t)]
            }
        };
        let mut fit: Vec<(f64, f64)> = Vec::with_capacity(nsp);
        for j in 0..nsp {
            let mut pts: Vec<(f64, f64)> = Vec::new();
            for (sg, ta, tb) in subs(j) {
                for k in 0..=8 {
                    let ev = eval(&sg.c, ta + (tb - ta) * k as f64 / 8.0);
                    pts.push((ev.0, ev.1));
                }
            }
            let mut cum = vec![0.0_f64];
            for k in 1..pts.len() {
                let d = (pts[k].0 - pts[k - 1].0).hypot(pts[k].1 - pts[k - 1].1);
                cum.push(cum[k - 1] + d);
            }
            let tot = cum.last().copied().filter(|&v| v != 0.0).unwrap_or(1.0);
            let smp: Vec<(f64, f64, f64)> =
                pts.iter().enumerate().map(|(k, s)| (s.0, s.1, cum[k] / tot)).filter(|s| s.2 > 1e-6 && s.2 < 1.0 - 1e-6).collect();
            fit.push(fit_span_handles(l[j], l[(j + 1) % m], d_ek[j], d_ek[(j + 1) % m], &smp));
        }
        let (mut d_out, mut d_in, mut l_out, mut l_in) = (vec![], vec![], vec![], vec![]);
        for j in 0..m {
            let a = l[j];
            let w = wt[g[j]];
            let r = rules[j];
            let ho = (r.1.x - a.x, r.1.y - a.y);
            let hi = (a.x - r.0.x, a.y - r.0.y);
            let (lo, li) = (ho.0.hypot(ho.1), hi.0.hypot(hi.1));
            let c_o = if lo > 1e-9 { (ho.0 / lo, ho.1 / lo) } else { d_ek[j] };
            let c_i = if li > 1e-9 { (hi.0 / li, hi.1 / li) } else { d_ek[j] };
            d_out.push(unit((1.0 - w) * d_ek[j].0 + w * c_o.0, (1.0 - w) * d_ek[j].1 + w * c_o.1, d_ek[j]));
            d_in.push(unit((1.0 - w) * d_ek[j].0 + w * c_i.0, (1.0 - w) * d_ek[j].1 + w * c_i.1, d_ek[j]));
            let fo = if j < nsp { fit[j].0 } else { lo };
            let fi = if ch.cyc {
                fit[(j + m - 1) % m].1
            } else if j > 0 {
                fit[j - 1].1
            } else {
                li
            };
            l_out.push((1.0 - w) * fo + w * lo);
            l_in.push((1.0 - w) * fi + w * li);
        }
        for j in 0..nsp {
            let (a, jn) = (l[j], (j + 1) % m);
            let b = l[jn];
            spans.push(Span {
                from: g[j],
                c: [a, pt(a.x + d_out[j].0 * l_out[j], a.y + d_out[j].1 * l_out[j]), pt(b.x - d_in[jn].0 * l_in[jn], b.y - d_in[jn].1 * l_in[jn]), b],
            });
        }
        off += q;
    }
    let ok = spans.iter().all(|s| s.c.iter().all(|q| q.x.is_finite() && q.y.is_finite()));
    ok.then_some(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn cp(x: f64, y: f64) -> CurvePoint {
        CurvePoint { p: Point::new(x, y), corner: false }
    }

    #[test]
    fn concircular_points_give_a_circle() {
        for n in [4usize, 8] {
            let pts: Vec<CurvePoint> =
                (0..n).map(|i| cp(300.0 + 100.0 * (TAU * i as f64 / n as f64).cos(), 300.0 + 100.0 * (TAU * i as f64 / n as f64).sin())).collect();
            let spans = hybrid_spans(&pts, true).expect("a curve");
            assert_eq!(spans.len(), n);
            let mut worst = 0.0_f64;
            for s in &spans {
                for k in 0..=100 {
                    let e = eval(&s.c, k as f64 / 100.0);
                    worst = worst.max(((e.0 - 300.0).hypot(e.1 - 300.0) - 100.0).abs() / 100.0);
                }
            }
            assert!(worst < 0.003, "n = {n}: {worst}");
        }
    }

    #[test]
    fn free_form_points_give_finite_spans_through_every_point() {
        let pts = [cp(0.0, 0.0), cp(40.0, 60.0), cp(160.0, 70.0), cp(180.0, -20.0), cp(300.0, 10.0)];
        let spans = hybrid_spans(&pts, false).expect("a curve");
        assert_eq!(spans.len(), 4);
        for (i, s) in spans.iter().enumerate() {
            assert_eq!(s.from, i);
            assert!((s.c[0].x - pts[i].p.x).abs() < 1e-9 && (s.c[3].x - pts[i + 1].p.x).abs() < 1e-9);
        }
    }

    /// The reference's own εκ pieces for the closed test set below (`buildGeo`, sharpness 0.5): the four control points and t.
    const JS_PIECES: [([[f64; 2]; 4], f64); 5] = [
        (
            [
                [-12.607828460571707, 33.91316736277798],
                [-7.514881950388791, -1.7374582085133516],
                [4.536398125109145, -12.186703914508403],
                [50.26841541159144, -20.60463632067446],
            ],
            0.43111235031340156,
        ),
        (
            [
                [50.26841541159144, -20.60463632067446],
                [101.1242945628626, -29.965722460167598],
                [120.14255357319522, -23.28774611172144],
                [149.4941145959355, 14.236979410348965],
            ],
            0.5233605273522018,
        ),
        (
            [
                [149.4941145959355, 14.236979410348965],
                [179.98356535128542, 53.216448680374654],
                [177.68482836773808, 69.30760756520235],
                [137.50070424699288, 98.19085185292828],
            ],
            0.49999999999998623,
        ),
        (
            [
                [137.50070424699288, 98.19085185292828],
                [98.81628251898141, 125.9961512677472],
                [78.6889204914976, 127.08189603936239],
                [32.48838062533817, 103.85560718309452],
            ],
            0.4766394726477624,
        ),
        (
            [
                [32.48838062533817, 103.85560718309452],
                [-9.057334895955009, 82.96942723296178],
                [-17.700774970754402, 69.56379293406778],
                [-12.607828460571707, 33.91316736277798],
            ],
            0.5688876496866534,
        ),
    ];

    /// The reference's final Hybrid spans for the same points (5 decimals).
    const JS_SPANS: [[[f64; 2]; 4]; 5] = [
        [[0.0, 0.0], [20.18155, -24.15255], [82.13048, -31.23726], [110.0, -20.0]],
        [[110.0, -20.0], [134.69299, -10.04355], [174.04455, 31.68817], [170.0, 60.0]],
        [[170.0, 60.0], [165.95545, 88.31183], [116.49308, 117.35585], [90.0, 120.0]],
        [[90.0, 120.0], [60.09882, 122.9843], [2.61158, 98.83728], [-10.0, 70.0]],
        [[-10.0, 70.0], [-18.26958, 51.091], [-13.2319, 15.83546], [0.0, 0.0]],
    ];

    /// Splits the closed test set in two, so a failure says which stage differs from the reference:
    /// stage 1 compares the pieces this solver makes with the reference's pieces; stage 2 feeds the
    /// reference's own pieces to the rest of the pipeline and compares the spans.
    #[test]
    fn hybrid_stages_against_the_reference() {
        let raw = [(0.0, 0.0), (110.0, -20.0), (170.0, 60.0), (90.0, 120.0), (-10.0, 70.0)];
        let p: Vec<Point> = raw.iter().map(|&(x, y)| Point::new(x, y)).collect();
        let corner = [false; 5];
        let eg = build_geo(&p, &corner, &[E_DEF; 5], true, 150).expect("pieces");
        let (mut worst_piece, mut worst_t) = (0.0_f64, 0.0_f64);
        for (s, (c, t)) in eg.iter().zip(JS_PIECES.iter()) {
            worst_t = worst_t.max((s.t - t).abs());
            for k in 0..4 {
                worst_piece = worst_piece.max((s.c[k].x - c[k][0]).abs()).max((s.c[k].y - c[k][1]).abs());
            }
        }
        let js: Vec<Piece> = JS_PIECES
            .iter()
            .map(|(c, t)| Piece {
                c: [Point::new(c[0][0], c[0][1]), Point::new(c[1][0], c[1][1]), Point::new(c[2][0], c[2][1]), Point::new(c[3][0], c[3][1])],
                t: *t,
                pt: None,
            })
            .collect();
        let spans = spans_from_pieces(&p, &corner, true, &js, SNAP_R).expect("spans");
        let mut worst_span = 0.0_f64;
        let mut at = (0, 0);
        for (i, (s, w)) in spans.iter().zip(JS_SPANS.iter()).enumerate() {
            for k in 0..4 {
                let d = (s.c[k].x - w[k][0]).abs().max((s.c[k].y - w[k][1]).abs());
                if d > worst_span {
                    worst_span = d;
                    at = (i, k);
                }
            }
        }
        let report = format!(
            "stage 1 (solver pieces vs the reference's): worst piece {worst_piece:.7}, worst t {worst_t:.7}\nstage 2 (the rest, fed the reference's pieces): worst span point {worst_span:.7} at span {} point {}",
            at.0, at.1
        );
        eprintln!("{report}");
        assert!(worst_piece < 1e-4 && worst_t < 1e-4 && worst_span < 2e-5, "{report}");
    }

    #[test]
    fn corners_cut_the_curve_and_two_corners_are_straight() {
        let mut pts = vec![cp(0.0, 0.0), cp(80.0, 40.0), cp(200.0, 10.0), cp(260.0, 90.0), cp(300.0, 20.0)];
        pts[1].corner = true;
        pts[2].corner = true;
        let spans = hybrid_spans(&pts, false).expect("a curve");
        let s = &spans[1];
        let (a, b) = (s.c[0], s.c[3]);
        let len = (b.x - a.x).hypot(b.y - a.y);
        for q in [s.c[1], s.c[2]] {
            assert!(((q.x - a.x) * (b.y - a.y) - (q.y - a.y) * (b.x - a.x)).abs() / len < 1e-6);
        }
    }
}
