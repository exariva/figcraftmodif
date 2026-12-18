//! The swatch commands (`swatch.*`): palettes of named colours kept in the file, applying them to layers, making
//! one global (linked to a colour variable, so every layer that uses it follows), and the tools that make new
//! colours: harmonies from a base colour, regenerating a palette with some colours locked, a palette from the
//! pixels of a picture, and import and export in the plain palette formats. Everything is a command, so the
//! side panel, a shortcut, a script or an agent all do the same thing.
//!
//! The colour maths is in `figcraft_color::palette`, the file formats in `figcraft_color::palette_io`, the list
//! itself in `figcraft_doc::Swatches`.

use figcraft_color::Color;
use figcraft_color::palette::{self, Harmony, PaletteSort, Wheel};
use figcraft_color::palette_io::{NamedColor, PaletteFile, PaletteFormat};
use figcraft_doc::{Collection, Document, Mode, Swatch, Variable, VariableType, VariableValue};
use serde_json::{Value, json};

use super::{CommandSpec, ok};
use crate::params::{boolean, color, color_of, get, num, req_string, req_targets, string};
use crate::{Result, Session, bad, spec};

/// The variable collection global swatches live in.
const COLLECTION: &str = "Swatches";
/// The longest side, in pixels, a layer is drawn at to read its colours (a bigger layer is drawn smaller).
const EXTRACT_SIDE: f64 = 512.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!("swatch.list", "List swatches", "{} → {groups: [{id, name, swatches: [{id, name, color, global, variable?}]}]}", false, list),
        spec!("swatch.createGroup", "Create palette", "{name} → {id}", true, create_group),
        spec!("swatch.renameGroup", "Rename palette", "{group, name}", true, rename_group),
        spec!("swatch.deleteGroup", "Delete palette", "{group} (its swatches go with it; layers keep the colours they have)", true, delete_group),
        spec!("swatch.moveGroup", "Move palette", "{group, index}", true, move_group),
        spec!(
            "swatch.add",
            "Add swatch",
            "{color? (default: the first solid fill of the selection), name? (default: the hex code), group? (default: the first palette, made if there is none), global? (default false)} → {id}",
            true,
            add
        ),
        spec!("swatch.addPalette", "Add palette", "{name, colors: [colour | {color, name?}], global?} → {group, count}", true, add_palette),
        spec!(
            "swatch.update",
            "Edit swatch",
            "{swatch, name?, color?} (a global swatch changes the variable too, and so every layer that uses it)",
            true,
            update
        ),
        spec!("swatch.delete", "Delete swatches", "{swatches [ids] | swatch} (layers keep the colours they have)", true, delete),
        spec!("swatch.move", "Move swatch", "{swatch, group? (default: where it is), index? (default: the end)}", true, move_swatch),
        spec!(
            "swatch.setGlobal",
            "Make swatch global",
            "{swatch, on? (default true)}: on links it to a colour variable in the `Swatches` collection (made if needed); off turns it back into a plain colour (layers that used it keep the colour)",
            true,
            set_global
        ),
        spec!(
            "swatch.apply",
            "Apply swatch",
            "{swatch, target? fill|stroke (default fill), ids? (default: the selection)}: a plain swatch copies its colour, a global one binds the layer to its variable",
            false,
            apply
        ),
        spec!("swatch.sort", "Sort palette", "{group, by: hue|lightness|chroma}", true, sort),
        spec!(
            "swatch.harmony",
            "Colour harmony",
            "{base, rule? (monochromatic|analogous|complementary|split-complementary|triadic|tetradic-rectangle|tetradic-square|double-complementary; default analogous), count? (1 to 12, default 5), wheel? classic|perceptual} → {colors: [hex]}",
            false,
            harmony
        ),
        spec!(
            "swatch.generate",
            "Generate palette",
            "{slots? [colour | {color, locked?}] (default: `count` unlocked slots), count? (default 5), rule?, wheel?, seed? (default: a new one)} → {colors: [hex], seed}: locked colours stay, the others are made again by the rule from the first locked colour",
            false,
            generate
        ),
        spec!(
            "swatch.extract",
            "Palette from picture",
            "{ids? (default: the selection), count? (1 to 64, default 6)} → {colors: [hex]}: the colours the layers show, most common first",
            false,
            extract
        ),
        spec!(
            "swatch.export",
            "Export palette",
            "{format? gpl|hex|css|json (default gpl), group? (default: every swatch)} → {text, extension, name}",
            false,
            export
        ),
        spec!(
            "swatch.import",
            "Import palette",
            "{text, format? gpl|hex|css|json (default: found from the text), name? (default: the file's, else `Imported`), group? (add to this palette instead of making one), global?} → {group, count}",
            true,
            import
        ),
    ]
}

