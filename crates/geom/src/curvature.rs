//! Curvature: the circle a curve bends along at a point, and the curvature comb of a path.
//!
//! Ported from VectorCraft's `curvature.rs` (same licences, MIT OR Apache-2.0), with its own path
//! type replaced by the small [`CurveRun`] below so this file needs only `kurbo`.

//! The circle that touches a curve at one of its points with the curve's curvature there (its
//! osculating circle): the circle the curve bends along at that point.

use kurbo::{CubicBez, ParamCurve, ParamCurveDeriv, Point, Vec2};



/// How near a handle may lie to its anchor and still count as "no handle".
const HANDLE_EPS: f64 = 1e-9;

/// One anchor of a [`CurveRun`]: its point, its two handles (a handle on the point means none) and
/// whether it is marked smooth (its two handles kept in line).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunAnchor {
    pub p: Point,
    pub h_in: Point,
    pub h_out: Point,
    pub smooth: bool,
}

impl RunAnchor {
    pub fn corner(p: Point) -> Self {
        Self { p, h_in: p, h_out: p, smooth: false }
    }
    pub fn has_in(&self) -> bool {
        self.h_in.distance(self.p) > HANDLE_EPS
    }
    pub fn has_out(&self) -> bool {
        self.h_out.distance(self.p) > HANDLE_EPS
    }
}

/// An open or closed run of anchors joined by cubic segments: the shape the curvature functions
/// read. [`CurveRun::from_bez_path`] makes them from a kurbo path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CurveRun {
    pub anchors: Vec<RunAnchor>,
    pub closed: bool,
}

impl CurveRun {
    pub fn new(anchors: Vec<RunAnchor>, closed: bool) -> Self {
        Self { anchors, closed }
    }

    /// A run of straight segments through `points`.
    pub fn polyline(points: &[Point], closed: bool) -> Self {
        Self { anchors: points.iter().map(|&p| RunAnchor::corner(p)).collect(), closed }
    }

    pub fn segment_count(&self) -> usize {
        let n = self.anchors.len();
        if n < 2 {
            0
        } else if self.closed {
            n
        } else {
            n - 1
        }
    }

    /// Segment `i` as a cubic (a line is a cubic with its handles on the anchors).
    pub fn segment(&self, i: usize) -> CubicBez {
        let n = self.anchors.len().max(1);
        let a = self.anchors.get(i % n).copied().unwrap_or(RunAnchor::corner(Point::ORIGIN));
        let b = self.anchors.get((i + 1) % n).copied().unwrap_or(a);
        CubicBez::new(a.p, a.h_out, b.h_in, b.p)
    }

    /// Is segment `i` a straight line (no handle on either end)?
    pub fn segment_is_line(&self, i: usize) -> bool {
        let n = self.anchors.len().max(1);
        match (self.anchors.get(i % n), self.anchors.get((i + 1) % n)) {
            (Some(a), Some(b)) => !a.has_out() && !b.has_in(),
            _ => true,
        }
    }

    /// The runs of a kurbo path, one per sub-path. A closing line back to the first point is
    /// folded into the first anchor.
    pub fn from_bez_path(path: &kurbo::BezPath) -> Vec<CurveRun> {
        use kurbo::PathEl;
        let mut runs: Vec<CurveRun> = vec![];
        let mut cur: Option<CurveRun> = None;
        let finish = |run: Option<CurveRun>, runs: &mut Vec<CurveRun>| {
            if let Some(mut r) = run
                && r.anchors.len() >= 2
            {
                // An explicit last point on the first one: fold it into the first anchor.
                if r.closed && r.anchors.len() >= 3 {
                    let (first, last) = (r.anchors[0], r.anchors[r.anchors.len() - 1]);
                    if first.p.distance(last.p) < 1e-9 {
                        r.anchors[0].h_in = last.h_in;
                        r.anchors.pop();
                    }
                }
                runs.push(r);
            }
        };
        for el in path.elements() {
            match *el {
                PathEl::MoveTo(p) => {
                    finish(cur.take(), &mut runs);
                    cur = Some(CurveRun::new(vec![RunAnchor::corner(p)], false));
                }
                PathEl::LineTo(p) => {
                    if let Some(r) = cur.as_mut() {
                        r.anchors.push(RunAnchor::corner(p));
                    }
                }
                PathEl::QuadTo(c, p) => {
                    if let Some(r) = cur.as_mut()
                        && let Some(last) = r.anchors.last_mut()
                    {
                        let q = last.p;
                        last.h_out = q + (c - q) * (2.0 / 3.0);
                        let h_in = p + (c - p) * (2.0 / 3.0);
                        r.anchors.push(RunAnchor { p, h_in, h_out: p, smooth: false });
                    }
                }
                PathEl::CurveTo(c1, c2, p) => {
                    if let Some(r) = cur.as_mut()
                        && let Some(last) = r.anchors.last_mut()
                    {
                        last.h_out = c1;
                        r.anchors.push(RunAnchor { p, h_in: c2, h_out: p, smooth: false });
                    }
                }
                PathEl::ClosePath => {
                    if let Some(r) = cur.as_mut() {
                        r.closed = true;
                    }
                    finish(cur.take(), &mut runs);
                }
            }
        }
        finish(cur.take(), &mut runs);
        runs
    }
}

