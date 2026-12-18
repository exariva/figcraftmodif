//! The Roughen brush: a drag over an outline makes its edge jagged, thorny, petalled or crumpled where the
//! nib went. Unlike the other brushes it is not worked out step by step: the whole stroke is worked out from
//! the outline as it was when the stroke began (`base`) and every place the nib has been (`centers`), so
//! going over the same place again, or holding still, gives the same edge, and a stroke adds at most one node
//! per `spacing` of the stretch it covered, however long it lasts.
//!
//! Ported from TraceDraw's `effects.rs` (tracedraw/tracedraw, MIT OR Apache-2.0). TraceDraw repairs an
//! outline that crosses itself with its own boolean code; this crate has none, so [`roughen_pieces`] returns
//! the subpaths with a flag for the ones the stroke made jagged and the caller repairs them (the engine uses
//! `figcraft_pathops`; see [`crosses_itself`]).

use std::collections::HashMap;

use kurbo::{BezPath, ParamCurve as _, ParamCurveArclen as _, ParamCurveDeriv as _, PathEl, PathSeg, Point, Rect, Shape as _, Vec2};

use crate::brush::subpaths;

/// The most points a stroke pushes along a path, whatever the spacing (a guard against a huge path and a tiny
/// spacing).
const MAX_PUSHES: f64 = 20_000.0;

/// The edge the Roughen brush makes where the nib goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RoughEdge {
    /// Spikes in and out at random, joined by straight lines.
    #[default]
    Jagged,
    /// Sharp points sticking out of the shape, every other point pushed out and the ones between left on
    /// the outline.
    Thorns,
    /// Points pulled into the shape with round lobes between them that come back out to the outline, as
    /// the edge of a petal or a doily.
    Petals,
    /// Soft waves in and out at random, the outline staying smooth.
    Crumple,
}

impl RoughEdge {
    /// Every edge, in the order a bar lists them.
    pub const ALL: [RoughEdge; 4] = [RoughEdge::Jagged, RoughEdge::Thorns, RoughEdge::Petals, RoughEdge::Crumple];

    /// The name shown for the edge.
    pub fn label(self) -> &'static str {
        match self {
            RoughEdge::Jagged => "Jagged",
            RoughEdge::Thorns => "Thorns",
            RoughEdge::Petals => "Petals",
            RoughEdge::Crumple => "Crumple",
        }
    }

    /// The name the edge goes by in commands.
    pub fn id(self) -> &'static str {
        match self {
            RoughEdge::Jagged => "jagged",
            RoughEdge::Thorns => "thorns",
            RoughEdge::Petals => "petals",
            RoughEdge::Crumple => "crumple",
        }
    }

    /// The edge with that name.
    pub fn from_id(id: &str) -> Option<RoughEdge> {
        RoughEdge::ALL.into_iter().find(|e| e.id() == id)
    }
}

/// A subpath flattened into points with the arc length up to each, so a place a given length along it is
/// quick to find.
struct Polyline {
    pts: Vec<Point>,
    at: Vec<f64>,
    closed: bool,
}