fn hexes(colors: &[Color]) -> Vec<String> {
    colors.iter().map(|c| c.to_css_hex()).collect()
}

fn swatch_json(s: &Swatch) -> Value {
    json!({"id": s.id, "name": s.name, "color": s.color.to_css_hex(), "global": s.variable.is_some(), "variable": s.variable})
}

fn list(s: &mut Session, _p: &Value) -> Result<Value> {
    let groups: Vec<Value> = s
        .doc()?
        .swatches
        .groups
        .iter()
        .map(|g| json!({"id": g.id, "name": g.name, "swatches": g.swatches.iter().map(swatch_json).collect::<Vec<_>>()}))
        .collect();
    Ok(json!({"groups": groups}))
}

fn create_group(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.createGroup";
    let name = req_string(cmd, p, "name")?;
    let id = s.doc_mut()?.swatches.add_group(&name).ok_or_else(|| bad(cmd, "a palette needs a name (and a file keeps at most 256 palettes)"))?;
    Ok(json!({"id": id}))
}

fn rename_group(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.renameGroup";
    let (group, name) = (req_string(cmd, p, "group")?, req_string(cmd, p, "name")?);
    if !s.doc_mut()?.swatches.rename_group(&group, &name) {
        return Err(bad(cmd, "no such palette, or the name is empty"));
    }
    ok()
}

fn delete_group(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.deleteGroup";
    let group = req_string(cmd, p, "group")?;
    let gone = s.doc_mut()?.swatches.remove_group(&group).ok_or_else(|| bad(cmd, "no such palette"))?;
    unlink_all(s, gone.swatches.into_iter().filter_map(|x| x.variable));
    ok()
}

fn move_group(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.moveGroup";
    let group = req_string(cmd, p, "group")?;
    let index = num(p, "index").map_or(usize::MAX, |n| n.max(0.0) as usize);
    if !s.doc_mut()?.swatches.move_group(&group, index) {
        return Err(bad(cmd, "no such palette"));
    }
    ok()
}

/// The first visible solid fill of the selection.
fn selection_color(s: &Session) -> Option<Color> {
    let doc = s.doc().ok()?;
    s.selection().iter().find_map(|id| doc.node(*id)?.fills.iter().find(|f| f.visible).and_then(|f| f.solid_color()))
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.add";
    let c = match color(p, "color") {
        Some(c) => c,
        None => selection_color(s).ok_or_else(|| bad(cmd, "pass `color`, or select a layer with a solid fill"))?,
    };
    let name = string(p, "name").unwrap_or_default();
    let group = string(p, "group");
    let global = boolean(p, "global").unwrap_or(false);
    let doc = s.doc_mut()?;
    if let Some(g) = &group {
        doc.swatches.group(g).ok_or_else(|| bad(cmd, "no such palette"))?;
    }
    let id = doc.swatches.add(group.as_deref(), &name, c).ok_or_else(|| bad(cmd, "a file keeps at most 4096 swatches"))?;
    if global {
        link(doc, &id)?;
    }
    Ok(json!({"id": id}))
}

