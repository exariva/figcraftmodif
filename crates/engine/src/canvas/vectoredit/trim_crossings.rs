//! Virtual Segment Delete / Trim at crossings (CorelDRAW's tool, TraceDraw's Segment Delete): remove
//! the stretch of a path between the places where other paths, or the path itself, cross it, or
//! between its open ends. It works on every visible, unlocked path or shape on the page, selected
//! or not (a shape is turned into a path when it is trimmed).
//!
//! A click removes the stretch under the pointer; a rectangle removes every stretch it touches; a
//! freehand line removes every stretch it crosses. A stretch goes whole, however many corners it
//! passes (TraceDraw's "virtual segment").
//!
//! Speed, like TraceDraw: only the layers the pick comes near are cut, each cut only against the
//! curves whose boxes meet it, and what was worked out is kept while the document is unchanged.

use std::cell::{OnceCell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};

use figcraft_doc::{Document, NodeId, NodeKind, VectorNetwork};
use figcraft_geom::kurbo::{BezPath, CubicBez, ParamCurveExtrema, ParamCurveNearest, PathEl};
use figcraft_geom::{Affine, Point, Rect};

use super::ops::remove_segments;
use super::virtual_segment::split_with_points;
use super::{edit, ensure_vector, network};
use crate::Result;

/// What to remove (page space).
#[derive(Clone, Debug)]
pub enum Pick {
    /// The stretch nearest `at`, within `tol`.
    Click { at: Point, tol: f64 },
    /// Every stretch the rectangle touches.
    Rect(Rect),
    /// Every stretch the line crosses.
    Line(Vec<Point>),
}

/// The most segments a page may hold for a hover to work on it at all (past it a hover shows
/// nothing; a click still works).
pub const PREVIEW_SEGMENTS: usize = 6000;
/// The most points a freehand line keeps.
pub const MAX_LINE_POINTS: usize = 4096;

/// One layer after its crossings became cuts: its pieces, and which pieces make one stretch (the
/// run of the outline between two crossings or open ends: a corner inside it joins two pieces).
struct Cut {
    net: VectorNetwork,
    /// Each segment of `net` as a polyline in page space, for rectangle and line picks.
    polys: Vec<Vec<Point>>,
    /// The stretch each segment belongs to.
    stretch_of: Vec<usize>,
    /// The segments of each stretch.
    stretches: Vec<Vec<usize>>,
}

/// One trimmable layer, cut when the pointer first comes near it (like TraceDraw, only what the
/// pick reaches is worked out).
struct Layer {
    id: NodeId,
    world: Affine,
    net: VectorNetwork,
    /// Every curve in page space with its box.
    curves: Vec<(CubicBez, Rect)>,
    /// The box of them all.
    bbox: Rect,
    cut: OnceCell<Cut>,
}

struct Prepared {
    layers: Vec<Layer>,
}

thread_local! {
    /// The prepared layers a hover or a drag keeps, with a key of the document state they were
    /// made from (`None` inside: the page holds too many segments).
    static SPLIT: RefCell<Option<(u64, Option<Prepared>)>> = const { RefCell::new(None) };
}

/// Drop the kept layers (the next hover prepares them again).
fn forget() {
    SPLIT.with(|s| *s.borrow_mut() = None);
}

/// The layers that can be trimmed: visible, unlocked paths and shapes on the page.
pub(super) fn candidates(doc: &Document, page: NodeId) -> Vec<NodeId> {
    fn walk(doc: &Document, id: NodeId, out: &mut Vec<NodeId>, depth: usize) {
        let Some(n) = doc.node(id) else { return };
        if depth > 64 || !n.visible || n.locked {
            return;
        }
        if depth > 0 && n.kind.is_shape() {
            out.push(id);
        }
        for c in &n.children {
            walk(doc, *c, out, depth + 1);
        }
    }
    let mut out = Vec::new();
    walk(doc, page, &mut out, 0);
    out
}

fn polyline(c: &CubicBez) -> Vec<Point> {
    let mut path = BezPath::new();
    path.move_to(c.p0);
    path.curve_to(c.p1, c.p2, c.p3);
    let mut out = Vec::new();
    figcraft_geom::kurbo::flatten(path.iter(), 0.25, |el| {
        if let PathEl::MoveTo(p) | PathEl::LineTo(p) = el {
            out.push(p);
        }
    });
    out
}