/// Why no circle matches a curve at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoCircle {
    /// The curve is straight there (a straight segment, or the turn of an S curve): the circle
    /// would have no end.
    Straight,
    /// The curve has no single direction there: a cusp, a handle drawn back onto its anchor, or a
    /// segment with no length.
    Cusp,
    /// Two segments meet at an anchor at an angle: the path has no single direction there.
    Corner,
}

/// The circle that touches a curve at one point and bends as the curve does there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvatureCircle {
    /// The point where the circle touches the curve.
    pub at: Point,
    pub center: Point,
    pub radius: f64,
    /// The segment is the usual cubic of a circular arc of 90° or less ([`circular_arc`]), and the
    /// circle has that arc's own radius rather than the cubic's curvature at the point.
    pub nominal: bool,
}

/// Largest turn (radians) of an arc that [`circular_arc`] takes: a quarter turn.
const MAX_ARC: f64 = std::f64::consts::FRAC_PI_2 * (1.0 + 1e-9);
/// How far apart (as a share of the radius) the arc's two ends may lie from its center.
const RADIUS_TOL: f64 = 1e-4;
/// How far each handle's length may differ from the circular arc's (as a share of it).
const HANDLE_TOL: f64 = 1e-3;
/// Below this sine of the angle between the curve's first two derivatives, the curve is straight.
const STRAIGHT_SIN: f64 = 1e-10;
/// Below this share of the control polygon's length, the curve's direction is not defined.
const CUSP_SHARE: f64 = 1e-9;
/// The largest turn (radians) at an anchor not marked smooth that still counts as smooth: half a
/// degree, which takes in handles rounded to a few decimals in imported files.
const SMOOTH_TURN: f64 = 0.5 * std::f64::consts::PI / 180.0;

/// The circle that touches segment `c` at `t` (0 to 1) with its curvature there, on the side the
/// segment bends toward, or on the other side with `convex`. A segment that is the usual cubic of
/// a circular arc of 90° or less gives a circle of that arc's radius: on the concave side it is the
/// arc's own circle, and it touches the arc's circle at the point nearest `c` at `t`; on the convex
/// side it touches `c` at `t`, its center one radius out from there. A `t` outside 0 to
/// 1 and a segment whose points are not finite give [`NoCircle::Cusp`].
pub fn curvature_circle(c: CubicBez, t: f64, convex: bool) -> Result<CurvatureCircle, NoCircle> {
    curvature_circle_with(c, t, convex, true)
}

/// [`curvature_circle`], with `arcs` off giving the cubic's own curvature at `t` on the cubic of a
/// circular arc too.
pub fn curvature_circle_with(c: CubicBez, t: f64, convex: bool, arcs: bool) -> Result<CurvatureCircle, NoCircle> {
    let finite = [c.p0, c.p1, c.p2, c.p3].iter().all(|p| p.is_finite());
    if !finite || !(0.0..=1.0).contains(&t) {
        return Err(NoCircle::Cusp);
    }
    let at = c.eval(t);
    let (center, radius, nominal) = match circular_arc(c).filter(|_| arcs) {
        Some((center, radius)) => {
            let out = at - center;
            let len = out.hypot();
            if len == 0.0 || !len.is_finite() {
                return Err(NoCircle::Cusp);
            }
            if convex {
                // One radius out from `at`, so the circle touches the segment at `at` even where
                // the cubic strays a little from the arc's circle.
                return Ok(CurvatureCircle { at, center: at + out * (radius / len), radius, nominal: true });
            }
            // The point of the arc's circle nearest `at`: the circle touches the segment there.
            let on = center + out * (radius / len);
            return Ok(CurvatureCircle { at: on, center, radius, nominal: true });
        }
        None => {
            let (center, radius) = osculating(c, t)?;
            (center, radius, false)
        }
    };
    let center = if convex { at + (at - center) } else { center };
    Ok(CurvatureCircle { at, center, radius, nominal })
}

