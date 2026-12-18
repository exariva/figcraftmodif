//! The numbered tests of the simulator's Hybrid guide (section 8), run against this port with its
//! own numbers. Test 2 (circle weights) is internal to the solver and is not repeated here; test 5
//! (speed) is covered by the plan's timing budget.

use std::f64::consts::TAU;

use figcraft_geom::Point;

use super::hybrid::{HybridParams, hybrid_spans, hybrid_spans_with};
use super::modes::Span;
use super::spline::CurvePoint;

fn cp(x: f64, y: f64) -> CurvePoint {
    CurvePoint { p: Point::new(x, y), corner: false }
}

/// `n` points on a circle of radius 100 round (300, 300), rotated 0.3 rad: the guide's test circle.
fn circle(n: usize) -> Vec<CurvePoint> {
    (0..n)
        .map(|i| {
            let a = 0.3 + TAU * i as f64 / n as f64;
            cp(300.0 + 100.0 * a.cos(), 300.0 + 100.0 * a.sin())
        })
        .collect()
}

fn at(c: &[Point; 4], t: f64) -> Point {
    let u = 1.0 - t;
    let (a, b, d, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point::new(a * c[0].x + b * c[1].x + d * c[2].x + e * c[3].x, a * c[0].y + b * c[1].y + d * c[2].y + e * c[3].y)
}

/// The worst distance from the circle, in percent of its radius, over 200 samples per span.
fn worst_radial_percent(spans: &[Span]) -> f64 {
    let mut worst = 0.0_f64;
    for s in spans {
        for k in 0..=200 {
            let q = at(&s.c, k as f64 / 200.0);
            worst = worst.max(((q.x - 300.0).hypot(q.y - 300.0) - 100.0).abs());
        }
    }
    worst
}

/// Test 1: points on a circle give (nearly) a circle. The guide's numbers are 0.1535%, 0.0271%,
/// 0.0071%, 0.0004% and about 0 for 3, 4, 5, 8 and 12 points.
#[test]
fn test_1_points_on_a_circle() {
    for (n, want) in [(3, 0.1535), (4, 0.0271), (5, 0.0071), (8, 0.0004), (12, 0.0)] {
        let spans = hybrid_spans(&circle(n), true).expect("a curve");
        assert_eq!(spans.len(), n);
        let got = worst_radial_percent(&spans);
        assert!(got <= want * 1.1 + 0.0008, "{n} points: {got}% off the circle, the guide has {want}%");
    }
}

/// A small deterministic random source (so the test needs no extra crate).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f64) / (1u64 << 31) as f64
    }
}

/// Test 3: continuity. 200 random closed shapes of 5 to 12 points: at every join the incoming and
/// outgoing tangent agree within half a degree (the guide measures 0.000 degrees).
#[test]
fn test_3_tangents_are_continuous_at_every_join() {
    let mut rng = Lcg(12345);
    let mut joins = 0;
    let mut worst = 0.0_f64;
    for shape in 0..200 {
        let n = 5 + (rng.next() * 8.0) as usize;
        let pts: Vec<CurvePoint> = (0..n)
            .map(|i| {
                let a = TAU * (i as f64 + 0.3 * rng.next()) / n as f64;
                let r = 80.0 + 60.0 * rng.next();
                cp(300.0 + r * a.cos(), 300.0 + r * a.sin())
            })
            .collect();
        let spans = hybrid_spans(&pts, true).expect("a curve");
        assert_eq!(spans.len(), n, "shape {shape}");
        for i in 0..spans.len() {
            let prev = &spans[(i + spans.len() - 1) % spans.len()];
            let next = &spans[i];
            let (ax, ay) = (prev.c[3].x - prev.c[2].x, prev.c[3].y - prev.c[2].y);
            let (bx, by) = (next.c[1].x - next.c[0].x, next.c[1].y - next.c[0].y);
            let (la, lb) = (ax.hypot(ay), bx.hypot(by));
            if la < 1e-9 || lb < 1e-9 {
                continue;
            }
            let deg = ((ax * bx + ay * by) / (la * lb)).clamp(-1.0, 1.0).acos().to_degrees();
            worst = worst.max(deg);
            joins += 1;
        }
    }
    assert!(joins > 1000, "only {joins} joins checked");
    assert!(worst < 0.5, "worst tangent difference at a join: {worst} degrees");
}

