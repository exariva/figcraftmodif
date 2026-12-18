//! Contour: concentric copies of a shape, inside, outside or both, stepping from the shape's colour
//! to an end colour. The options (steps, distance, direction, corners, colours, colour blend,
//! spacing and colour acceleration) follow TraceDraw's Contour effect (tracedraw/tracedraw, MIT or
//! Apache-2.0); the rings are made with FigCraft's own path operations, in pixels.

use figcraft_color::{Color, Paint};
use figcraft_doc::{BoolOp, Document, Node, NodeId, NodeKind, StrokeAlign, StrokeJoin, StrokeProps, VectorNetwork};
use figcraft_geom::{Affine, BezPath, Point, Shape, Vec2};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

use super::CommandSpec;
use crate::params::{id_of, num_or, req_targets, string};
use crate::{Result, Session, bad, spec};

/// The most rings one Contour makes (each ring is a boolean operation).
const MAX_STEPS: u32 = 100;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "vector.contour",
            "Contour",
            "{ids?, steps? (1-100, default 3), offset? (px per step, default 10), direction? outside|inside|both|center, corners? miter|round|bevel, fillTo? (colour the last ring reaches, default white), outlineTo? (same for rings' outlines), colorBlend? rgb|hsbClockwise|hsbCounterClockwise, accelObjects? (-1..1), accelColors? (-1..1)}",
            true,
            contour
        ),
        spec!(
            "vector.contourUpdate",
            "Update Contour",
            "{id?, steps?, offset?, direction?, corners?, fillTo?, outlineTo?, colorBlend?, accelObjects?, accelColors?} changes the settings of a Contour group and rebuilds its rings from the shape inside; with no settings it just refreshes",
            true,
            contour_update
        ),
        spec!(
            "vector.contourExpand",
            "Expand Contour",
            "{id?} turns a Contour group into plain shapes (the rings stay, the live settings go)",
            true,
            contour_expand
        ),
    ]
}

/// Where a Contour group keeps its settings and its shape, as JSON, in `plugin_data`.
pub const DATA_KEY: &str = "figcraft.contour";
/// Marks the ring layers a Contour group made (they are replaced on every update).
const RING_KEY: &str = "figcraft.contourRing";
/// The setting names, as the command takes them.
const KEYS: [&str; 9] = ["steps", "offset", "direction", "corners", "fillTo", "outlineTo", "colorBlend", "accelObjects", "accelColors"];

/// How the colours of the rings run from the shape's colour to the end colour.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Blend {
    Rgb,
    HsbClockwise,
    HsbCounterClockwise,
}

/// `t` (0 to 1) bent by an acceleration `a` (-1 to 1): positive packs steps toward the start, negative
/// toward the end (from TraceDraw).
pub(crate) fn accelerate(t: f64, a: f64) -> f64 {
    let a = if a.is_finite() { a.clamp(-1.0, 1.0) } else { 0.0 };
    if !t.is_finite() {
        return 0.0;
    }
    t.clamp(0.0, 1.0).powf(4f64.powf(a))
}

fn to_hsb(c: Color) -> (f32, f32, f32) {
    let (r, g, b) = (c.r, c.g, c.b);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= 1e-6 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h.rem_euclid(360.0), if max <= 0.0 { 0.0 } else { d / max }, max)
}

fn from_hsb(h: f32, s: f32, v: f32, a: f32) -> Color {
    let h = h.rem_euclid(360.0) / 60.0;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color::new(r, g, b, a)
}

/// The colour `t` (0 to 1) of the way from `a` to `b`.
pub(crate) fn mix(a: Color, b: Color, t: f64, blend: Blend) -> Color {
    let t = t.clamp(0.0, 1.0) as f32;
    if blend == Blend::Rgb {
        return a.lerp(b, t);
    }
    let ((h1, s1, v1), (h2, s2, v2)) = (to_hsb(a), to_hsb(b));
    let mut dh = h2 - h1;
    if blend == Blend::HsbClockwise && dh < 0.0 {
        dh += 360.0;
    }
    if blend == Blend::HsbCounterClockwise && dh > 0.0 {
        dh -= 360.0;
    }
    from_hsb(h1 + dh * t, s1 + (s2 - s1) * t, v1 + (v2 - v1) * t, a.a + (b.a - a.a) * t)
}

