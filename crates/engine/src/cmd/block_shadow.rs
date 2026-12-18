//! Block shadow: a solid, flat shadow cast from a shape (or a group) along a direction, kept live
//! until it is broken apart. The options (depth, direction, colour, gap) and the shape of the
//! shadow follow TraceDraw's Block Shadow effect (tracedraw/tracedraw, MIT or Apache-2.0): the
//! union of the shape, its copy moved by the offset, and the strip each edge facing the offset
//! sweeps along it.
//!
//! Like Contour, the shape and its shadow live in a group; the settings are saved on the group and
//! the shadow layer is rebuilt when the shape (or any layer inside it) changes. Break apart keeps
//! the shadow as a plain shape.

use figcraft_color::{Color, Paint};
use figcraft_doc::{BoolOp, Document, Node, NodeId, NodeKind, StrokeAlign, StrokeJoin, StrokeProps, VectorNetwork};
use figcraft_geom::kurbo::PathEl;
use figcraft_geom::{Affine, BezPath, Point, Shape, Vec2};
use figcraft_render::FillRule;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

use super::CommandSpec;
use crate::params::{id_of, num_or, req_targets, string};
use crate::{Result, Session, bad, spec};

/// The longest shadow, in pixels.
const MAX_DEPTH: f64 = 10_000.0;
/// How exactly curves are flattened to find the strips (pixels).
const FLATNESS: f64 = 0.05;
/// The most flattened edges one shadow takes (past this it is refused, so the app never stalls).
const MAX_EDGES: usize = 60_000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "vector.blockShadow",
            "Block shadow",
            "{ids?, depth? (px, default 20), angle? (degrees, 0 = right, counter-clockwise, default -45 = down and right), color? (default 60% black), gap? (px of clear band, default 0)} casts a live block shadow; selecting a shape that already has one changes it",
            true,
            block_shadow
        ),
        spec!(
            "vector.blockShadowUpdate",
            "Update block shadow",
            "{id?, depth?, angle?, color?, gap?} changes the settings of a block shadow group and rebuilds the shadow; with no settings it just refreshes",
            true,
            block_shadow_update
        ),
        spec!("vector.blockShadowClear", "Clear block shadow", "{ids?} takes the block shadow away and leaves the shape", true, block_shadow_clear),
        spec!(
            "vector.blockShadowBreak",
            "Break block shadow apart",
            "{ids?} turns a block shadow group into plain shapes (the shadow stays, the live settings go)",
            true,
            block_shadow_break
        ),
    ]
}

/// Where a block shadow group keeps its settings and its shape, as JSON, in `plugin_data`.
pub const DATA_KEY: &str = "figcraft.blockShadow";
/// Marks the shadow layer a group made (it is replaced on every update).
const SHADOW_KEY: &str = "figcraft.blockShadowLayer";
/// The setting names, as the commands take them.
const KEYS: [&str; 4] = ["depth", "angle", "color", "gap"];

/// The settings, checked and turned into what the maker needs.
struct Settings {
    depth: f64,
    angle: f64,
    color: Color,
    gap: f64,
}

impl Settings {
    fn parse(p: &Value) -> Result<Settings> {
        let depth = num_or(p, "depth", 20.0);
        let angle = num_or(p, "angle", -45.0);
        let gap = num_or(p, "gap", 0.0);
        if !(depth.is_finite() && angle.is_finite() && gap.is_finite()) {
            return Err(bad("vector.blockShadow", "`depth`, `angle` and `gap` must be numbers"));
        }
        let color = match string(p, "color") {
            Some(s) => Color::parse_css(&s).ok_or_else(|| bad("vector.blockShadow", format!("`color` is not a colour: {s}")))?,
            None => Color::new(0.0, 0.0, 0.0, 0.6),
        };
        Ok(Settings { depth: depth.clamp(0.0, MAX_DEPTH), angle, color, gap: gap.clamp(0.0, MAX_DEPTH) })
    }

    /// The offset in page space: 0 degrees is right, counter-clockwise is positive (y runs down).
    fn page_offset(&self) -> Vec2 {
        let a = self.angle.to_radians();
        Vec2::new(self.depth * a.cos(), -self.depth * a.sin())
    }
}