/// Colours from a JSON list: each a colour, or `{color, name?}`.
fn named_colors(cmd: &str, v: &Value) -> Result<Vec<NamedColor>> {
    let Value::Array(items) = v else { return Err(bad(cmd, "`colors` must be an array")) };
    items
        .iter()
        .map(|it| match it {
            Value::Object(o) if o.contains_key("color") => {
                let c = o.get("color").and_then(color_of).ok_or_else(|| bad(cmd, "a `color` is not a CSS colour like #RRGGBB"))?;
                Ok(NamedColor { name: o.get("name").and_then(Value::as_str).unwrap_or("").to_string(), color: c })
            }
            other => color_of(other)
                .map(|color| NamedColor { name: String::new(), color })
                .ok_or_else(|| bad(cmd, "each colour must be a CSS colour like #RRGGBB, or {color, name?}")),
        })
        .collect()
}

/// Add `colors` to the palette `group`, or to a new palette called `new_name`. Returns the palette and how
/// many swatches went in.
fn add_colors(doc: &mut Document, cmd: &str, group: Option<&str>, new_name: &str, colors: &[NamedColor], global: bool) -> Result<(String, usize)> {
    let gid = match group {
        Some(g) => {
            doc.swatches.group(g).ok_or_else(|| bad(cmd, "no such palette"))?;
            g.to_string()
        }
        None => doc.swatches.add_group(new_name).ok_or_else(|| bad(cmd, "a palette needs a name (and a file keeps at most 256 palettes)"))?,
    };
    let mut made = Vec::new();
    for c in colors {
        let Some(id) = doc.swatches.add(Some(&gid), &c.name, c.color) else { break };
        made.push(id);
    }
    if global {
        for id in &made {
            link(doc, id)?;
        }
    }
    Ok((gid, made.len()))
}

fn add_palette(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.addPalette";
    let name = req_string(cmd, p, "name")?;
    let colors = named_colors(cmd, get(p, "colors").unwrap_or(&Value::Null))?;
    let global = boolean(p, "global").unwrap_or(false);
    let (group, count) = add_colors(s.doc_mut()?, cmd, None, &name, &colors, global)?;
    Ok(json!({"group": group, "count": count}))
}

/// The collection global swatches are kept in (made when there is none).
fn ensure_collection(doc: &mut Document) -> String {
    if let Some(c) = doc.variables.collections.iter().find(|c| c.name == COLLECTION) {
        return c.id.clone();
    }
    let id = doc.new_collection_id();
    doc.variables.collections.push(Collection {
        id: id.clone(),
        name: COLLECTION.into(),
        modes: vec![Mode { id: format!("{id}/mode1"), name: "Mode 1".into() }],
        extends: None,
    });
    id
}

/// Link a swatch to a colour variable of its colour (made in the `Swatches` collection, named after the
/// palette and the swatch). Nothing happens when it is linked already.
fn link(doc: &mut Document, swatch: &str) -> Result<()> {
    let cmd = "swatch.setGlobal";
    let (group_name, name, color, linked) = {
        let Some((g, sw)) = doc.swatches.all().find(|(_, sw)| sw.id == swatch) else { return Err(bad(cmd, "no such swatch")) };
        (g.name.clone(), sw.name.clone(), sw.color, sw.variable.is_some())
    };
    if linked {
        return Ok(());
    }
    let cid = ensure_collection(doc);
    let modes: Vec<String> = doc.variables.collection(&cid).map(|c| c.modes.iter().map(|m| m.id.clone()).collect()).unwrap_or_default();
    let base = format!("{group_name}/{name}");
    let mut var_name = base.clone();
    let mut n = 2;
    while doc.variables.variables.iter().any(|v| v.collection == cid && v.name == var_name) {
        var_name = format!("{base} {n}");
        n += 1;
    }
    let vid = doc.new_variable_id();
    doc.variables.variables.push(Variable {
        id: vid.clone(),
        name: var_name,
        collection: cid,
        kind: VariableType::Color,
        values: modes.into_iter().map(|m| (m, VariableValue::Color(color))).collect(),
        description: String::new(),
        scopes: None,
        hidden_from_publishing: false,
        extends: None,
        overrides: Default::default(),
        code_syntax: Default::default(),
    });
    if let Some(sw) = doc.swatches.get_mut(swatch) {
        sw.variable = Some(vid);
    }
    Ok(())
}

