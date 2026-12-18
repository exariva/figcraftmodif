//! Swatches (`swatch.*`): palettes of named colours in the file; applying one copies its colour onto a layer, or,
//! for a global swatch, binds the layer to a colour variable; harmonies, locked regeneration, and palette files.

use figcraft_color::Color;
use figcraft_doc::{NodeId, VariableValue};
use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;

fn rectangle(s: &mut Session) -> NodeId {
    id_of(&s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 100, "height": 60})).unwrap()["id"]).expect("an id")
}

fn add(s: &mut Session, params: Value) -> String {
    s.execute("swatch.add", &params).unwrap()["id"].as_str().expect("an id").to_string()
}

fn lower(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_ascii_lowercase()
}

/// The names of the swatches in the first palette.
fn names(s: &Session) -> Vec<String> {
    s.doc().unwrap().swatches.groups.first().map(|g| g.swatches.iter().map(|x| x.name.clone()).collect()).unwrap_or_default()
}

fn first_fill(s: &Session, id: NodeId) -> Option<Color> {
    s.doc().unwrap().node(id).unwrap().fills.first().and_then(|f| f.solid_color())
}

#[test]
fn a_swatch_is_added_listed_and_undone() {
    let mut s = Session::new();
    let id = add(&mut s, json!({"color": "#ff0000", "name": "Red"}));
    let list = s.execute("swatch.list", &json!({})).unwrap();
    let groups = list["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "a palette is made for it");
    let sw = &groups[0]["swatches"][0];
    assert_eq!(sw["id"], id.as_str());
    assert_eq!(sw["name"], "Red");
    assert_eq!(lower(&sw["color"]), "#ff0000");
    assert_eq!(sw["global"], false);
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(s.doc().unwrap().swatches.is_empty(), "one undo takes it and its palette away");
}

#[test]
fn a_swatch_can_be_taken_from_the_selection() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    s.execute("node.set", &json!({"ids": [r], "props": {"fill": "#00ff00"}})).unwrap();
    s.set_selection(vec![r]);
    let id = add(&mut s, json!({}));
    assert_eq!(s.doc().unwrap().swatches.get(&id).unwrap().color, Color::from_rgba8(0, 255, 0, 255));
    assert!(s.execute("swatch.add", &json!({"color": "not a colour"})).is_err());
}

#[test]
fn applying_a_plain_swatch_copies_its_colour() {
    let mut s = Session::new();
    let id = add(&mut s, json!({"color": "#ff0000"}));
    let r = rectangle(&mut s);
    s.set_selection(vec![r]);
    s.execute("swatch.apply", &json!({"swatch": id})).unwrap();
    assert_eq!(first_fill(&s, r), Some(Color::from_rgba8(255, 0, 0, 255)));
    s.execute("swatch.apply", &json!({"swatch": id, "target": "stroke", "ids": [r]})).unwrap();
    let doc = s.doc().unwrap();
    assert_eq!(doc.node(r).unwrap().strokes.first().and_then(|p| p.solid_color()), Some(Color::from_rgba8(255, 0, 0, 255)));
    assert!(s.execute("swatch.apply", &json!({"swatch": "nope"})).is_err());
}

#[test]
fn a_global_swatch_is_linked_to_a_variable_that_follows_it() {
    let mut s = Session::new();
    let id = add(&mut s, json!({"color": "#ff0000", "name": "Red", "global": true}));
    let vid = s.doc().unwrap().swatches.get(&id).unwrap().variable.clone().expect("linked");
    {
        let doc = s.doc().unwrap();
        let v = doc.variables.get_by_id(&vid).expect("the variable exists");
        assert_eq!(v.name, "Swatches/Red");
        assert!(doc.variables.collections.iter().any(|c| c.name == "Swatches"));
    }
    // Applying it binds the layer: no error, and the layer shows the colour.
    let r = rectangle(&mut s);
    s.set_selection(vec![r]);
    s.execute("swatch.apply", &json!({"swatch": id})).unwrap();
    // Editing the swatch edits the variable.
    s.execute("swatch.update", &json!({"swatch": id, "color": "#0000ff", "name": "Blue"})).unwrap();
    {
        let doc = s.doc().unwrap();
        let v = doc.variables.get_by_id(&vid).unwrap();
        assert_eq!(v.name, "Swatches/Blue");
        assert!(v.values.values().all(|val| matches!(val, VariableValue::Color(c) if *c == Color::from_rgba8(0, 0, 255, 255))));
    }
    // Plain again: the link and the variable go, the swatch stays.
    s.execute("swatch.setGlobal", &json!({"swatch": id, "on": false})).unwrap();
    let doc = s.doc().unwrap();
    assert!(doc.swatches.get(&id).unwrap().variable.is_none());
    assert!(doc.variables.get_by_id(&vid).is_none());
}

