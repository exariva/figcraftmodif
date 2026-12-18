//! Yuksel Hybrid mode (kind `q`), C2. Ported from the Super Curvature Editor reference
//! (`circleBlendChain` with local mode `yh`, `mCirc3`, `mEllLocal`, `mLocal`) after Yuksel's
//! "Hybrid circle-ellipse" interpolating curves: through every three neighbouring points runs a
//! circle (an ellipse where the arc would turn more than 90 degrees); along each span the two
//! local curves that cover it are blended with a sin squared weight.
//!
//! The result is not made of cubics, so each span is fitted with cubic Béziers
//! (`fit::cubics_through`).

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use figcraft_geom::Point;

use super::fit::cubics_through;
use super::hybrid::{chain_list, split_chains};
use super::modes::Span;
use super::spline::CurvePoint;

struct Circ {
    cx: f64,
    cy: f64,
    r: f64,
    t0: f64,
    t1: f64,
    t2: f64,
}

/// The circle through three points with the angles at which it passes them, or `None` when they
/// are nearly in a line.
fn circ3(a: Point, b: Point, c: Point) -> Option<Circ> {
    let cr = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
    let sc = (b.x - a.x).hypot(b.y - a.y) * (c.x - b.x).hypot(c.y - b.y);
    if !(cr.abs() > 1e-4 * sc) {
        return None;
    }
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    let (a2, b2, c2) = (a.x * a.x + a.y * a.y, b.x * b.x + b.y * b.y, c.x * c.x + c.y * c.y);
    let cx = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let cy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let r = (a.x - cx).hypot(a.y - cy);
    let dir = if cr > 0.0 { 1.0 } else { -1.0 };
    let md = |v: f64| ((v % TAU) + TAU) % TAU;
    let t0 = (a.y - cy).atan2(a.x - cx);
    let t1 = t0 + dir * md(dir * ((b.y - cy).atan2(b.x - cx) - t0));
    let t2 = t1 + dir * md(dir * ((c.y - cy).atan2(c.x - cx) - t1));
    Some(Circ { cx, cy, r, t0, t1, t2 })
}

#[derive(Clone)]
struct EllAt {
    qx: f64,
    qy: f64,
    ux: f64,
    uy: f64,
    vx: f64,
    vy: f64,
    x: f64,
    y: f64,
    g: f64,
}

/// The two halves of the local curve through three points: `before(t)` goes A to B, `after(t)`
/// goes B to C, `t` in 0..1.
enum Local {
    Line(Point, Point, Point),
    Arc(Circ),
    Ell { e: EllAt, bphi: f64, far_is_a: bool },
}

impl Local {
    fn before(&self, t: f64) -> Point {
        match self {
            Local::Line(a, b, _) => Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t),
            Local::Arc(c) => arc_at(c, c.t0 + (c.t1 - c.t0) * t),
            Local::Ell { e, bphi, far_is_a } => {
                if *far_is_a {
                    ell_pt(e, FRAC_PI_2 * t)
                } else {
                    ell_pt(e, bphi + (FRAC_PI_2 - bphi) * t)
                }
            }
        }
    }

    fn after(&self, t: f64) -> Point {
        match self {
            Local::Line(_, b, c) => Point::new(b.x + (c.x - b.x) * t, b.y + (c.y - b.y) * t),
            Local::Arc(c) => arc_at(c, c.t1 + (c.t2 - c.t1) * t),
            Local::Ell { e, bphi, far_is_a } => {
                if *far_is_a {
                    ell_pt(e, FRAC_PI_2 + (bphi - FRAC_PI_2) * t)
                } else {
                    ell_pt(e, FRAC_PI_2 - FRAC_PI_2 * t)
                }
            }
        }
    }
}

fn arc_at(c: &Circ, th: f64) -> Point {
    Point::new(c.cx + c.r * th.cos(), c.cy + c.r * th.sin())
}

fn ell_pt(e: &EllAt, ph: f64) -> Point {
    Point::new(e.qx + ph.cos() * e.ux + ph.sin() * e.vx, e.qy + ph.cos() * e.uy + ph.sin() * e.vy)
}