/// Whether the segment a-b touches the rectangle (Liang-Barsky).
fn touches_rect(a: Point, b: Point, r: Rect) -> bool {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let d = b - a;
    for (p, q) in [(-d.x, a.x - r.x0), (d.x, r.x1 - a.x), (-d.y, a.y - r.y0), (d.y, r.y1 - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |p: Point, q: Point, r: Point| (q - p).cross(r - p);
    let (d1, d2, d3, d4) = (side(a, b, c), side(a, b, d), side(c, d, a), side(c, d, b));
    d1 * d2 <= 0.0 && d3 * d4 <= 0.0 && !(d1 == 0.0 && d2 == 0.0)
}

/// Whether a rectangle or line pick touches a piece, given as a polyline in page space.
fn poly_hit(pick: &Pick, poly: &[Point]) -> bool {
    match pick {
        Pick::Click { .. } => false,
        Pick::Rect(r) => poly.windows(2).any(|w| touches_rect(w[0], w[1], *r)),
        Pick::Line(line) => poly.windows(2).any(|w| line.windows(2).any(|l| segments_cross(w[0], w[1], l[0], l[1]))),
    }
}

fn meets(a: Rect, b: Rect) -> bool {
    !(a.x0 > b.x1 || a.x1 < b.x0 || a.y0 > b.y1 || a.y1 < b.y0)
}

/// The box a pick can reach (page space).
fn reach(pick: &Pick) -> Rect {
    match pick {
        Pick::Click { at, tol } => Rect::new(at.x - tol, at.y - tol, at.x + tol, at.y + tol),
        Pick::Rect(r) => *r,
        Pick::Line(line) => {
            let mut r = Rect::new(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for p in line {
                r = Rect::new(r.x0.min(p.x), r.y0.min(p.y), r.x1.max(p.x), r.y1.max(p.y));
            }
            r
        }
    }
}

/// Every candidate's curves in page space, nothing cut yet. `None` when the page holds more than
/// `max_segments` segments.
fn prepare(doc: &Document, page: NodeId, max_segments: usize, scope: &[NodeId]) -> Option<Prepared> {
    let mut found = candidates(doc, page);
    // With a selection, only the selected layers (and what is inside selected groups) are cut, and
    // only they cut each other.
    if !scope.is_empty() {
        found.retain(|id| scope.iter().any(|s| s == id || doc.is_ancestor(*s, *id)));
    }
    // A cheap count before the document is copied: a shape that is not a path yet counts as four.
    let rough: usize = found.iter().map(|id| network(doc, *id).map_or(4, |n| n.segments.len())).sum();
    if rough > max_segments {
        return None;
    }
    let mut scratch = doc.clone();
    let mut layers = Vec::new();
    for id in found {
        if ensure_vector(&mut scratch, id).is_err() {
            continue;
        }
        let Some(net) = network(&scratch, id) else { continue };
        let world = scratch.world_transform(id);
        let curves: Vec<(CubicBez, Rect)> =
            (0..net.segments.len()).filter_map(|i| net.cubic(i)).map(|c| world * c).map(|c| (c, c.bounding_box())).collect();
        if curves.is_empty() {
            continue;
        }
        let bbox = curves.iter().fold(curves[0].1, |a, (_, b)| a.union(*b));
        layers.push(Layer { id, world, net: net.clone(), curves, bbox, cut: OnceCell::new() });
    }
    Some(Prepared { layers })
}

impl Prepared {
    /// Layer `k` cut at its own crossings and where the other layers' curves that come near it
    /// cross it; worked out the first time it is asked for.
    fn cut(&self, k: usize) -> &Cut {
        let layer = &self.layers[k];
        layer.cut.get_or_init(|| {
            let inv = layer.world.inverse();
            let near = layer.bbox.inflate(1e-2, 1e-2);
            let foreign: Vec<CubicBez> = self
                .layers
                .iter()
                .enumerate()
                .filter(|(o, other)| *o != k && meets(other.bbox, near))
                .flat_map(|(_, other)| other.curves.iter().filter(|(_, b)| meets(*b, near)).map(|(c, _)| inv * *c))
                .collect();
            let mut net = layer.net.clone();
            let (_, marks) = split_with_points(&mut net, &foreign);
            let polys: Vec<Vec<Point>> =
                (0..net.segments.len()).map(|i| net.cubic(i).map(|c| polyline(&(layer.world * c))).unwrap_or_default()).collect();
            let (stretch_of, stretches) = stretches_of(&net, &marks);
            Cut { net, polys, stretch_of, stretches }
        })
    }
}

/// Group the pieces of `net` into stretches: pieces meeting at a point where exactly two ways meet
/// and nothing crosses (not in `marks`) belong together.
fn stretches_of(net: &VectorNetwork, marks: &[Point]) -> (Vec<usize>, Vec<Vec<usize>>) {
    let n = net.segments.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let mut at: Vec<Vec<usize>> = vec![Vec::new(); net.vertices.len()];
    for (i, s) in net.segments.iter().enumerate() {
        if let Some(l) = at.get_mut(s.a) {
            l.push(i);
        }
        if let Some(l) = at.get_mut(s.b) {
            l.push(i);
        }
    }
    for (v, list) in at.iter().enumerate() {
        if list.len() != 2 || list[0] == list[1] {
            continue;
        }
        let Some(vx) = net.vertices.get(v) else { continue };
        if marks.iter().any(|m| (m.x - vx.x).abs() < 1e-6 && (m.y - vx.y).abs() < 1e-6) {
            continue;
        }
        let (a, b) = (find(&mut parent, list[0]), find(&mut parent, list[1]));
        if a != b {
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut ids: std::collections::BTreeMap<usize, usize> = Default::default();
    let mut stretch_of = vec![0; n];
    let mut stretches: Vec<Vec<usize>> = Vec::new();
    for i in 0..n {
        let r = find(&mut parent, i);
        let k = *ids.entry(r).or_insert_with(|| {
            stretches.push(Vec::new());
            stretches.len() - 1
        });
        stretch_of[i] = k;
        stretches[k].push(i);
    }
    (stretch_of, stretches)
}

/// What `pick` takes: for each layer (its place in `prep.layers`) the pieces of it, every
/// stretch the pick touches taken whole.
fn hits(prep: &Prepared, pick: &Pick) -> Vec<(usize, Vec<usize>)> {
    let region = reach(pick);
    if let Pick::Click { at, tol } = pick {
        let mut best: Option<(usize, usize, f64)> = None;
        for (k, layer) in prep.layers.iter().enumerate() {
            if !meets(layer.bbox.inflate(*tol, *tol), region) {
                continue;
            }
            let cut = prep.cut(k);
            for i in 0..cut.net.segments.len() {
                let Some(c) = cut.net.cubic(i) else { continue };
                let d = (layer.world * c).nearest(*at, 1e-3).distance_sq;
                if d <= tol * tol && best.is_none_or(|b| d < b.2) {
                    best = Some((k, i, d));
                }
            }
        }
        return best
            .map(|(k, i, _)| {
                let cut = prep.cut(k);
                (k, cut.stretches[cut.stretch_of[i]].clone())
            })
            .into_iter()
            .collect();
    }
    let mut out = Vec::new();
    for (k, layer) in prep.layers.iter().enumerate() {
        if !meets(layer.bbox.inflate(1e-3, 1e-3), region) {
            continue;
        }
        let cut = prep.cut(k);
        let mut taken: Vec<usize> = Vec::new();
        for (i, poly) in cut.polys.iter().enumerate() {
            let s = cut.stretch_of[i];
            if !taken.contains(&s) && poly_hit(pick, poly) {
                taken.push(s);
            }
        }
        if !taken.is_empty() {
            let mut segs: Vec<usize> = taken.into_iter().flat_map(|s| cut.stretches[s].iter().copied()).collect();
            segs.sort_unstable();
            out.push((k, segs));
        }
    }
    out
}

/// Trim: remove what `pick` takes. Returns how many stretches went.
pub fn trim(doc: &mut Document, page: NodeId, pick: &Pick) -> Result<usize> {
    trim_in(doc, page, pick, &[])
}

/// [`trim`] on the `scope` layers only (everything when `scope` is empty).
pub fn trim_in(doc: &mut Document, page: NodeId, pick: &Pick, scope: &[NodeId]) -> Result<usize> {
    Ok(trim_in_ends(doc, page, pick, scope)?.stretches)
}

/// What a trim took, and the open ends it left.
#[derive(Clone, Debug, Default)]
pub struct Trimmed {
    /// How many stretches went.
    pub stretches: usize,
    /// The open ends the trim made, each as its layer and its place in page space: where a stretch
    /// that went used to run on and exactly one piece stays. (The Trim and join tool joins those that
    /// meet.)
    pub ends: Vec<(NodeId, Point)>,
}

/// The points of `net` that a removal of `removed` leaves as open ends (one piece stays), each once.
fn ends_left_by(net: &VectorNetwork, removed: &[usize]) -> Vec<Point> {
    let mut kept = vec![0u32; net.vertices.len()];
    let gone: std::collections::HashSet<usize> = removed.iter().copied().collect();
    for (i, s) in net.segments.iter().enumerate() {
        if !gone.contains(&i) {
            for v in [s.a, s.b] {
                if let Some(k) = kept.get_mut(v) {
                    *k += 1;
                }
            }
        }
    }
    let mut seen = vec![false; net.vertices.len()];
    let mut out = Vec::new();
    for s in removed.iter().filter_map(|i| net.segments.get(*i)) {
        for v in [s.a, s.b] {
            if kept.get(v) == Some(&1) && !seen.get(v).copied().unwrap_or(true) {
                seen[v] = true;
                if let Some(vx) = net.vertices.get(v) {
                    out.push(vx.point());
                }
            }
        }
    }
    out
}

/// [`trim_in`], reporting the open ends it left as well.
pub fn trim_in_ends(doc: &mut Document, page: NodeId, pick: &Pick, scope: &[NodeId]) -> Result<Trimmed> {
    forget();
    let mut out = Trimmed::default();
    let Some(prep) = prepare(doc, page, usize::MAX, scope) else { return Ok(out) };
    for (k, segs) in hits(&prep, pick) {
        let layer = &prep.layers[k];
        let cut = prep.cut(k);
        let mut net = cut.net.clone();
        out.stretches += segs.iter().map(|s| cut.stretch_of[*s]).collect::<std::collections::BTreeSet<_>>().len();
        out.ends.extend(ends_left_by(&net, &segs).into_iter().map(|p| (layer.id, layer.world * p)));
        remove_segments(&mut net, &segs);
        ensure_vector(doc, layer.id)?;
        edit(doc, layer.id, |n| *n = net)?;
    }
    Ok(out)
}

/// The pieces `pick` takes as polylines in page space.
fn highlight(prep: &Prepared, pick: &Pick) -> Vec<Vec<[f64; 2]>> {
    let mut out = Vec::new();
    for (k, segs) in hits(prep, pick) {
        let cut = prep.cut(k);
        for i in segs {
            if let Some(poly) = cut.polys.get(i) {
                out.push(poly.iter().map(|q| [q.x, q.y]).collect());
            }
        }
    }
    out
}

/// What `pick` would take, as polylines in page space (for the highlight). Empty past
/// [`PREVIEW_SEGMENTS`]. Prepares the layers afresh each call: for a hover or a drag use
/// [`preview_cached`].
pub fn preview(doc: &Document, page: NodeId, pick: &Pick) -> Vec<Vec<[f64; 2]>> {
    prepare(doc, page, PREVIEW_SEGMENTS, &[]).map(|p| highlight(&p, pick)).unwrap_or_default()
}

/// [`preview`] for a hover or a drag: the prepared layers (and each one's cuts, once the pointer
/// has been near it) are kept while `revision` (the document's change counter) and the page stay
/// the same, so each pointer move costs only the pick.
pub fn preview_cached(doc: &Document, page: NodeId, pick: &Pick, revision: impl Hash) -> Vec<Vec<[f64; 2]>> {
    preview_cached_in(doc, page, pick, revision, &[])
}

/// [`preview_cached`] on the `scope` layers only (everything when `scope` is empty).
pub fn preview_cached_in(doc: &Document, page: NodeId, pick: &Pick, revision: impl Hash, scope: &[NodeId]) -> Vec<Vec<[f64; 2]>> {
    let mut h = DefaultHasher::new();
    (page, revision, scope).hash(&mut h);
    let key = h.finish();
    SPLIT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.as_ref().is_none_or(|(k, _)| *k != key) {
            *slot = Some((key, prepare(doc, page, PREVIEW_SEGMENTS, scope)));
        }
        match slot.as_ref() {
            Some((_, Some(prep))) => highlight(prep, pick),
            _ => Vec::new(),
        }
    })
}

/// The curves of every path on the page in page space: what a gradient handle snaps to (their
/// anchor points and edges). Only layers that already are paths count; a rectangle or an ellipse
/// is snapped to by its box. (cl2, 2026-12-10.)
pub fn outline_curves(doc: &Document, page: NodeId) -> Vec<CubicBez> {
    let mut out = Vec::new();
    for id in candidates(doc, page) {
        if let Some(net) = network(doc, id) {
            let w = doc.world_transform(id);
            out.extend((0..net.segments.len()).filter_map(|i| net.cubic(i)).map(|c| w * c));
        }
    }
    out
}

/// Whether the layer is a path now (a shape trimmed becomes one).
pub fn is_path(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|n| matches!(n.kind, NodeKind::Vector { .. }))
}