/// [`curvature_circle`] at `t` on segment `seg` of `sp`. At an end of the segment where it meets
/// the next or previous segment at a corner, the path has no single direction: that is a
/// [`NoCircle::Corner`]. A segment `sp` lacks is a [`NoCircle::Cusp`]. Segments with no length
/// between the two are passed over, and a closed subpath with one segment of length meets itself.
/// The anchor is smooth when it is marked smooth, with both handles pulled out and no segment of no
/// length passed over to reach it, and the path turns there by less than 90°, or when
/// the two segments leave it within [`SMOOTH_TURN`] of one direction.
pub fn curvature_circle_on(sp: &CurveRun, seg: usize, t: f64, convex: bool) -> Result<CurvatureCircle, NoCircle> {
    curvature_circle_on_with(sp, seg, t, convex, true)
}

/// [`curvature_circle_on`] with [`curvature_circle_with`]'s `arcs`.
pub fn curvature_circle_on_with(sp: &CurveRun, seg: usize, t: f64, convex: bool, arcs: bool) -> Result<CurvatureCircle, NoCircle> {
    let n = sp.segment_count();
    if seg >= n {
        return Err(NoCircle::Cusp);
    }
    let c = sp.segment(seg);
    let corner = if start_direction(c) == Vec2::ZERO {
        false
    } else if t == 0.0 {
        neighbor(sp, seg, false).is_some_and(|(prev, skipped)| !smooth(sp, seg, skipped, end_direction(prev), start_direction(c)))
    } else if t == 1.0 {
        neighbor(sp, seg, true).is_some_and(|(next, skipped)| !smooth(sp, (seg + 1) % n, skipped, end_direction(c), start_direction(next)))
    } else {
        false
    };
    if corner {
        return Err(NoCircle::Corner);
    }
    curvature_circle_with(c, t, convex, arcs)
}

/// The nearest segment with length before (or with `forward`, after) segment `seg`, and whether
/// segments with no length lay between; `None` at an open end of the subpath. In a closed subpath
/// whose only segment with length is `seg`, that is `seg` itself.
fn neighbor(sp: &CurveRun, seg: usize, forward: bool) -> Option<(CubicBez, bool)> {
    let n = sp.segment_count();
    for k in 1..=n {
        let i = if forward { (seg + k < n || sp.closed).then(|| (seg + k) % n)? } else { (seg >= k || sp.closed).then(|| (seg + n - k) % n)? };
        let s = sp.segment(i);
        if start_direction(s) != Vec2::ZERO {
            return Some((s, k > 1));
        }
    }
    None
}

/// Is the join at anchor `anchor` smooth: marked smooth (with no segment of no length passed
/// over) with the directions `a` into it and `b` out of it less than 90° apart, or `a` and `b` the
/// same within [`SMOOTH_TURN`]?
fn smooth(sp: &CurveRun, anchor: usize, skipped: bool, a: Vec2, b: Vec2) -> bool {
    let marked = !skipped && sp.anchors.get(anchor).is_some_and(|an| an.smooth && an.has_in() && an.has_out());
    let (la, lb) = (a.hypot(), b.hypot());
    let ahead = la > 0.0 && lb > 0.0 && a.dot(b) > 0.0;
    ahead && (marked || a.cross(b).abs() <= SMOOTH_TURN.sin() * la * lb)
}

/// The direction a segment leaves its first anchor in: toward its first control point that is
/// not on that anchor; zero for a segment with no length.
fn start_direction(c: CubicBez) -> Vec2 {
    [c.p1 - c.p0, c.p2 - c.p0, c.p3 - c.p0].into_iter().find(|v| v.hypot() > 0.0).unwrap_or_default()
}

/// The direction a segment reaches its last anchor in, as [`start_direction`] finds it.
fn end_direction(c: CubicBez) -> Vec2 {
    [c.p3 - c.p2, c.p3 - c.p1, c.p3 - c.p0].into_iter().find(|v| v.hypot() > 0.0).unwrap_or_default()
}

