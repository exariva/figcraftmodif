//! Brush strokes on a path: Smear and Smudge. The nib (a circle of `radius` around a point) pushes the
//! outline it passes over. Only the stretch the nib reaches is drawn again; the rest of the path, and
//! every subpath out of reach, stays exactly as it was.
//!
//! Ported from TraceDraw's `effects.rs` (tracedraw/tracedraw, MIT OR Apache-2.0). TraceDraw merges the
//! rebuilt curves with its own curve fitter; here the points are thinned out before the curve is drawn
//! through them ([`reduced`]), because the general fitter in kurbo panics on the sharp hairpins a smudge
//! makes at the tip of a tongue.

use kurbo::{BezPath, PathEl, PathSeg, Point, Rect, Shape as _, Vec2};

/// How far past the nib's edge a brush's rebuilt stretch runs, as a share of the nib: the points there
/// do not move, so the rebuilt stretch joins the kept curve smoothly.
const REACH_MARGIN: f64 = 0.25;
/// A piece of a segment out of reach shorter than this share of the reach is rebuilt along with the
/// piece in reach, so a stroke does not leave a node at every step.
const LEFTOVER_SHARE: f64 = 1.5;
/// How far from the line between its neighbours a point of a rebuilt stretch may lie and still be taken
/// out, so a stroke leaves a handful of nodes, not one every few units.
const REDUCE_TOLERANCE: f64 = 0.1;
/// The most points one stretch is measured into (a guard against a huge path or a tiny nib).
const MAX_SAMPLES: usize = 4096;
/// Points closer than this are one point: a curve through two almost equal points has a segment of next
/// to no length.
const MIN_GAP: f64 = 1e-3;

/// The share of the nib, from its centre, that Smudge carries whole.
const SMUDGE_CORE: f64 = 0.5;
/// How far the nib goes in one of Smudge's small moves, as a share of its radius. The carried share
/// falls from all to nothing over half the radius, so a move of an eighth of the radius shifts
/// neighbouring points by at most three eighths of their distance: the outline never folds over itself.
const SMUDGE_STEP: f64 = 0.125;
/// How far behind the nib's centre, as a share of its radius, Smudge's push eases out.
const SMUDGE_BEHIND: f64 = 0.1;
/// How many small moves one call makes at most (a longer move is made in longer steps).
const SMUDGE_MAX_STEPS: usize = 2048;

/// Each subpath of `path` with whether it is closed.
pub(crate) fn subpaths(path: &BezPath) -> Vec<(BezPath, bool)> {
    let mut out = Vec::new();
    let mut cur = BezPath::new();
    let mut closed = false;
    for el in path.elements() {
        match el {
            PathEl::MoveTo(_) => {
                if !cur.elements().is_empty() {
                    out.push((std::mem::take(&mut cur), closed));
                }
                closed = false;
                cur.push(*el);
            }
            PathEl::ClosePath => {
                closed = true;
                cur.push(*el);
            }
            _ => cur.push(*el),
        }
    }
    if !cur.elements().is_empty() {
        out.push((cur, closed));
    }
    out
}

/// `points` without those that lie within [`MIN_GAP`] of the one kept before them, and without any that
/// is not a number. The last point stays as it is, so a stretch still joins the outline it was cut from
/// exactly.
fn distinct(points: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        let far_enough = match out.last() {
            Some(q) => (*p - *q).hypot() >= MIN_GAP,
            None => true,
        };
        if far_enough && p.is_finite() {
            out.push(*p);
        }
    }
    if let (Some(last), Some(kept)) = (points.last(), out.last_mut()) {
        if last.is_finite() {
            *kept = *last;
        }
    }
    out
}

/// How far `p` is from the segment `a` to `b`.
fn distance_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let len2 = ab.hypot2();
    if len2 < 1e-18 {
        return (p - a).hypot();
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    (p - (a + ab * t)).hypot()
}

/// `points` with those taken out that lie within `tolerance` of the line between the points
/// kept on either side of them (Ramer-Douglas-Peucker). The first and last point stay, and so does every
/// corner and tip. Unlike a general curve fitter this cannot fail on a hairpin.
fn reduced(points: &[Point], tolerance: f64) -> Vec<Point> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (pa, pb) = (points[a], points[b]);
        let mut worst = 0.0;
        let mut at = a;
        for (i, p) in points.iter().enumerate().take(b).skip(a + 1) {
            let d = distance_to_segment(*p, pa, pb);
            if d > worst {
                worst = d;
                at = i;
            }
        }
        if worst > tolerance && at > a {
            keep[at] = true;
            stack.push((a, at));
            stack.push((at, b));
        }
    }
    points.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| *p).collect()
}

