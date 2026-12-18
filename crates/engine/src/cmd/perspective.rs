//! Perspective (`vector.perspective`): lay the selected layers onto a four-sided plane, as
//! CorelDRAW's Add Perspective, TraceDraw's perspective effect and VectorCraft's perspective
//! distort do. The maths is `figcraft_geom::perspective`; the plane starts as the selection's
//! outline box and ends as the quad it is given.
//!
//! The effect can be opened again: each layer keeps its geometry from before the effect, in page
//! space, with the box, the four corners and the places the result's points were put, as JSON in
//! `plugin_data` (key `figcraft.perspective`, the way Block shadow keeps its settings). Every change
//! is made from that original, so dragging a corner twice never compounds. If the layer was moved
//! since, the effect moves with it; if it was reshaped or resized by hand, the effect is dropped and
//! the layer counts as plain geometry again. `vector.perspectiveReset` puts the original back,
//! `vector.perspectiveRelease` keeps the result and forgets the original, `vector.perspectiveCopy`
//! gives layers the plane of another layer.

use figcraft_doc::{Document, NodeId, NodeKind, VectorNetwork};
use figcraft_geom::perspective::{Edge, Perspective, narrowed};
use figcraft_geom::{Affine, Point, Rect, Shape};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::{id_of, num_or, req_targets};
use crate::vectoredit::{edit, ensure_vector};
use crate::{Result, Session, bad, spec};

const NAME: &str = "vector.perspective";
/// Where a layer keeps its saved effect.
const KEY: &str = "figcraft.perspective";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "vector.perspective",
            "Perspective",
            "{ids?, corners? ([[x, y] x4]: where the top-left, top-right, bottom-right and bottom-left corners of the selection's box go, in page pixels), edge? (top|bottom|left|right: the edge to pull in, default top), amount? (0 to 0.95 of that edge's length, default 0.25), slide? (-1 to 1 of its length, default 0); corners wins over edge, amount and slide; applying again changes the effect}",
            true,
            perspective
        ),
        spec!("vector.perspectiveReset", "Reset perspective", "{ids?}", true, perspective_reset),
        spec!("vector.perspectiveRelease", "Release perspective", "{ids?}", true, perspective_release),
        spec!("vector.perspectiveCopy", "Copy perspective", "{ids?, from (a layer that has a perspective)}", true, perspective_copy),
    ]
}

/// A layer's saved effect.
struct Saved {
    /// The geometry before the effect, in page space (points and curve handles).
    src: VectorNetwork,
    /// The box of the geometry that goes through the map (the union of the selection).
    rect: Rect,
    /// Where the box's top-left, top-right, bottom-right and bottom-left corners went.
    corners: [Point; 4],
    /// Where the result's points are (page space): to tell whether the layer was changed since.
    baked: Vec<Point>,
}

fn point_of(v: &Value) -> Option<Point> {
    let a = v.as_array()?;
    Some(Point::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?))
}

fn encode(sv: &Saved) -> String {
    let pair = |q: &Point| json!([q.x, q.y]);
    json!({
        "src": sv.src,
        "rect": [sv.rect.x0, sv.rect.y0, sv.rect.x1, sv.rect.y1],
        "corners": sv.corners.iter().map(pair).collect::<Vec<_>>(),
        "baked": sv.baked.iter().map(pair).collect::<Vec<_>>(),
    })
    .to_string()
}

fn decode(text: &str) -> Option<Saved> {
    let v: Value = serde_json::from_str(text).ok()?;
    let src: VectorNetwork = serde_json::from_value(v.get("src")?.clone()).ok()?;
    let r = v.get("rect")?.as_array()?;
    let num = |i: usize| r.get(i).and_then(Value::as_f64);
    let rect = Rect::new(num(0)?, num(1)?, num(2)?, num(3)?);
    let corners: Vec<Point> = v.get("corners")?.as_array()?.iter().filter_map(point_of).collect();
    let [c0, c1, c2, c3] = corners.as_slice() else { return None };
    let baked: Vec<Point> = v.get("baked")?.as_array()?.iter().filter_map(point_of).collect();
    Some(Saved { src, rect, corners: [*c0, *c1, *c2, *c3], baked })
}

