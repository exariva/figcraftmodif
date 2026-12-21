//! Fit objects to path (`object.fitToPath`): place the selected objects, and copies of them, along the
//! path selected last, as TraceDraw's Object > Fit Objects to Path does. The placement maths is
//! `figcraft_geom::fit_path`; this file reads the layers, applies the places and makes the copies.
//!
//! Apply is one undo step; [`preview`] gives the boxes the panel draws as dashed outlines. There is
//! no live link to the path yet (TraceDraw's Live). The objects keep their parents and their
//! stacking; a copy sits right above its original.

use figcraft_doc::{Document, NodeId, NodeKind};
use figcraft_geom::fit_path::{Item, MAX_PLACED, Place, Settings, layout};
use figcraft_geom::{Affine, BezPath, Point, Rect};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::id_of;
use crate::vectoredit::ensure_vector;
use crate::{Result, Session, bad, spec};

const NAME: &str = "object.fitToPath";
/// With more objects than this the panel draws no preview (Apply still works).
pub const PREVIEW_LIMIT: usize = 200;

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "object.fitToPath",
        "Fit objects to path",
        "{ids? (the objects, then the path last; default: the selection), settings? ({keepOriginals, group, contiguous, spacing: evenly|fixed, distance, between: centers|edges, startOffset, endOffset, placeAt: start|middle|end, copies: once|number|fill, count, placement: on|above|below, offset, reference: center|box, origin: [column, row], rotation: follow|fixed, angle (degrees counterclockwise), ignoreInitial, style: none|uniform|progressive|jitter|progressiveJitter, startAngle, spin, revolutions, range, clockwise, order, reverse}; every field optional)}",
        true,
        fit_to_path
    )]
}

/// The four corners of the layer's own box in page space.
fn corners(doc: &Document, id: NodeId) -> Option<[Point; 4]> {
    let n = doc.node(id)?;
    let world = doc.world_transform(id);
    let (w, h) = (n.width, n.height);
    Some([world * Point::new(0.0, 0.0), world * Point::new(w, 0.0), world * Point::new(w, h), world * Point::new(0.0, h)])
}

fn bounds(pts: &[Point]) -> Rect {
    let first = pts.first().copied().unwrap_or(Point::ORIGIN);
    pts.iter().fold(Rect::from_points(first, first), |r, p| r.union_pt(*p))
}

/// What the maths needs to know about one object.
fn item_of(doc: &Document, id: NodeId) -> Option<Item> {
    let pts = corners(doc, id)?;
    let b = bounds(&pts);
    let centre = b.center();
    let [a, c, ..] = doc.world_transform(id).as_coeffs();
    let init = c.atan2(a);
    let back = Affine::rotate_about(-init, centre);
    let turned: Vec<Point> = pts.iter().map(|p| back * *p).collect();
    let t = bounds(&turned);
    Some(Item { id: id.0 as u64, centre, w: b.width(), h: b.height(), turned_back_w: t.width(), turned_back_h: t.height(), init })
}

/// The path's outline in page space (a shape is turned into a path on a copy of the document).
fn outline(doc: &Document, id: NodeId) -> Result<BezPath> {
    let mut scratch = doc.clone();
    ensure_vector(&mut scratch, id).map_err(|_| bad(NAME, "the last selected layer must be a path or a shape"))?;
    let world = scratch.world_transform(id);
    match scratch.node(id).map(|n| &n.kind) {
        Some(NodeKind::Vector { network }) => Ok(world * network.stroke_path()),
        _ => Err(bad(NAME, "the last selected layer must be a path or a shape")),
    }
}

/// The move that puts a place's object where it goes: turned back, turned, then carried over.
fn move_of(pl: &Place) -> Affine {
    Affine::translate(pl.target - pl.reference) * Affine::rotate_about(pl.turn, pl.reference) * Affine::rotate_about(pl.turn_back, pl.centre)
}

/// Whether the layer's position is set by its parent's auto layout (a move would be undone by it).
fn in_flow(doc: &Document, id: NodeId) -> bool {
    let Some(n) = doc.node(id) else { return false };
    n.parent.and_then(|p| doc.node(p)).is_some_and(|parent| parent.layout.is_some()) && !n.child_layout.absolute
}

/// How many of the layers before the last are left out because auto layout controls them.
pub fn skipped(doc: &Document, ids: &[NodeId]) -> usize {
    let objects = ids.split_last().map_or(&[][..], |(_, rest)| rest);
    objects.iter().filter(|id| doc.node(**id).is_some_and(|n| n.visible && !n.locked) && in_flow(doc, **id)).count()
}