/// The saved settings with the ones in `p` laid over them.
fn merged(base: &Map<String, Value>, p: &Value) -> Map<String, Value> {
    let mut out = base.clone();
    for k in KEYS {
        if let Some(v) = p.get(k) {
            out.insert(k.into(), v.clone());
        }
    }
    out
}

/// `path` grown by `d` pixels with mitred corners; `None` when nothing comes out.
fn grown(path: &BezPath, d: f64) -> Option<BezPath> {
    let props = StrokeProps { weight: d * 2.0, join: StrokeJoin::Miter, align: StrokeAlign::Center, ..Default::default() };
    let ring = figcraft_pathops::stroke_center(path, d * 2.0, &props);
    if ring.elements().is_empty() {
        return Some(path.clone());
    }
    let out = figcraft_pathops::boolean(&[path.clone(), ring], BoolOp::Union).ok()?;
    (!out.elements().is_empty()).then_some(out)
}

/// The signed area of a closed polygon (the shoelace sum): its sign says which way round it runs.
fn signed_area(poly: &[Point]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| poly[i].x * poly[(i + 1) % n].y - poly[(i + 1) % n].x * poly[i].y).sum::<f64>() / 2.0
}

/// The block shadow of `outline` along `off` (all in one space): the outline, its copy moved by
/// `off` and the strip every edge facing `off` sweeps, joined in one pass; with `gap` above 0 the
/// outline grown by `gap` is cut away. `None` when the shape is empty or has too many edges.
pub(crate) fn shadow_path(outline: &BezPath, even_odd: bool, off: Vec2, gap: f64) -> Option<BezPath> {
    let base = figcraft_pathops::normalize_with_rule(outline, even_odd).ok()?;
    if base.elements().is_empty() {
        return None;
    }
    let mut polys: Vec<Vec<Point>> = Vec::new();
    let mut cur: Vec<Point> = Vec::new();
    figcraft_geom::kurbo::flatten(base.iter(), FLATNESS, |el| match el {
        PathEl::MoveTo(p) => {
            if cur.len() > 1 {
                polys.push(std::mem::take(&mut cur));
            }
            cur = vec![p];
        }
        PathEl::LineTo(p) => cur.push(p),
        PathEl::ClosePath => {
            if cur.len() > 1 {
                polys.push(std::mem::take(&mut cur));
            }
        }
        _ => {}
    });
    if cur.len() > 1 {
        polys.push(cur);
    }
    let edges: usize = polys.iter().map(Vec::len).sum();
    if edges > MAX_EDGES {
        return None;
    }
    // Which way round the outer contours run (holes run the other way): the strips run that way too,
    // so one non-zero pass reads them all as solid.
    let sigma = if polys.iter().map(|p| signed_area(p)).sum::<f64>() < 0.0 { -1.0 } else { 1.0 };
    // One path: the shape, its moved copy, and a strip for every edge that faces the offset (an
    // edge whose outward side, away from the material, looks the way the shadow goes). The edges
    // facing away add nothing.
    let mut all = base.clone();
    let mut moved = base.clone();
    moved.apply_affine(Affine::translate(off));
    all.extend(moved.elements().iter().copied());
    for poly in &polys {
        let n = poly.len();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let e = b - a;
            let outward = Vec2::new(e.y, -e.x) * sigma;
            if outward.dot(off) <= 1e-9 {
                continue;
            }
            let mut q = [a, b, b + off, a + off];
            if signed_area(&q) * sigma < 0.0 {
                q.reverse();
            }
            all.move_to(q[0]);
            for p in &q[1..] {
                all.line_to(*p);
            }
            all.close_path();
        }
    }
    let mut out = figcraft_pathops::simplify_with_rule(&all, false).ok()?;
    if gap > 0.0
        && let Some(cut) = grown(&base, gap)
    {
        out = figcraft_pathops::boolean(&[out, cut], BoolOp::Subtract).ok()?;
    }
    (!out.elements().is_empty()).then_some(out)
}