/// Delete the variables of swatches that are gone or turned plain (layers that were bound to them keep the
/// colour they show). A variable already gone is not an error.
fn unlink_all(s: &mut Session, variables: impl IntoIterator<Item = String>) {
    for v in variables {
        s.execute("variable.delete", &json!({"variable": v})).ok();
    }
}

fn update(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.update";
    let id = req_string(cmd, p, "swatch")?;
    let name = string(p, "name").map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    let new_color = match get(p, "color") {
        Some(v) if !v.is_null() => Some(color_of(v).ok_or_else(|| bad(cmd, "`color` must be a CSS colour like #RRGGBB"))?),
        _ => None,
    };
    let doc = s.doc_mut()?;
    let group_name = doc.swatches.all().find(|(_, x)| x.id == id).map(|(g, _)| g.name.clone()).ok_or_else(|| bad(cmd, "no such swatch"))?;
    let (variable, color, name) = {
        let sw = doc.swatches.get_mut(&id).ok_or_else(|| bad(cmd, "no such swatch"))?;
        if let Some(n) = name {
            sw.name = n;
        }
        if let Some(c) = new_color {
            sw.color = c;
        }
        (sw.variable.clone(), sw.color, sw.name.clone())
    };
    // A global swatch carries its variable along: the colour for every mode, and the name.
    if let Some(vid) = variable
        && let Some(v) = doc.variables.variables.iter_mut().find(|v| v.id == vid)
    {
        for val in v.values.values_mut() {
            *val = VariableValue::Color(color);
        }
        v.name = format!("{group_name}/{name}");
    }
    ok()
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.delete";
    let ids: Vec<String> = match get(p, "swatches") {
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => vec![req_string(cmd, p, "swatch")?],
    };
    let doc = s.doc_mut()?;
    if let Some(missing) = ids.iter().find(|i| doc.swatches.get(i).is_none()) {
        return Err(bad(cmd, format!("no such swatch `{missing}`")));
    }
    let mut variables = Vec::new();
    for id in &ids {
        if let Some(sw) = doc.swatches.remove(id) {
            variables.extend(sw.variable);
        }
    }
    unlink_all(s, variables);
    ok()
}

fn move_swatch(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.move";
    let id = req_string(cmd, p, "swatch")?;
    let doc = s.doc_mut()?;
    let group = match string(p, "group") {
        Some(g) => g,
        None => doc.swatches.group_of(&id).cloned().ok_or_else(|| bad(cmd, "no such swatch"))?,
    };
    let index = num(p, "index").map_or(usize::MAX, |n| n.max(0.0) as usize);
    if !doc.swatches.move_to(&id, &group, index) {
        return Err(bad(cmd, "no such swatch or palette"));
    }
    ok()
}

fn set_global(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.setGlobal";
    let id = req_string(cmd, p, "swatch")?;
    let on = boolean(p, "on").unwrap_or(true);
    let variable = s.doc()?.swatches.get(&id).ok_or_else(|| bad(cmd, "no such swatch"))?.variable.clone();
    if on {
        link(s.doc_mut()?, &id)?;
    } else if let Some(v) = variable {
        if let Some(sw) = s.doc_mut()?.swatches.get_mut(&id) {
            sw.variable = None;
        }
        unlink_all(s, [v]);
    }
    ok()
}

fn apply(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.apply";
    let id = req_string(cmd, p, "swatch")?;
    let key = match string(p, "target").as_deref() {
        None | Some("fill") => "fill",
        Some("stroke") => "stroke",
        _ => return Err(bad(cmd, "target: fill|stroke")),
    };
    let ids = req_targets(cmd, s, p)?;
    let (color, variable) = {
        let sw = s.doc()?.swatches.get(&id).ok_or_else(|| bad(cmd, "no such swatch"))?;
        (sw.color, sw.variable.clone())
    };
    let value = match variable {
        Some(v) => json!({"$var": v}),
        None => json!(color.to_css_hex()),
    };
    s.execute("node.set", &json!({"ids": ids, "props": {key: value}}))?;
    ok()
}