impl Polyline {
    fn of(sub: &BezPath, closed: bool) -> Self {
        let mut pts: Vec<Point> = Vec::new();
        kurbo::flatten(sub.elements().iter().copied(), 0.01, &mut |el| match el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => pts.push(p),
            _ => {}
        });
        if closed {
            if let (Some(a), Some(b)) = (pts.first().copied(), pts.last().copied()) {
                if (a - b).hypot() > 1e-12 {
                    pts.push(a);
                }
            }
        }
        let mut at = Vec::with_capacity(pts.len());
        let mut s = 0.0;
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                s += (*p - pts[i - 1]).hypot();
            }
            at.push(s);
        }
        Polyline { pts, at, closed }
    }

    fn len(&self) -> f64 {
        self.at.last().copied().unwrap_or(0.0)
    }

    /// The place `s` along (wrapped round on a closed subpath, held to the ends on an open one).
    fn point(&self, s: f64) -> Option<Point> {
        let len = self.len();
        if self.pts.len() < 2 || len <= 1e-12 {
            return None;
        }
        let s = if self.closed { s.rem_euclid(len) } else { s.clamp(0.0, len) };
        let i = self.at.partition_point(|a| *a <= s).clamp(1, self.pts.len() - 1);
        let (a, b) = (self.at[i - 1], self.at[i]);
        let f = if b - a > 1e-12 { (s - a) / (b - a) } else { 0.0 };
        Some(self.pts[i - 1].lerp(self.pts[i], f))
    }

    /// The way the subpath runs at `s`: from the last place before it to the first place after it that lie
    /// `reach` away from it in a straight line (on a jagged stretch the length along the outline says little
    /// about how far it has got). `None` where the subpath never gets that far, or that gives no direction.
    fn direction(&self, s: f64, reach: f64) -> Option<Vec2> {
        let p = self.point(s)?;
        let len = self.len();
        let n = self.pts.len();
        if n < 2 {
            return None;
        }
        let i = self.at.partition_point(|a| *a <= s.clamp(0.0, len)).clamp(1, n - 1);
        let far = |q: &Point| (*q - p).hypot() >= reach;
        let step = |k: usize, fwd: bool| -> Option<usize> {
            if fwd {
                if k + 1 < n {
                    Some(k + 1)
                } else if self.closed {
                    Some(1)
                } else {
                    None
                }
            } else if k > 0 {
                Some(k - 1)
            } else if self.closed {
                Some(n.saturating_sub(2))
            } else {
                None
            }
        };
        let mut ahead = None;
        let mut k = i;
        for _ in 0..n {
            if far(&self.pts[k]) {
                ahead = Some(self.pts[k]);
                break;
            }
            k = step(k, true)?;
        }
        let mut behind = None;
        let mut k = i - 1;
        for _ in 0..n {
            if far(&self.pts[k]) {
                behind = Some(self.pts[k]);
                break;
            }
            k = step(k, false)?;
        }
        let v = ahead? - behind?;
        (v.hypot() > 1e-9).then_some(v)
    }
}

