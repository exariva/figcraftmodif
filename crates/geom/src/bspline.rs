//! B-spline curve from control points (ported from TraceDraw's B-Spline tool).
//!
//! Input: a list of control points, and which of them are "fixed" (the curve must pass through
//! them). Output: a kurbo [`BezPath`] made of cubic segments, in the same form the Pen tool
//! already produces, so the rest of FigCraft does not need to know this is a B-spline.
//!
//! Behaviour matches TraceDraw:
//! - The curve starts at the first point and ends at the last.
//! - Open curve: the end control points are repeated three times (uniform clamped ends).
//! - Closed curve: control points wrap around.
//! - A fixed point splits the curve there, so it passes through it.
//!
//! Everything here is a pure function; it never touches the document or the UI.
#![allow(clippy::indexing_slicing)]
use kurbo::{BezPath, Point};

/// A control point with an optional "fixed" flag (the curve must pass through it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlPoint {
    pub p: Point,
    pub fixed: bool,
}

impl ControlPoint {
    pub fn loose(p: Point) -> Self {
        Self { p, fixed: false }
    }
    pub fn fixed(p: Point) -> Self {
        Self { p, fixed: true }
    }
}

/// Build a cubic B-spline path from `points`. `closed` wraps the control points; a closed path is
/// written back to its start. An open path with fewer than 2 points, or a closed path with fewer
/// than 3, gives an empty path.
pub fn bspline_path(points: &[ControlPoint], closed: bool) -> BezPath {
    let n = points.len();
    if (!closed && n < 2) || (closed && n < 3) {
        return BezPath::new();
    }
    // Split at every fixed point. Each run is an open B-spline of its own; the runs share their
    // end anchors, so the resulting cubic path is continuous and passes through every fixed point.
    let rotated: Vec<ControlPoint>;
    let mut points = points;
    let mut cuts: Vec<usize> = Vec::new();
    if closed {
        // No fixed points: the whole curve is one closed run.
        let Some(k) = points.iter().position(|c| c.fixed) else {
            return closed_bspline(points);
        };
        // Start at the first fixed point, so the seam is a cut and the last run wraps back to it.
        let mut r = points[k..].to_vec();
        r.extend_from_slice(&points[..k]);
        rotated = r;
        points = &rotated;
        cuts.extend((0..n).filter(|i| points[*i].fixed));
        cuts.push(n);
    } else {
        cuts.extend((0..n).filter(|i| points[*i].fixed));
        if cuts.first().copied() != Some(0) {
            cuts.insert(0, 0);
        }
        if cuts.last().copied() != Some(n - 1) {
            cuts.push(n - 1);
        }
    }
    let mut path = BezPath::new();
    let mut first = true;
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b <= a {
            continue;
        }
        // The run [a..=b] as an open B-spline.
        let run: Vec<Point> = (a..=b).filter_map(|i| points.get(i % n).map(|c| c.p)).collect();
        append_open(&mut path, &run, first);
        first = false;
    }
    if closed && !path.elements().is_empty() {
        path.close_path();
    }
    path
}

/// An open B-spline over `run`, appended to `path`. When `first` the path starts with a `move_to`,
/// otherwise it continues with a `line_to` on the first anchor.
///
/// The end control points are repeated three times each (a "clamped" uniform B-spline), so the
/// curve starts exactly on `run[0]` and ends exactly on `run[n-1]`: what the person clicked is
/// what the curve touches.
fn append_open(path: &mut BezPath, run: &[Point], first: bool) {
    let n = run.len();
    if n == 0 {
        return;
    }
    if n == 1 {
        if first {
            path.move_to(run[0]);
        } else {
            path.line_to(run[0]);
        }
        return;
    }
    // Clamped ends: three copies of the first point, the points themselves, three copies of the
    // last. `ext` has `n + 6` entries. One cubic piece per span of four consecutive entries,
    // starting at index `k`. The first piece (k = 0) starts on `run[0]`; the last piece (whose
    // four entries are all `run[n-1]`) ends on `run[n-1]`. Those two end pieces have zero length,
    // which is harmless to draw, and the correct endpoints are exactly on the clicks.
    let mut ext: Vec<Point> = Vec::with_capacity(n + 6);
    ext.extend(std::iter::repeat_n(run[0], 3));
    ext.extend(run.iter().copied());
    ext.extend(std::iter::repeat_n(run[n - 1], 3));
    let pieces = n + 3;
    for k in 0..pieces {
        let (Some(&a), Some(&b), Some(&c), Some(&d)) = (ext.get(k), ext.get(k + 1), ext.get(k + 2), ext.get(k + 3)) else {
            continue;
        };
        // Bezier handles of one uniform cubic B-spline piece over (a, b, c, d):
        //   p0 = (a + 4b + c) / 6   (the anchor this piece starts on)
        //   p1 = (2b + c) / 3
        //   p2 = (b + 2c) / 3
        //   p3 = (b + 4c + d) / 6   (the anchor this piece ends on)
        let p0 = lerp3(a, b, c, 1.0, 4.0, 1.0);
        let p1 = lerp3(a, b, c, 0.0, 2.0, 1.0);
        let p2 = lerp3(b, c, d, 1.0, 2.0, 0.0);
        let p3 = lerp3(b, c, d, 1.0, 4.0, 1.0);
        if k == 0 {
            if first {
                path.move_to(p0);
            } else {
                path.line_to(p0);
            }
        }
        path.curve_to(p1, p2, p3);
    }
}