/// A smooth curve through `points` once the ones that add nothing (within `tolerance`) are taken out.
fn smoothed(points: &[Point], closed: bool, tolerance: f64) -> BezPath {
    smooth_path(&reduced(points, tolerance), closed)
}

/// Straight segments through the points.
fn polyline_path(points: &[Point], closed: bool) -> BezPath {
    let mut path = BezPath::new();
    for (i, p) in points.iter().enumerate() {
        if i == 0 {
            path.move_to(*p);
        } else {
            path.line_to(*p);
        }
    }
    if closed && points.len() > 2 {
        path.close_path();
    }
    path
}

/// A smooth cubic curve through the points (Catmull-Rom converted to Bezier). A closed curve wraps
/// around, with the tangents running on through the join. A closing point equal to the first is dropped.
fn smooth_path(points: &[Point], closed: bool) -> BezPath {
    let distinct = distinct(points);
    let mut pts: &[Point] = &distinct;
    if closed && pts.len() > 3 {
        if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
            if (*first - *last).hypot() < MIN_GAP {
                pts = &pts[..pts.len() - 1];
            }
        }
    }
    let n = pts.len();
    if n < 3 {
        return polyline_path(pts, closed);
    }
    let mut path = BezPath::new();
    path.move_to(pts[0]);
    let get = |i: isize| -> Point {
        let idx = if closed { i.rem_euclid(n as isize) as usize } else { i.clamp(0, n as isize - 1) as usize };
        pts[idx]
    };
    let segments = if closed { n } else { n - 1 };
    // The tangent at a point runs from the point before to the one after, and the handles along it are
    // a third of the segment long, so a long segment next to a short one neither overshoots nor flattens.
    let handle = |from: Point, along: Vec2, len: f64| -> Point {
        let l = along.hypot();
        if l < 1e-12 { from } else { from + along * (len / (3.0 * l)) }
    };
    for i in 0..segments {
        let p0 = get(i as isize - 1);
        let p1 = get(i as isize);
        let p2 = get(i as isize + 1);
        let p3 = get(i as isize + 2);
        let len = (p2 - p1).hypot();
        let c1 = handle(p1, p2 - p0, len);
        let c2 = handle(p2, p1 - p3, len);
        path.curve_to(c1, c2, p2);
    }
    if closed {
        path.close_path();
    }
    path
}

/// Flatten `path` and insert points so no segment is longer than `max_len`.
fn densify(path: &BezPath, max_len: f64) -> Vec<Point> {
    let mut pts: Vec<Point> = Vec::new();
    kurbo::flatten(path.elements().iter().copied(), 0.05, &mut |el| match el {
        PathEl::MoveTo(p) => {
            if pts.is_empty() {
                pts.push(p)
            }
        }
        PathEl::LineTo(p) => pts.push(p),
        _ => {}
    });
    let mut out = Vec::new();
    for w in pts.windows(2) {
        let len = (w[1] - w[0]).hypot();
        let n = if len.is_finite() { ((len / max_len.max(0.05)).ceil() as usize).clamp(1, MAX_SAMPLES) } else { 1 };
        for k in 0..n {
            out.push(w[0].lerp(w[1], k as f64 / n as f64));
        }
    }
    if let Some(l) = pts.last() {
        out.push(*l);
    }
    out
}