/// The outline of `n` in its own space: a shape's, or for a group the union of what its layers
/// cover (each in the group's space), so a group casts one shadow of all its layers together.
fn outline_of(doc: &Document, n: &Node, depth: usize) -> Option<(BezPath, bool)> {
    if let Some((p, rule)) = figcraft_render::node_outline(doc, n) {
        return Some((p, rule == FillRule::EvenOdd));
    }
    if depth > 32 || n.children.is_empty() {
        return None;
    }
    let mut parts: Vec<BezPath> = Vec::new();
    for c in n.children.iter().filter_map(|c| doc.node(*c)).filter(|c| c.visible) {
        let Some((p, even_odd)) = outline_of(doc, c, depth + 1) else { continue };
        let mut p = figcraft_pathops::normalize_with_rule(&p, even_odd).ok()?;
        p.apply_affine(c.transform);
        if !p.elements().is_empty() {
            parts.push(p);
        }
    }
    if parts.is_empty() {
        return None;
    }
    let joined = if parts.len() == 1 { parts.remove(0) } else { figcraft_pathops::boolean(&parts, BoolOp::Union).ok()? };
    Some((joined, false))
}

/// Read the settings and the shape id a block shadow group saved.
fn saved(doc: &Document, group: NodeId) -> Result<(Map<String, Value>, NodeId)> {
    let n = doc.get(group)?;
    let data: Option<Map<String, Value>> = n.plugin_data.get(DATA_KEY).and_then(|t| serde_json::from_str(t).ok());
    let Some(mut data) = data else { return Err(bad("vector.blockShadow", "that is not a block shadow group")) };
    let source = data.remove("source").and_then(|v| id_of(&v)).filter(|src| n.children.contains(src));
    match source {
        Some(src) => Ok((data, src)),
        None => Err(bad("vector.blockShadow", "the shape inside this block shadow is gone; break it apart instead")),
    }
}

/// Throw away the group's old shadow and cast a new one from the shape inside it, as `data` says;
/// then save `data` on the group.
fn rebuild(doc: &mut Document, group: NodeId, source: NodeId, data: &Map<String, Value>) -> Result<()> {
    let set = Settings::parse(&Value::Object(data.clone()))?;
    let n = doc.get(source)?.clone();
    let Some((path, even_odd)) = outline_of(doc, &n, 0) else {
        return Err(bad("vector.blockShadow", "this shape has no outline to cast a shadow from"));
    };
    // The offset is in page space; the shape's own space may be turned or scaled.
    let inv = doc.world_transform(source).inverse();
    let off = (inv * Point::new(set.page_offset().x, set.page_offset().y)) - (inv * Point::ZERO);
    let gap = set.gap / doc.world_transform(source).determinant().abs().sqrt().max(1e-9);
    let made = shadow_path(&path, even_odd, off, gap);
    // Out with the old shadow.
    let old: Vec<NodeId> =
        doc.get(group)?.children.iter().copied().filter(|c| doc.node(*c).is_some_and(|k| k.plugin_data.contains_key(SHADOW_KEY))).collect();
    for c in old {
        doc.remove(c)?;
    }
    if let Some(mut shape) = made {
        let bb = shape.bounding_box();
        shape.apply_affine(Affine::translate((-bb.x0, -bb.y0)));
        let vid = doc.alloc_id();
        let mut v = Node::new(vid, NodeKind::Vector { network: VectorNetwork::from_path(&shape).into() }, "Block shadow", bb.width(), bb.height());
        v.transform = n.transform * Affine::translate((bb.x0, bb.y0));
        v.fills = vec![Paint::solid(set.color)];
        v.opacity = n.opacity;
        v.plugin_data.insert(SHADOW_KEY.into(), "1".into());
        let at = doc.index_in_parent(source).unwrap_or(0);
        doc.insert(v, group, Some(at))?;
    }
    doc.fit_to_children(group)?;
    doc.fit_ancestors(group);
    let mut keep = data.clone();
    keep.insert("source".into(), json!(source));
    keep.insert("sig".into(), json!(signature(doc, source)));
    doc.get_mut(group)?.plugin_data.insert(DATA_KEY.into(), Value::Object(keep).to_string());
    Ok(())
}

