//! Fit objects to path (`object.fitToPath`): place the selected objects, and copies of them, along the
//! path selected last, as TraceDraw's Object > Fit Objects to Path does. The placement maths is
//! `figcraft_geom::fit_path`; this file reads the layers, applies the places and makes the copies.
//!
//! Step 1 is apply only: one undo step, no preview and no live link to the path (TraceDraw's Live).
//! The objects keep their parents and their stacking; a copy sits right above its original.

use figcraft_doc::{Document, NodeId, NodeKind};
use figcraft_geom::fit_path::{Item, MAX_PLACED, Place, Settings, layout};
use figcraft_geom::{Affine, BezPath, Point, Rect, Shape};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::id_of;
use crate::vectoredit::ensure_vector;
use crate::{Result, Session, bad, spec};

const NAME: &str = "object.fitToPath";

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
    pts.iter().fold(Rect::from_points(pts[0], pts[0]), |r, p| r.union_pt(*p))
}

/// What the maths needs to know about one object.
fn item_of(doc: &Document, id: NodeId) -> Option<Item> {
    let pts = corners(doc, id)?;
    let b = bounds(&pts);
    let centre = b.center();
    let [a, bb, ..] = doc.world_transform(id).as_coeffs();
    let init = bb.atan2(a);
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
        Some(NodeKind::Vector { network }) => Ok((world * network.stroke_path()).to_path(0.1)),
        _ => Err(bad(NAME, "the last selected layer must be a path or a shape")),
    }
}

/// The move that puts a place's object where it goes: turned back, turned, then carried over.
fn move_of(pl: &Place) -> Affine {
    Affine::translate(pl.target - pl.reference) * Affine::rotate_about(pl.turn, pl.reference) * Affine::rotate_about(pl.turn_back, pl.centre)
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
    crate::components::copy_in_file(doc, src, parent, at)
}

fn fit_to_path(s: &mut Session, p: &Value) -> Result<Value> {
    let settings: Settings = serde_json::from_value(p.get("settings").cloned().unwrap_or_else(|| json!({}))).map_err(|e| bad(NAME, e.to_string()))?;
    let mut ids: Vec<NodeId> = match p.get("ids").and_then(Value::as_array) {
        Some(list) => list.iter().filter_map(id_of).collect(),
        None => s.selection(),
    };
    let Some(path) = ids.pop() else { return Err(bad(NAME, "select the objects, then the path last")) };
    ids.retain(|id| *id != path);
    {
        let doc = s.doc()?;
        // Hidden and locked layers are left alone.
        ids.retain(|id| doc.node(*id).is_some_and(|n| n.visible && !n.locked && n.parent.is_some()));
    }
    if ids.is_empty() {
        return Err(bad(NAME, "select the objects to place, then the path last"));
    }
    if ids.len() > MAX_PLACED {
        return Err(bad(NAME, format!("at most {MAX_PLACED} objects at once")));
    }
    let places = {
        let doc = s.doc()?;
        let route = outline(doc, path)?;
        let items: Vec<Item> = ids.iter().filter_map(|id| item_of(doc, *id)).collect();
        if items.len() != ids.len() {
            return Err(bad(NAME, "an object has no box"));
        }
        layout(&route, &items, &settings)
    };
    if places.is_empty() {
        return Err(bad(NAME, "the path has no length"));
    }
    let n = ids.len();
    let mut placed = Vec::with_capacity(places.len());
    let doc = s.doc_mut()?;
    for (k, pl) in places.iter().enumerate() {
        let src = *ids.get(pl.item).ok_or_else(|| bad(NAME, "no such object"))?;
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