/// The pieces of `seg` by whether they lie within `reach` of `at`: the stretch within reach (one
/// piece, from the first place in reach to the last) and what lies before and after it, kept as it is.
fn pieces_in_reach(seg: PathSeg, at: Point, reach: f64) -> Vec<(PathSeg, bool)> {
    use kurbo::{ParamCurve as _, ParamCurveArclen as _};
    const SAMPLES: usize = 32;
    let inside = |t: f64| (seg.eval(t) - at).hypot() <= reach;
    let ts: Vec<f64> = (0..=SAMPLES).map(|k| k as f64 / SAMPLES as f64).collect();
    let first = ts.iter().position(|t| inside(*t));
    let last = ts.iter().rposition(|t| inside(*t));
    let (Some(a), Some(b)) = (first, last) else {
        return vec![(seg, false)];
    };
    // One sample out on each side, so the piece holds the crossing.
    let mut t0 = ts[a.saturating_sub(1)];
    let mut t1 = ts[(b + 1).min(SAMPLES)];
    // A leftover shorter than LEFTOVER_SHARE of the reach joins the touched piece: otherwise a stroke
    // that advances step by step leaves a cut node, and a sliver of the old curve, at every step.
    let min_leftover = reach * LEFTOVER_SHARE;
    if t0 > 0.0 && seg.subsegment(0.0..t0).arclen(0.1) < min_leftover {
        t0 = 0.0;
    }
    if t1 < 1.0 && seg.subsegment(t1..1.0).arclen(0.1) < min_leftover {
        t1 = 1.0;
    }
    let mut out = Vec::new();
    if t0 > 0.0 {
        out.push((seg.subsegment(0.0..t0), false));
    }
    out.push((seg.subsegment(t0..t1), true));
    if t1 < 1.0 {
        out.push((seg.subsegment(t1..1.0), false));
    }
    out
}

/// A brush stroke step on each stretch of `path` the nib (`radius` around `at`) reaches: each run of
/// segment pieces within the nib and a margin goes through `rebuild` (with whether it is a whole closed
/// subpath) and comes back in its place; the pieces out of reach, and the subpaths out of reach, stay
/// exactly as they were. A closed subpath touched in part starts from a piece out of reach, so a run
/// does not straddle its start.
fn brush_runs(path: &BezPath, at: Point, radius: f64, mut rebuild: impl FnMut(&BezPath, bool) -> BezPath) -> BezPath {
    use kurbo::ParamCurve as _;
    let reach = radius * (1.0 + REACH_MARGIN);
    let mut out = BezPath::new();
    for (sub, closed) in subpaths(path) {
        if !sub.bounding_box().inflate(reach, reach).contains(at) {
            out.extend(sub.elements().iter().copied());
            continue;
        }
        let mut pieces: Vec<(PathSeg, bool)> = sub.segments().flat_map(|seg| pieces_in_reach(seg, at, reach)).collect();
        if pieces.is_empty() {
            out.extend(sub.elements().iter().copied());
            continue;
        }
        let Some(first_free) = pieces.iter().position(|(_, touched)| !touched) else {
            // The whole subpath is within reach.
            let rebuilt = rebuild(&sub, closed);
            out.extend(rebuilt.elements().iter().copied());
            continue;
        };
        if !pieces.iter().any(|(_, touched)| *touched) {
            out.extend(sub.elements().iter().copied());
            continue;
        }
        if closed {
            pieces.rotate_left(first_free);
        }
        out.move_to(pieces[0].0.start());
        let mut i = 0;
        while i < pieces.len() {
            if !pieces[i].1 {
                out.push(pieces[i].0.as_path_el());
                i += 1;
                continue;
            }
            let mut run = BezPath::new();
            run.move_to(pieces[i].0.start());
            while i < pieces.len() && pieces[i].1 {
                run.push(pieces[i].0.as_path_el());
                i += 1;
            }
            let rebuilt = rebuild(&run, false);
            out.extend(rebuilt.elements().iter().filter(|e| !matches!(e, PathEl::MoveTo(_))).copied());
        }
        if closed {
            out.close_path();
        }
    }
    out
}

/// Push the points of the path within `radius` of `at` along `delta` (Smear): the nearer a point is to
/// the nib's centre, the more of `delta` it takes (`(1 - d / radius)^2`), so the outline bends smoothly
/// into the part that stays.
pub fn smear(path: &BezPath, at: Point, delta: Vec2, radius: f64) -> BezPath {
    let usable = at.is_finite() && delta.is_finite() && radius.is_finite() && radius > 0.0;
    if !usable {
        return path.clone();
    }
    brush_runs(path, at, radius, |run, closed| {
        let pts: Vec<Point> = densify(run, radius / 6.0)
            .into_iter()
            .map(|p| {
                let d = (p - at).hypot();
                if d < radius {
                    let w = 1.0 - d / radius;
                    p + delta * (w * w)
                } else {
                    p
                }
            })
            .collect();
        smoothed(&pts, closed, REDUCE_TOLERANCE)
    })
}