/// The center and radius of the circle of curvature of `c` at `t`.
fn osculating(c: CubicBez, t: f64) -> Result<(Point, f64), NoCircle> {
    let polygon = c.p0.distance(c.p1) + c.p1.distance(c.p2) + c.p2.distance(c.p3);
    let d = c.deriv().eval(t).to_vec2();
    let dd = c.deriv().deriv().eval(t).to_vec2();
    let speed = d.hypot();
    if polygon <= 0.0 || !polygon.is_finite() {
        return Err(NoCircle::Cusp);
    }
    // All four control points on one line: a straight segment, whatever its handles.
    let (v1, v2, v3) = (c.p1 - c.p0, c.p2 - c.p0, c.p3 - c.p0);
    if [v1.cross(v2), v1.cross(v3), v2.cross(v3)].iter().all(|a| a.abs() <= 1e-12 * polygon * polygon) {
        return Err(NoCircle::Straight);
    }
    if speed <= CUSP_SHARE * polygon {
        return Err(NoCircle::Cusp);
    }
    let cross = d.cross(dd);
    if cross.abs() <= STRAIGHT_SIN * speed * dd.hypot().max(polygon) {
        return Err(NoCircle::Straight);
    }
    // The center lies along the normal toward the side the curve turns to, `|d|² / cross` of the
    // normal `(-d.y, d.x)` away: its length is the radius, `|d|³ / |cross|`.
    let center = c.eval(t) + Vec2::new(-d.y, d.x) * (d.hypot2() / cross);
    let radius = speed.powi(3) / cross.abs();
    if !center.is_finite() || !radius.is_finite() {
        return Err(NoCircle::Straight);
    }
    Ok((center, radius))
}

/// The center and radius of the circular arc `c` draws, when it is the usual cubic of an arc of
/// 90° or less: its two ends are the same distance from the point where the lines square to its
/// handles meet, and each handle is `4/3 · tan(θ/4)` of the radius long for an arc of θ, pointing
/// along the arc.
pub fn circular_arc(c: CubicBez) -> Option<(Point, f64)> {
    let (d0, d3, chord) = (c.p1 - c.p0, c.p3 - c.p2, c.p3 - c.p0);
    let (l0, l3) = (d0.hypot(), d3.hypot());
    let usable = |v: f64| v.is_finite() && v != 0.0;
    if !usable(l0) || !usable(l3) || !usable(chord.hypot()) || d0.dot(chord) <= 0.0 || d3.dot(chord) <= 0.0 {
        return None;
    }
    // The ends' normals: p0 + s·n0 = p3 + u·n3.
    let (n0, n3) = (Vec2::new(-d0.y, d0.x), Vec2::new(-d3.y, d3.x));
    let den = n0.cross(n3);
    if den.abs() <= 1e-12 * l0 * l3 {
        return None;
    }
    let center = c.p0 + n0 * (chord.cross(n3) / den);
    let (r0, r3) = (c.p0.distance(center), c.p3.distance(center));
    let radius = (r0 + r3) / 2.0;
    if !center.is_finite() || !usable(radius) || (r0 - r3).abs() > RADIUS_TOL * radius {
        return None;
    }
    let (a, b) = (c.p0 - center, c.p3 - center);
    let turn = a.cross(b).abs().atan2(a.dot(b));
    if turn.is_nan() || turn <= 0.0 || turn > MAX_ARC {
        return None;
    }
    let handle = 4.0 / 3.0 * (turn / 4.0).tan() * radius;
    ((l0 - handle).abs() <= HANDLE_TOL * handle && (l3 - handle).abs() <= HANDLE_TOL * handle).then_some((center, radius))
}

/// One tooth of a curvature comb: it starts on the curve at `at` and ends at `tip`, along the
/// curve's normal on the side away from its center of curvature, `scale` times the curvature long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombTooth {
    pub at: Point,
    pub tip: Point,
    /// The first tooth of the comb, the first after a point or segment that has no tooth, or the
    /// first after the curve turns back on itself (a cusp between two teeth): a line through the
    /// tips starts again here.
    pub start: bool,
    /// The index of the segment the tooth sits on.
    pub segment: usize,
}

/// The most teeth a curvature comb draws in all.
pub const MAX_COMB_TEETH: usize = 20_000;