/// `net` with its points carried through `m` and its curve handles through the linear part of `m`.
fn carried(net: &VectorNetwork, m: Affine) -> VectorNetwork {
    let [a, b, c, d, _, _] = m.as_coeffs();
    let turn = |t: (f64, f64)| (a * t.0 + c * t.1, b * t.0 + d * t.1);
    let mut out = net.clone();
    for v in &mut out.vertices {
        let p = m * v.point();
        v.x = p.x;
        v.y = p.y;
    }
    for s in &mut out.segments {
        s.ta = turn(s.ta);
        s.tb = turn(s.tb);
    }
    out
}

fn net_of(doc: &Document, id: NodeId) -> Option<&VectorNetwork> {
    match &doc.node(id)?.kind {
        NodeKind::Vector { network } => {
            let net: &VectorNetwork = network;
            Some(net)
        }
        _ => None,
    }
}

/// The layer's points in page space.
fn page_points(doc: &Document, id: NodeId) -> Option<Vec<Point>> {
    let world = doc.world_transform(id);
    net_of(doc, id).map(|n| n.vertices.iter().map(|v| world * v.point()).collect())
}

/// The layer's saved effect, if it is still good. A layer moved since keeps it (carried along); one
/// whose points changed any other way loses it.
fn saved_of(doc: &Document, id: NodeId) -> Option<Saved> {
    let mut sv = decode(doc.node(id)?.plugin_data.get(KEY)?)?;
    let now = page_points(doc, id)?;
    if now.is_empty() || now.len() != sv.baked.len() {
        return None;
    }
    let delta = now[0] - sv.baked[0];
    if !now.iter().zip(&sv.baked).all(|(a, b)| (*a - *b - delta).hypot() < 1e-6) {
        return None;
    }
    if delta.hypot() > 1e-9 {
        sv.src = carried(&sv.src, Affine::translate(delta));
        sv.rect = Rect::new(sv.rect.x0 + delta.x, sv.rect.y0 + delta.y, sv.rect.x1 + delta.x, sv.rect.y1 + delta.y);
        sv.corners.iter_mut().for_each(|c| *c += delta);
        sv.baked.iter_mut().for_each(|b| *b += delta);
    }
    Some(sv)
}

fn box_corners(r: Rect) -> [Point; 4] {
    [Point::new(r.x0, r.y0), Point::new(r.x1, r.y0), Point::new(r.x1, r.y1), Point::new(r.x0, r.y1)]
}

/// The box of one layer in page space: its path's box when it is a path, else its own box.
fn layer_box(doc: &Document, id: NodeId) -> Option<Rect> {
    let world = doc.world_transform(id);
    let n = doc.node(id)?;
    let b = match net_of(doc, id) {
        Some(net) => (world * net.stroke_path()).bounding_box(),
        None => (world * Rect::new(0.0, 0.0, n.width, n.height).to_path(0.1)).bounding_box(),
    };
    Some(b)
}

/// The box of `layers` and the four corners it goes to now: the saved effect's when every layer has
/// the same one, else the box's own corners (no effect yet). What the Perspective tool shows.
pub fn plane_of(doc: &Document, layers: &[NodeId]) -> Option<(Rect, [Point; 4])> {
    let saved: Vec<Option<Saved>> = layers.iter().map(|id| saved_of(doc, *id)).collect();
    if let Some(Some(first)) = saved.first()
        && saved.iter().all(|s| {
            s.as_ref().is_some_and(|s| near_rect(s.rect, first.rect) && s.corners.iter().zip(&first.corners).all(|(a, b)| a.distance(*b) < 1e-6))
        })
    {
        return Some((first.rect, first.corners));
    }
    let mut out: Option<Rect> = None;
    for id in layers {
        let b = layer_box(doc, *id)?;
        out = Some(out.map_or(b, |u| u.union(b)));
    }
    out.filter(|b| b.width() > 1e-9 && b.height() > 1e-9).map(|b| (b, box_corners(b)))
}

/// Whether the layer has a live perspective (one that can still be changed or reset).
pub fn is_live(doc: &Document, id: NodeId) -> bool {
    saved_of(doc, id).is_some()
}

fn near_rect(a: Rect, b: Rect) -> bool {
    (a.x0 - b.x0).abs() < 1e-6 && (a.y0 - b.y0).abs() < 1e-6 && (a.x1 - b.x1).abs() < 1e-6 && (a.y1 - b.y1).abs() < 1e-6
}