/// `path` grown by `d` pixels (shrunk when negative), its corners turned as `join` says; `None` when
/// nothing is left.
fn offset(path: &BezPath, d: f64, join: StrokeJoin) -> Option<BezPath> {
    let props = StrokeProps { weight: d.abs() * 2.0, join, align: StrokeAlign::Center, ..Default::default() };
    let ring = figcraft_pathops::stroke_center(path, d.abs() * 2.0, &props);
    if ring.elements().is_empty() {
        return None;
    }
    let op = if d >= 0.0 { BoolOp::Union } else { BoolOp::Subtract };
    let out = figcraft_pathops::boolean(&[path.clone(), ring], op).ok()?;
    (!out.elements().is_empty()).then_some(out)
}

fn colour_param(p: &Value, key: &str) -> Option<Color> {
    string(p, key).and_then(|s| Color::parse_css(&s))
}

/// The settings, checked and turned into what the maker needs.
struct Settings {
    steps: u32,
    step: f64,
    outside: bool,
    inside: bool,
    to_center: bool,
    join: StrokeJoin,
    blend: Blend,
    fill_to: Color,
    outline_to: Option<Color>,
    accel_objects: f64,
    accel_colors: f64,
}

impl Settings {
    fn parse(p: &Value) -> Result<Settings> {
        let steps = num_or(p, "steps", 3.0);
        let step = num_or(p, "offset", 10.0);
        if !(steps.is_finite() && step.is_finite() && step > 0.0) {
            return Err(bad("vector.contour", "`steps` and `offset` must be numbers, and offset above 0"));
        }
        let direction = string(p, "direction").unwrap_or_else(|| "outside".into()).to_ascii_lowercase();
        let (outside, inside, to_center) = match direction.as_str() {
            "outside" => (true, false, false),
            "inside" => (false, true, false),
            "both" => (true, true, false),
            "center" | "centre" | "tocenter" => (false, true, true),
            other => return Err(bad("vector.contour", format!("`direction` must be outside, inside, both or center, not `{other}`"))),
        };
        let join = match string(p, "corners").unwrap_or_else(|| "round".into()).to_ascii_lowercase().as_str() {
            "miter" | "mitre" | "sharp" => StrokeJoin::Miter,
            "bevel" => StrokeJoin::Bevel,
            _ => StrokeJoin::Round,
        };
        let blend = match string(p, "colorBlend").unwrap_or_default().to_ascii_lowercase().as_str() {
            "hsbclockwise" | "clockwise" => Blend::HsbClockwise,
            "hsbcounterclockwise" | "counterclockwise" => Blend::HsbCounterClockwise,
            _ => Blend::Rgb,
        };
        Ok(Settings {
            steps: steps.round().clamp(1.0, f64::from(MAX_STEPS)) as u32,
            step,
            outside,
            inside,
            to_center,
            join,
            blend,
            fill_to: colour_param(p, "fillTo").unwrap_or(Color::WHITE),
            outline_to: colour_param(p, "outlineTo"),
            accel_objects: num_or(p, "accelObjects", 0.0),
            accel_colors: num_or(p, "accelColors", 0.0),
        })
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

/// Read the settings and the shape id a Contour group saved.
fn saved(doc: &Document, group: NodeId) -> Result<(Map<String, Value>, NodeId)> {
    let n = doc.get(group)?;
    let data: Option<Map<String, Value>> = n.plugin_data.get(DATA_KEY).and_then(|t| serde_json::from_str(t).ok());
    let Some(mut data) = data else { return Err(bad("vector.contour", "that is not a Contour group")) };
    let source = data.remove("source").and_then(|v| id_of(&v)).filter(|src| n.children.contains(src));
    match source {
        Some(src) => Ok((data, src)),
        None => Err(bad("vector.contour", "the shape inside this Contour is gone; expand it instead")),
    }
}

/// Throw away the group's old rings and make new ones round the shape inside it, as `data` says;
/// then save `data` on the group.
fn rebuild(doc: &mut Document, group: NodeId, source: NodeId, data: &Map<String, Value>) -> Result<()> {
    let set = Settings::parse(&Value::Object(data.clone()))?;
    let n = doc.get(source)?.clone();
    let Some((path, _)) = figcraft_render::node_outline(doc, &n) else {
        return Err(bad("vector.contour", "this shape has no outline to contour"));
    };
    let from_fill = n.fills.iter().filter(|f| f.visible).find_map(Paint::solid_color).unwrap_or(Color::DEFAULT_SHAPE);
    let from_line = n.strokes.iter().filter(|f| f.visible).find_map(Paint::solid_color);

    // Each ring's distance: step i of n is at n * offset * accelerate(i / n); to the centre, steps
    // of one offset each until nothing is left.
    let mut rings: Vec<(BezPath, bool)> = Vec::new(); // (outline, is outside)
    let mut sides = Vec::new();
    if set.outside {
        sides.push(true);
    }
    if set.inside {
        sides.push(false);
    }
    for out_side in sides {
        let sign = if out_side { 1.0 } else { -1.0 };
        let count = if set.to_center { MAX_STEPS } else { set.steps };
        for i in 1..=count {
            let d = if set.to_center {
                set.step * f64::from(i)
            } else {
                set.step * f64::from(set.steps) * accelerate(f64::from(i) / f64::from(set.steps), set.accel_objects)
            };
            let Some(ring) = offset(&path, sign * d, set.join) else { break };
            rings.push((ring, out_side));
        }
    }
    let total = rings.len() as f64;
    let per_side = if set.outside && set.inside { total / 2.0 } else { total };
    let mut outside_layers = Vec::new();
    let mut inside_layers = Vec::new();
    let (mut seen_out, mut seen_in) = (0.0, 0.0);
    for (mut ring, out_side) in rings {
        let rank = if out_side {
            seen_out += 1.0;
            seen_out
        } else {
            seen_in += 1.0;
            seen_in
        };
        let t = accelerate(rank / per_side.max(1.0), set.accel_colors);
        let bb = ring.bounding_box();
        ring.apply_affine(Affine::translate((-bb.x0, -bb.y0)));
        let vid = doc.alloc_id();
        let mut v = Node::new(vid, NodeKind::Vector { network: VectorNetwork::from_path(&ring).into() }, n.name.clone(), bb.width(), bb.height());
        v.transform = n.transform * Affine::translate((bb.x0, bb.y0));
        v.fills = vec![Paint::solid(mix(from_fill, set.fill_to, t, set.blend))];
        if let Some(line) = from_line {
            v.strokes = vec![Paint::solid(mix(line, set.outline_to.unwrap_or(set.fill_to), t, set.blend))];
            v.stroke = n.stroke.clone();
        }
        v.opacity = n.opacity;
        v.plugin_data.insert(RING_KEY.into(), "1".into());
        if out_side { outside_layers.push(v) } else { inside_layers.push(v) }
    }
    // Out with the old rings.
    let old: Vec<NodeId> =
        doc.get(group)?.children.iter().copied().filter(|c| doc.node(*c).is_some_and(|k| k.plugin_data.contains_key(RING_KEY))).collect();
    for c in old {
        doc.remove(c)?;
    }
    // Back to front: the farthest outside ring, ..., the nearest, the shape, the nearest inside ring, ...
    let mut at = doc.index_in_parent(source).unwrap_or(0);
    for v in outside_layers.into_iter().rev() {
        doc.insert(v, group, Some(at))?;
        at += 1;
    }
    at += 1;
    for v in inside_layers {
        doc.insert(v, group, Some(at))?;
        at += 1;
    }
    doc.fit_to_children(group)?;
    doc.fit_ancestors(group);
    let mut saved = data.clone();
    saved.insert("source".into(), json!(source));
    saved.insert("sig".into(), json!(signature(doc, source)));
    doc.get_mut(group)?.plugin_data.insert(DATA_KEY.into(), Value::Object(saved).to_string());
    Ok(())
}

/// Make a Contour group round each selected shape.
fn contour(s: &mut Session, p: &Value) -> Result<Value> {
    let data = merged(&Map::new(), p);
    Settings::parse(&Value::Object(data.clone()))?; // refuse bad settings before touching anything
    let mut made = Vec::new();
    for id in req_targets("vector.contour", s, p)? {
        let n = s.doc()?.get(id)?;
        // Containers hold other layers: a contour needs one outline. Contours do not nest.
        if !n.children.is_empty() || n.parent.is_none() {
            continue;
        }
        let g = super::structure::group(s, &[id], "Contour")?;
        if let Err(e) = rebuild(s.doc_mut()?, g, id, &data) {
            let _ = s.execute("object.ungroup", &json!({"ids": [g]}));
            return Err(e);
        }
        made.push(g);
    }
    if made.is_empty() {
        return Err(bad("vector.contour", "select a shape that has one outline (not a frame or group)"));
    }
    s.set_selection(made.clone());
    Ok(json!({"ids": made}))
}

/// Change a Contour group's settings and rebuild its rings.
fn contour_update(s: &mut Session, p: &Value) -> Result<Value> {
    let group = *req_targets("vector.contourUpdate", s, p)?.first().ok_or_else(|| bad("vector.contourUpdate", "select a Contour group"))?;
    let (base, source) = saved(s.doc()?, group)?;
    let data = merged(&base, p);
    rebuild(s.doc_mut()?, group, source, &data)?;
    Ok(json!({"ids": [group]}))
}

/// Keep the rings but drop the live settings.
fn contour_expand(s: &mut Session, p: &Value) -> Result<Value> {
    let mut done = Vec::new();
    for id in req_targets("vector.contourExpand", s, p)? {
        let doc = s.doc_mut()?;
        if doc.get(id)?.plugin_data.contains_key(DATA_KEY) {
            let kids = doc.get(id)?.children.clone();
            doc.get_mut(id)?.plugin_data.remove(DATA_KEY);
            for k in kids {
                if let Some(kn) = doc.node_mut(k) {
                    kn.plugin_data.remove(RING_KEY);
                }
            }
            done.push(id);
        }
    }
    if done.is_empty() {
        return Err(bad("vector.contourExpand", "select a Contour group"));
    }
    Ok(json!({"ids": done}))
}

/// What the rings depend on in the shape inside: its outline, size, look and place on the page.
fn signature(doc: &Document, source: NodeId) -> String {
    use std::hash::{Hash, Hasher};
    let Some(n) = doc.node(source) else { return String::new() };
    let world = doc.world_transform(source).as_coeffs().map(|c| (c * 1000.0).round() as i64);
    let text = format!("{world:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{}", n.kind, n.fills, n.strokes, n.stroke, n.opacity, (n.width, n.height), n.visible);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    format!("{:x}", h.finish())
}

/// Rebuild every Contour group whose shape changed since its rings were made: called after each
/// edit with the layers it touched, so the rings follow the shape's colours, outline, size and
/// place as TraceDraw's live Contour does. Returns whether anything was rebuilt.
pub(crate) fn refresh_live(doc: &mut Document, touched: &BTreeSet<NodeId>) -> bool {
    let mut groups = BTreeSet::new();
    for id in touched {
        let Some(n) = doc.node(*id) else { continue };
        if n.plugin_data.contains_key(DATA_KEY) {
            groups.insert(*id);
        } else if let Some(parent) = n.parent
            && !n.plugin_data.contains_key(RING_KEY)
            && doc.node(parent).is_some_and(|g| g.plugin_data.contains_key(DATA_KEY))
        {
            groups.insert(parent);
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

/// A Contour group's drag handle: where it is, and where its distance is measured from. All in page
/// coordinates. `along` runs from the shape's top edge out to the handle for one px of contour
/// distance (it carries the shape's scale and turn).
pub struct ContourHandle {
    pub at: Point,
    pub anchor: Point,
    pub along: Vec2,
    pub steps: f64,
}

/// The handle of the selected Contour group `group`: on the line out from the middle of the shape's
/// top edge, as far as the outermost ring (or inner ring, for inside contours). None for contours
/// to the centre, where the distance is just the step.
pub fn handle(doc: &Document, group: NodeId) -> Option<ContourHandle> {
    let (data, source) = saved(doc, group).ok()?;
    let set = Settings::parse(&Value::Object(data)).ok()?;
    if set.to_center {
        return None;
    }
    let n = doc.node(source)?;
    let world = doc.world_transform(source);
    let anchor = world * Point::new(n.width / 2.0, 0.0);
    let up = world.as_coeffs();
    // The world vector of one local unit toward the top of the shape.
    let mut along = Vec2::new(-up[2], -up[3]);
    if !set.outside {
        along = -along;
    }
    let total = set.step * f64::from(set.steps);
    let at = anchor + along * total;
    (at.x.is_finite() && at.y.is_finite()).then_some(ContourHandle { at, anchor, along, steps: f64::from(set.steps) })
}

/// Drag the handle of `group` to page point `p`: the distance between rings becomes whatever puts
/// the outermost ring there.
pub fn drag_handle(doc: &mut Document, group: NodeId, p: Point) -> Result<()> {
    let Some(h) = handle(doc, group) else { return Ok(()) };
    let (mut data, source) = saved(doc, group)?;
    let len2 = h.along.hypot2();
    if len2 < 1e-12 {
        return Ok(());
    }
    let total = (p - h.anchor).dot(h.along) / len2;
    let step = (total / h.steps).max(0.1);
    if !step.is_finite() {
        return Ok(());
    }
    data.insert("offset".into(), json!((step * 100.0).round() / 100.0));
    rebuild(doc, group, source, &data)
}

/// The distance between rings of Contour group `group` (the readout while its handle is dragged).
pub fn step_of(doc: &Document, group: NodeId) -> Option<f64> {
    let (data, _) = saved(doc, group).ok()?;
    Some(Settings::parse(&Value::Object(data)).ok()?.step)
}