/// Test 4: structure. One point gives no span, two open points one span, a closed shape of two
/// points behaves as open.
#[test]
fn test_4_structure() {
    assert_eq!(hybrid_spans(&[cp(1.0, 1.0)], false).expect("ok").len(), 0);
    assert_eq!(hybrid_spans(&[cp(0.0, 0.0), cp(50.0, 20.0)], false).expect("ok").len(), 1);
    assert_eq!(hybrid_spans(&[cp(0.0, 0.0), cp(50.0, 20.0)], true).expect("ok").len(), 1);
}

/// The smoothest curve is the default, and ease is a working control: both give a finite curve through
/// every point, and ease changes a curve that has an inflection while leaving one without any alone.
#[test]
fn the_smooth_default_and_ease_draw_curves_through_the_points() {
    assert_eq!(HybridParams::default(), HybridParams::SMOOTH);
    let wave: Vec<CurvePoint> =
        [(0.0, 0.0), (60.0, 50.0), (120.0, -40.0), (180.0, 55.0), (240.0, -30.0), (300.0, 20.0)].iter().map(|&(x, y)| cp(x, y)).collect();
    let plain = hybrid_spans_with(&wave, false, HybridParams::SMOOTH).expect("a curve");
    let eased = hybrid_spans_with(&wave, false, HybridParams { ease: 0.8, ..HybridParams::SMOOTH }).expect("a curve");
    assert_eq!(plain.len(), wave.len() - 1);
    assert_eq!(eased.len(), wave.len() - 1);
    for (i, s) in eased.iter().enumerate() {
        assert!(s.c.iter().all(|q| q.x.is_finite() && q.y.is_finite()));
        assert!((s.c[0].x - wave[i].p.x).abs() < 1e-9 && (s.c[3].x - wave[i + 1].p.x).abs() < 1e-9);
    }
    let moved = plain.iter().zip(&eased).any(|(a, b)| a.c.iter().zip(&b.c).any(|(m, n)| (m.x - n.x).abs() > 1e-6 || (m.y - n.y).abs() > 1e-6));
    assert!(moved, "ease changed nothing on a curve with inflections");
    // An arch has no inflection: ease leaves it alone.
    let arch: Vec<CurvePoint> = [(0.0, 0.0), (50.0, 60.0), (100.0, 80.0), (150.0, 60.0), (200.0, 0.0)].iter().map(|&(x, y)| cp(x, y)).collect();
    let a = hybrid_spans_with(&arch, false, HybridParams::SMOOTH).expect("a curve");
    let b = hybrid_spans_with(&arch, false, HybridParams { ease: 0.8, ..HybridParams::SMOOTH }).expect("a curve");
    for (x, y) in a.iter().zip(&b) {
        assert!(x.c.iter().zip(&y.c).all(|(m, n)| (m.x - n.x).abs() < 1e-9 && (m.y - n.y).abs() < 1e-9));
    }
}

/// Test 6: the circle weight matters. With the snap radius at 0 (free curve only) the same circles
/// are 28.0%, 11.2% and 1.55% off for 3, 4 and 8 points. With the default snap radius they are
/// not (test 1), so the circle rule is being applied.
#[test]
fn test_6_without_the_circle_rule_the_free_curve_is_visibly_off() {
    let free = HybridParams { snap_radius: 0.0, ..HybridParams::SIMULATOR };
    for (n, want) in [(3, 28.0), (4, 11.2), (8, 1.55)] {
        let spans = hybrid_spans_with(&circle(n), true, free).expect("a curve");
        let got = worst_radial_percent(&spans);
        assert!((got - want).abs() <= want * 0.03, "{n} points: {got}% off, the guide has {want}%");
    }
}