/// The quad the box goes to: the given `corners`, else the box with one edge pulled in.
fn target_quad(p: &Value, b: Rect) -> Result<[Point; 4]> {
    if let Some(list) = p.get("corners").and_then(Value::as_array) {
        let pts: Vec<Point> = list.iter().filter_map(point_of).collect();
        let [q0, q1, q2, q3] = pts.as_slice() else {
            return Err(bad(NAME, "corners needs four [x, y] points: top-left, top-right, bottom-right, bottom-left"));
        };
        return Ok([*q0, *q1, *q2, *q3]);
    }
    let edge = match p.get("edge").and_then(Value::as_str).unwrap_or("top") {
        "top" => Edge::Top,
        "bottom" => Edge::Bottom,
        "left" => Edge::Left,
        "right" => Edge::Right,
        other => return Err(bad(NAME, format!("edge is top, bottom, left or right, not {other}"))),
    };
    Ok(narrowed(b, edge, num_or(p, "amount", 0.25), num_or(p, "slide", 0.0)))
}

/// Move every point and curve handle of `net` (a layer with page transform `world`) through `map`.
/// A curve handle goes where its own point goes, so the curve bends the way the plane does; a
/// point that cannot be mapped (beyond the horizon) stays, with its handles as they were.
fn warp(net: &mut VectorNetwork, world: Affine, map: &Perspective) {
    let inv = world.inverse();
    let to_local = |p: Point| map.map(world * p).map(|q| inv * q);
    let old: Vec<Point> = net.vertices.iter().map(|v| v.point()).collect();
    let new: Vec<Point> = old.iter().map(|p| to_local(*p).unwrap_or(*p)).collect();
    for seg in &mut net.segments {
        let (Some(oa), Some(ob), Some(na), Some(nb)) = (old.get(seg.a), old.get(seg.b), new.get(seg.a), new.get(seg.b)) else { continue };
        if seg.ta != (0.0, 0.0) {
            let handle = Point::new(oa.x + seg.ta.0, oa.y + seg.ta.1);
            let moved = to_local(handle).unwrap_or(Point::new(na.x + seg.ta.0, na.y + seg.ta.1));
            seg.ta = (moved.x - na.x, moved.y - na.y);
        }
        if seg.tb != (0.0, 0.0) {
            let handle = Point::new(ob.x + seg.tb.0, ob.y + seg.tb.1);
            let moved = to_local(handle).unwrap_or(Point::new(nb.x + seg.tb.0, nb.y + seg.tb.1));
            seg.tb = (moved.x - nb.x, moved.y - nb.y);
        }
    }
    for (v, p) in net.vertices.iter_mut().zip(&new) {
        v.x = p.x;
        v.y = p.y;
    }
}

/// What a layer is made from: its geometry before the effect (page space) and its saved effect.
struct Source {
    id: NodeId,
    src: VectorNetwork,
    saved: Option<Saved>,
}

fn union_box(sources: &[Source]) -> Option<Rect> {
    let mut out: Option<Rect> = None;
    for s in sources {
        let b = s.src.stroke_path().bounding_box();
        out = Some(out.map_or(b, |u| u.union(b)));
    }
    out.filter(|b| b.width() > 1e-9 && b.height() > 1e-9)
}

/// The box the layers' sources share: the saved one when every layer has the same, else their union.
fn shared_box(sources: &[Source]) -> Option<Rect> {
    let first = sources.first().and_then(|s| s.saved.as_ref()).map(|sv| sv.rect);
    match first {
        Some(first) if sources.iter().all(|s| s.saved.as_ref().is_some_and(|sv| near_rect(sv.rect, first))) => Some(first),
        _ => union_box(sources),
    }
}