fn sort(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.sort";
    let group = req_string(cmd, p, "group")?;
    let by = PaletteSort::from_id(&req_string(cmd, p, "by")?).ok_or_else(|| bad(cmd, "by: hue|lightness|chroma"))?;
    let doc = s.doc_mut()?;
    let g = doc.swatches.groups.iter_mut().find(|x| x.id == group).ok_or_else(|| bad(cmd, "no such palette"))?;
    let colors: Vec<Color> = g.swatches.iter().map(|x| x.color).collect();
    let order = palette::sort_order(&colors, by);
    let old = std::mem::take(&mut g.swatches);
    g.swatches = order.into_iter().filter_map(|i| old.get(i).cloned()).collect();
    ok()
}

fn rule_of(cmd: &str, p: &Value) -> Result<Harmony> {
    match string(p, "rule") {
        None => Ok(Harmony::default()),
        Some(r) => Harmony::from_id(&r).ok_or_else(|| bad(cmd, format!("rule: {}", Harmony::ALL.map(Harmony::id).join("|")))),
    }
}

fn wheel_of(cmd: &str, p: &Value) -> Result<Wheel> {
    match string(p, "wheel") {
        None => Ok(Wheel::default()),
        Some(w) => Wheel::from_id(&w).ok_or_else(|| bad(cmd, "wheel: classic|perceptual")),
    }
}

fn harmony(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.harmony";
    let base = color(p, "base").ok_or_else(|| bad(cmd, "`base` must be a CSS colour like #RRGGBB"))?;
    let count = num(p, "count").map_or(5, |n| n.round().max(1.0) as usize);
    let colors = palette::harmony(base, rule_of(cmd, p)?, count, wheel_of(cmd, p)?);
    Ok(json!({"colors": hexes(&colors)}))
}

/// A seed from the clock, small enough to survive a round trip through JSON.
fn clock_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| (d.as_nanos() / 1000) as u64).unwrap_or(1) % (1 << 52)
}

fn generate(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.generate";
    let slots: Vec<(Color, bool)> = match get(p, "slots") {
        Some(Value::Array(items)) => items
            .iter()
            .map(|it| match it {
                Value::Object(o) if o.contains_key("color") => {
                    let c = o.get("color").and_then(color_of).ok_or_else(|| bad(cmd, "a slot's `color` is not a CSS colour"))?;
                    Ok((c, o.get("locked").and_then(Value::as_bool).unwrap_or(false)))
                }
                other => color_of(other).map(|c| (c, false)).ok_or_else(|| bad(cmd, "each slot must be a CSS colour, or {color, locked?}")),
            })
            .collect::<Result<Vec<_>>>()?,
        _ => {
            let n = num(p, "count").map_or(5, |n| n.round().clamp(1.0, palette::MAX_COLORS as f64) as usize);
            vec![(Color::new(0.0, 0.0, 0.0, 1.0), false); n]
        }
    };
    let seed = num(p, "seed").map_or_else(clock_seed, |n| n.max(0.0) as u64);
    let colors = palette::regenerate(&slots, rule_of(cmd, p)?, wheel_of(cmd, p)?, seed);
    Ok(json!({"colors": hexes(&colors), "seed": seed}))
}

/// A pixel of a premultiplied RGBA buffer as straight RGBA.
fn straight(c: &[u8]) -> [u8; 4] {
    let a = u32::from(c[3]);
    if a == 0 || a == 255 {
        return [c[0], c[1], c[2], c[3]];
    }
    let un = |v: u8| ((u32::from(v) * 255 + a / 2) / a).min(255) as u8;
    [un(c[0]), un(c[1]), un(c[2]), c[3]]
}

