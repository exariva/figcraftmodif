//! Repeat: live copies of a layer, arranged radially, in a grid, mirrored (one line, or up to 12 for a
//! kaleidoscope) or in steps. The modes and options follow Illustrator's Repeat (Radial, Grid, Mirror)
//! and CorelDRAW's Symmetry (several mirror lines); step copies are the "Transform copies" of both.
//!
//! The result is a group: the original first and still editable, then the copies, which are real clones
//! made here and replaced whenever the original or the settings change (the same live-group scheme as
//! Contour and Block shadow). All numbers are in the group's own space, relative to the original, so
//! moving or turning the group moves or turns the whole repeat.

use figcraft_doc::{Document, NodeId};
use figcraft_geom::{Affine, Point, Vec2};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::f64::consts::PI;

use super::CommandSpec;
use crate::params::{id_of, num_or, req_targets, string};
use crate::{Result, Session, bad, spec};

/// The most copies one Repeat makes (the original is not counted).
pub const MAX_COPIES: usize = 500;

/// Where a Repeat group keeps its settings and its original, as JSON, in `plugin_data`.
pub const DATA_KEY: &str = "figcraft.repeat";
/// Marks the layers a Repeat made (they are replaced on every update).
pub const COPY_KEY: &str = "figcraft.repeatCopy";
/// The setting names, as the commands take them.
const KEYS: [&str; 20] = [
    "kind", "count", "radius", "angle", "sweep", "rotate", "reverse", "columns", "rows", "hGap", "vGap", "gridType", "flipRows", "flipColumns",
    "lines", "axis", "offset", "copies", "dx", "dy", "rotateStep",
];
/// More setting names (kept apart so the array above stays readable).
const KEYS_MORE: [&str; 2] = ["scaleStep", "fade"];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "vector.repeat",
            "Repeat",
            "{ids?, kind? radial|grid|mirror|step (default radial), then by kind: radial {count? (2-501, default 8), radius? (px from the original's middle to the ring's centre, default its larger side), angle? (degrees, the direction to the centre, default 90 = below), sweep? (degrees, default 360), rotate? (turn copies with the ring, default true), reverse? (copies behind the original)}; grid {columns? (default 3), rows? (default 3), hGap?, vGap? (px, default 10), gridType? grid|brickRow|brickColumn, flipRows? none|x|y, flipColumns? none|x|y}; mirror {lines? (1-12, default 1), axis? (degrees, default 90 = vertical), offset? (px from the original's middle to the axis, default its half width)}; step {copies? (default 5), dx?, dy? (px per step), rotateStep? (degrees per step), scaleStep? (factor per step, default 1), fade? (opacity factor per step, default 1)}}; at most 500 copies",
            true,
            repeat
        ),
        spec!(
            "vector.repeatUpdate",
            "Update Repeat",
            "{id?, any of the settings of vector.repeat} changes the settings of a Repeat group and rebuilds its copies; with none it just refreshes",
            true,
            repeat_update
        ),
        spec!(
            "vector.repeatExpand",
            "Expand Repeat",
            "{id?} turns a Repeat group into plain layers (the copies stay, the live settings go)",
            true,
            repeat_expand
        ),
        spec!(
            "vector.repeatRelease",
            "Release Repeat",
            "{id?} removes the copies and the group, leaving the original where it is",
            true,
            repeat_release
        ),
    ]
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Radial,
    Grid,
    Mirror,
    Step,
}

fn kind_of(data: &Map<String, Value>) -> Result<Kind> {
    match data.get("kind").and_then(Value::as_str).unwrap_or("radial").to_ascii_lowercase().as_str() {
        "radial" => Ok(Kind::Radial),
        "grid" => Ok(Kind::Grid),
        "mirror" => Ok(Kind::Mirror),
        "step" | "steps" => Ok(Kind::Step),
        other => Err(bad("vector.repeat", format!("`kind` must be radial, grid, mirror or step, not `{other}`"))),
    }
}

/// One copy: the transform that carries the original to it (in the group's space) and its opacity factor.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placement {
    pub t: Affine,
    pub opacity: f64,
}

fn flag(p: &Value, key: &str, default: bool) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// Reflection across the line through `about` at `angle` (radians).
fn reflect(about: Point, angle: f64) -> Affine {
    let v = about.to_vec2();
    Affine::translate(v) * Affine::rotate(angle) * Affine::scale_non_uniform(1.0, -1.0) * Affine::rotate(-angle) * Affine::translate(-v)
}