/// Cast a block shadow from each selected shape (or change the one it already has).
fn block_shadow(s: &mut Session, p: &Value) -> Result<Value> {
    Settings::parse(&Value::Object(merged(&Map::new(), p)))?; // refuse bad settings before touching anything
    let mut made = Vec::new();
    for id in req_targets("vector.blockShadow", s, p)? {
        let n = s.doc()?.get(id)?;
        // A shape already inside a block shadow group: change that one.
        if let Some(parent) = n.parent
            && s.doc()?.node(parent).is_some_and(|g| g.plugin_data.contains_key(DATA_KEY))
        {
            let (base, source) = saved(s.doc()?, parent)?;
            rebuild(s.doc_mut()?, parent, source, &merged(&base, p))?;
            made.push(parent);
            continue;
        }
        if n.plugin_data.contains_key(DATA_KEY) {
            let (base, source) = saved(s.doc()?, id)?;
            rebuild(s.doc_mut()?, id, source, &merged(&base, p))?;
            made.push(id);
            continue;
        }
        // A page has no outline; shapes, text and groups (the union of their layers) do.
        if n.parent.is_none() || matches!(n.kind, NodeKind::Page { .. }) {
            continue;
        }
        let g = super::structure::group(s, &[id], "Block shadow")?;
        if let Err(e) = rebuild(s.doc_mut()?, g, id, &merged(&Map::new(), p)) {
            let _ = s.execute("object.ungroup", &json!({"ids": [g]}));
            return Err(e);
        }
        made.push(g);
    }
    if made.is_empty() {
        return Err(bad("vector.blockShadow", "select a shape, text or group"));
    }
    s.set_selection(made.clone());
    Ok(json!({"ids": made}))
}

/// Change a block shadow group's settings and rebuild its shadow.
fn block_shadow_update(s: &mut Session, p: &Value) -> Result<Value> {
    let group =
        *req_targets("vector.blockShadowUpdate", s, p)?.first().ok_or_else(|| bad("vector.blockShadowUpdate", "select a block shadow group"))?;
    let (base, source) = saved(s.doc()?, group)?;
    rebuild(s.doc_mut()?, group, source, &merged(&base, p))?;
    Ok(json!({"ids": [group]}))
}

/// Take the shadow away: the shadow layer goes and the group is undone, leaving the shape.
fn block_shadow_clear(s: &mut Session, p: &Value) -> Result<Value> {
    let mut done = Vec::new();
    for id in req_targets("vector.blockShadowClear", s, p)? {
        let doc = s.doc_mut()?;
        let group = if doc.get(id)?.plugin_data.contains_key(DATA_KEY) {
            id
        } else if let Some(parent) = doc.get(id)?.parent.filter(|g| doc.node(*g).is_some_and(|k| k.plugin_data.contains_key(DATA_KEY))) {
            parent
        } else {
            continue;
        };
        let (_, source) = saved(doc, group)?;
        let layers: Vec<NodeId> =
            doc.get(group)?.children.iter().copied().filter(|c| doc.node(*c).is_some_and(|k| k.plugin_data.contains_key(SHADOW_KEY))).collect();
        for c in layers {
            doc.remove(c)?;
        }
        doc.get_mut(group)?.plugin_data.remove(DATA_KEY);
        s.execute("object.ungroup", &json!({"ids": [group]}))?;
        done.push(source);
    }
    if done.is_empty() {
        return Err(bad("vector.blockShadowClear", "select a shape that has a block shadow"));
    }
    s.set_selection(done.clone());
    Ok(json!({"ids": done}))
}

/// Keep the shadow but drop the live settings.
fn block_shadow_break(s: &mut Session, p: &Value) -> Result<Value> {
    let mut done = Vec::new();
    for id in req_targets("vector.blockShadowBreak", s, p)? {
        let doc = s.doc_mut()?;
        let group = if doc.get(id)?.plugin_data.contains_key(DATA_KEY) {
            id
        } else if let Some(parent) = doc.get(id)?.parent.filter(|g| doc.node(*g).is_some_and(|k| k.plugin_data.contains_key(DATA_KEY))) {
            parent
        } else {
            continue;
        };
        let kids = doc.get(group)?.children.clone();
        doc.get_mut(group)?.plugin_data.remove(DATA_KEY);
        for k in kids {
            if let Some(kn) = doc.node_mut(k) {
                kn.plugin_data.remove(SHADOW_KEY);
            }
        }
        done.push(group);
    }
    if done.is_empty() {
        return Err(bad("vector.blockShadowBreak", "select a block shadow group"));
    }
    Ok(json!({"ids": done}))
}