/// Put `layers` (shapes become paths first) on the plane `quad_for` gives for their box, working from
/// each layer's original geometry. Returns the layers it changed. Changes nothing but the layers.
pub fn apply(doc: &mut Document, layers: &[NodeId], quad_for: &dyn Fn(Rect) -> Result<[Point; 4]>) -> Result<Vec<NodeId>> {
    let ids: Vec<NodeId> = layers.iter().copied().filter(|id| ensure_vector(doc, *id).is_ok()).collect();
    if ids.is_empty() {
        return Err(bad(NAME, "select a shape or a path"));
    }
    let mut sources = Vec::new();
    for id in &ids {
        let Some(net) = net_of(doc, *id) else { continue };
        let saved = saved_of(doc, *id);
        let src = match &saved {
            Some(sv) => sv.src.clone(),
            None => carried(net, doc.world_transform(*id)),
        };
        sources.push(Source { id: *id, src, saved });
    }
    let rect = shared_box(&sources).ok_or_else(|| bad(NAME, "the selection needs some width and some height"))?;
    let quad = quad_for(rect)?;
    let map = Perspective::new(rect, quad).ok_or_else(|| bad(NAME, "the four corners must make a convex shape with some area"))?;
    for s in sources {
        let mut warped = s.src.clone();
        warp(&mut warped, Affine::IDENTITY, &map);
        let local = carried(&warped, doc.world_transform(s.id).inverse());
        edit(doc, s.id, |net| *net = local)?;
        let baked = page_points(doc, s.id).unwrap_or_default();
        let saved = Saved { src: s.src, rect, corners: quad, baked };
        doc.get_mut(s.id)?.plugin_data.insert(KEY.into(), encode(&saved));
    }
    Ok(ids)
}

/// Put the layers' box on `quad` now (what dragging a corner does, again and again).
pub fn set_corners(doc: &mut Document, layers: &[NodeId], quad: [Point; 4]) -> Result<Vec<NodeId>> {
    apply(doc, layers, &|_| Ok(quad))
}

fn perspective(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = req_targets(NAME, s, p)?;
    // Work it out on a copy first, so a refused set of corners leaves the document as it was.
    apply(&mut s.doc()?.clone(), &ids, &|r| target_quad(p, r))?;
    let layers = apply(s.doc_mut()?, &ids, &|r| target_quad(p, r))?;
    s.set_selection(layers.clone());
    Ok(json!({"ids": layers}))
}

/// Put the original geometry back and forget the effect.
fn perspective_reset(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = req_targets("vector.perspectiveReset", s, p)?;
    let mut done = Vec::new();
    for id in ids {
        let Some(sv) = saved_of(s.doc()?, id) else { continue };
        let local = carried(&sv.src, s.doc()?.world_transform(id).inverse());
        edit(s.doc_mut()?, id, |net| *net = local)?;
        s.doc_mut()?.get_mut(id)?.plugin_data.remove(KEY);
        done.push(id);
    }
    if done.is_empty() {
        return Err(bad("vector.perspectiveReset", "none of these layers has a perspective to reset"));
    }
    Ok(json!({"ids": done}))
}

/// Keep the result as it is and forget the original: the layer is plain geometry again.
fn perspective_release(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = req_targets("vector.perspectiveRelease", s, p)?;
    let mut done = Vec::new();
    for id in ids {
        if s.doc_mut()?.get_mut(id)?.plugin_data.remove(KEY).is_some() {
            done.push(id);
        }
    }
    if done.is_empty() {
        return Err(bad("vector.perspectiveRelease", "none of these layers has a perspective"));
    }
    Ok(json!({"ids": done}))
}

/// Give the layers the plane of another layer, scaled to their own box.
fn perspective_copy(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = req_targets("vector.perspectiveCopy", s, p)?;
    let from = p.get("from").and_then(id_of).ok_or_else(|| bad("vector.perspectiveCopy", "from is the layer to copy the perspective of"))?;
    let sv = saved_of(s.doc()?, from).ok_or_else(|| bad("vector.perspectiveCopy", "that layer has no perspective"))?;
    let (w, h) = (sv.rect.width(), sv.rect.height());
    let norm: Vec<(f64, f64)> = sv.corners.iter().map(|c| ((c.x - sv.rect.x0) / w, (c.y - sv.rect.y0) / h)).collect();
    let quad_for = |r: Rect| -> Result<[Point; 4]> {
        let at = |i: usize| norm.get(i).map(|n| Point::new(r.x0 + n.0 * r.width(), r.y0 + n.1 * r.height()));
        match (at(0), at(1), at(2), at(3)) {
            (Some(a), Some(b), Some(c), Some(d)) => Ok([a, b, c, d]),
            _ => Err(bad("vector.perspectiveCopy", "that layer's perspective is damaged")),
        }
    };
    apply(&mut s.doc()?.clone(), &ids, &quad_for)?;
    let layers = apply(s.doc_mut()?, &ids, &quad_for)?;
    s.set_selection(layers.clone());
    Ok(json!({"ids": layers}))
}