/// A flip of the original about its own middle: `x` mirrors left to right, `y` top to bottom.
fn flip(about: Point, which: &str) -> Option<Affine> {
    let v = about.to_vec2();
    let s = match which {
        "x" => Affine::scale_non_uniform(-1.0, 1.0),
        "y" => Affine::scale_non_uniform(1.0, -1.0),
        _ => return None,
    };
    Some(Affine::translate(v) * s * Affine::translate(-v))
}

/// The copies of kind `kind` for an original whose middle is `c0` and size `w` by `h` (all in the group's
/// space), as `p` (the settings, with defaults already filled in) says. The error is the user's reason.
pub(crate) fn placements(kind: Kind, p: &Value, c0: Point, w: f64, h: f64) -> std::result::Result<Vec<Placement>, String> {
    let capped = |n: usize| -> std::result::Result<(), String> {
        if n > MAX_COPIES { Err(format!("a Repeat makes at most {MAX_COPIES} copies (this one would make {n})")) } else { Ok(()) }
    };
    let finite = |keys: &[&str]| -> std::result::Result<(), String> {
        for k in keys {
            if let Some(v) = p.get(*k).and_then(Value::as_f64)
                && !v.is_finite()
            {
                return Err(format!("`{k}` must be a number"));
            }
        }
        Ok(())
    };
    let mut out = Vec::new();
    match kind {
        Kind::Radial => {
            finite(&["count", "radius", "angle", "sweep"])?;
            let n = num_or(p, "count", 8.0).round().clamp(2.0, 100_000.0) as usize;
            capped(n - 1)?;
            let radius = num_or(p, "radius", w.max(h));
            let sweep = num_or(p, "sweep", 360.0);
            let a = num_or(p, "angle", 90.0).to_radians();
            let ctr = c0 + Vec2::new(a.cos(), a.sin()) * radius;
            let step = if sweep.abs() >= 360.0 - 1e-9 { 360.0 / n as f64 } else { sweep / (n - 1) as f64 }.to_radians();
            let turn = flag(p, "rotate", true);
            for i in 1..n {
                let rot = Affine::rotate_about(step * i as f64, ctr);
                let t = if turn { rot } else { Affine::translate(rot * c0 - c0) };
                out.push(Placement { t, opacity: 1.0 });
            }
        }
        Kind::Grid => {
            finite(&["columns", "rows", "hGap", "vGap"])?;
            let cols = num_or(p, "columns", 3.0).round().clamp(1.0, 100_000.0) as usize;
            let rows = num_or(p, "rows", 3.0).round().clamp(1.0, 100_000.0) as usize;
            capped((cols.saturating_mul(rows)).saturating_sub(1))?;
            let (cw, ch) = (w + num_or(p, "hGap", 10.0), h + num_or(p, "vGap", 10.0));
            let kind = p.get("gridType").and_then(Value::as_str).unwrap_or("grid").to_ascii_lowercase();
            let flip_rows = p.get("flipRows").and_then(Value::as_str).unwrap_or("none").to_ascii_lowercase();
            let flip_cols = p.get("flipColumns").and_then(Value::as_str).unwrap_or("none").to_ascii_lowercase();
            for r in 0..rows {
                for c in 0..cols {
                    if r == 0 && c == 0 {
                        continue;
                    }
                    let (mut x, mut y) = (c as f64 * cw, r as f64 * ch);
                    if kind == "brickrow" && r % 2 == 1 {
                        x += cw / 2.0;
                    }
                    if kind == "brickcolumn" && c % 2 == 1 {
                        y += ch / 2.0;
                    }
                    let mut t = Affine::translate((x, y));
                    if r % 2 == 1
                        && let Some(f) = flip(c0, &flip_rows)
                    {
                        t *= f;
                    }
                    if c % 2 == 1
                        && let Some(f) = flip(c0, &flip_cols)
                    {
                        t *= f;
                    }
                    out.push(Placement { t, opacity: 1.0 });
                }
            }
        }
        Kind::Mirror => {
            finite(&["lines", "axis", "offset"])?;
            let k = num_or(p, "lines", 1.0).round().clamp(1.0, 12.0) as usize;
            let axis = num_or(p, "axis", 90.0).to_radians();
            // The axis (or, with several lines, the centre where they cross) lies `offset` from the original's
            // middle, to the side the axis turns toward.
            let normal = Vec2::new(axis.sin(), -axis.cos());
            let default_offset = (normal.x.abs() * w + normal.y.abs() * h) / 2.0;
            let pivot = c0 + normal * num_or(p, "offset", default_offset);
            for m in 1..k {
                out.push(Placement { t: Affine::rotate_about(2.0 * PI * m as f64 / k as f64, pivot), opacity: 1.0 });
            }
            for m in 0..k {
                out.push(Placement { t: reflect(pivot, axis + PI * m as f64 / k as f64), opacity: 1.0 });
            }
        }
        Kind::Step => {
            finite(&["copies", "dx", "dy", "rotateStep", "scaleStep", "fade"])?;
            let n = num_or(p, "copies", 5.0).round().clamp(1.0, 100_000.0) as usize;
            capped(n)?;
            let (dx, dy) = (num_or(p, "dx", 20.0), num_or(p, "dy", 0.0));
            let (rot, scale, fade) = (num_or(p, "rotateStep", 0.0), num_or(p, "scaleStep", 1.0), num_or(p, "fade", 1.0));
            let v = c0.to_vec2();
            for i in 1..=n {
                let i = i as f64;
                let s = scale.powf(i);
                let t = Affine::translate((dx * i, dy * i)) * Affine::translate(v) * Affine::rotate((rot * i).to_radians()) * Affine::scale(s) * Affine::translate(-v);
                out.push(Placement { t, opacity: fade.powf(i).clamp(0.0, 1.0) });
            }
        }
    }
    Ok(out)
}