/// Does the direction `next` head back against the direction `previous`? A right angle
/// whose dot product rounds a little below zero does not count.
fn turns_back(previous: Vec2, next: Vec2) -> bool {
    let unit = |v: Vec2| {
        let v = v / v.x.abs().max(v.y.abs());
        v / v.hypot()
    };
    unit(previous).dot(unit(next)) < -1e-9
}

/// The curvature comb of `sp`: `samples` teeth on each segment (at least 2), evenly spaced in `t`
/// from 0 to 1, each `scale` times the signed curvature long ([`CombTooth`]). A straight segment
/// gives teeth of no length, its ends included. A point of a curved segment where it has no
/// direction (a handle drawn back onto its anchor) gives no tooth, and neither does a segment
/// with no length, a segment whose points are not finite, or a `scale` that is not finite. When
/// `samples` teeth on every segment would pass `max_teeth`, every segment gets 2 teeth, and when
/// that would still pass it, only every k-th segment gets teeth, spread along the whole subpath.
/// The line through the tips starts again wherever the path turns back on itself, at a straight
/// segment as at a curve.
pub fn curvature_comb(sp: &CurveRun, samples: usize, scale: f64, max_teeth: usize) -> Vec<CombTooth> {
    let n = sp.segment_count();
    if n == 0 || !scale.is_finite() || max_teeth < 2 {
        return vec![];
    }
    let per = if samples.max(2).saturating_mul(n) <= max_teeth { samples.max(2) } else { 2 };
    let stride = (per * n).div_ceil(max_teeth).max(1);
    let mut teeth = Vec::with_capacity((per * n / stride).min(max_teeth));
    let mut start = true;
    // The direction of the last curved tooth, carried across segments so that a cusp at an
    // anchor also starts a new line through the tips.
    let mut previous_direction: Option<Vec2> = None;
    for seg in (0..n).step_by(stride) {
        if stride > 1 {
            start = true;
            previous_direction = None;
        }
        let c = sp.segment(seg);
        if ![c.p0, c.p1, c.p2, c.p3].iter().all(|p| p.is_finite()) {
            start = true;
            previous_direction = None;
            continue;
        }
        let (d1, d2) = (c.deriv(), c.deriv().deriv());
        // The control polygon's length sets what counts as no speed.
        let size = (c.p1 - c.p0).hypot() + (c.p2 - c.p1).hypot() + (c.p3 - c.p2).hypot();
        let chord = c.p3 - c.p0;
        let line = sp.segment_is_line(seg) && chord.hypot() > 0.0;
        for i in 0..per {
            if teeth.len() >= max_teeth {
                return teeth;
            }
            let t = i as f64 / (per - 1) as f64;
            if line {
                // A line stored with its handles on its anchors has no speed at its ends, but a
                // direction and no curvature all along.
                // A line that turns back on the segment before it is a cusp at their anchor.
                let at = c.eval(t);
                start |= previous_direction.is_some_and(|previous| turns_back(previous, chord));
                previous_direction = Some(chord);
                if !at.is_finite() {
                    start = true;
                    continue;
                }
                teeth.push(CombTooth { at, tip: at, start, segment: seg });
                start = false;
                continue;
            }
            let (v, a) = (d1.eval(t).to_vec2(), d2.eval(t).to_vec2());
            let speed = v.hypot();
            if speed <= CUSP_SHARE * size || !speed.is_finite() {
                start = true;
                previous_direction = None;
                continue;
            }
            let k = v.cross(a) / (speed * speed * speed);
            let direction = v / speed;
            start |= previous_direction.is_some_and(|previous| turns_back(previous, direction));
            previous_direction = Some(direction);
            let normal = Vec2::new(-direction.y, direction.x);
            let at = c.eval(t);
            let tip = at - normal * (k * scale);
            if !at.is_finite() || !tip.is_finite() {
                start = true;
                previous_direction = None;
                continue;
            }
            teeth.push(CombTooth { at, tip, start, segment: seg });
            start = false;
        }
    }
    teeth
}

