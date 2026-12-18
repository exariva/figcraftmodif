//! Turns a curve given as a function of `t` into ordinary cubic Béziers: S9 and Yuksel Hybrid
//! are not made of cubics, but FigCraft paths are. Ported from the Super Curvature Editor
//! reference (`simplifyCubics` / `fit`, guide section 6.2): one cubic per span between the user's
//! points, split in two (to a depth of 4) only where one cubic cannot match.
//!
//! End tangents come from the curve; the two handle lengths come from a 2 x 2 least squares
//! against 41 samples, then the samples are re-projected onto the fitted cubic and the fit is
//! repeated (up to 6 times, stopping when the worst error is under 0.002 of the length).

use figcraft_geom::Point;

fn unit(x: f64, y: f64) -> (f64, f64) {
    let l = x.hypot(y);
    let l = if l == 0.0 { 1.0 } else { l };
    (x / l, y / l)
}

/// The worst distance from a sample to the polyline `b`.
fn worst_dist(s: &[Point], b: &[Point]) -> f64 {
    let mut worst = 0.0_f64;
    for q in s {
        let mut best = 1e18_f64;
        for w in b.windows(2) {
            let (a, c) = (w[0], w[1]);
            let (vx, vy) = (c.x - a.x, c.y - a.y);
            let l2 = vx * vx + vy * vy;
            let u = if l2 != 0.0 { (((q.x - a.x) * vx + (q.y - a.y) * vy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            best = best.min((a.x + u * vx - q.x).hypot(a.y + u * vy - q.y));
        }
        worst = worst.max(best);
    }
    worst
}

fn fit(s: &[Point], t0: (f64, f64), t3: (f64, f64), depth: usize, out: &mut Vec<[Point; 4]>) {
    let n = s.len();
    let (p0, p3) = (s[0], s[n - 1]);
    let mut cum = vec![0.0_f64];
    for i in 1..n {
        cum.push(cum[i - 1] + (s[i].x - s[i - 1].x).hypot(s[i].y - s[i - 1].y));
    }
    let l = if cum[n - 1] != 0.0 { cum[n - 1] } else { 1.0 };
    let mut ts: Vec<f64> = cum.iter().map(|c| c / l).collect();
    let (mut a, mut b) = (l / 3.0, l / 3.0);
    let (mut h1, mut h2) = (p0, p3);
    let mut err = 1e18_f64;
    for _ in 0..6 {
        let (mut m11, mut m12, mut m22, mut r1, mut r2) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for i in 0..n {
            let (t, u) = (ts[i], 1.0 - ts[i]);
            let (b0, b1, b2, b3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            let ex = s[i].x - (b0 + b1) * p0.x - (b2 + b3) * p3.x;
            let ey = s[i].y - (b0 + b1) * p0.y - (b2 + b3) * p3.y;
            let (ax, ay, bx, by) = (b1 * t0.0, b1 * t0.1, -b2 * t3.0, -b2 * t3.1);
            m11 += ax * ax + ay * ay;
            m12 += ax * bx + ay * by;
            m22 += bx * bx + by * by;
            r1 += ax * ex + ay * ey;
            r2 += bx * ex + by * ey;
        }
        let det = m11 * m22 - m12 * m12;
        if det.abs() > 1e-9 * (m11 * m22 + 1e-12) {
            a = (r1 * m22 - r2 * m12) / det;
            b = (m11 * r2 - m12 * r1) / det;
        } else {
            a = l / 3.0;
            b = l / 3.0;
        }
        // Handle lengths outside (0.02 L, 2 L) fall back to L / 3 (the negated tests also catch NaN).
        if !(a > 0.02 * l) || !(b > 0.02 * l) || a > 2.0 * l || b > 2.0 * l {
            a = l / 3.0;
            b = l / 3.0;
        }
        h1 = Point::new(p0.x + t0.0 * a, p0.y + t0.1 * a);
        h2 = Point::new(p3.x - t3.0 * b, p3.y - t3.1 * b);
        let bez = |t: f64| {
            let u = 1.0 - t;
            Point::new(
                u * u * u * p0.x + 3.0 * u * u * t * h1.x + 3.0 * u * t * t * h2.x + t * t * t * p3.x,
                u * u * u * p0.y + 3.0 * u * u * t * h1.y + 3.0 * u * t * t * h2.y + t * t * t * p3.y,
            )
        };
        let bb: Vec<Point> = (0..=120).map(|j| bez(j as f64 / 120.0)).collect();
        err = worst_dist(s, &bb);
        // Re-project every sample onto the fitted curve for better parameters. The reference's
        // monotonic clamp reads the previous parameter of the old array.
        let old = ts.clone();
        for i in 0..n {
            let lo = ((old[i] * 120.0).floor() as isize - 12).max(0) as usize;
            let hi = (((old[i] * 120.0).ceil() as isize) + 12).min(120) as usize;
            let (mut bj, mut bd) = (0usize, 1e18_f64);
            for j in lo..=hi {
                let d = (bb[j].x - s[i].x).powi(2) + (bb[j].y - s[i].y).powi(2);
                if d < bd {
                    bd = d;
                    bj = j;
                }
            }
            let prev = if i > 0 { old[i - 1] } else { 0.0 };
            ts[i] = prev.max((bj as f64 / 120.0).min(1.0));
        }
        ts[0] = 0.0;
        ts[n - 1] = 1.0;
        if err < 0.002 * l {
            break;
        }
    }
    if err > 0.006 * l + 0.15 && depth < 4 && n > 8 {
        let k = n / 2;
        let tm = unit(s[(k + 1).min(n - 1)].x - s[k - 1].x, s[(k + 1).min(n - 1)].y - s[k - 1].y);
        fit(&s[..=k], t0, tm, depth + 1, out);
        fit(&s[k..], tm, t3, depth + 1, out);
        return;
    }
    out.push([p0, h1, h2, p3]);
}

/// Cubic Béziers that follow the curve `pos(t)`, `t` in `0..=1`: one for most spans, a few where
/// the shape needs them.
pub fn cubics_through(pos: &dyn Fn(f64) -> Point) -> Vec<[Point; 4]> {
    let s: Vec<Point> = (0..=40).map(|j| pos(j as f64 / 40.0)).collect();
    let (e0, e0b, e1, e1b) = (pos(0.0), pos(1e-3), pos(1.0), pos(1.0 - 1e-3));
    let mut out = Vec::new();
    fit(&s, unit(e0b.x - e0.x, e0b.y - e0.y), unit(e1.x - e1b.x, e1.y - e1b.y), 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_circular_arc_needs_one_cubic() {
        let arc = |t: f64| {
            let a = t * std::f64::consts::FRAC_PI_2;
            Point::new(100.0 * a.cos(), 100.0 * a.sin())
        };
        let c = cubics_through(&arc);
        assert_eq!(c.len(), 1);
        let mut worst = 0.0_f64;
        for k in 0..=50 {
            let (t, u) = (k as f64 / 50.0, 1.0 - k as f64 / 50.0);
            let x = u * u * u * c[0][0].x + 3.0 * u * u * t * c[0][1].x + 3.0 * u * t * t * c[0][2].x + t * t * t * c[0][3].x;
            let y = u * u * u * c[0][0].y + 3.0 * u * u * t * c[0][1].y + 3.0 * u * t * t * c[0][2].y + t * t * t * c[0][3].y;
            worst = worst.max((x.hypot(y) - 100.0).abs());
        }
        // The reference accepts a fit up to 0.006 of the length plus 0.15 before it splits (here about 1.1).
        assert!(worst < 1.0, "{worst}");
    }

    #[test]
    fn a_straight_line_stays_straight() {
        let c = cubics_through(&|t| Point::new(10.0 + 80.0 * t, 5.0 + 40.0 * t));
        assert_eq!(c.len(), 1);
        for q in [c[0][1], c[0][2]] {
            assert!(((q.x - 10.0) * 40.0 - (q.y - 5.0) * 80.0).abs() < 1e-6);
        }
    }
}
