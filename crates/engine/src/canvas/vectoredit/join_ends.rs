//! Joining the open ends of path layers: the join half of the Trim and join tool (TraceDraw's Join
//! tool, and its "Shift box joins near end nodes"). Two ends within the merge distance of each other
//! become one point halfway between them; ends further apart are joined by a straight segment. The
//! two ends of one path close it (and its fill with it); the ends of two layers make one layer, the
//! first end's, which keeps its fill and outline, and the other layer goes.
//!
//! Speed: nothing here looks at a whole page unless it is asked to (`near: None`). Looking for ends
//! near a point or a box tests each layer's box first and reads the points of only the layers that
//! meet it; degrees are counted once per layer, never per point.

use figcraft_doc::{Document, NodeId, NodeKind, Segment, VectorNetwork};
use figcraft_geom::{Affine, Point, Rect};

use super::{edit, ensure_vector, network, ops, trim_crossings::candidates};
use crate::Result;

/// An open end of a path layer: the layer, and where the end is (page space).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenEnd {
    pub layer: NodeId,
    pub at: Point,
}

fn meets(a: Rect, b: Rect) -> bool {
    a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
}

fn inside(r: Rect, p: Point) -> bool {
    r.x0 <= p.x && p.x <= r.x1 && r.y0 <= p.y && p.y <= r.y1
}

/// How many segments end at each point of `net`.
fn degrees(net: &VectorNetwork) -> Vec<u32> {
    let mut deg = vec![0u32; net.vertices.len()];
    for s in &net.segments {
        for v in [s.a, s.b] {
            if let Some(d) = deg.get_mut(v) {
                *d += 1;
            }
        }
    }
    deg
}

/// The open ends of layer `id` in page space: points with exactly one segment, or the two ends of a
/// line layer (which is a path once it is joined).
fn page_ends(doc: &Document, id: NodeId) -> Vec<Point> {
    let Some(n) = doc.node(id) else { return Vec::new() };
    let world = doc.world_transform(id);
    match &n.kind {
        NodeKind::Vector { network } => {
            let deg = degrees(network);
            network.vertices.iter().enumerate().filter(|(v, _)| deg.get(*v) == Some(&1)).map(|(_, vx)| world * vx.point()).collect()
        }
        NodeKind::Line => vec![world * Point::ORIGIN, world * Point::new(n.width, 0.0)],
        _ => Vec::new(),
    }
}

/// The open ends of the visible, unlocked path layers of `page`: of the `scope` layers only when
/// there are some (and what is in them), and only of layers whose box meets `near` when that is
/// given (and then only the ends inside it).
pub fn open_ends(doc: &Document, page: NodeId, scope: &[NodeId], near: Option<Rect>) -> Vec<OpenEnd> {
    let mut out = Vec::new();
    for id in candidates(doc, page) {
        if !scope.is_empty() && !scope.iter().any(|s| *s == id || doc.is_ancestor(*s, id)) {
            continue;
        }
        if !doc.node(id).is_some_and(|n| matches!(n.kind, NodeKind::Vector { .. } | NodeKind::Line)) {
            continue;
        }
        if let Some(area) = near {
            let Some(b) = doc.world_bounds(id) else { continue };
            if !meets(b.inflate(1e-2, 1e-2), area) {
                continue;
            }
        }
        for at in page_ends(doc, id) {
            if near.is_none_or(|area| inside(area, at)) {
                out.push(OpenEnd { layer: id, at });
            }
        }
    }
    out
}