/// The saved settings with the ones in `p` laid over them.
fn merged(base: &Map<String, Value>, p: &Value) -> Map<String, Value> {
    let mut out = base.clone();
    for k in KEYS.iter().chain(KEYS_MORE.iter()) {
        if let Some(v) = p.get(*k) {
            out.insert((*k).into(), v.clone());
        }
    }
    out
}

/// Fill in the settings that depend on the original's size, so they are saved as real numbers the
/// user can then change.
fn fill_defaults(data: &mut Map<String, Value>, w: f64, h: f64) {
    data.entry("radius").or_insert_with(|| json!(w.max(h).max(10.0).round()));
    if !data.contains_key("offset") {
        let axis = data.get("axis").and_then(Value::as_f64).unwrap_or(90.0).to_radians();
        let (nx, ny) = (axis.sin(), -axis.cos());
        data.insert("offset".into(), json!(((nx.abs() * w + ny.abs() * h) / 2.0).round()));
    }
}

/// The original's middle and size in the group's space (its box, turned and all).
fn bounds(doc: &Document, source: NodeId) -> Result<(Point, f64, f64)> {
    let n = doc.get(source)?;
    let t = n.transform;
    let c = [t * Point::new(0.0, 0.0), t * Point::new(n.width, 0.0), t * Point::new(n.width, n.height), t * Point::new(0.0, n.height)];
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for q in c {
        x0 = x0.min(q.x);
        y0 = y0.min(q.y);
        x1 = x1.max(q.x);
        y1 = y1.max(q.y);
    }
    Ok((Point::new((x0 + x1) / 2.0, (y0 + y1) / 2.0), x1 - x0, y1 - y0))
}

/// Read the settings and the original's id a Repeat group saved.
fn saved(doc: &Document, group: NodeId) -> Result<(Map<String, Value>, NodeId)> {
    let n = doc.get(group)?;
    let data: Option<Map<String, Value>> = n.plugin_data.get(DATA_KEY).and_then(|t| serde_json::from_str(t).ok());
    let Some(mut data) = data else { return Err(bad("vector.repeat", "that is not a Repeat group")) };
    let source = data.remove("source").and_then(|v| id_of(&v)).filter(|src| n.children.contains(src));
    match source {
        Some(src) => Ok((data, src)),
        None => Err(bad("vector.repeat", "the original inside this Repeat is gone; release or expand it instead")),
    }
}

/// A deep copy of `src` (and everything inside it) as a child of `parent` at `at`.
fn clone_tree(doc: &mut Document, src: NodeId, parent: NodeId, at: Option<usize>) -> Result<NodeId> {
    let mut n = doc.get(src)?.clone();
    let kids = std::mem::take(&mut n.children);
    let id = doc.alloc_id();
    n.id = id;
    n.parent = None;
    // The live settings of a group inside the original are not copied (they point at the original's layers).
    n.plugin_data.retain(|k, _| !k.starts_with("figcraft."));
    doc.insert(n, parent, at)?;
    for k in kids {
        clone_tree(doc, k, id, None)?;
    }
    Ok(id)
}