#[test]
fn swatches_are_sorted_moved_and_deleted() {
    let mut s = Session::new();
    for (name, c) in [("mid", "#808080"), ("dark", "#101010"), ("light", "#f0f0f0")] {
        add(&mut s, json!({"color": c, "name": name}));
    }
    let group = s.doc().unwrap().swatches.groups[0].id.clone();
    s.execute("swatch.sort", &json!({"group": group, "by": "lightness"})).unwrap();
    assert_eq!(names(&s), ["light", "mid", "dark"]);
    let dark = s.doc().unwrap().swatches.groups[0].swatches[2].id.clone();
    s.execute("swatch.move", &json!({"swatch": dark, "index": 0})).unwrap();
    assert_eq!(names(&s), ["dark", "light", "mid"]);
    s.execute("swatch.delete", &json!({"swatches": [dark]})).unwrap();
    assert_eq!(names(&s), ["light", "mid"]);
    assert!(s.execute("swatch.delete", &json!({"swatch": "nope"})).is_err());
    assert_eq!(names(&s), ["light", "mid"], "a bad id changes nothing");
}

#[test]
fn palettes_are_made_renamed_moved_and_deleted() {
    let mut s = Session::new();
    let a = s.execute("swatch.createGroup", &json!({"name": "Warm"})).unwrap()["id"].as_str().unwrap().to_string();
    let b = s.execute("swatch.createGroup", &json!({"name": "Cool"})).unwrap()["id"].as_str().unwrap().to_string();
    s.execute("swatch.renameGroup", &json!({"group": a, "name": "Warm tones"})).unwrap();
    s.execute("swatch.moveGroup", &json!({"group": b, "index": 0})).unwrap();
    assert_eq!(s.doc().unwrap().swatches.groups[0].id, b);
    assert_eq!(s.doc().unwrap().swatches.group(&a).unwrap().name, "Warm tones");
    add(&mut s, json!({"color": "#ff8800", "group": a}));
    s.execute("swatch.deleteGroup", &json!({"group": a})).unwrap();
    assert_eq!(s.doc().unwrap().swatches.count(), 0);
    assert!(s.execute("swatch.createGroup", &json!({"name": "  "})).is_err());
}

#[test]
fn a_palette_goes_out_and_comes_back_in_every_format() {
    let mut s = Session::new();
    add(&mut s, json!({"color": "#c81e1e", "name": "Brand red"}));
    add(&mut s, json!({"color": "#ffc800", "name": "Gold"}));
    for format in ["gpl", "hex", "css", "json"] {
        let out = s.execute("swatch.export", &json!({"format": format})).unwrap();
        let text = out["text"].as_str().unwrap().to_string();
        assert!(!text.is_empty(), "{format}");
        let back = s.execute("swatch.import", &json!({"text": text, "name": format!("copy {format}")})).unwrap();
        assert_eq!(back["count"], 2, "{format}");
        let group = back["group"].as_str().unwrap().to_string();
        let doc = s.doc().unwrap();
        let colors: Vec<[u8; 4]> = doc.swatches.group(&group).unwrap().swatches.iter().map(|x| x.color.to_rgba8()).collect();
        assert_eq!(colors, vec![[200, 30, 30, 255], [255, 200, 0, 255]], "{format}");
    }
    assert!(s.execute("swatch.import", &json!({"text": "nothing here"})).is_err(), "no colours in it");
}

#[test]
fn harmonies_and_locked_regeneration() {
    let mut s = Session::new();
    let h = s.execute("swatch.harmony", &json!({"base": "#ff0000", "rule": "complementary", "count": 2})).unwrap();
    let colors: Vec<String> = h["colors"].as_array().unwrap().iter().map(lower).collect();
    assert_eq!(colors, ["#ff0000", "#00ffff"]);
    assert!(s.execute("swatch.harmony", &json!({"base": "#ff0000", "rule": "nope"})).is_err());
    let slots = json!([{"color": "#ff0000", "locked": true}, "#000000", {"color": "#0000ff", "locked": true}, "#000000"]);
    let a = s.execute("swatch.generate", &json!({"slots": slots, "rule": "triadic", "seed": 5})).unwrap();
    let b = s.execute("swatch.generate", &json!({"slots": slots, "rule": "triadic", "seed": 5})).unwrap();
    let c = s.execute("swatch.generate", &json!({"slots": slots, "rule": "triadic", "seed": 6})).unwrap();
    assert_eq!(a, b, "the same seed gives the same palette");
    assert_ne!(a["colors"], c["colors"]);
    let list: Vec<String> = a["colors"].as_array().unwrap().iter().map(lower).collect();
    assert_eq!((list.len(), list[0].as_str(), list[2].as_str()), (4, "#ff0000", "#0000ff"), "locked colours stay");
    let fresh = s.execute("swatch.generate", &json!({"count": 6})).unwrap();
    assert_eq!(fresh["colors"].as_array().unwrap().len(), 6);
}

#[test]
fn a_palette_is_read_from_what_a_layer_shows() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    s.execute("node.set", &json!({"ids": [r], "props": {"fill": "#ff0000"}})).unwrap();
    s.set_selection(vec![r]);
    let out = s.execute("swatch.extract", &json!({"count": 3})).unwrap();
    let colors: Vec<String> = out["colors"].as_array().unwrap().iter().map(lower).collect();
    assert!(!colors.is_empty() && colors.len() <= 3, "{colors:?}");
    let c = Color::parse_css(&colors[0]).unwrap().to_rgba8();
    assert!(c[0] > 240 && c[1] < 15 && c[2] < 15, "the red first: {c:?}");
}
