//! The Curvature tool's curve: a path that bends smoothly through the points clicked, with no
//! handles to pull. Ported from VectorCraft's Curvature tool (MIT OR Apache-2.0): each smooth
//! point's handles follow the circle through it and its two neighbours; the ends of an open path
//! get one handle that carries the curve on; corners have none.

use figcraft_geom::{BezPath, Point, Vec2};

/// A point the Curvature tool placed: where it is, and whether it is a corner (no handles).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvePoint {
    pub p: Point,
    pub corner: bool,
}

/// An anchor of the curve with its handles as points (a handle on the anchor itself is no handle).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub p: Point,
    pub h_in: Point,
    pub h_out: Point,
}

impl Anchor {
    pub fn corner(p: Point) -> Self {
        Self { p, h_in: p, h_out: p }
    }
    pub fn has_in(&self) -> bool {
        self.h_in.distance(self.p) > 1e-9
    }
    pub fn has_out(&self) -> bool {
        self.h_out.distance(self.p) > 1e-9
    }
}

/// A handle's length as a fraction of its segment's chord where the handle runs along the chord.
const HANDLE_K: f64 = 1.0 / 3.0;

/// The sine of half the angle between a smooth point's chords (sin 15°) below which its handles
/// shorten, so a narrow V comes to a point instead of a near-whole circle.
const TIGHT_TURN: f64 = 0.258_819_045_102_520_8;

/// How long a handle leaving along `dir` should be for its segment, `chord`, to follow a circular
/// arc: `|chord| / (3 cos²(α/2))`, `α` the angle between the handle and the chord.
fn arc_handle(chord: Vec2, dir: Vec2) -> f64 {
    let (l, ld) = (chord.hypot(), dir.hypot());
    if !(l > 1e-9 && ld > 1e-12) {
        return 0.0;
    }
    let cos = (dir.dot(chord) / (ld * l)).clamp(0.0, 1.0);
    2.0 * HANDLE_K * l / (1.0 + cos)
}

/// The handles `(in, out)` of a smooth point `p` between `prev` and `next`, so the curve through
/// the three follows the circle through them. `None` when there is no direction (a chord of no
/// length, or a fold straight back on itself): the point is then a corner.
pub fn smooth_handles(prev: Point, p: Point, next: Point) -> Option<(Point, Point)> {
    let (a, b) = (prev - p, next - p);
    let (la2, lb2) = (a.hypot2(), b.hypot2());
    if !(la2.is_finite() && lb2.is_finite()) || la2 <= 1e-18 || lb2 <= 1e-18 {
        return None;
    }
    if a.cross(b).abs() <= 1e-9 * la2.sqrt() * lb2.sqrt() && a.dot(b) > 0.0 {
        return None;
    }
    let t = b / lb2 - a / la2;
    let lt = t.hypot();
    if !lt.is_finite() || lt * la2.sqrt().min(lb2.sqrt()) <= 1e-9 {
        return None;
    }
    let u = t / lt;
    let cos = (a.dot(b) / (la2.sqrt() * lb2.sqrt())).clamp(-1.0, 1.0);
    let k = (((1.0 - cos) / 2.0).sqrt() / TIGHT_TURN).min(1.0).powi(2);
    let (h_in, h_out) = (p - u * (k * arc_handle(a, -u)), p + u * (k * arc_handle(b, u)));
    let ok = h_in.x.is_finite() && h_in.y.is_finite() && h_out.x.is_finite() && h_out.y.is_finite();
    ok.then_some((h_in, h_out))
}

/// The one handle an end `p` of an open path gets so its segment, to the neighbour `q`, follows the
/// same circle as the curve at `q`. `forward` when `p` comes before `q` on the path. `None` when
/// `q` has no handle to take a tangent from: the segment stays straight.
pub fn end_handle(p: Point, q: &Anchor, forward: bool) -> Option<Point> {
    let t = if q.has_out() {
        q.h_out - q.p
    } else if q.has_in() {
        q.p - q.h_in
    } else {
        return None;
    };
    let t = if forward { t } else { -t };
    let chord = q.p - p;
    let (lt, lc) = (t.hypot(), chord.hypot());
    if !(lt > 1e-12 && lc > 1e-9) {
        return None;
    }
    let (t, c) = (t / lt, chord / lc);
    let d = c * (2.0 * t.dot(c)) - t;
    let back_to = if forward { q.h_in } else { q.h_out };
    let back = back_to - q.p;
    let full = arc_handle(p - q.p, back);
    let share = if back.hypot() > 1e-9 && full > 1e-9 { (back.hypot() / full).min(1.0) } else { 1.0 };
    let d = c * (1.0 - share) + d * share;
    let d = d / d.hypot().max(1e-12);
    let h = p + d * (share * arc_handle(chord, d));
    (h.x.is_finite() && h.y.is_finite()).then_some(h)
}

