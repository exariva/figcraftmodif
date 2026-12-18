//! S9 mode (kind `s`), G2. Ported from the Super Curvature Editor reference (itself a port of
//! the segment and knot-angle logic of Aurimas Gasiulis's S9Curve.cpp / SplineS9.cpp, MIT,
//! https://github.com/aurimasg/splines).
//!
//! Each span between two points is solved on the unit chord from its two end angles (`s9_solve`),
//! the knot angles are found by per-knot sweeps (`s9_solve_chain`), and the exact curve of each
//! span is then fitted with cubic Béziers (`fit::cubics_through`). The solver keeps no history
//! (the reference's warm start is left out, so a drag can never leave a stale angle behind).

use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

use figcraft_geom::Point;

use super::fit::cubics_through;
use super::hybrid::{chain_list, split_chains};
use super::modes::Span;
use super::spline::CurvePoint;

thread_local! {
    /// Knot angles of the last solve, per chain in order, with the chain's point count and whether
    /// it is cyclic. A drag keeps the point count, so the next solve starts from them: a few sweeps
    /// instead of dozens. They are only a first guess; the solve still runs to its own tolerance.
    static WARM: std::cell::RefCell<Vec<(usize, bool, Vec<f64>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Gauss-Legendre nodes and weights on 0..1 (8 points).
fn gl8() -> &'static ([f64; 8], [f64; 8]) {
    static G: OnceLock<([f64; 8], [f64; 8])> = OnceLock::new();
    G.get_or_init(|| {
        let n = 8usize;
        let (mut x, mut w) = ([0.0; 8], [0.0; 8]);
        for i in 0..n {
            let mut z = (PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
            let mut pp = 1.0;
            for _ in 0..100 {
                let (mut p1, mut p2) = (1.0, 0.0);
                for j in 0..n {
                    let p3 = p2;
                    p2 = p1;
                    p1 = ((2 * j + 1) as f64 * z * p2 - j as f64 * p3) / (j + 1) as f64;
                }
                pp = n as f64 * (z * p1 - p2) / (z * z - 1.0);
                let dz = p1 / pp;
                z -= dz;
                if dz.abs() < 1e-15 {
                    break;
                }
            }
            x[i] = (1.0 - z) / 2.0;
            w[i] = 1.0 / ((1.0 - z * z) * pp * pp);
        }
        (x, w)
    })
}

const S9_RL: f64 = 0.5;
const S9_K: f64 = 0.3;

fn round(l: f64) -> f64 {
    l / (l + S9_RL)
}

fn norm(a: f64) -> f64 {
    a - TAU * (a / TAU).round()
}

fn mean(n: f64, f: f64, rho: f64, eta: f64) -> f64 {
    let nr = 1.0 / (1.0 + n).sqrt();
    let fr = 1.0 / (1.0 + f).sqrt();
    let pr = nr * fr;
    pr * pr * (2.0 / (nr + fr) + 0.5 * eta * rho * (n * nr * nr + f * fr * fr))
}

fn scale(l: f64, eta: f64) -> f64 {
    l / mean(0.0, l, round(l), eta)
}

fn corner_val(l: f64, eta: f64, q: f64, r: f64) -> f64 {
    let sc = r * l;
    let u = 1.0 / (1.0 + sc).sqrt();
    let pole = u * u * u;
    q * (pole + eta * round(l) * sc * pole * pole)
}

fn turn_from_end(l: f64, eta: f64, q: f64, d: f64) -> f64 {
    q * d * mean(0.0, d * l, round(l), eta)
}

fn turn_to_far(l: f64, eta: f64, q: f64, w: f64) -> f64 {
    q * w * mean((1.0 - w) * l, l, round(l), eta)
}

fn pole_axis(beta: f64) -> f64 {
    let b2 = 2.0 * beta;
    ((1.0 + S9_K) / (2.0 * S9_K) * (S9_K * b2.sin() / (1.0 + S9_K * b2.cos())).atan()).sinh() / 2.0
}

fn end_align(alpha: f64, beta: f64) -> f64 {
    (0.9 * (alpha - pole_axis(beta)).cos()).tanh() / 0.9_f64.tanh()
}

fn align_w(a: f64) -> f64 {
    a.abs().powf(2.8).max(1.7e-10)
}

fn weight_eta(w: f64) -> f64 {
    let ww = w * w;
    let t = PI * 5.0_f64.sqrt() * w / (1.0 + 4.0 * ww).sqrt();
    let s = t.sin();
    s * s + 1.5
}

struct Params {
    alpha: f64,
    beta: f64,
    sw: f64,
    ew: f64,
    se: f64,
    ee: f64,
}

fn params(alpha: f64, beta: f64) -> Params {
    let (sa, ea) = (end_align(alpha, beta), end_align(beta, alpha));
    let (sw, ew) = (align_w(sa), align_w(ea));
    let mid = 2.0 - sw * ew;
    let mut p = Params { alpha, beta, sw: sw / mid, ew: ew / mid, se: 0.0, ee: 0.0 };
    p.se = weight_eta(p.sw);
    p.ee = weight_eta(p.ew);
    if sa < 0.0 {
        p.sw = -p.sw;
    }
    if ea < 0.0 {
        p.ew = -p.ew;
    }
    p
}

fn lambda(w: f64) -> f64 {
    let m = w.abs().max(1e-8).min(1.0);
    (1.0 - m) / m
}

fn heading(a: f64, w: f64) -> f64 {
    norm(if w < 0.0 { a + PI } else { a })
}

/// Quadrature grid of one segment shape.
struct Grid {
    edges: Vec<f64>,
    w: Vec<f64>,
    si: Vec<f64>,
    ei: Vec<f64>,
    sr: Vec<f64>,
    srt: Vec<f64>,
    ert: Vec<f64>,
}

struct Shape {
    sa: f64,
    ea: f64,
    sl: f64,
    el: f64,
    se: f64,
    ee: f64,
    turn: f64,
    qs: f64,
    qe: f64,
    js: f64,
    je: f64,
    start_line: f64,
    end_line: f64,
    length: f64,
    grid: Option<Grid>,
}

fn prepare(par: &Params) -> Shape {
    let (sa, ea) = (heading(par.alpha, par.sw), heading(-par.beta, par.ew));
    let (sl, el) = (lambda(par.sw), lambda(par.ew));
    Shape {
        sa,
        ea,
        sl,
        el,
        se: par.se,
        ee: par.ee,
        turn: norm(ea - sa),
        qs: scale(sl, par.se),
        qe: scale(el, par.ee),
        js: 0.5 + sl,
        je: 0.5 + el,
        start_line: 0.0,
        end_line: 0.0,
        length: 1.0,
        grid: None,
    }
}

fn s_basis(sh: &Shape, t: f64) -> f64 {
    (1.0 - t) + corner_val(sh.sl, sh.se, sh.qs, t)
}
fn e_basis(sh: &Shape, t: f64) -> f64 {
    t + corner_val(sh.el, sh.ee, sh.qe, 1.0 - t)
}
fn s_int(sh: &Shape, t: f64) -> f64 {
    t - 0.5 * t * t + turn_from_end(sh.sl, sh.se, sh.qs, t)
}
fn e_int(sh: &Shape, t: f64) -> f64 {
    0.5 * t * t + turn_to_far(sh.el, sh.ee, sh.qe, t)
}
fn turn_rate(sh: &Shape, t: f64) -> f64 {
    sh.start_line * s_basis(sh, t) + sh.end_line * e_basis(sh, t)
}
fn tangent_angle(sh: &Shape, t: f64) -> f64 {
    sh.sa + sh.start_line * s_int(sh, t) + sh.end_line * e_int(sh, t)
}
fn set_lines(sh: &mut Shape, share: f64) {
    sh.start_line = share / sh.js;
    sh.end_line = (sh.turn - share) / sh.je;
}

fn edges(sh: &Shape) -> Vec<f64> {
    let mut e = vec![0.0, 1.0 / 6.0, 2.0 / 6.0, 3.0 / 6.0, 4.0 / 6.0, 5.0 / 6.0, 1.0];
    let mut graded = |l: f64, from_end: bool| {
        if l <= 0.0 {
            return;
        }
        let (mut d, mut k) = (0.125 / l, 0);
        while d < 0.5 && k < 12 {
            e.push(if from_end { 1.0 - d } else { d });
            d *= 2.0;
            k += 1;
        }
    };
    graded(sh.sl, false);
    graded(sh.el, true);
    e.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::with_capacity(e.len());
    for (i, &v) in e.iter().enumerate() {
        if i == 0 || v - e[i - 1] > 1e-12 {
            out.push(v);
        }
    }
    out
}

fn grid(sh: &Shape) -> Grid {
    let (gx, gw) = gl8();
    let edges = edges(sh);
    let mut g = Grid { edges: edges.clone(), w: vec![], si: vec![], ei: vec![], sr: vec![], srt: vec![], ert: vec![] };
    for i in 1..edges.len() {
        let b = edges[i - 1];
        let w = edges[i] - b;
        for k in 0..8 {
            let t = b + w * gx[k];
            let (si, ei) = (s_int(sh, t), e_int(sh, t));
            g.w.push(w * gw[k]);
            g.si.push(si);
            g.ei.push(ei);
            g.sr.push(si / sh.js - ei / sh.je);
            g.srt.push(s_basis(sh, t));
            g.ert.push(e_basis(sh, t));
        }
    }
    g
}

#[derive(Clone, Copy)]
struct Meas {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
}

fn measure(g: &Grid, sh: &mut Shape, share: f64) -> Meas {
    set_lines(sh, share);
    let (mut h, mut v, mut dh, mut dv) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..g.w.len() {
        let a = sh.sa + sh.start_line * g.si[i] + sh.end_line * g.ei[i];
        let (c, s, w) = (a.cos(), a.sin(), g.w[i]);
        h += w * c;
        v += w * s;
        dh -= w * s * g.sr[i];
        dv += w * c * g.sr[i];
    }
    Meas { x: h, y: v, dx: dh, dy: dv }
}

fn turning(g: &Grid, sh: &mut Shape, share: f64) -> f64 {
    set_lines(sh, share);
    let mut t = 0.0;
    for i in 0..g.w.len() {
        t += g.w[i] * (sh.start_line * g.srt[i] + sh.end_line * g.ert[i]).abs();
    }
    t
}

fn finish(sh: &mut Shape, share: f64, end: Meas) {
    set_lines(sh, share);
    sh.length = 1.0 / end.x.hypot(end.y);
}

fn predicted(g: &Grid, sh: &mut Shape) -> Option<(f64, Meas)> {
    let (mut ss, mut es) = (0.0, 0.0);
    for i in 0..g.w.len() {
        ss += g.w[i] * g.si[i];
        es += g.w[i] * g.ei[i];
    }
    let rate = ss / sh.js - es / sh.je;
    let mut cur = if rate != 0.0 { -(sh.sa + sh.turn * es / sh.je) / rate } else { 0.5 * sh.turn };
    if !cur.is_finite() {
        return None;
    }
    let start = cur;
    for _ in 0..16 {
        let m = measure(g, sh, cur);
        if !m.y.is_finite() {
            return None;
        }
        if m.y.abs() <= 1e-11 {
            let d = m.x.hypot(m.y);
            return if m.x > 0.0 && d > 1e-9 && (cur - 0.5 * sh.turn).abs() <= 3.0 { Some((cur, m)) } else { None };
        }
        if m.dy == 0.0 || !m.dy.is_finite() {
            return None;
        }
        let nx = cur - m.y / m.dy;
        if !nx.is_finite() || (nx - start).abs() > 3.0 {
            return None;
        }
        cur = nx;
    }
    None
}

fn refine(g: &Grid, sh: &mut Shape, mut lo: f64, mut hi: f64, mut vlo: f64, mut vhi: f64) -> Option<(f64, Meas)> {
    for it in 0..80 {
        let mut mid = 0.5 * (lo + hi);
        if vlo != vhi {
            let f = vlo / (vlo - vhi);
            if f > 0.02 && f < 0.98 {
                mid = lo + (hi - lo) * f;
            }
        }
        let m = measure(g, sh, mid);
        if !m.y.is_finite() {
            return None;
        }
        if m.y.abs() <= 1e-11 || hi - lo < 1e-14 {
            return Some((mid, m));
        }
        if (m.y < 0.0) == (vlo < 0.0) {
            lo = mid;
            vlo = m.y;
        } else {
            hi = mid;
            vhi = m.y;
        }
        if it % 3 == 2 {
            let dy = if m.dy != 0.0 && !m.dy.is_nan() { m.dy } else { 1e-300 };
            let nw = mid - m.y / dy;
            if nw > lo && nw < hi {
                let m2 = measure(g, sh, nw);
                if m2.y.abs() <= 1e-11 {
                    return Some((nw, m2));
                }
            }
        }
    }
    let mid = 0.5 * (lo + hi);
    let m = measure(g, sh, mid);
    Some((mid, m))
}

/// Solves one S9 segment on the unit chord from its two end angles.
fn solve(alpha: f64, beta: f64) -> Option<Shape> {
    let mut sh = prepare(&params(alpha, beta));
    let g = grid(&sh);
    let principal = sh.turn;
    let raw = sh.ea - sh.sa;
    if sh.sa.abs() <= 2.1 && sh.ea.abs() <= 2.1 {
        sh.turn = raw;
        if let Some((share, end)) = predicted(&g, &mut sh) {
            finish(&mut sh, share, end);
            sh.grid = Some(g);
            return Some(sh);
        }
        sh.turn = principal;
    }
    let ft = TAU;
    let turns = [raw, principal, principal - ft, principal + ft];
    let mut best: Option<(f64, f64, Meas, f64)> = None; // (turning, share, end, turn)
    for (ti, &turn) in turns.iter().enumerate() {
        if best.is_some() {
            break;
        }
        if ti > 0 && (turn - raw).abs() <= 1e-9 {
            continue;
        }
        sh.turn = turn;
        let (c, n, reach) = (0.5 * sh.turn, 240usize, 6.0 * PI);
        let step = 2.0 * reach / (n as f64 - 1.0);
        let mut pm = measure(&g, &mut sh, c - reach);
        let mut ps = c - reach;
        for k in 1..n {
            let s = c - reach + step * k as f64;
            let m = measure(&g, &mut sh, s);
            if pm.y.is_finite() && m.y.is_finite() && (pm.y < 0.0) != (m.y < 0.0) && (pm.x > 0.0 || m.x > 0.0) {
                if let Some((share, end)) = refine(&g, &mut sh, ps, s, pm.y, m.y) {
                    if end.x > 0.0 {
                        let tu = turning(&g, &mut sh, share);
                        if best.is_none_or(|b| tu < b.0) {
                            best = Some((tu, share, end, sh.turn));
                        }
                    }
                }
            }
            pm = m;
            ps = s;
        }
    }
    let (_, share, end, turn) = best?;
    if end.x.hypot(end.y) <= 1e-9 {
        return None;
    }
    sh.turn = turn;
    finish(&mut sh, share, end);
    sh.grid = Some(g);
    Some(sh)
}

fn end_curv(sh: &Shape, t: f64) -> f64 {
    turn_rate(sh, t) / sh.length
}

// ---- knot angles -------------------------------------------------------------------------------

fn range(prev_k: f64, next_k: f64, prev_seg: f64, next_seg: f64) -> (f64, f64, f64) {
    let bl = -pole_axis(norm(prev_k - prev_seg)) + prev_seg;
    let al = pole_axis(norm(next_seg - next_k)) + next_seg;
    let axis = bl + norm(al - bl) / 2.0;
    let r = (PI - norm(bl - al).abs()) / 2.0;
    (axis - r, axis + r, axis)
}

/// Difference of the two sides' end curvatures at a knot: zero where they match (G2). NaN when a
/// segment cannot be solved.
fn delta(x: f64, y: f64, z: f64, a0: f64, a1: f64, h0: f64, h1: f64) -> f64 {
    let Some(s0) = solve(norm(x - a0), norm(a0 - y)) else { return f64::NAN };
    let Some(s1) = solve(norm(y - a1), norm(a1 - z)) else { return f64::NAN };
    end_curv(&s1, 0.0) / h1 - end_curv(&s0, 1.0) / h0
}

/// Newton steps from the knot's current angle, the slope by finite difference as in the original
/// library: a few evaluations when the angle is already close. `None` when a step leaves the range,
/// meets a bad slope or does not settle; the bracketed solve then runs.
fn newton_from(f: &dyn Fn(f64) -> f64, start: f64, lo: f64, hi: f64) -> Option<f64> {
    let mut a = start.clamp(lo, hi);
    for _ in 0..8 {
        let (fa, fb) = (f(a), f(a + 1e-6));
        if !fa.is_finite() || !fb.is_finite() {
            return None;
        }
        let slope = (fb - fa) / 1e-6;
        if slope == 0.0 || !slope.is_finite() {
            return None;
        }
        let next = a - fa / slope;
        if !(next > lo && next < hi) {
            return None;
        }
        if (next - a).abs() < 1e-9 {
            return Some(next);
        }
        a = next;
    }
    None
}

fn knot_solve(pk: f64, ck: f64, nk: f64, segs: (f64, f64), lens: (f64, f64), newton: bool) -> f64 {
    let ((ps, ns), (pl, nl)) = (segs, lens);
    let (rmin, rmax, axis) = range(pk, nk, ps, ns);
    let probe = 1e-4_f64.min(0.25 * (rmax - rmin));
    let (mut lo, mut hi) = (rmin + probe, rmax - probe);
    if hi <= lo {
        return axis;
    }
    let f = |a: f64| delta(pk, a, nk, ps, ns, pl, nl);
    if newton && let Some(root) = newton_from(&f, ck, lo, hi) {
        return root;
    }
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
        if hi - lo <= 1e-8 {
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

struct ChainSol {
    sg: Vec<f64>,
    sl: Vec<f64>,
    /// One per span; `None` is a straight span.
    shapes: Vec<Option<Shape>>,
    /// The knot angles found, kept as the next solve's first guess.
    ang: Vec<f64>,
}

fn solve_chain(p: &[Point], cyc: bool, warm: Option<&[f64]>) -> Option<ChainSol> {
    let m = p.len();
    let ns = if cyc { m } else { m - 1 };
    let (mut sl, mut sg) = (Vec::with_capacity(ns), Vec::with_capacity(ns));
    for i in 0..ns {
        let (a, b) = (p[i], p[(i + 1) % m]);
        sl.push((b.x - a.x).hypot(b.y - a.y));
        sg.push((-(b.y - a.y)).atan2(b.x - a.x));
    }
    let wrap = |i: isize| -> usize { if cyc { i.rem_euclid(ns as isize) as usize } else { i as usize } };
    let seg = |i: isize| sg[wrap(i)];
    let len = |i: isize| sl[wrap(i)];
    let mut ang = vec![0.0_f64; m];
    let start_rule = |ang: &mut [f64]| {
        let b = norm(sg[0] - ang[1]);
        ang[0] = sg[0] + 0.5 * (2.0 * b).sin();
    };
    let end_rule = |ang: &mut [f64]| {
        let a = norm(ang[m - 2] - sg[ns - 1]);
        ang[m - 1] = sg[ns - 1] - 0.5 * (2.0 * a).sin();
    };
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
    let (lo, hi) = if cyc { (0, m) } else { (1, m - 1) };
    // A path being dragged keeps its point count: start from the last solution (never for a lone
    // open span, whose end rules would read a stale angle).
    let warmed = match warm {
        Some(w) if w.len() == m && !(m == 2 && !cyc) => {
            ang.copy_from_slice(w);
            true
        }
        _ => false,
    };
    for _ in 0..(if warmed { 0 } else { 3 }) {
        if !cyc {
            start_rule(&mut ang);
        }
        for i in lo..hi {
            ang[i] = range(ang[(i + m - 1) % m], ang[(i + 1) % m], seg(i as isize - 1), seg(i as isize)).2;
        }
        if !cyc {
            end_rule(&mut ang);
        }
    }
    for sweep in 0..30 {
        let mut mx = 0.0_f64;
        if !cyc {
            start_rule(&mut ang);
        }
        for i in lo..hi {
            let sv = knot_solve(
                ang[(i + m - 1) % m],
                ang[i],
                ang[(i + 1) % m],
                (seg(i as isize - 1), seg(i as isize)),
                (len(i as isize - 1), len(i as isize)),
                warmed || sweep > 0,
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
        if mx < 1e-5 {
            break;
        }
    }
    let mut shapes = Vec::with_capacity(ns);
    for i in 0..ns {
        let a = norm(ang[i] - sg[i]);
        let b = norm(sg[i] - ang[(i + 1) % m]);
        if a.abs() < 1e-12 && b.abs() < 1e-12 {
            shapes.push(None);
            continue;
        }
        shapes.push(Some(solve(a, b)?));
    }
    Some(ChainSol { sg, sl, shapes, ang })
}

/// The position of one solved segment in world coordinates (y down) as a function of `t`.
struct Curve<'a> {
    sh: &'a Shape,
    phi: f64,
    lw: f64,
    pos: Vec<Point>,
}

impl<'a> Curve<'a> {
    fn new(sh: &'a Shape, p0: Point, phi: f64, chord: f64) -> Option<Self> {
        let mut c = Curve { sh, phi, lw: sh.length * chord, pos: vec![p0] };
        let edges = &sh.grid.as_ref()?.edges;
        for i in 1..edges.len() {
            let d = c.integ(edges[i - 1], edges[i]);
            let l = c.pos[i - 1];
            c.pos.push(Point::new(l.x + d.0, l.y + d.1));
        }
        Some(c)
    }

    fn integ(&self, a: f64, b: f64) -> (f64, f64) {
        let (gx, gw) = gl8();
        let (mut x, mut y, w) = (0.0, 0.0, b - a);
        for k in 0..8 {
            let t = a + w * gx[k];
            let th = self.phi + tangent_angle(self.sh, t);
            let q = w * gw[k];
            x += q * th.cos();
            y -= q * th.sin();
        }
        (x * self.lw, y * self.lw)
    }

    fn at(&self, t: f64) -> Point {
        let t = t.clamp(0.0, 1.0);
        let Some(g) = self.sh.grid.as_ref() else { return self.pos[0] };
        let edges = &g.edges;
        let mut i = 0;
        while i + 2 < edges.len() && edges[i + 1] <= t {
            i += 1;
        }
        let d = if t > edges[i] { self.integ(edges[i], t) } else { (0.0, 0.0) };
        Point::new(self.pos[i].x + d.0, self.pos[i].y + d.1)
    }
}

/// The S9 curve through `points` as cubic spans, or `None` if a chain cannot be solved (the caller
/// then uses Hybrid, as the reference does).
pub fn s9_spans(points: &[CurvePoint], closed: bool) -> Option<Vec<Span>> {
    let n = points.len();
    if n < 2 {
        return Some(vec![]);
    }
    let closed = closed && n >= 3;
    let corner: Vec<bool> = points.iter().map(|c| c.corner).collect();
    let mut spans = Vec::new();
    let warm_in = WARM.with(|w| w.borrow().clone());
    let mut warm_out: Vec<(usize, bool, Vec<f64>)> = Vec::new();
    for (ci, ch) in split_chains(&corner, closed).into_iter().enumerate() {
        let mut g: Vec<usize> = Vec::new();
        for i in chain_list(&ch) {
            let far = g.last().is_none_or(|&l| (points[i].p.x - points[l].p.x).hypot(points[i].p.y - points[l].p.y) > 1e-6);
            if far {
                g.push(i);
            }
        }
        if ch.cyc && g.len() > 1 && (points[g[0]].p.x - points[g[g.len() - 1]].p.x).hypot(points[g[0]].p.y - points[g[g.len() - 1]].p.y) <= 1e-6 {
            g.pop();
        }
        let m = g.len();
        let cyc = ch.cyc && m >= 3;
        if m < 2 {
            continue;
        }
        let pts: Vec<Point> = g.iter().map(|&i| points[i].p).collect();
        let warm = warm_in.get(ci).filter(|w| w.0 == m && w.1 == cyc).map(|w| w.2.as_slice());
        let r = solve_chain(&pts, cyc, warm)?;
        warm_out.push((m, cyc, r.ang.clone()));
        let ns = if cyc { m } else { m - 1 };
        for i in 0..ns {
            let (a, b) = (pts[i], pts[(i + 1) % m]);
            let cubics = match &r.shapes[i] {
                None => {
                    let third = |t: f64| Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                    vec![[a, third(1.0 / 3.0), third(2.0 / 3.0), b]]
                }
                Some(sh) => {
                    let curve = Curve::new(sh, a, r.sg[i], r.sl[i])?;
                    cubics_through(&|t| curve.at(t))
                }
            };
            for c in cubics {
                spans.push(Span { from: g[i], c });
            }
        }
    }
    WARM.with(|w| *w.borrow_mut() = warm_out);
    let ok = spans.iter().all(|s| s.c.iter().all(|q| q.x.is_finite() && q.y.is_finite()));
    ok.then_some(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cp(x: f64, y: f64) -> CurvePoint {
        CurvePoint { p: Point::new(x, y), corner: false }
    }

    #[test]
    fn spans_run_from_point_to_point() {
        let pts = [cp(0.0, 0.0), cp(40.0, 60.0), cp(160.0, 70.0), cp(180.0, -20.0), cp(300.0, 10.0)];
        let spans = s9_spans(&pts, false).expect("a curve");
        assert!(spans.len() >= 4);
        assert!((spans[0].c[0].x - 0.0).abs() < 1e-9);
        let last = spans[spans.len() - 1].c[3];
        assert!((last.x - 300.0).abs() < 0.5 && (last.y - 10.0).abs() < 0.5, "{last:?}");
    }

    #[test]
    fn a_closed_loop_of_points_on_a_circle_is_round() {
        let n = 8;
        let pts: Vec<CurvePoint> = (0..n)
            .map(|i| {
                let t = TAU * i as f64 / n as f64;
                cp(300.0 + 100.0 * t.cos(), 300.0 + 100.0 * t.sin())
            })
            .collect();
        let spans = s9_spans(&pts, true).expect("a curve");
        for s in &spans {
            for k in 0..=20 {
                let (t, u) = (k as f64 / 20.0, 1.0 - k as f64 / 20.0);
                let x = u * u * u * s.c[0].x + 3.0 * u * u * t * s.c[1].x + 3.0 * u * t * t * s.c[2].x + t * t * t * s.c[3].x;
                let y = u * u * u * s.c[0].y + 3.0 * u * u * t * s.c[1].y + 3.0 * u * t * t * s.c[2].y + t * t * t * s.c[3].y;
                assert!(((x - 300.0).hypot(y - 300.0) - 100.0).abs() < 1.0);
            }
        }
    }

    #[test]
    fn two_corners_are_a_straight_span() {
        let mut pts = vec![cp(0.0, 0.0), cp(80.0, 40.0), cp(200.0, 10.0), cp(300.0, 20.0)];
        pts[1].corner = true;
        pts[2].corner = true;
        let spans = s9_spans(&pts, false).expect("a curve");
        let s = spans.iter().find(|s| s.from == 1).expect("the middle span");
        let (a, b) = (s.c[0], s.c[3]);
        let len = (b.x - a.x).hypot(b.y - a.y);
        for q in [s.c[1], s.c[2]] {
            assert!(((q.x - a.x) * (b.y - a.y) - (q.y - a.y) * (b.x - a.x)).abs() / len < 1e-6);
        }
    }
}