/// The subpaths of `base` made rough where the nib (`radius`) went, each with whether the stroke made it
/// jagged (closed subpaths only). `centers` are the places the nib has been. Points `spacing` apart along
/// each subpath, counted from its start, are pushed off the curve along its normal by up to `amount` times
/// the nib's weight there (`1 - d / radius` from the nearest nib on the way); the nodes stay where they are.
/// Between pushed points the outline runs in straight lines (Jagged, Thorns), in lobes (Petals) or smoothly
/// (Crumple); the rest keeps its segments exactly, nodes and handles included.
///
/// The result can cross itself where a spike is pushed in on a tight bend: see [`crosses_itself`].
pub fn roughen_pieces(base: &BezPath, centers: &[Point], radius: f64, amount: f64, spacing: f64, edge: RoughEdge) -> Vec<(BezPath, bool)> {
    let untouched = || subpaths(base).into_iter().map(|(p, _)| (p, false)).collect::<Vec<_>>();
    let mut spacing = if spacing.is_finite() { spacing.max(0.05) } else { 1.0 };
    let centers: Vec<Point> = centers.iter().copied().filter(|c| c.is_finite()).collect();
    let usable = radius.is_finite() && radius > 0.0 && amount.is_finite() && amount.abs() > 1e-12;
    let Some(reach) =
        centers.iter().map(|c| Rect::from_points(*c, *c)).reduce(|a, b| a.union(b)).filter(|_| usable).map(|r| r.inflate(radius, radius))
    else {
        return untouched();
    };
    let total: f64 = base.segments().map(|s| s.arclen(0.5)).filter(|l| l.is_finite()).sum();
    spacing = spacing.max(total / MAX_PUSHES);
    let meets = |b: Rect| b.x0 <= reach.x1 && reach.x0 <= b.x1 && b.y0 <= reach.y1 && reach.y0 <= b.y1;
    // The places in cells a nib wide, so a point looks only at the places of its own cell and the eight
    // around it: a long stroke's steps stay quick.
    let cell_of = |p: Point| ((p.x / radius).floor() as i64, (p.y / radius).floor() as i64);
    let mut cells: HashMap<(i64, i64), Vec<Point>> = HashMap::new();
    for c in &centers {
        cells.entry(cell_of(*c)).or_default().push(*c);
    }
    let weight = |p: Point| -> f64 {
        let (cx, cy) = cell_of(p);
        let mut best: f64 = 0.0;
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(list) = cells.get(&(cx + dx, cy + dy)) {
                    for c in list {
                        best = best.max(1.0 - (p - *c).hypot() / radius);
                    }
                }
            }
        }
        best
    };
    // The nearest nib's centre to a place.
    let nearest = |p: Point| -> Point { centers.iter().copied().min_by(|a, b| (p - *a).hypot2().total_cmp(&(p - *b).hypot2())).unwrap_or(p) };
    // Whether a place lies within a nib of the box `b`.
    let near = |b: Rect| -> bool {
        let (x0, y0) = cell_of(Point::new(b.x0 - radius, b.y0 - radius));
        let (x1, y1) = cell_of(Point::new(b.x1 + radius, b.y1 + radius));
        if (x1 - x0 + 1).saturating_mul(y1 - y0 + 1) > cells.len() as i64 {
            return cells.keys().any(|(x, y)| (x0..=x1).contains(x) && (y0..=y1).contains(y));
        }
        (x0..=x1).any(|x| (y0..=y1).any(|y| cells.contains_key(&(x, y))))
    };
    let tangent = |seg: &PathSeg, t: f64| -> Vec2 {
        let v = match seg {
            PathSeg::Line(l) => l.p1 - l.p0,
            PathSeg::Quad(q) => q.deriv().eval(t).to_vec2(),
            PathSeg::Cubic(c) => c.deriv().eval(t).to_vec2(),
        };
        if v.hypot() > 1e-9 { v } else { seg.eval((t + 1e-4).min(1.0)) - seg.eval((t - 1e-4).max(0.0)) }
    };
    let mut pieces: Vec<(BezPath, bool)> = Vec::new();
    for (sub, closed) in subpaths(base) {
        // A closed piece no bigger than the spikes (the bits a crossed outline leaves when it is cleaned
        // up) is left as it is: spikes as tall as itself only shattered it into more such bits every stroke.
        let b = sub.bounding_box();
        let tiny = closed && b.width().max(b.height()) < amount.abs();
        if tiny || !meets(b) {
            pieces.push((sub, false));
            continue;
        }
        let Some(start) = sub.elements().iter().find_map(|e| match e {
            PathEl::MoveTo(p) => Some(*p),
            _ => None,
        }) else {
            pieces.push((sub, false));
            continue;
        };
        let mut els: Vec<PathEl> = vec![PathEl::MoveTo(start)];
        // The way the outline runs at a place, taken between the places before and after it that lie `span`
        // away in a straight line rather than at the place itself: on an outline a stroke has already made
        // jagged, the local direction swings with every spike, and pushes along those swung normals crossed
        // the outline over itself.
        let span = spacing.max(amount.abs()) * 2.0;
        let way = Polyline::of(&sub, closed);
        // Arc length from the subpath's start: where the segment starts and where the next point falls.
        let mut s0 = 0.0;
        let mut next = spacing;
        // The last pushed point, its lobe's pull and the outline's way there, while a run of pushed points
        // goes on.
        let mut prev: Option<(Point, Vec2, Vec2)> = None;
        for seg in sub.segments() {
            let len = seg.arclen(0.01);
            if !len.is_finite() {
                els.push(seg.as_path_el());
                prev = None;
                continue;
            }
            let near = meets(seg.bounding_box()) && near(seg.bounding_box());
            // The points on this segment: (t, place, pushed, a Petals lobe's pull out, the way the outline
            // ran there).
            let mut pts: Vec<(f64, Point, bool, Vec2, Vec2)> = Vec::new();
            while next < s0 + len - 1e-9 {
                if near {
                    let t = seg.inv_arclen(next - s0, 0.01).clamp(0.0, 1.0);
                    let p = seg.eval(t);
                    let w = weight(p);
                    let tan = way.direction(next, span).unwrap_or_else(|| tangent(&seg, t));
                    let l = tan.hypot();
                    if w > 0.0 && l > 1e-12 {
                        let normal = Vec2::new(-tan.y / l, tan.x / l);
                        // A number from -1 to 1 that depends on the place only.
                        let h = ((p.x * 12.9898 + p.y * 78.233).sin() * 43758.5453).fract();
                        let r = 2.0 * h.abs() - 1.0;
                        // Away from the shape: out of a closed subpath, else away from the nib's centre.
                        let out = if closed {
                            let probe = p + normal * (amount.abs() * 0.01).max(1e-4);
                            if sub.winding(probe) != 0 { -normal } else { normal }
                        } else if normal.dot(p - nearest(p)) < 0.0 {
                            -normal
                        } else {
                            normal
                        };
                        let odd = (next / spacing).round() as i64 % 2 != 0;
                        let push = match edge {
                            RoughEdge::Jagged => normal * (r * amount * w),
                            RoughEdge::Thorns if odd => out * (amount * w),
                            RoughEdge::Thorns => Vec2::ZERO,
                            RoughEdge::Petals => -out * (amount * w),
                            RoughEdge::Crumple => normal * (r * amount * w),
                        };
                        let bulge = out * (amount * w / 0.75);
                        pts.push((t, p + push, true, bulge, tan / l));
                    } else {
                        pts.push((t, p, false, Vec2::ZERO, Vec2::ZERO));
                    }
                }
                next += spacing;
            }
            s0 += len;
            if !pts.iter().any(|(_, _, pushed, _, _)| *pushed) {
                els.push(seg.as_path_el());
                // A Petals or Crumple run ends at an unpushed stretch.
                prev = None;
                continue;
            }
            // Unpushed points keep the segment exactly between them; from and to a pushed point the outline
            // runs straight (Jagged, Thorns), or, from one pushed point to the next, in a lobe (Petals) or
            // smoothly (Crumple).
            let mut exact_from = Some(0.0);
            let (mut prev_t, mut prev_pushed) = (0.0, false);
            for (t, p, pushed, bulge, way) in pts.into_iter().chain(std::iter::once((1.0, seg.end(), false, Vec2::ZERO, Vec2::ZERO))) {
                if pushed || prev_pushed {
                    if let Some(t0) = exact_from.take() {
                        if prev_t > t0 + 1e-12 {
                            els.push(seg.subsegment(t0..prev_t).as_path_el());
                        }
                    }
                    match (edge, prev.filter(|_| pushed)) {
                        (RoughEdge::Petals, Some((q, qb, _))) => {
                            els.push(PathEl::CurveTo(q + qb, p + bulge, p));
                        }
                        (RoughEdge::Crumple, Some((q, _, qw))) => {
                            let d = (p - q).hypot() / 3.0;
                            els.push(PathEl::CurveTo(q + qw * d, p - way * d, p));
                        }
                        _ => els.push(PathEl::LineTo(p)),
                    }
                    if !pushed {
                        exact_from = Some(t);
                    }
                }
                prev = pushed.then_some((p, bulge, way));
                prev_t = t;
                prev_pushed = pushed;
            }
            if let Some(t0) = exact_from {
                if t0 < 1.0 - 1e-12 {
                    els.push(seg.subsegment(t0..1.0).as_path_el());
                }
            }
        }
        if closed {
            // The closing line is drawn by the close.
            if matches!(els.last(), Some(PathEl::LineTo(p)) if (*p - start).hypot() < 1e-9) && els.len() > 2 {
                els.pop();
            }
            els.push(PathEl::ClosePath);
        }
        let made = BezPath::from_vec(els);
        let jagged = closed && made != sub;
        pieces.push((made, jagged));
    }
    pieces
}