/// Throw away the group's old copies and make new ones from the original inside it, as `data` says; then
/// save `data` on the group.
fn rebuild(doc: &mut Document, group: NodeId, source: NodeId, data: &Map<String, Value>) -> Result<()> {
    let (c0, w, h) = bounds(doc, source)?;
    let mut data = data.clone();
    fill_defaults(&mut data, w, h);
    let kind = kind_of(&data)?;
    let places = placements(kind, &Value::Object(data.clone()), c0, w, h).map_err(|m| bad("vector.repeat", m))?;
    // Out with the old copies.
    let old: Vec<NodeId> =
        doc.get(group)?.children.iter().copied().filter(|c| doc.node(*c).is_some_and(|k| k.plugin_data.contains_key(COPY_KEY))).collect();
    for c in old {
        doc.remove(c)?;
    }
    let (opacity, base_t) = {
        let n = doc.get(source)?;
        (f64::from(n.opacity), n.transform)
    };
    let behind = flag(&Value::Object(data.clone()), "reverse", false);
    let base = doc.index_in_parent(source).unwrap_or(0);
    let mut at = if behind { base } else { base + 1 };
    for pl in &places {
        let id = clone_tree(doc, source, group, Some(at))?;
        let n = doc.get_mut(id)?;
        n.transform = pl.t * base_t;
        n.opacity = (opacity * pl.opacity).clamp(0.0, 1.0) as _;
        n.plugin_data.insert(COPY_KEY.into(), "1".into());
        if !behind {
            at += 1;
        }
    }
    doc.fit_to_children(group)?;
    doc.fit_ancestors(group);
    let mut keep = data;
    keep.insert("source".into(), json!(source));
    keep.insert("sig".into(), json!(signature(doc, source)));
    doc.get_mut(group)?.plugin_data.insert(DATA_KEY.into(), Value::Object(keep).to_string());
    Ok(())
}

/// Make a Repeat group round the selected layers (several are repeated as one).
fn repeat(s: &mut Session, p: &Value) -> Result<Value> {
    let data = merged(&Map::new(), p);
    kind_of(&data)?; // refuse a bad kind before touching anything
    let mut ids = Vec::new();
    for id in req_targets("vector.repeat", s, p)? {
        let n = s.doc()?.get(id)?;
        // The page itself, and the copies of another Repeat, cannot be repeated.
        if n.parent.is_none() || n.plugin_data.contains_key(COPY_KEY) {
            continue;
        }
        ids.push(id);
    }
    if ids.is_empty() {
        return Err(bad("vector.repeat", "select a layer to repeat (not the page, and not a copy made by another Repeat)"));
    }
    let source = if ids.len() > 1 { super::structure::group(s, &ids, "Repeat original")? } else { ids[0] };
    let g = super::structure::group(s, &[source], "Repeat")?;
    if let Err(e) = rebuild(s.doc_mut()?, g, source, &data) {
        let _ = s.execute("object.ungroup", &json!({"ids": [g]}));
        return Err(e);
    }
    s.set_selection(vec![g]);
    Ok(json!({"ids": [g]}))
}

/// Change a Repeat group's settings and rebuild its copies.
fn repeat_update(s: &mut Session, p: &Value) -> Result<Value> {
    let group = *req_targets("vector.repeatUpdate", s, p)?.first().ok_or_else(|| bad("vector.repeatUpdate", "select a Repeat group"))?;
    let (base, source) = saved(s.doc()?, group)?;
    let data = merged(&base, p);
    rebuild(s.doc_mut()?, group, source, &data)?;
    Ok(json!({"ids": [group]}))
}

/// Keep the copies but drop the live settings.
fn repeat_expand(s: &mut Session, p: &Value) -> Result<Value> {
    let mut done = Vec::new();
    for id in req_targets("vector.repeatExpand", s, p)? {
        let doc = s.doc_mut()?;
        if doc.get(id)?.plugin_data.contains_key(DATA_KEY) {
            let kids = doc.get(id)?.children.clone();
            doc.get_mut(id)?.plugin_data.remove(DATA_KEY);
            for k in kids {
                if let Some(kn) = doc.node_mut(k) {
                    kn.plugin_data.remove(COPY_KEY);
                }
            }
            done.push(id);
        }
    }
    if done.is_empty() {
        return Err(bad("vector.repeatExpand", "select a Repeat group"));
    }
    Ok(json!({"ids": done}))
}