/// The end nearest `p` within `reach` (page units), looking only at layers near it.
pub fn end_near(doc: &Document, page: NodeId, scope: &[NodeId], p: Point, reach: f64) -> Option<OpenEnd> {
    let area = Rect::new(p.x - reach, p.y - reach, p.x + reach, p.y + reach);
    open_ends(doc, page, scope, Some(area))
        .into_iter()
        .map(|e| (e, (e.at - p).hypot()))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// The ends of `ends` that the stroke `line` passes within `reach` of, in the order it reaches them.
pub fn ends_along(ends: &[OpenEnd], line: &[Point], reach: f64) -> Vec<OpenEnd> {
    let points: Vec<Point> = ends.iter().map(|e| e.at).collect();
    order_along(&points, line, reach).into_iter().filter_map(|i| ends.get(i).copied()).collect()
}

/// The indexes of the `points` the stroke `line` passes within `reach` of, in the order it reaches
/// them. Only points inside the stroke's box (grown by `reach`) are measured against its pieces.
fn order_along(points: &[Point], line: &[Point], reach: f64) -> Vec<usize> {
    let Some(first) = line.first() else { return Vec::new() };
    let area = line.iter().fold(Rect::from_points(*first, *first), |r, p| r.union_pt(*p)).inflate(reach, reach);
    let mut hit: Vec<(f64, usize)> = Vec::new();
    for (i, at) in points.iter().enumerate().filter(|(_, at)| inside(area, **at)) {
        // Where along the stroke it comes nearest (segment number plus how far along that segment).
        let mut best: Option<(f64, f64)> = None;
        if line.len() == 1 {
            let d = (*first - *at).hypot();
            if d <= reach {
                best = Some((0.0, d));
            }
        }
        for (k, w) in line.windows(2).enumerate() {
            let ab = w[1] - w[0];
            let len2 = ab.x * ab.x + ab.y * ab.y;
            let t = if len2 > 0.0 { ((*at - w[0]).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let d = (w[0] + ab * t - *at).hypot();
            if d <= reach && best.is_none_or(|b| d < b.1) {
                best = Some((k as f64 + t, d));
            }
        }
        if let Some((pos, _)) = best {
            hit.push((pos, i));
        }
    }
    hit.sort_by(|a, b| a.0.total_cmp(&b.0));
    hit.into_iter().map(|(_, i)| i).collect()
}

/// The open-end point of `layer` at page point `at` (nearest within `tol`), other than `skip`.
fn resolve(doc: &Document, layer: NodeId, at: Point, skip: Option<usize>, tol: f64) -> Option<usize> {
    let net = network(doc, layer)?;
    let world = doc.world_transform(layer);
    let deg = degrees(net);
    let mut best: Option<(usize, f64)> = None;
    for (v, vx) in net.vertices.iter().enumerate() {
        if deg.get(v) != Some(&1) || Some(v) == skip {
            continue;
        }
        let d = (world * vx.point() - at).hypot();
        if d <= tol && best.is_none_or(|b| d < b.1) {
            best = Some((v, d));
        }
    }
    best.map(|b| b.0)
}

/// The open-end point of `layer` at page point `at` (within `tol`): what a tool that found an end by
/// its place (see [`end_near`]) needs to work on it.
pub fn resolve_end(doc: &Document, layer: NodeId, at: Point, tol: f64) -> Option<usize> {
    resolve(doc, layer, at, None, tol)
}

/// Add `other` to `net`, its points taken through `m` (its coordinates to this one's). Returns the
/// number of points `net` had before, which is where `other`'s first point now is.
fn append_net(net: &mut VectorNetwork, other: &VectorNetwork, m: Affine) -> usize {
    let (vo, so) = (net.vertices.len(), net.segments.len());
    // A handle is a vector relative to its point: it goes through the linear part of `m` only.
    let handle = |p: Point, t: (f64, f64)| -> (f64, f64) {
        let d = m * Point::new(p.x + t.0, p.y + t.1) - m * p;
        (d.x, d.y)
    };
    for v in &other.vertices {
        let p = m * v.point();
        let mut moved = v.clone();
        moved.x = p.x;
        moved.y = p.y;
        net.vertices.push(moved);
    }
    for s in &other.segments {
        let at = |i: usize| other.vertices.get(i).map_or(Point::ORIGIN, |v| v.point());
        net.segments.push(Segment { a: s.a + vo, b: s.b + vo, ta: handle(at(s.a), s.ta), tb: handle(at(s.b), s.tb) });
    }
    for r in &other.regions {
        let mut r = r.clone();
        for lp in &mut r.loops {
            for i in lp.iter_mut() {
                *i += so;
            }
        }
        if let Some(space) = r.paint_space.as_mut() {
            space.transform = m * space.transform;
        }
        net.regions.push(r);
    }
    vo
}

/// Join points `va` and `vb` of `net` (both open ends). `merge`: they become one point halfway
/// between them; otherwise a straight segment joins them. Closing a path first makes its fill region
/// (`connect` does), and merging then takes the connecting piece out of that loop.
fn join_vertices(net: &mut VectorNetwork, va: usize, vb: usize, merge: bool) {
    if va == vb || va >= net.vertices.len() || vb >= net.vertices.len() {
        return;
    }
    let _ = ops::connect(net, va, vb, (0.0, 0.0), (0.0, 0.0));
    if merge {
        let (pa, pb) = (net.vertices[va].point(), net.vertices[vb].point());
        let mid = Point::new((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0);
        for v in [va, vb] {
            net.vertices[v].x = mid.x;
            net.vertices[v].y = mid.y;
        }
        ops::merge_vertices(net, va, vb);
    }
}

/// Join two ends. `merge_within`: ends this close (page units) become one point; further apart, a
/// straight segment joins them. Returns the layer that went and the one it went into (the same
/// layer twice when both ends were of one path), or `None` when an end can no longer be found.
fn join_pair(doc: &mut Document, a: OpenEnd, b: OpenEnd, merge_within: f64) -> Result<Option<(NodeId, NodeId)>> {
    const FIND: f64 = 1e-3;
    ensure_vector(doc, a.layer)?;
    ensure_vector(doc, b.layer)?;
    let Some(va) = resolve(doc, a.layer, a.at, None, FIND) else { return Ok(None) };
    let skip = (a.layer == b.layer).then_some(va);
    let Some(vb) = resolve(doc, b.layer, b.at, skip, FIND) else { return Ok(None) };
    let merge = (a.at - b.at).hypot() <= merge_within;
    if a.layer == b.layer {
        edit(doc, a.layer, |net| join_vertices(net, va, vb, merge))?;
        return Ok(Some((a.layer, a.layer)));
    }
    let m = doc.world_transform(a.layer).inverse() * doc.world_transform(b.layer);
    let Some(other) = network(doc, b.layer).cloned() else { return Ok(None) };
    edit(doc, a.layer, |net| {
        let offset = append_net(net, &other, m);
        join_vertices(net, va, vb + offset, merge);
    })?;
    doc.remove(b.layer)?;
    Ok(Some((b.layer, a.layer)))
}

/// Follow `layer` through the layers that were joined into others.
fn now_in(layer: NodeId, replaced: &[(NodeId, NodeId)]) -> NodeId {
    let mut cur = layer;
    for _ in 0..=replaced.len() {
        match replaced.iter().find(|(gone, _)| *gone == cur) {
            Some((_, kept)) => cur = *kept,
            None => break,
        }
    }
    cur
}

/// Join each pair of ends, one after the other (an end of a layer that an earlier join took into
/// another follows it there). Returns how many pairs were joined.
pub fn join_pairs(doc: &mut Document, pairs: &[(OpenEnd, OpenEnd)], merge_within: f64) -> Result<usize> {
    let mut replaced: Vec<(NodeId, NodeId)> = Vec::new();
    let mut joined = 0;
    for (a, b) in pairs {
        let a = OpenEnd { layer: now_in(a.layer, &replaced), ..*a };
        let b = OpenEnd { layer: now_in(b.layer, &replaced), ..*b };
        if let Some((gone, kept)) = join_pair(doc, a, b, merge_within)? {
            joined += 1;
            if gone != kept {
                replaced.push((gone, kept));
            }
        }
    }
    Ok(joined)
}

/// Join ends in the order a stroke reached them: the first with the second, the third with the
/// fourth, and so on (a last one alone stays).
pub fn join_in_order(doc: &mut Document, ends: &[OpenEnd], merge_within: f64) -> Result<usize> {
    let pairs: Vec<(OpenEnd, OpenEnd)> = ends.chunks_exact(2).map(|c| (c[0], c[1])).collect();
    join_pairs(doc, &pairs, merge_within)
}

/// After a trim: join each end it made (`fresh`: layer and page point) to the nearest other open end
/// within `tol`, if there is one. Only ends near the new ones are looked at. Returns the joins made.
pub fn join_new_ends(doc: &mut Document, page: NodeId, scope: &[NodeId], fresh: &[(NodeId, Point)], tol: f64) -> Result<usize> {
    let Some(&(_, first)) = fresh.first() else { return Ok(0) };
    let area = fresh.iter().fold(Rect::from_points(first, first), |r, (_, p)| r.union_pt(*p)).inflate(tol, tol);
    let ends = open_ends(doc, page, scope, Some(area));
    let mut used = vec![false; ends.len()];
    let mut pairs: Vec<(OpenEnd, OpenEnd)> = Vec::new();
    for (layer, p) in fresh {
        let Some(own) = ends.iter().enumerate().position(|(i, e)| !used[i] && e.layer == *layer && (e.at - *p).hypot() < 1e-6) else { continue };
        used[own] = true;
        let near = ends
            .iter()
            .enumerate()
            .filter(|(i, _)| !used[*i])
            .map(|(i, e)| (i, (e.at - *p).hypot()))
            .filter(|(_, d)| *d <= tol)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((other, _)) = near {
            used[other] = true;
            pairs.push((ends[own], ends[other]));
        }
    }
    join_pairs(doc, &pairs, tol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stroke_reaches_points_in_order_and_ignores_far_ones() {
        let p = |x: f64, y: f64| Point::new(x, y);
        let points = [p(50.0, 1.0), p(10.0, -1.0), p(90.0, 40.0), p(30.0, 0.5)];
        let got = order_along(&points, &[p(0.0, 0.0), p(100.0, 0.0)], 3.0);
        assert_eq!(got, vec![1, 3, 0]);
        assert!(order_along(&points, &[], 3.0).is_empty());
        assert_eq!(order_along(&points, &[p(10.0, 0.0)], 3.0), vec![1], "a click is a stroke of one point");
    }

    #[test]
    fn handles_follow_the_linear_part_of_the_map_when_a_net_is_appended() {
        let mut a = VectorNetwork::default();
        let mut b = VectorNetwork::default();
        b.vertices.push(figcraft_doc::Vertex::new(0.0, 0.0));
        b.vertices.push(figcraft_doc::Vertex::new(10.0, 0.0));
        b.segments.push(Segment { a: 0, b: 1, ta: (3.0, 0.0), tb: (0.0, 0.0) });
        let off = append_net(&mut a, &b, Affine::translate((5.0, 5.0)) * Affine::scale(2.0));
        assert_eq!(off, 0);
        assert_eq!((a.vertices[1].x, a.vertices[1].y), (25.0, 5.0));
        assert_eq!(a.segments[0].ta, (6.0, 0.0), "doubled, and the shift does not touch a handle");
    }

    #[test]
    fn two_ends_close_a_path_and_a_near_pair_becomes_one_point() {
        let mut net = VectorNetwork::default();
        for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.3, 0.0)] {
            net.vertices.push(figcraft_doc::Vertex::new(x, y));
        }
        net.segments.push(Segment::line(0, 1));
        net.segments.push(Segment::line(1, 2));
        net.segments.push(Segment::line(2, 3));
        join_vertices(&mut net, 0, 3, true);
        // 0 and 3 became one point (at 0.15), so four points are three and the path is a loop.
        assert_eq!(net.vertices.len(), 3);
        assert_eq!(net.segments.len(), 3);
        assert!((net.vertices[0].x - 0.15).abs() < 1e-9);
        assert!(!net.regions.is_empty(), "closing a path makes its fill");
    }

    #[test]
    fn far_ends_get_a_straight_segment() {
        let mut net = VectorNetwork::default();
        for (x, y) in [(0.0, 0.0), (10.0, 0.0), (20.0, 20.0)] {
            net.vertices.push(figcraft_doc::Vertex::new(x, y));
        }
        net.segments.push(Segment::line(0, 1));
        join_vertices(&mut net, 1, 2, false);
        assert_eq!((net.vertices.len(), net.segments.len()), (3, 2));
        assert!(net.segments[1].is_straight());
    }
}