/// Whether the outlines of a path cross: any of its pieces, flattened, meet anywhere but where one runs into
/// the next. Spikes pushed in on a tight bend, or a stroke over an outline an earlier one made jagged, can
/// cross the outline over itself; an even-odd fill shows each overlap as a hole, so the caller repairs it.
pub fn crosses_itself(path: &BezPath) -> bool {
    // The flattened pieces, each with the next and previous of its own subpath.
    let mut segs: Vec<(Point, Point)> = Vec::new();
    let mut chain: Vec<(usize, usize)> = Vec::new(); // (first, last) piece of each subpath
    let mut pts: Vec<Point> = Vec::new();
    let flush = |pts: &mut Vec<Point>, segs: &mut Vec<(Point, Point)>, chain: &mut Vec<(usize, usize)>| {
        pts.dedup_by(|a, b| (*a - *b).hypot() < 1e-9);
        if pts.len() >= 2 {
            let first = segs.len();
            for w in pts.windows(2) {
                segs.push((w[0], w[1]));
            }
            chain.push((first, segs.len() - 1));
        }
        pts.clear();
    };
    kurbo::flatten(path.elements().iter().copied(), 0.01, &mut |el| match el {
        PathEl::MoveTo(p) => {
            flush(&mut pts, &mut segs, &mut chain);
            pts.push(p);
        }
        PathEl::LineTo(p) => pts.push(p),
        PathEl::ClosePath => {
            if let Some(a) = pts.first().copied() {
                pts.push(a);
            }
            flush(&mut pts, &mut segs, &mut chain);
        }
        _ => {}
    });
    flush(&mut pts, &mut segs, &mut chain);
    let mut sub_of = vec![0usize; segs.len()];
    for (k, (f, l)) in chain.iter().enumerate() {
        for s in sub_of.iter_mut().take(l + 1).skip(*f) {
            *s = k;
        }
    }
    let next_to = |i: usize, j: usize| -> bool {
        if sub_of[i] != sub_of[j] {
            return false;
        }
        let (f, l) = chain[sub_of[i]];
        let ring = (segs[f].0 - segs[l].1).hypot() < 1e-9;
        i.abs_diff(j) == 1 || (ring && i.min(j) == f && i.max(j) == l)
    };
    let side = |p: Point, q: Point, r: Point| (q - p).cross(r - p);
    // Pieces in order of their left edge; each is checked against those still open at that edge.
    let x0 = |i: usize| segs[i].0.x.min(segs[i].1.x);
    let x1 = |i: usize| segs[i].0.x.max(segs[i].1.x);
    let mut order: Vec<usize> = (0..segs.len()).collect();
    order.sort_by(|a, b| x0(*a).total_cmp(&x0(*b)));
    let mut open: Vec<usize> = Vec::new();
    for &i in &order {
        open.retain(|&j| x1(j) >= x0(i));
        let (a, b) = segs[i];
        for &j in &open {
            let (c, d) = segs[j];
            if next_to(i, j) || a.y.max(b.y) < c.y.min(d.y) || c.y.max(d.y) < a.y.min(b.y) {
                continue;
            }
            // Strictly through each other: pieces that only touch (at a node put in for both, up to
            // rounding) don't count.
            const EPS: f64 = 1e-9;
            let (d1, d2) = (side(a, b, c), side(a, b, d));
            let (d3, d4) = (side(c, d, a), side(c, d, b));
            let apart = |x: f64, y: f64| (x > EPS && y < -EPS) || (x < -EPS && y > EPS);
            if apart(d1, d2) && apart(d3, d4) {
                return true;
            }
        }
        open.push(i);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> BezPath {
        Rect::new(0.0, 0.0, 100.0, 100.0).to_path(0.01)
    }

    fn right_edge_nib() -> Vec<Point> {
        (0..=10).map(|i| Point::new(100.0, 20.0 + i as f64 * 6.0)).collect()
    }

    /// The same stroke gives the same edge, however often it is worked out, and it stays within `amount`
    /// of the outline (a little more for Petals' lobes).
    #[test]
    fn a_stroke_is_repeatable_and_stays_within_the_amount() {
        for edge in RoughEdge::ALL {
            let a = roughen_pieces(&square(), &right_edge_nib(), 20.0, 4.0, 5.0, edge);
            let b = roughen_pieces(&square(), &right_edge_nib(), 20.0, 4.0, 5.0, edge);
            assert_eq!(a, b, "{edge:?} is not repeatable");
            assert_eq!(a.len(), 1);
            let bb = a[0].0.bounding_box();
            assert!(bb.x0 > -0.5 && bb.y0 > -0.5 && bb.y1 < 100.5, "{edge:?}: the rest of the square stayed: {bb:?}");
            assert!(bb.x1 < 100.0 + 4.0 / 0.75 + 0.5, "{edge:?}: within the push: {bb:?}");
            assert!(a[0].0.elements().len() > square().elements().len(), "{edge:?} made no teeth");
            assert!(a[0].1, "{edge:?}: marked as made jagged");
        }
    }

    /// Where the nib did not go, nothing changes; Thorns only stick out, Petals only pull in.
    #[test]
    fn out_of_reach_is_untouched_and_the_edges_go_their_own_way() {
        let far = vec![Point::new(5000.0, 5000.0)];
        let pieces = roughen_pieces(&square(), &far, 20.0, 4.0, 5.0, RoughEdge::Jagged);
        assert_eq!(pieces.len(), 1);
        assert!(!pieces[0].1);
        assert_eq!(pieces[0].0.elements(), square().elements());
        let thorns = roughen_pieces(&square(), &right_edge_nib(), 20.0, 4.0, 5.0, RoughEdge::Thorns);
        let bb = thorns[0].0.bounding_box();
        assert!(bb.x1 > 100.5, "thorns stick out: {bb:?}");
        assert!(bb.x0 > -0.5 && bb.y0 > -0.5 && bb.y1 < 100.5, "{bb:?}");
        let petals = roughen_pieces(&square(), &right_edge_nib(), 20.0, 4.0, 5.0, RoughEdge::Petals);
        assert!(petals[0].0.bounding_box().x1 < 100.0 + 4.0 / 0.75, "petals pull in, their lobes come back to the outline");
    }

    /// No nib, no amount, or a nib of no size: nothing changes.
    #[test]
    fn unusable_input_changes_nothing() {
        let c = right_edge_nib();
        for pieces in [
            roughen_pieces(&square(), &[], 20.0, 4.0, 5.0, RoughEdge::Jagged),
            roughen_pieces(&square(), &c, 20.0, 0.0, 5.0, RoughEdge::Jagged),
            roughen_pieces(&square(), &c, 0.0, 4.0, 5.0, RoughEdge::Jagged),
            roughen_pieces(&square(), &c, 20.0, f64::NAN, 5.0, RoughEdge::Jagged),
        ] {
            assert_eq!(pieces.len(), 1);
            assert_eq!(pieces[0].0.elements(), square().elements());
            assert!(!pieces[0].1);
        }
    }

    /// A figure of eight crosses itself; a square does not.
    #[test]
    fn crossings_are_found() {
        let mut eight = BezPath::new();
        eight.move_to(Point::new(0.0, 0.0));
        eight.line_to(Point::new(10.0, 10.0));
        eight.line_to(Point::new(10.0, 0.0));
        eight.line_to(Point::new(0.0, 10.0));
        eight.close_path();
        assert!(crosses_itself(&eight));
        assert!(!crosses_itself(&square()));
    }

    /// Edges go by name.
    #[test]
    fn edge_names_round_trip() {
        for e in RoughEdge::ALL {
            assert_eq!(RoughEdge::from_id(e.id()), Some(e));
        }
        assert_eq!(RoughEdge::from_id("nonsense"), None);
    }
}