/// What the shadow depends on in the shape inside: its outline, size, look and place on the page,
/// and for a group the same of every layer inside it.
fn signature(doc: &Document, source: NodeId) -> String {
    use std::hash::{Hash, Hasher};
    fn add(doc: &Document, id: NodeId, depth: usize, text: &mut String) {
        let Some(n) = doc.node(id) else { return };
        text.push_str(&format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{}|{:?};",
            n.transform.as_coeffs().map(|c| (c * 1000.0).round() as i64),
            n.kind,
            n.fills,
            n.strokes,
            n.stroke,
            (n.width, n.height),
            n.visible,
            n.opacity
        ));
        if depth < 32 {
            for c in &n.children {
                add(doc, *c, depth + 1, text);
            }
        }
    }
    if doc.node(source).is_none() {
        return String::new();
    }
    let mut text = format!("{:?}|", doc.world_transform(source).as_coeffs().map(|c| (c * 1000.0).round() as i64));
    add(doc, source, 0, &mut text);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    format!("{:x}", h.finish())
}

/// Rebuild every block shadow whose shape changed since its shadow was cast: called after each edit
/// with the layers it touched, so the shadow follows the shape as TraceDraw's live effect does.
/// Returns whether anything was rebuilt.
pub(crate) fn refresh_live(doc: &mut Document, touched: &BTreeSet<NodeId>) -> bool {
    let mut groups = BTreeSet::new();
    for id in touched {
        // The block shadow group itself, or the one whose shape (or a layer inside it) changed.
        let mut cur = *id;
        for _ in 0..64 {
            let Some(n) = doc.node(cur) else { break };
            if n.plugin_data.contains_key(DATA_KEY) {
                groups.insert(cur);
                break;
            }
            if n.plugin_data.contains_key(SHADOW_KEY) {
                break;
            }
            match n.parent {
                Some(p) => cur = p,
                None => break,
            }
        }
    }
    let mut done = false;
    for g in groups {
        let Ok((data, source)) = saved(doc, g) else { continue };
        let fresh = signature(doc, source);
        if data.get("sig").and_then(Value::as_str) == Some(fresh.as_str()) {
            continue;
        }
        done |= rebuild(doc, g, source, &data).is_ok();
    }
    done
}

/// A block shadow group's drag handle: the shape's middle and the end of the shadow, in page space.
pub struct ShadowHandle {
    pub anchor: Point,
    pub at: Point,
}

/// The handle of the selected block shadow group `group`.
pub fn handle(doc: &Document, group: NodeId) -> Option<ShadowHandle> {
    let (data, source) = saved(doc, group).ok()?;
    let set = Settings::parse(&Value::Object(data)).ok()?;
    let n = doc.node(source)?;
    let anchor = doc.world_transform(source) * Point::new(n.width / 2.0, n.height / 2.0);
    let at = anchor + set.page_offset();
    (at.x.is_finite() && at.y.is_finite()).then_some(ShadowHandle { anchor, at })
}

/// The saved settings of block shadow group `group` for the panel: depth, angle, colour as CSS
/// text and gap (the defaults where one was never set).
pub fn settings_of(doc: &Document, group: NodeId) -> Option<(f64, f64, String, f64)> {
    let (data, _) = saved(doc, group).ok()?;
    let set = Settings::parse(&Value::Object(data)).ok()?;
    Some((set.depth, set.angle, set.color.to_css_hex(), set.gap))
}

/// The shadow's depth (the handle's readout).
pub fn depth_of(doc: &Document, group: NodeId) -> Option<f64> {
    let (data, _) = saved(doc, group).ok()?;
    data.get("depth").and_then(Value::as_f64)
}

/// Move the end of `group`'s shadow to page point `p`: depth and direction follow the handle.
pub fn drag_handle(doc: &mut Document, group: NodeId, p: Point) -> Result<()> {
    let Some(h) = handle(doc, group) else { return Ok(()) };
    let (mut data, source) = saved(doc, group)?;
    let v = p - h.anchor;
    let depth = v.hypot().min(MAX_DEPTH);
    if !depth.is_finite() {
        return Ok(());
    }
    let angle = if depth < 1e-9 { 0.0 } else { (-v.y).atan2(v.x).to_degrees() };
    data.insert("depth".into(), json!((depth * 100.0).round() / 100.0));
    data.insert("angle".into(), json!((angle * 100.0).round() / 100.0));
    rebuild(doc, group, source, &data)
}