/// The turn (radians) past which [`twirl`] measures its points no closer: about twelve turns.
const TWIRL_MAX_ANGLE: f64 = 75.0;
/// How close the points Smooth works on are.
const SMOOTH_STEP: f64 = 0.5;
/// How far along the curve, as a share of the nib's radius, the stretch a point is eased towards
/// reaches on each side.
const SMOOTH_SPAN: f64 = 0.25;
/// How far a point goes towards the average of the stretch around it each step (times the nib's weight).
const SMOOTH_EASE: f64 = 0.75;
/// How far Attract and Repel's rebuilt curve may stray from the moved points: a step moves the curve only
/// a little, which a looser thinning would swallow.
const ATTRACT_TOLERANCE: f64 = 0.05;

/// Twirl: rotate the points of the path within `radius` of `at` by up to `angle` (radians), all of it at
/// the nib's centre and none at its edge. The stretch in reach is measured into points a sixth of the nib
/// apart for a small turn and closer the more it turns, so neighbours stay about as far apart once turned
/// and a big turn still comes back as a smooth spiral.
pub fn twirl(path: &BezPath, at: Point, angle: f64, radius: f64) -> BezPath {
    let usable = at.is_finite() && angle.is_finite() && radius.is_finite() && radius > 0.0 && angle.abs() > 1e-12;
    if !usable {
        return path.clone();
    }
    let spacing = radius / 6.0 / (1.0 + angle.abs().min(TWIRL_MAX_ANGLE));
    brush_runs(path, at, radius, |run, closed| {
        let pts: Vec<Point> = densify(run, spacing)
            .into_iter()
            .map(|p| {
                let v = p - at;
                let d = v.hypot();
                if d < radius {
                    let a = angle * (1.0 - d / radius);
                    at + Vec2::new(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos())
                } else {
                    p
                }
            })
            .collect();
        smoothed(&pts, closed, REDUCE_TOLERANCE)
    })
}

/// Smooth: the stretch of the curve within the nib's reach is measured into close points, each eased
/// towards the middle of its neighbours by the nib's weight (full at the centre, none at the edge; the ends
/// stay put) times `strength` (0 to 1), so jags and wobbles melt away a little with every step of the
/// stroke. The points that matter within `tolerance` are kept and a smooth curve is drawn through them. The
/// rest of the curve is exactly as it was.
pub fn smooth(path: &BezPath, at: Point, radius: f64, tolerance: f64, strength: f64) -> BezPath {
    let usable = at.is_finite() && radius.is_finite() && radius > 0.0 && tolerance.is_finite() && strength.is_finite() && strength > 0.0;
    if !usable {
        return path.clone();
    }
    let tolerance = tolerance.max(1e-3);
    let ease = SMOOTH_EASE * strength.min(1.0);
    brush_runs(path, at, radius, |run, closed| {
        let mut pts = densify(run, SMOOTH_STEP);
        let n = pts.len();
        if n < 3 {
            return run.clone();
        }
        let weight = |p: Point| (1.0 - (p - at).hypot() / radius).clamp(0.0, 1.0);
        let w: Vec<f64> = pts.iter().map(|p| weight(*p)).collect();
        // Each point goes towards the average of the stretch around it (a span of the nib's size, nearer
        // points counting more), by the nib's weight at the point.
        let span = (((radius * SMOOTH_SPAN) / SMOOTH_STEP).ceil().max(1.0) as usize).min(n - 1);
        let before = pts.clone();
        for i in 0..n {
            if w[i] <= 0.0 || (!closed && (i == 0 || i == n - 1)) {
                continue;
            }
            let mut sum = Vec2::ZERO;
            let mut total = 0.0;
            for k in 0..=span {
                let share = 1.0 - k as f64 / (span + 1) as f64;
                let both = if k == 0 { 1 } else { 2 };
                for side in 0..both {
                    let j = if closed {
                        if side == 0 { (i + k) % n } else { (i + n - k) % n }
                    } else if side == 0 {
                        (i + k).min(n - 1)
                    } else {
                        i.saturating_sub(k)
                    };
                    sum += before[j].to_vec2() * share;
                    total += share;
                }
            }
            if total <= 0.0 {
                continue;
            }
            let mean = (sum / total).to_point();
            pts[i] = before[i] + (mean - before[i]) * (ease * w[i]);
        }
        smoothed(&pts, closed, tolerance * 0.5)
    })
}