/// Remove the copies and the group, leaving the original.
fn repeat_release(s: &mut Session, p: &Value) -> Result<Value> {
    let mut freed = Vec::new();
    for id in req_targets("vector.repeatRelease", s, p)? {
        let (_, source) = saved(s.doc()?, id)?;
        let doc = s.doc_mut()?;
        let copies: Vec<NodeId> =
            doc.get(id)?.children.iter().copied().filter(|c| doc.node(*c).is_some_and(|k| k.plugin_data.contains_key(COPY_KEY))).collect();
        for c in copies {
            doc.remove(c)?;
        }
        doc.get_mut(id)?.plugin_data.remove(DATA_KEY);
        s.execute("object.ungroup", &json!({"ids": [id]}))?;
        freed.push(source);
    }
    s.set_selection(freed.clone());
    Ok(json!({"ids": freed}))
}

fn fingerprint(doc: &Document, id: NodeId, depth: usize, out: &mut String) {
    use std::fmt::Write as _;
    let Some(n) = doc.node(id) else { return };
    let t = n.transform.as_coeffs().map(|c| (c * 1000.0).round() as i64);
    let _ = write!(out, "{t:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{};", n.kind, n.fills, n.strokes, n.stroke, n.opacity, (n.width, n.height), n.visible);
    if depth < 8 {
        for c in &n.children {
            fingerprint(doc, *c, depth + 1, out);
        }
    }
}

/// What the copies depend on in the original: everything about it and what it holds, and its place in the group.
fn signature(doc: &Document, source: NodeId) -> String {
    use std::hash::{Hash, Hasher};
    let mut text = String::new();
    fingerprint(doc, source, 0, &mut text);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    format!("{:x}", h.finish())
}