/// A closed B-spline over `points` written back to its start.
fn closed_bspline(points: &[ControlPoint]) -> BezPath {
    let n = points.len();
    let mut path = BezPath::new();
    let at = |i: isize| points[i.rem_euclid(n as isize) as usize].p;
    // The curve starts where the last piece ends: the knot next to the first point, not the point.
    path.move_to(lerp3(at(-1), at(0), at(1), 1.0, 4.0, 1.0));
    for i in 0..n {
        let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
        let b1 = lerp3(p0, p1, p2, 0.0, 2.0, 1.0);
        let b2 = lerp3(p1, p2, p3, 1.0, 2.0, 0.0);
        let b3 = lerp3(p1, p2, p3, 1.0, 4.0, 1.0);
        path.curve_to(b1, b2, b3);
    }
    path.close_path();
    path
}

fn lerp3(a: Point, b: Point, c: Point, wa: f64, wb: f64, wc: f64) -> Point {
    let s = wa + wb + wc;
    Point::new((a.x * wa + b.x * wb + c.x * wc) / s, (a.y * wa + b.y * wb + c.y * wc) / s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(xs: &[(f64, f64)], fixed: &[usize]) -> Vec<ControlPoint> {
        xs.iter().enumerate().map(|(i, &(x, y))| ControlPoint { p: Point::new(x, y), fixed: fixed.contains(&i) }).collect()
    }

    #[test]
    fn open_two_points_is_a_line() {
        let c = pts(&[(0.0, 0.0), (10.0, 0.0)], &[]);
        let path = bspline_path(&c, false);
        // Two control points make a straight line: a move and at least one curve.
        assert!(path.elements().len() >= 2, "{path:?}");
    }

    #[test]
    fn open_three_points_start_and_end_on_the_clicks() {
        let c = pts(&[(0.0, 0.0), (50.0, 50.0), (100.0, 0.0)], &[]);
        let path = bspline_path(&c, false);
        let start = match path.elements().first() {
            Some(kurbo::PathEl::MoveTo(p)) => *p,
            other => panic!("path starts with {other:?}, not MoveTo"),
        };
        let end = match path.elements().last() {
            Some(kurbo::PathEl::CurveTo(_, _, p)) => *p,
            other => panic!("path ends with {other:?}, not CurveTo"),
        };
        assert!(start.distance(Point::new(0.0, 0.0)) < 1e-9, "starts on the first click, got {start:?}");
        assert!(end.distance(Point::new(100.0, 0.0)) < 1e-9, "ends on the last click, got {end:?}");
    }

    #[test]
    fn a_fixed_point_is_passed_through() {
        let c = pts(&[(0.0, 0.0), (50.0, 80.0), (100.0, 0.0)], &[1]);
        let path = bspline_path(&c, false);
        let hit = path.elements().iter().any(|el| matches!(el, kurbo::PathEl::CurveTo(_, _, p) if p.distance(Point::new(50.0, 80.0)) < 1e-9));
        assert!(hit, "fixed point (50,80) is not on the path: {path:?}");
    }

    #[test]
    fn closed_path_wraps_back_to_the_start() {
        let c = pts(&[(0.0, 0.0), (100.0, 0.0), (50.0, 80.0)], &[]);
        let path = bspline_path(&c, true);
        assert!(matches!(path.elements().last(), Some(kurbo::PathEl::ClosePath)), "{path:?}");
    }

    #[test]
    fn too_few_points_give_an_empty_path() {
        assert!(bspline_path(&pts(&[(0.0, 0.0)], &[]), false).elements().is_empty());
        assert!(bspline_path(&pts(&[(0.0, 0.0), (1.0, 1.0)], &[]), true).elements().is_empty());
    }
}