/// Attract and Repel: the stretch of the curve within the nib's reach is measured into points (a twelfth of
/// the nib apart), each moved straight towards (`dose` above 0, Attract) or away from (`dose` below 0,
/// Repel) the nib's centre, by the same rule in every direction. `dose` runs from 0 (no change) to 1 (the
/// whole effect). With `f` the size of the dose, `w = 1 - d / radius` and the weight easing smoothly to
/// nothing at the nib's edge, `s = w^2 (3 - 2 w)`, a point `d` from the centre goes to `d (1 - f s)` for
/// Attract (never past the centre) and to `d + f s (radius - d) / 2` for Repel (at most half the nib out,
/// never past the nib's edge). Both keep the order of the points along every ray from the centre, so the
/// outline never folds over.
pub fn attract(path: &BezPath, at: Point, radius: f64, dose: f64) -> BezPath {
    if !(at.is_finite() && dose.is_finite() && radius.is_finite() && radius > 0.0) || dose.abs() < 1e-12 {
        return path.clone();
    }
    let f = dose.abs().min(1.0);
    let pull = dose > 0.0;
    let moved = |p: Point| -> Point {
        let v = p - at;
        let d = v.hypot();
        if d >= radius || d < 1e-9 {
            return p;
        }
        let w = 1.0 - d / radius;
        let s = w * w * (3.0 - 2.0 * w);
        let to = if pull { d * (1.0 - f * s) } else { d + f * s * (radius - d) / 2.0 };
        at + v * (to / d)
    };
    brush_runs(path, at, radius, |run, closed| {
        let pts: Vec<Point> = densify(run, radius / 12.0).into_iter().map(moved).collect();
        smoothed(&pts, closed, ATTRACT_TOLERANCE)
    })
}

/// Smudge: the nib (`radius`) goes from `from` to `to` and carries the outline under it along. The
/// points within half the radius of the nib's centre go all the way with it (times `pressure`, 0 to 1),
/// so a stroke draws the outline out into a tongue as wide as that core; from there to the nib's edge
/// the carried share eases to nothing, so the tongue's sides run smoothly into the outline that stayed.
///
/// The move is made in small moves of an eighth of the radius, each from the outline the one before
/// left, whatever the distance between `from` and `to`, so a quick stroke gives the same outline as a
/// slow one. The outline behind the nib at the start of a stroke stays where it is.
pub fn smudge(path: &BezPath, from: Point, to: Point, radius: f64, pressure: f64) -> BezPath {
    smudge_way(path, from, to, radius, pressure, false)
}

/// Smudge on the way back: a move of a stroke that turns back against the way it went out (see
/// [`smudge`]). The outline the stroke drew out is behind the nib's centre now, and it comes back with
/// the nib, so pushing an edge out and dragging back over the same path in one stroke brings it back
/// near where it was.
pub fn smudge_back(path: &BezPath, from: Point, to: Point, radius: f64, pressure: f64) -> BezPath {
    smudge_way(path, from, to, radius, pressure, true)
}

fn smudge_way(path: &BezPath, from: Point, to: Point, radius: f64, pressure: f64, back: bool) -> BezPath {
    let delta = to - from;
    let len = delta.hypot();
    let usable = from.is_finite() && to.is_finite() && radius.is_finite() && radius > 0.0 && pressure.is_finite() && pressure > 0.0 && len > 1e-9;
    if !usable {
        return path.clone();
    }
    let pressure = pressure.min(1.0);
    let steps = ((len / (radius * SMUDGE_STEP)).ceil() as usize).clamp(1, SMUDGE_MAX_STEPS);
    let step = delta / steps as f64;
    let max_len = radius / 8.0;
    let core = radius * SMUDGE_CORE;
    let carried = |d: f64| -> f64 {
        if d <= core {
            1.0
        } else if d >= radius {
            0.0
        } else {
            let u = (radius - d) / (radius - core);
            u * u * (3.0 - 2.0 * u)
        }
    };
    // The nib pushes what lies before it: the outline behind its centre stays where it is, easing in
    // over a tenth of the radius, so a stroke from inside a shape draws its edge out and one from
    // outside dents it, and the rest of the object is not dragged along.
    let dir = delta / len;
    let ahead = |along: f64| -> f64 {
        let fade = radius * SMUDGE_BEHIND;
        if back || along >= 0.0 {
            1.0
        } else if along <= -fade {
            0.0
        } else {
            let u = (along + fade) / fade;
            u * u * (3.0 - 2.0 * u)
        }
    };
    // The stretch the nib passes over: a circle round the middle of the move that holds the nib at both ends.
    let middle = from.midpoint(to);
    brush_runs(path, middle, radius + len / 2.0, |run, closed| {
        let mut pts = sampled(run, max_len);
        for k in 0..steps {
            // The sides of the tongue stretch as its end goes on: keep their points close, every few moves.
            if k > 0 && k % 4 == 0 {
                pts = spaced(&pts, max_len);
            }
            let c = from + step * k as f64;
            // The front that pushes goes as far as the pressure lets the outline follow.
            let front = from + step * (k as f64 * pressure);
            let reach = Rect::from_points(c, c).inflate(radius, radius);
            for q in &mut pts {
                if reach.contains(q.at) {
                    let w = carried((q.at - c).hypot()) * ahead((q.at - front).dot(dir));
                    if w > 0.0 {
                        q.at += step * (w * pressure);
                        q.moved = true;
                    }
                }
            }
        }
        rebuild_moved(run, &pts, closed)
    })
}

