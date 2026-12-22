//! Blur FX commands: set merges and makes safe, clear takes it away, the Layer blur is left alone.

use figcraft_doc::NodeId;
use figcraft_doc::blur_fx::{BlurKind, MAX_PINS, MAX_RADIUS, PLUGIN_KEY};
use serde_json::{Value, json};

use super::settings_of;
use crate::Session;
use crate::params::id_of;

fn id(v: &Value) -> NodeId {
    id_of(v).expect("an id")
}

fn square(s: &mut Session) -> NodeId {
    id(&s.execute("shape.rectangle", &json!({"x": 10, "y": 10, "width": 40, "height": 40})).unwrap()["id"])
}

#[test]
fn set_gives_defaults_then_merges_only_what_changed() {
    let mut s = Session::new();
    let r = square(&mut s);
    assert!(settings_of(s.doc().unwrap(), r).is_none());
    s.execute("blurFx.set", &json!({"ids": [r], "kind": "motion", "distance": 30})).unwrap();
    let b = settings_of(s.doc().unwrap(), r).unwrap();
    assert_eq!((b.kind, b.distance), (BlurKind::Motion, 30.0));
    // A later change keeps what was set before.
    s.execute("blurFx.set", &json!({"ids": [r], "angle": 45})).unwrap();
    let b = settings_of(s.doc().unwrap(), r).unwrap();
    assert_eq!((b.kind, b.distance, b.angle), (BlurKind::Motion, 30.0, 45.0));
}

#[test]
fn hostile_or_mistyped_settings_never_reach_the_node() {
    let mut s = Session::new();
    let r = square(&mut s);
    s.execute("blurFx.set", &json!({"ids": [r], "radius": 1e99})).unwrap();
    assert_eq!(settings_of(s.doc().unwrap(), r).unwrap().radius, MAX_RADIUS);
    // A setting of the wrong type is refused and changes nothing.
    assert!(s.execute("blurFx.set", &json!({"ids": [r], "radius": "wide"})).is_err());
    assert_eq!(settings_of(s.doc().unwrap(), r).unwrap().radius, MAX_RADIUS);
}

#[test]
fn a_lens_and_freeform_pins_are_set_like_any_other_setting() {
    let mut s = Session::new();
    let r = square(&mut s);
    s.execute("blurFx.set", &json!({"ids": [r], "kind": "lens", "radius": 10, "boost": 40})).unwrap();
    let b = settings_of(s.doc().unwrap(), r).unwrap();
    assert_eq!((b.kind, b.radius, b.boost), (BlurKind::Lens, 10.0, 40.0));
    // More pins than allowed are cut to the limit.
    let many: Vec<Value> = (0..30).map(|i| json!({"x": f64::from(i) / 30.0, "y": 0.5, "radius": 5})).collect();
    s.execute("blurFx.set", &json!({"ids": [r], "kind": "gaussian", "ramp": "freeform", "pins": many})).unwrap();
    assert_eq!(settings_of(s.doc().unwrap(), r).unwrap().pins.len(), MAX_PINS);
    // A pin of the wrong type is refused and changes nothing.
    assert!(s.execute("blurFx.set", &json!({"ids": [r], "pins": [{"x": "left"}]})).is_err());
    assert_eq!(settings_of(s.doc().unwrap(), r).unwrap().pins.len(), MAX_PINS);
}

#[test]
fn clear_takes_the_blur_away_and_leaves_the_layer_blur_effects_alone() {
    let mut s = Session::new();
    let r = square(&mut s);
    let effects_before = s.doc().unwrap().node(r).unwrap().effects.clone();
    s.execute("blurFx.set", &json!({"ids": [r], "radius": 12})).unwrap();
    assert_eq!(s.doc().unwrap().node(r).unwrap().effects, effects_before, "setting a Blur FX is not a Layer blur");
    assert!(s.doc().unwrap().node(r).unwrap().plugin_data.contains_key(PLUGIN_KEY));
    s.execute("blurFx.clear", &json!({"ids": [r]})).unwrap();
    assert!(settings_of(s.doc().unwrap(), r).is_none());
    assert_eq!(s.doc().unwrap().node(r).unwrap().effects, effects_before);
}

#[test]
fn a_blurred_node_paints_further_than_its_box() {
    let mut s = Session::new();
    let r = square(&mut s);
    let plain = figcraft_render::paint_bounds(s.doc().unwrap(), r).unwrap();
    s.execute("blurFx.set", &json!({"ids": [r], "radius": 20})).unwrap();
    let blurred = figcraft_render::paint_bounds(s.doc().unwrap(), r).unwrap();
    assert!(blurred.x0 < plain.x0 && blurred.y1 > plain.y1, "{plain:?} then {blurred:?}");
    // Hidden, it reaches no further.
    s.execute("blurFx.set", &json!({"ids": [r], "visible": false})).unwrap();
    assert_eq!(figcraft_render::paint_bounds(s.doc().unwrap(), r).unwrap(), plain);
}