/// Yuksel section 4.3: an ellipse with B on one axis end, the farther neighbour on the other axis
/// end, and the third point on the far side of the first axis. Its centre lies on the circle with
/// diameter (far, B); a bisection finds the centre that makes the third point land on the ellipse.
fn ell_local(a: Point, b: Point, c: Point) -> Option<Local> {
    let (da, dc) = ((a.x - b.x).hypot(a.y - b.y), (c.x - b.x).hypot(c.y - b.y));
    let far_is_a = da >= dc;
    let (f, n) = if far_is_a { (a, c) } else { (c, a) };
    let (mx, my) = ((f.x + b.x) / 2.0, (f.y + b.y) / 2.0);
    let r = (f.x - b.x).hypot(f.y - b.y) / 2.0;
    let at = |ps: f64| -> Option<EllAt> {
        let (qx, qy) = (mx + r * ps.cos(), my + r * ps.sin());
        let (ux, uy, vx, vy) = (f.x - qx, f.y - qy, b.x - qx, b.y - qy);
        let (u2, v2) = (ux * ux + uy * uy, vx * vx + vy * vy);
        if u2 < 1e-12 || v2 < 1e-12 {
            return None;
        }
        let x = ((n.x - qx) * ux + (n.y - qy) * uy) / u2;
        let y = ((n.x - qx) * vx + (n.y - qy) * vy) / v2;
        Some(EllAt { qx, qy, ux, uy, vx, vy, x, y, g: x * x + y * y - 1.0 })
    };
    let (mut best, mut bphi): (Option<EllAt>, f64) = (None, 1e9);
    let (mut prev, mut pp): (Option<EllAt>, f64) = (None, 0.0);
    let steps = 720;
    for k in 0..=steps {
        let ps = k as f64 / steps as f64 * TAU;
        let cur = at(ps);
        if let (Some(p), Some(cu)) = (&prev, &cur) {
            if p.g * cu.g <= 0.0 {
                let (mut lo, mut hi, mut gl) = (pp, ps, p.g);
                for _ in 0..60 {
                    let m = (lo + hi) / 2.0;
                    let Some(e) = at(m) else { break };
                    if gl * e.g <= 0.0 {
                        hi = m;
                    } else {
                        lo = m;
                        gl = e.g;
                    }
                }
                if let Some(e) = at((lo + hi) / 2.0) {
                    if e.x < 0.0 && e.y > 0.0 {
                        let ph = e.y.atan2(e.x);
                        if ph < bphi {
                            bphi = ph;
                            best = Some(e);
                        }
                    }
                }
            }
        }
        prev = cur;
        pp = ps;
    }
    Some(Local::Ell { e: best?, bphi, far_is_a })
}

/// The local curve through three points in the Hybrid circle-ellipse mode.
fn local(a: Point, b: Point, c: Point) -> Local {
    let circ = circ3(a, b, c);
    if let Some(ci) = &circ {
        if (ci.t1 - ci.t0).abs() > PI / 2.0 + 1e-9 || (ci.t2 - ci.t1).abs() > PI / 2.0 + 1e-9 {
            if let Some(e) = ell_local(a, b, c) {
                return e;
            }
        }
    }
    match circ {
        None => Local::Line(a, b, c),
        Some(ci) => Local::Arc(ci),
    }
}