/// The anchors of the curve through `points`: every smooth point takes [`smooth_handles`] from its
/// neighbours (a corner, or one with no direction, gets none); with three or more points the ends
/// of an open path get an [`end_handle`] unless they are corners. Two points are a straight line.
pub fn curvature_anchors(points: &[CurvePoint], closed: bool) -> Vec<Anchor> {
    let n = points.len();
    let closed = closed && n > 2;
    let mut anchors: Vec<Anchor> = Vec::with_capacity(n);
    for (i, cp) in points.iter().enumerate() {
        let open_end = !closed && (i == 0 || i + 1 == n);
        let around = (n >= 3 && !cp.corner && !open_end)
            .then(|| (points.get((i + n - 1) % n), points.get((i + 1) % n)))
            .and_then(|(prev, next)| Some((prev?.p, next?.p)));
        anchors.push(match around.and_then(|(prev, next)| smooth_handles(prev, cp.p, next)) {
            Some((h_in, h_out)) => Anchor { p: cp.p, h_in, h_out },
            None => Anchor::corner(cp.p),
        });
    }
    if n >= 3 && !closed {
        let first = points.first().is_some_and(|f| !f.corner);
        let last = points.last().is_some_and(|l| !l.corner);
        let head = match (anchors.first(), anchors.get(1)) {
            (Some(a), Some(b)) if first => end_handle(a.p, b, true),
            _ => None,
        };
        let tail = match (anchors.last(), n.checked_sub(2).and_then(|j| anchors.get(j))) {
            (Some(a), Some(b)) if last => end_handle(a.p, b, false),
            _ => None,
        };
        if let (Some(h), Some(a)) = (head, anchors.first_mut()) {
            a.h_out = h;
        }
        if let (Some(h), Some(a)) = (tail, anchors.last_mut()) {
            a.h_in = h;
        }
    }
    anchors
}

/// The cubic Bézier path through `anchors`.
fn anchors_path(anchors: &[Anchor], closed: bool) -> BezPath {
    let mut path = BezPath::new();
    let Some(first) = anchors.first() else { return path };
    path.move_to(first.p);
    for w in anchors.windows(2) {
        if let [a, b] = w {
            path.curve_to(a.h_out, b.h_in, b.p);
        }
    }
    if closed && anchors.len() > 2 {
        if let Some(last) = anchors.last() {
            path.curve_to(last.h_out, first.h_in, first.p);
        }
        path.close_path();
    }
    path
}

/// The path the Curvature tool draws through `points`.
pub fn curvature_path(points: &[CurvePoint], closed: bool) -> BezPath {
    let anchors = curvature_anchors(points, closed);
    anchors_path(&anchors, closed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(v: &[(f64, f64)]) -> Vec<CurvePoint> {
        v.iter().map(|&(x, y)| CurvePoint { p: Point::new(x, y), corner: false }).collect()
    }

    #[test]
    fn two_points_are_a_straight_line() {
        let a = curvature_anchors(&pts(&[(0.0, 0.0), (10.0, 5.0)]), false);
        assert!(a.iter().all(|x| !x.has_in() && !x.has_out()));
    }

    #[test]
    fn the_middle_of_an_arch_has_level_handles() {
        let a = curvature_anchors(&pts(&[(0.0, 0.0), (50.0, 50.0), (100.0, 0.0)]), false);
        let m = a[1];
        assert!((m.h_in.y - 50.0).abs() < 1e-6 && (m.h_out.y - 50.0).abs() < 1e-6);
        assert!(m.h_in.x < 50.0 && m.h_out.x > 50.0);
    }

    #[test]
    fn the_ends_of_an_open_curve_carry_it_on() {
        let a = curvature_anchors(&pts(&[(0.0, 0.0), (50.0, 50.0), (100.0, 0.0)]), false);
        assert!(a[0].has_out() && !a[0].has_in());
        assert!(a[2].has_in() && !a[2].has_out());
    }

    #[test]
    fn a_corner_has_no_handles() {
        let mut p = pts(&[(0.0, 0.0), (50.0, 50.0), (100.0, 0.0)]);
        p[1].corner = true;
        let a = curvature_anchors(&p, false);
        assert!(!a[1].has_in() && !a[1].has_out());
    }

    #[test]
    fn a_closed_curve_bends_at_every_point() {
        let a = curvature_anchors(&pts(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]), true);
        assert!(a.iter().all(|x| x.has_in() && x.has_out()));
    }
}