/// Rebuild every Repeat group whose original changed since its copies were made: called after each edit
/// with the layers it touched, so the copies follow the original as Illustrator's live Repeat does.
/// Returns whether anything was rebuilt.
pub(crate) fn refresh_live(doc: &mut Document, touched: &BTreeSet<NodeId>) -> bool {
    let mut groups = BTreeSet::new();
    for id in touched {
        let Some(n) = doc.node(*id) else { continue };
        if n.plugin_data.contains_key(DATA_KEY) {
            groups.insert(*id);
        } else if let Some(parent) = n.parent
            && !n.plugin_data.contains_key(COPY_KEY)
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

/// The kind a Repeat group was made with and its settings (for the panel); `None` if `group` is not a Repeat.
pub fn settings(doc: &Document, group: NodeId) -> Option<Map<String, Value>> {
    let (mut data, _) = saved(doc, group).ok()?;
    data.remove("sig");
    Some(data)
}

/// Whether `id` is a Repeat group.
pub fn is_repeat(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|n| n.plugin_data.contains_key(DATA_KEY))
}

/// Keep `string` linked even when no setting names a text value (the grid and flip settings do).
#[allow(dead_code)]
fn _text(p: &Value, key: &str) -> Option<String> {
    string(p, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(pl: &Placement, p: Point) -> Point {
        pl.t * p
    }

    #[test]
    fn radial_copies_sit_evenly_on_the_ring() {
        let c0 = Point::new(0.0, 0.0);
        let pl = placements(Kind::Radial, &json!({"count": 8, "radius": 100.0, "angle": 90.0, "rotate": false}), c0, 20.0, 20.0).expect("copies");
        assert_eq!(pl.len(), 7);
        let ctr = Point::new(0.0, 100.0);
        for p in &pl {
            let q = at(p, c0);
            assert!(((q - ctr).hypot() - 100.0).abs() < 1e-9, "every copy is 100 from the centre");
        }
        // Eight copies are 45 degrees apart: the second (index 1) is two steps round.
        let (a, b) = (at(&pl[0], c0) - ctr, at(&pl[1], c0) - ctr);
        let turn = (a.x * b.y - a.y * b.x).atan2(a.x * b.x + a.y * b.y).to_degrees();
        assert!((turn - 45.0).abs() < 1e-9, "{turn}");
    }

    #[test]
    fn a_partial_sweep_spreads_the_copies_over_the_arc() {
        let c0 = Point::new(0.0, 0.0);
        let pl = placements(Kind::Radial, &json!({"count": 5, "radius": 50.0, "sweep": 180.0}), c0, 10.0, 10.0).expect("copies");
        assert_eq!(pl.len(), 4);
        let ctr = Point::new(0.0, 50.0);
        let last = at(&pl[3], c0) - ctr;
        let first = c0 - ctr;
        let turn = (first.x * last.y - first.y * last.x).atan2(first.x * last.x + first.y * last.y).to_degrees();
        assert!((turn - 180.0).abs() < 1e-9, "the last copy is half way round: {turn}");
    }

    #[test]
    fn a_grid_steps_by_size_plus_gap() {
        let c0 = Point::new(0.0, 0.0);
        let pl = placements(Kind::Grid, &json!({"columns": 3, "rows": 2, "hGap": 5.0, "vGap": 7.0}), c0, 20.0, 10.0).expect("copies");
        assert_eq!(pl.len(), 5);
        assert_eq!(at(&pl[0], c0), Point::new(25.0, 0.0)); // column 1, row 0
        assert_eq!(at(&pl[2], c0), Point::new(0.0, 17.0)); // column 0, row 1
        assert_eq!(at(&pl[4], c0), Point::new(50.0, 17.0));
    }

    #[test]
    fn a_brick_grid_shifts_every_other_row_by_half_a_cell() {
        let c0 = Point::new(0.0, 0.0);
        let pl = placements(Kind::Grid, &json!({"columns": 2, "rows": 2, "hGap": 0.0, "vGap": 0.0, "gridType": "brickRow"}), c0, 20.0, 10.0).expect("copies");
        assert_eq!(at(&pl[1], c0), Point::new(10.0, 10.0)); // row 1, column 0: shifted by half of 20
    }

    #[test]
    fn a_mirror_copy_is_the_original_reflected_across_the_axis() {
        let c0 = Point::new(0.0, 0.0);
        let pl = placements(Kind::Mirror, &json!({"lines": 1, "axis": 90.0, "offset": 10.0}), c0, 8.0, 8.0).expect("copies");
        assert_eq!(pl.len(), 1);
        let q = at(&pl[0], Point::new(-3.0, 4.0));
        assert!((q.x - 23.0).abs() < 1e-9 && (q.y - 4.0).abs() < 1e-9, "{q:?}"); // across x = 10
    }

    #[test]
    fn k_mirror_lines_make_two_k_minus_one_copies() {
        let c0 = Point::new(0.0, 0.0);
        for k in 1..=12usize {
            let pl = placements(Kind::Mirror, &json!({"lines": k, "offset": 0.0}), c0, 10.0, 10.0).expect("copies");
            assert_eq!(pl.len(), 2 * k - 1, "{k} lines");
        }
    }

    #[test]
    fn step_copies_move_turn_scale_and_fade_by_a_step_each() {
        let c0 = Point::new(0.0, 0.0);
        let pl = placements(Kind::Step, &json!({"copies": 3, "dx": 10.0, "dy": 5.0, "scaleStep": 2.0, "fade": 0.5}), c0, 4.0, 4.0).expect("copies");
        assert_eq!(pl.len(), 3);
        assert_eq!(at(&pl[1], c0), Point::new(20.0, 10.0));
        assert!((pl[2].opacity - 0.125).abs() < 1e-12);
        let corner = at(&pl[1], Point::new(1.0, 0.0)); // scaled by 4 about the middle, then moved
        assert!((corner.x - (4.0 + 20.0)).abs() < 1e-9 && (corner.y - 10.0).abs() < 1e-9, "{corner:?}");
    }

    #[test]
    fn more_than_five_hundred_copies_are_refused() {
        let c0 = Point::new(0.0, 0.0);
        assert!(placements(Kind::Radial, &json!({"count": 502}), c0, 10.0, 10.0).is_err());
        assert!(placements(Kind::Radial, &json!({"count": 501}), c0, 10.0, 10.0).is_ok());
        assert!(placements(Kind::Grid, &json!({"columns": 23, "rows": 23}), c0, 10.0, 10.0).is_err());
        assert!(placements(Kind::Step, &json!({"copies": 501}), c0, 10.0, 10.0).is_err());
    }

    #[test]
    fn settings_that_are_not_numbers_are_refused() {
        let c0 = Point::new(0.0, 0.0);
        assert!(placements(Kind::Grid, &json!({"columns": f64::NAN}), c0, 10.0, 10.0).is_err());
    }
}