fn extract(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.extract";
    let ids = req_targets(cmd, s, p)?;
    let count = num(p, "count").map_or(6, |n| n.round().clamp(1.0, palette::MAX_EXTRACTED as f64) as usize);
    let doc = s.doc()?;
    let area = ids.iter().filter_map(|i| doc.world_bounds(*i)).reduce(|a, b| a.union(b)).ok_or_else(|| bad(cmd, "nothing to read colours from"))?;
    let side = area.width().max(area.height());
    if side.is_nan() || side <= 0.0 {
        return Err(bad(cmd, "nothing to read colours from"));
    }
    // Drawn small enough to read quickly, never bigger than it is.
    let scale = (EXTRACT_SIDE / side).min(1.0);
    let pix = figcraft_render::render_area(doc, &crate::cmd::edit::z_sorted(doc, &ids), area, scale)
        .ok_or_else(|| bad(cmd, "nothing to read colours from"))?;
    let pixels: Vec<[u8; 4]> = pix.data().chunks_exact(4).map(straight).collect();
    let colors = palette::extract_palette(&pixels, count);
    Ok(json!({"colors": hexes(&colors)}))
}

fn palette_of(doc: &Document, cmd: &str, group: Option<&str>) -> Result<PaletteFile> {
    let named = |s: &Swatch| NamedColor { name: s.name.clone(), color: s.color };
    match group {
        Some(g) => {
            let g = doc.swatches.group(g).ok_or_else(|| bad(cmd, "no such palette"))?;
            Ok(PaletteFile { name: g.name.clone(), colors: g.swatches.iter().map(named).collect() })
        }
        None => Ok(PaletteFile { name: COLLECTION.into(), colors: doc.swatches.all().map(|(_, s)| named(s)).collect() }),
    }
}

fn export(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.export";
    let format = string(p, "format").unwrap_or_else(|| "gpl".into());
    let file = palette_of(s.doc()?, cmd, string(p, "group").as_deref())?;
    if format == "json" {
        let colors: Vec<Value> = file.colors.iter().map(|c| json!({"name": c.name, "color": c.color.to_css_hex()})).collect();
        let text = serde_json::to_string_pretty(&json!({"name": file.name, "colors": colors})).unwrap_or_default();
        return Ok(json!({"text": text, "extension": "json", "name": file.name}));
    }
    let f = PaletteFormat::from_id(&format).ok_or_else(|| bad(cmd, "format: gpl|hex|css|json"))?;
    Ok(json!({"text": f.write(&file), "extension": f.extension(), "name": file.name}))
}

/// A palette from JSON: `{name?, colors: [...]}` or the list itself.
fn json_palette(cmd: &str, text: &str) -> Result<PaletteFile> {
    let v: Value = serde_json::from_str(text).map_err(|e| bad(cmd, format!("the JSON can't be read: {e}")))?;
    let (name, list) = match &v {
        Value::Object(o) => (o.get("name").and_then(Value::as_str).unwrap_or("").to_string(), o.get("colors").cloned().unwrap_or(Value::Null)),
        other => (String::new(), other.clone()),
    };
    Ok(PaletteFile { name, colors: named_colors(cmd, &list)? })
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "swatch.import";
    let text = req_string(cmd, p, "text")?;
    let format = string(p, "format");
    let looks_json = {
        let t = text.trim_start();
        t.starts_with('{') || t.starts_with('[')
    };
    let file = match format.as_deref() {
        Some("json") => json_palette(cmd, &text)?,
        Some(f) => PaletteFormat::from_id(f).ok_or_else(|| bad(cmd, "format: gpl|hex|css|json"))?.read(&text),
        None if looks_json => json_palette(cmd, &text)?,
        None => PaletteFormat::detect(&text).read(&text),
    };
    if file.colors.is_empty() {
        return Err(bad(cmd, "no colours found in that file"));
    }
    let name = string(p, "name")
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .or_else(|| Some(file.name.clone()).filter(|n| !n.is_empty()))
        .unwrap_or_else(|| "Imported".into());
    let group = string(p, "group");
    let global = boolean(p, "global").unwrap_or(false);
    let (group, count) = add_colors(s.doc_mut()?, cmd, group.as_deref(), &name, &file.colors, global)?;
    Ok(json!({"group": group, "count": count}))
}