/// A point of a stretch Smudge works on: where it is, where it lay on the stretch (segment and
/// parameter, for the points sampled from it), and whether the nib moved it.
#[derive(Clone, Copy)]
struct Carried {
    at: Point,
    on: Option<(usize, f64)>,
    moved: bool,
}

/// Points along `run`'s segments no more than about `max_len` apart, each with the segment and
/// parameter it lies at, the end included.
fn sampled(run: &BezPath, max_len: f64) -> Vec<Carried> {
    use kurbo::{ParamCurve as _, ParamCurveArclen as _};
    let segs: Vec<PathSeg> = run.segments().collect();
    let mut out = Vec::new();
    for (i, seg) in segs.iter().enumerate() {
        let len = seg.arclen(0.01);
        let n = if len.is_finite() { ((len / max_len.max(0.05)).ceil() as usize).clamp(1, MAX_SAMPLES) } else { 1 };
        for k in 0..n {
            let t = k as f64 / n as f64;
            out.push(Carried { at: seg.eval(t), on: Some((i, t)), moved: false });
        }
    }
    if let Some(last) = segs.last() {
        out.push(Carried { at: last.end(), on: Some((segs.len() - 1, 1.0)), moved: false });
    }
    out
}

/// `run` with only the stretch of `pts` the nib moved drawn again as smooth curves: the outline before
/// the first point it moved and after the last stays exactly as it was.
fn rebuild_moved(run: &BezPath, pts: &[Carried], closed: bool) -> BezPath {
    use kurbo::ParamCurve as _;
    let all = |pts: &[Carried]| pts.iter().map(|q| q.at).collect::<Vec<_>>();
    let (Some(first), Some(last)) = (pts.iter().position(|q| q.moved), pts.iter().rposition(|q| q.moved)) else {
        return run.clone();
    };
    // The points the curve is held at: the last sampled point before the moved stretch and the first after it.
    let a = (0..first).rev().find(|&i| pts.get(i).is_some_and(|q| q.on.is_some()));
    let b = (last + 1..pts.len()).find(|&i| pts.get(i).is_some_and(|q| q.on.is_some()));
    let (Some(a), Some(b)) = (a, b) else {
        // The nib moved an end of the stretch: it is all drawn again.
        return smoothed(&all(pts), closed, REDUCE_TOLERANCE);
    };
    let segs: Vec<PathSeg> = run.segments().collect();
    let (Some((ia, ta)), Some((ib, tb))) = (pts.get(a).and_then(|q| q.on), pts.get(b).and_then(|q| q.on)) else {
        return run.clone();
    };
    let mut out = BezPath::new();
    let Some(start) = segs.first().map(|s| s.start()) else {
        return run.clone();
    };
    out.move_to(start);
    for seg in segs.iter().take(ia) {
        out.push(seg.as_path_el());
    }
    if ta > 0.0 {
        if let Some(seg) = segs.get(ia) {
            out.push(seg.subsegment(0.0..ta).as_path_el());
        }
    }
    let middle = smoothed(&all(&pts[a..=b]), false, REDUCE_TOLERANCE);
    out.extend(middle.elements().iter().filter(|e| !matches!(e, PathEl::MoveTo(_))).copied());
    if tb < 1.0 {
        if let Some(seg) = segs.get(ib) {
            out.push(seg.subsegment(tb..1.0).as_path_el());
        }
    }
    for seg in segs.iter().skip(ib + 1) {
        out.push(seg.as_path_el());
    }
    if closed {
        out.close_path();
    }
    out
}