/// Does the line through the tips of `teeth`, the comb of `sp` ([`curvature_comb`]), close where
/// it starts: `sp` is closed, only segments with no length lie between its last tooth and its
/// first across the seam, the two sit on the same point, and the curve does not turn back on itself at its
/// first anchor. A comb that skips segments to keep to its budget does not close across the ones
/// it skipped at the end.
pub fn comb_closes(sp: &CurveRun, teeth: &[CombTooth]) -> bool {
    let (Some(first), Some(last)) = (teeth.first(), teeth.last()) else {
        return false;
    };
    let n = sp.segment_count();
    if !sp.closed || teeth.len() < 2 || first.at.distance(last.at) >= 1e-9 {
        return false;
    }
    // Only segments with no length may lie between the last tooth and the first across the seam.
    let no_length = |i: usize| start_direction(sp.segment(i)) == Vec2::ZERO;
    if !(last.segment + 1..n).chain(0..first.segment).all(no_length) {
        return false;
    }
    match ((0..n).rev().find(|&i| !no_length(i)), (0..n).find(|&i| !no_length(i))) {
        (Some(into), Some(out)) => {
            let (a, b) = (sp.segment(into), sp.segment(out));
            // A straight segment's chord, as `curvature_comb` uses it, when the chord has a length.
            let chord = |i: usize, c: CubicBez| Some(c.p3 - c.p0).filter(|v| sp.segment_is_line(i) && v.hypot() > 0.0);
            let a = chord(into, a).unwrap_or_else(|| end_direction(a));
            let b = chord(out, b).unwrap_or_else(|| start_direction(b));
            !turns_back(a, b)
        }
        _ => false,
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{Circle, Shape};

    fn circle_run(r: f64) -> CurveRun {
        CurveRun::from_bez_path(&Circle::new((0.0, 0.0), r).to_path(0.01)).remove(0)
    }

    #[test]
    fn a_circle_path_becomes_one_closed_run_of_four_segments() {
        let run = circle_run(50.0);
        assert!(run.closed);
        assert_eq!(run.segment_count(), 4, "{:?}", run.anchors.len());
    }

    #[test]
    fn the_curvature_circle_of_a_circle_is_that_circle() {
        let run = circle_run(50.0);
        for seg in 0..run.segment_count() {
            let c = curvature_circle_on(&run, seg, 0.5, false).unwrap();
            assert!((c.radius - 50.0).abs() < 1e-6, "{}", c.radius);
            assert!(c.center.distance(Point::ORIGIN) < 1e-6, "{:?}", c.center);
        }
    }

    #[test]
    fn a_straight_segment_has_no_circle() {
        let run = CurveRun::polyline(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0)], false);
        assert_eq!(curvature_circle_on(&run, 0, 0.5, false), Err(NoCircle::Straight));
    }

    #[test]
    fn a_corner_between_two_lines_has_no_circle() {
        let run = CurveRun::polyline(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(100.0, 100.0)], false);
        assert!(curvature_circle_on(&run, 0, 1.0, false).is_err());
    }

    #[test]
    fn the_comb_of_a_circle_has_even_teeth_as_long_as_the_curvature() {
        let run = circle_run(50.0);
        let teeth = curvature_comb(&run, 9, 1000.0, MAX_COMB_TEETH);
        assert_eq!(teeth.len(), 9 * run.segment_count());
        for t in &teeth {
            // Curvature 1/50 times scale 1000: each tooth is about 20 long (a circle drawn with
            // cubics is a hair off round, so its curvature varies a couple of percent), pointing
            // away from the centre.
            assert!((t.at.distance(t.tip) - 20.0).abs() < 1.0, "{}", t.at.distance(t.tip));
            assert!(t.tip.to_vec2().hypot() > t.at.to_vec2().hypot());
        }
    }

    #[test]
    fn a_straight_run_has_teeth_of_no_length() {
        let run = CurveRun::polyline(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0)], false);
        for t in curvature_comb(&run, 5, 1000.0, MAX_COMB_TEETH) {
            assert!(t.at.distance(t.tip) < 1e-9);
        }
    }

    #[test]
    fn bad_input_gives_nothing_instead_of_a_crash() {
        let run = CurveRun::polyline(&[Point::new(f64::NAN, 0.0), Point::new(100.0, 0.0)], false);
        let _ = curvature_comb(&run, 5, 1000.0, MAX_COMB_TEETH);
        assert!(curvature_comb(&circle_run(50.0), 5, f64::NAN, MAX_COMB_TEETH).is_empty());
        assert!(curvature_comb(&CurveRun::default(), 5, 1.0, MAX_COMB_TEETH).is_empty());
    }

    #[test]
    fn a_closed_circle_comb_closes() {
        let run = circle_run(50.0);
        let teeth = curvature_comb(&run, 5, 1000.0, MAX_COMB_TEETH);
        assert!(comb_closes(&run, &teeth));
    }
}