/// One chain `k` (the points it runs through, `g` their indices) as cubic spans.
fn blend_chain(k: &[Point], cyc: bool, g: &[usize], out: &mut Vec<Span>) {
    let m = k.len();
    if m < 2 {
        return;
    }
    if m == 2 && !cyc {
        let (a, b) = (k[0], k[1]);
        let third = |t: f64| Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        out.push(Span { from: g[0], c: [a, third(1.0 / 3.0), third(2.0 / 3.0), b] });
        return;
    }
    let ns = if cyc { m } else { m - 1 };
    let get = |j: isize| k[j.rem_euclid(m as isize) as usize];
    for s in 0..ns {
        let (has0, has3) = (cyc || s > 0, cyc || s < ns - 1);
        let (q1, q2) = (k[s], get(s as isize + 1));
        let a_loc = has0.then(|| local(get(s as isize - 1), q1, q2));
        let b_loc = has3.then(|| local(q1, q2, get(s as isize + 2)));
        let fa = |t: f64| match (&a_loc, &b_loc) {
            (Some(a), _) => a.after(t),
            (None, Some(b)) => b.before(t),
            _ => q1,
        };
        let fb = |t: f64| match (&b_loc, &a_loc) {
            (Some(b), _) => b.before(t),
            (None, Some(a)) => a.after(t),
            _ => q2,
        };
        let pos = |t: f64| {
            let w = (PI * t / 2.0).sin().powi(2);
            let (a, b) = (fa(t), fb(t));
            Point::new((1.0 - w) * a.x + w * b.x, (1.0 - w) * a.y + w * b.y)
        };
        for c in cubics_through(&pos) {
            out.push(Span { from: g[s], c });
        }
    }
}

/// The Yuksel Hybrid curve through `points` as cubic spans.
pub fn yuksel_spans(points: &[CurvePoint], closed: bool) -> Option<Vec<Span>> {
    let n = points.len();
    if n < 2 {
        return Some(vec![]);
    }
    let closed = closed && n >= 3;
    let corner: Vec<bool> = points.iter().map(|c| c.corner).collect();
    let mut spans = Vec::new();
    for ch in split_chains(&corner, closed) {
        let g = chain_list(&ch);
        if g.len() < 2 {
            continue;
        }
        let k: Vec<Point> = g.iter().map(|&i| points[i].p).collect();
        blend_chain(&k, ch.cyc, &g, &mut spans);
    }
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
    fn points_on_a_circle_give_a_circle() {
        let n = 8;
        let pts: Vec<CurvePoint> = (0..n)
            .map(|i| {
                let t = TAU * i as f64 / n as f64;
                cp(300.0 + 100.0 * t.cos(), 300.0 + 100.0 * t.sin())
            })
            .collect();
        let spans = yuksel_spans(&pts, true).expect("a curve");
        for s in &spans {
            for k in 0..=20 {
                let (t, u) = (k as f64 / 20.0, 1.0 - k as f64 / 20.0);
                let x = u * u * u * s.c[0].x + 3.0 * u * u * t * s.c[1].x + 3.0 * u * t * t * s.c[2].x + t * t * t * s.c[3].x;
                let y = u * u * u * s.c[0].y + 3.0 * u * u * t * s.c[1].y + 3.0 * u * t * t * s.c[2].y + t * t * t * s.c[3].y;
                assert!(((x - 300.0).hypot(y - 300.0) - 100.0).abs() < 0.5);
            }
        }
    }

    #[test]
    fn spans_start_and_end_on_the_points() {
        let pts = [cp(0.0, 0.0), cp(40.0, 60.0), cp(160.0, 70.0), cp(180.0, -20.0), cp(300.0, 10.0)];
        let spans = yuksel_spans(&pts, false).expect("a curve");
        assert!(spans.len() >= 4);
        assert!((spans[0].c[0].x).abs() < 1e-6);
        let last = spans[spans.len() - 1].c[3];
        assert!((last.x - 300.0).abs() < 1e-6 && (last.y - 10.0).abs() < 1e-6);
    }

    #[test]
    fn two_corners_are_a_line() {
        let mut pts = vec![cp(0.0, 0.0), cp(80.0, 40.0), cp(200.0, 10.0), cp(300.0, 20.0)];
        pts[1].corner = true;
        pts[2].corner = true;
        let spans = yuksel_spans(&pts, false).expect("a curve");
        let s = spans.iter().find(|s| s.from == 1).expect("the middle span");
        let (a, b) = (s.c[0], s.c[3]);
        let len = (b.x - a.x).hypot(b.y - a.y);
        for q in [s.c[1], s.c[2]] {
            assert!(((q.x - a.x) * (b.y - a.y) - (q.y - a.y) * (b.x - a.x)).abs() / len < 1e-6);
        }
    }
}