/// `pts` with points put in so that no two neighbours are more than `max_len` apart (the new ones lie
/// on no segment of the stretch and count as moved when either neighbour was).
fn spaced(pts: &[Carried], max_len: f64) -> Vec<Carried> {
    let max_len = max_len.max(0.05);
    let mut out = Vec::with_capacity(pts.len());
    for w in pts.windows(2) {
        let len = (w[1].at - w[0].at).hypot();
        let n = if len.is_finite() { ((len / max_len).ceil() as usize).clamp(1, MAX_SAMPLES) } else { 1 };
        out.push(w[0]);
        for k in 1..n {
            out.push(Carried { at: w[0].at.lerp(w[1].at, k as f64 / n as f64), on: None, moved: w[0].moved || w[1].moved });
        }
    }
    if let Some(l) = pts.last() {
        out.push(*l);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> BezPath {
        Rect::new(x0, y0, x1, y1).to_path(0.01)
    }

    fn line(a: Point, b: Point) -> BezPath {
        let mut p = BezPath::new();
        p.move_to(a);
        p.line_to(b);
        p
    }

    /// The brushes change only the subpaths the nib reaches, and keep closed ones closed.
    #[test]
    fn brushes_touch_only_the_subpaths_they_reach() {
        let mut two = rect(0.0, 0.0, 10.0, 10.0);
        let far = rect(100.0, 0.0, 110.0, 10.0);
        two.extend(far.elements().iter().copied());
        let at = Point::new(10.0, 5.0);
        for out in [smear(&two, at, Vec2::new(3.0, 0.0), 4.0), smudge(&two, Point::new(8.0, 5.0), Point::new(14.0, 5.0), 4.0, 1.0)] {
            let subs = subpaths(&out);
            assert_eq!(subs.len(), 2);
            assert!(subs.iter().all(|(_, closed)| *closed));
            assert_eq!(subs[1].0.elements(), far.elements(), "the subpath out of reach is untouched");
            assert_ne!(subs[0].0.elements(), rect(0.0, 0.0, 10.0, 10.0).elements(), "the one in reach changed");
        }
    }

    /// Smear moves the outline by at most the stroke's own move, and leaves what is out of reach alone.
    #[test]
    fn smear_pushes_the_outline_by_no_more_than_the_move() {
        let path = line(Point::new(0.0, 0.0), Point::new(100.0, 0.0));
        let out = smear(&path, Point::new(50.0, 0.0), Vec2::new(0.0, 10.0), 20.0);
        let bb = out.bounding_box();
        assert!(bb.y1 > 8.0 && bb.y1 < 11.0, "pushed up to the move: {bb:?}");
        assert!(bb.y0 > -0.5, "nothing goes the other way: {bb:?}");
        let (first, last) = (out.elements().first(), out.elements().last());
        assert!(matches!(first, Some(PathEl::MoveTo(p)) if p.distance(Point::new(0.0, 0.0)) < 1e-6));
        let end = match last {
            Some(PathEl::LineTo(p)) | Some(PathEl::CurveTo(_, _, p)) => *p,
            _ => Point::new(f64::NAN, f64::NAN),
        };
        assert!(end.distance(Point::new(100.0, 0.0)) < 1e-6, "the far end stays: {end:?}");
    }

    /// Smudge drags an edge out past where it was, and keeps the shape one closed subpath.
    #[test]
    fn smudge_draws_an_edge_out() {
        let path = rect(0.0, 0.0, 100.0, 100.0);
        let out = smudge(&path, Point::new(90.0, 50.0), Point::new(130.0, 50.0), 30.0, 1.0);
        let bb = out.bounding_box();
        assert!(bb.x1 > 110.0, "the edge went out: {bb:?}");
        assert!(bb.x0 > -1e-6 && bb.y0 > -1e-6 && bb.y1 < 101.0, "the rest stayed: {bb:?}");
        let subs = subpaths(&out);
        assert_eq!(subs.len(), 1);
        assert!(subs[0].1);
    }

    /// A stroke that goes nowhere, or a nib of no size, leaves the path as it was.
    #[test]
    fn unusable_input_leaves_the_path_alone() {
        let path = rect(0.0, 0.0, 10.0, 10.0);
        let p = Point::new(5.0, 5.0);
        assert_eq!(smudge(&path, p, p, 4.0, 1.0).elements(), path.elements());
        assert_eq!(smudge(&path, p, Point::new(9.0, 5.0), 0.0, 1.0).elements(), path.elements());
        assert_eq!(smudge(&path, p, Point::new(9.0, 5.0), 4.0, f64::NAN).elements(), path.elements());
        assert_eq!(smear(&path, p, Vec2::new(1.0, 0.0), 0.0).elements(), path.elements());
    }

    /// Twirl turns the outline round the nib's centre and leaves what is out of reach, and both ends, alone.
    #[test]
    fn twirl_turns_the_outline_round_the_centre() {
        let path = line(Point::new(0.0, 0.0), Point::new(100.0, 0.0));
        let out = twirl(&path, Point::new(50.0, 0.0), std::f64::consts::FRAC_PI_2, 20.0);
        let bb = out.bounding_box();
        assert!(bb.y1 > 2.0 || bb.y0 < -2.0, "the line was turned: {bb:?}");
        let (first, last) = (out.elements().first(), out.elements().last());
        assert!(matches!(first, Some(PathEl::MoveTo(p)) if p.distance(Point::new(0.0, 0.0)) < 1e-6));
        let end = match last {
            Some(PathEl::LineTo(p)) | Some(PathEl::CurveTo(_, _, p)) => *p,
            _ => Point::new(f64::NAN, f64::NAN),
        };
        assert!(end.distance(Point::new(100.0, 0.0)) < 1e-6, "the far end stays: {end:?}");
        // No turn, or no nib: no change.
        assert_eq!(twirl(&path, Point::new(50.0, 0.0), 0.0, 20.0).elements(), path.elements());
        assert_eq!(twirl(&path, Point::new(50.0, 0.0), 1.0, 0.0).elements(), path.elements());
    }

    /// Attract draws the outline towards the nib's centre (never past it), Repel pushes it away.
    #[test]
    fn attract_pulls_and_repel_pushes() {
        let path = line(Point::new(0.0, 0.0), Point::new(100.0, 0.0));
        let centre = Point::new(50.0, 5.0);
        let pulled = attract(&path, centre, 20.0, 1.0).bounding_box();
        assert!(pulled.y1 > 0.5 && pulled.y1 <= 5.0 + 0.05, "pulled up towards the centre, not past it: {pulled:?}");
        assert!(pulled.y0 > -0.05, "nothing goes the other way: {pulled:?}");
        let pushed = attract(&path, centre, 20.0, -1.0).bounding_box();
        assert!(pushed.y0 < -0.5, "pushed away from the centre: {pushed:?}");
        assert!(pushed.y1 < 0.05, "nothing goes towards it: {pushed:?}");
        assert_eq!(attract(&path, centre, 20.0, 0.0).elements(), path.elements());
    }

    /// Smooth shortens a zigzag under the nib and leaves what is out of reach alone.
    #[test]
    fn smooth_melts_a_zigzag() {
        let mut zig = BezPath::new();
        zig.move_to(Point::new(0.0, 0.0));
        for i in 1..=20 {
            zig.line_to(Point::new(i as f64 * 5.0, if i % 2 == 0 { 0.0 } else { 6.0 }));
        }
        let out = smooth(&zig, Point::new(50.0, 3.0), 40.0, 0.2, 1.0);
        assert!(out.perimeter(0.1) < zig.perimeter(0.1) * 0.95, "the wobble melted");
        let none = smooth(&zig, Point::new(50.0, 3.0), 40.0, 0.2, 0.0);
        assert_eq!(none.elements(), zig.elements(), "no strength, no change");
        let far = smooth(&zig, Point::new(5000.0, 3.0), 40.0, 0.2, 1.0);
        assert_eq!(far.elements(), zig.elements(), "out of reach, no change");
    }

    /// The brushes keep a tiny shape in one piece.
    #[test]
    fn brushes_take_awkward_shapes() {
        let tiny = rect(0.0, 0.0, 3.0, 2.0);
        let c = Point::new(1.5, 1.0);
        for out in [twirl(&tiny, c, 3.0, 2.0), smooth(&tiny, c, 2.0, 0.1, 1.0), attract(&tiny, c, 2.0, 1.0), attract(&tiny, c, 2.0, -1.0)] {
            assert!(out.bounding_box().is_finite());
            assert!(!out.elements().is_empty());
        }
    }
}