/// The objects to place (the layers but the last, those that can move) and the path (the last).
fn split(doc: &Document, ids: &[NodeId]) -> Result<(Vec<NodeId>, NodeId)> {
    let Some((path, objects)) = ids.split_last() else { return Err(bad(NAME, "select the objects, then the path last")) };
    // Hidden and locked layers, layers an auto layout places, and the path itself, are left alone.
    let objects: Vec<NodeId> = objects
        .iter()
        .copied()
        .filter(|id| id != path && doc.node(*id).is_some_and(|n| n.visible && !n.locked && n.parent.is_some()) && !in_flow(doc, *id))
        .collect();
    if objects.is_empty() {
        return Err(bad(NAME, "select the objects to place (not ones an auto layout places), then the path last"));
    }
    if objects.len() > MAX_PLACED {
        return Err(bad(NAME, format!("at most {MAX_PLACED} objects at once")));
    }
    Ok((objects, *path))
}

/// Where every object goes, given the layers selected (the path last).
fn plan(doc: &Document, ids: &[NodeId], settings: &Settings) -> Result<(Vec<NodeId>, Vec<Place>)> {
    let (objects, path) = split(doc, ids)?;
    let route = outline(doc, path)?;
    let items: Vec<Item> = objects.iter().filter_map(|id| item_of(doc, *id)).collect();
    if items.len() != objects.len() {
        return Err(bad(NAME, "an object has no box"));
    }
    let places = layout(&route, &items, settings);
    if places.is_empty() {
        return Err(bad(NAME, "the path has no length"));
    }
    Ok((objects, places))
}

/// What the panel says about a selection (the objects, then the path last): how many objects and what
/// kind the path is. `None` when it cannot be fitted.
pub fn summary(doc: &Document, ids: &[NodeId]) -> Option<(usize, &'static str)> {
    let (objects, path) = split(doc, ids).ok()?;
    let kind = match &doc.node(path)?.kind {
        NodeKind::Vector { .. } => "path",
        _ => "shape",
    };
    Some((objects.len(), kind))
}

/// The boxes (page space) the objects and copies would have after the fit: what the panel draws as dashed
/// outlines. Empty when it cannot be fitted or there are more than [`PREVIEW_LIMIT`] places.
pub fn preview(doc: &Document, ids: &[NodeId], settings: &Settings) -> Vec<[Point; 4]> {
    let Ok((objects, places)) = plan(doc, ids, settings) else { return Vec::new() };
    if places.len() > PREVIEW_LIMIT {
        return Vec::new();
    }
    places
        .iter()
        .filter_map(|pl| {
            let src = *objects.get(pl.item)?;
            let m = move_of(pl);
            let c = corners(doc, src)?;
            Some(c.map(|p| m * p))
        })
        .collect()
}

/// Put layer `id` through `m` in page space.
fn apply_move(doc: &mut Document, id: NodeId, m: Affine) -> Result<()> {
    let parent = doc.get(id)?.parent;
    let parent_world = parent.map_or(Affine::IDENTITY, |p| doc.world_transform(p));
    let world = doc.world_transform(id);
    doc.get_mut(id)?.transform = parent_world.inverse() * m * world;
    Ok(())
}

/// A copy of `src` right above it, in the same parent, with the same transform.
fn copy_of(doc: &mut Document, src: NodeId) -> Result<NodeId> {
    let parent = doc.get(src)?.parent.ok_or_else(|| bad(NAME, "a page cannot be copied"))?;
    let at = doc.index_in_parent(src).map(|x| x + 1);
    Ok(crate::components::copy_in_file(doc, src, parent, at)?)
}

fn fit_to_path(s: &mut Session, p: &Value) -> Result<Value> {
    let settings: Settings = serde_json::from_value(p.get("settings").cloned().unwrap_or_else(|| json!({}))).map_err(|e| bad(NAME, e.to_string()))?;
    let ids: Vec<NodeId> = match p.get("ids").and_then(Value::as_array) {
        Some(list) => list.iter().filter_map(id_of).collect(),
        None => s.selection(),
    };
    let (objects, places) = plan(s.doc()?, &ids, &settings)?;
    let n = objects.len();
    let mut placed = Vec::with_capacity(places.len());
    let doc = s.doc_mut()?;
    for (k, pl) in places.iter().enumerate() {
        let src = *objects.get(pl.item).ok_or_else(|| bad(NAME, "no such object"))?;
        // The first n places use the originals, unless they are to stay where they are.
        let id = if k < n && !settings.keep_originals { src } else { copy_of(doc, src)? };
        apply_move(doc, id, move_of(pl))?;
        placed.push(id);
    }
    if settings.group && placed.len() >= 2 {
        let group = crate::cmd::structure::group(s, &placed, "Fit to path")?;
        s.set_selection(vec![group]);
        return Ok(json!({"ids": [group], "placed": placed}));
    }
    s.set_selection(placed.clone());
    Ok(json!({"ids": placed}))
}
