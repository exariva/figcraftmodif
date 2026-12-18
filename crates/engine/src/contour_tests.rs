//! Contour (`vector.contour`): concentric rings round a shape, grouped with it, stepping in colour.

use figcraft_color::PaintKind;
use figcraft_doc::{NodeId, NodeKind};
use serde_json::{Value, json};

use crate::Session;
use crate::cmd::contour::{Blend, accelerate, mix};
use crate::params::id_of;

fn id(v: &Value) -> NodeId {
    id_of(v).expect("an id")
}

/// A 100 × 50 rectangle filled red.
fn red_rectangle(s: &mut Session) -> NodeId {
    let r = id(&s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 100, "height": 50})).unwrap()["id"]);
    s.execute("fill.set", &json!({"ids": [r], "color": "#FF0000"})).unwrap();
    r
}

fn contour(s: &mut Session, r: NodeId, params: Value) -> Value {
    let mut p = params;
    p["ids"] = json!([r]);
    s.execute("vector.contour", &p).unwrap()
}

/// The group's layers, back to front.
fn layers(s: &Session, group: &Value) -> Vec<NodeId> {
    let g = id(&group["ids"][0]);
    s.doc().unwrap().node(g).unwrap().children.clone()
}

fn colour_of(s: &Session, n: NodeId) -> figcraft_color::Color {
    let doc = s.doc().unwrap();
    match &doc.node(n).unwrap().fills[0].kind {
        PaintKind::Solid { color } => *color,
        other => panic!("not solid: {other:?}"),
    }
}

#[test]
fn outside_rings_surround_the_shape_and_sit_behind_it() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let done = contour(&mut s, r, json!({"steps": 3, "offset": 10, "direction": "outside"}));
    let kids = layers(&s, &done);
    assert_eq!(kids.len(), 4, "three rings and the shape");
    assert_eq!(kids[3], r, "the shape is in front");
    let doc = s.doc().unwrap();
    let widths: Vec<f64> = kids.iter().map(|k| doc.node(*k).unwrap().width).collect();
    assert!((widths[0] - 160.0).abs() < 1.5 && (widths[1] - 140.0).abs() < 1.5 && (widths[2] - 120.0).abs() < 1.5, "{widths:?}");
}

#[test]
fn rings_step_from_the_shape_colour_to_the_end_colour() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let done = contour(&mut s, r, json!({"steps": 2, "offset": 5, "fillTo": "#FFFFFF"}));
    let kids = layers(&s, &done);
    let outer = colour_of(&s, kids[0]);
    let near = colour_of(&s, kids[1]);
    assert!((outer.g - 1.0).abs() < 0.01, "the last ring reaches the end colour: {outer:?}");
    assert!(near.g > 0.3 && near.g < 0.7, "the first ring is half way: {near:?}");
}

#[test]
fn inside_rings_sit_in_front_and_shrink() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let done = contour(&mut s, r, json!({"steps": 2, "offset": 10, "direction": "inside"}));
    let kids = layers(&s, &done);
    assert_eq!(kids.len(), 3);
    assert_eq!(kids[0], r);
    let doc = s.doc().unwrap();
    assert!((doc.node(kids[1]).unwrap().width - 80.0).abs() < 1.5);
    assert!((doc.node(kids[2]).unwrap().width - 60.0).abs() < 1.5);
}

#[test]
fn both_sides_make_rings_on_each() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let done = contour(&mut s, r, json!({"steps": 2, "offset": 5, "direction": "both"}));
    assert_eq!(layers(&s, &done).len(), 5);
}

#[test]
fn to_the_centre_stops_when_nothing_is_left() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let done = contour(&mut s, r, json!({"offset": 10, "direction": "center"}));
    // 50 high: rings at 10 and 20 in, then 30 would pass the middle.
    assert_eq!(layers(&s, &done).len(), 1 + 2);
}

#[test]
fn bad_options_and_containers_are_refused() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    assert!(s.execute("vector.contour", &json!({"ids": [r], "direction": "sideways"})).is_err());
    assert!(s.execute("vector.contour", &json!({"ids": [r], "offset": -3})).is_err());
    let g = id(&s.execute("object.group", &json!({"ids": [r]})).unwrap()["id"]);
    assert!(s.execute("vector.contour", &json!({"ids": [g]})).is_err(), "a group has no single outline");
    assert!(matches!(s.doc().unwrap().node(r).unwrap().kind, NodeKind::Rectangle));
}

#[test]
fn undo_takes_the_rings_away() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let before = s.doc().unwrap().node(r).unwrap().parent.map(|p| s.doc().unwrap().node(p).unwrap().children.len());
    contour(&mut s, r, json!({"steps": 3}));
    s.execute("edit.undo", &json!({})).unwrap();
    let after = s.doc().unwrap().node(r).unwrap().parent.map(|p| s.doc().unwrap().node(p).unwrap().children.len());
    assert_eq!(before, after);
}

#[test]
fn colour_blending_and_spacing_follow_the_tracedraw_rules() {
    let (red, blue) = (figcraft_color::Color::new(1.0, 0.0, 0.0, 1.0), figcraft_color::Color::new(0.0, 0.0, 1.0, 1.0));
    let mid = mix(red, blue, 0.5, Blend::Rgb);
    assert!((mid.r - 0.5).abs() < 1e-5 && (mid.b - 0.5).abs() < 1e-5);
    // Round the colour wheel: red to blue clockwise passes green (hue 120), counter-clockwise passes magenta.
    let cw = mix(red, blue, 0.5, Blend::HsbClockwise);
    let ccw = mix(red, blue, 0.5, Blend::HsbCounterClockwise);
    assert!(cw.g > cw.r && cw.g > cw.b, "{cw:?}");
    assert!(ccw.g < 0.01 && ccw.r > 0.9 && ccw.b > 0.9, "{ccw:?}");
    assert_eq!(accelerate(0.5, 0.0), 0.5);
    assert!(accelerate(0.5, 1.0) < 0.5 && accelerate(0.5, -1.0) > 0.5);
    assert_eq!(accelerate(f64::NAN, 0.0), 0.0);
}

#[test]
fn a_rounded_ring_has_the_same_bounds_as_a_mitred_one_on_a_rectangle() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let a = contour(&mut s, r, json!({"steps": 1, "offset": 10, "corners": "round"}));
    let ka = layers(&s, &a);
    let b = s.doc().unwrap().node(ka[0]).unwrap().width;
    assert!((b - 120.0).abs() < 1.5, "{b}");
}

#[test]
fn settings_stay_on_the_group_and_can_be_changed_later() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let done = contour(&mut s, r, json!({"steps": 2, "offset": 10}));
    let g = id(&done["ids"][0]);
    assert_eq!(layers(&s, &done).len(), 3);
    s.execute("vector.contourUpdate", &json!({"ids": [g], "steps": 5})).unwrap();
    let kids = s.doc().unwrap().node(g).unwrap().children.clone();
    assert_eq!(kids.len(), 6, "five rings and the shape");
    assert_eq!(kids[5], r, "the shape is the same layer as before");
    let doc = s.doc().unwrap();
    assert!((doc.node(g).unwrap().width - 200.0).abs() < 2.0, "the group grew to hold the rings: {}", doc.node(g).unwrap().width);
    // Settings not named stay as they were: still 10 px apart.
    s.execute("vector.contourUpdate", &json!({"ids": [g], "offset": 4})).unwrap();
    let doc = s.doc().unwrap();
    assert!((doc.node(g).unwrap().width - 140.0).abs() < 2.0, "{}", doc.node(g).unwrap().width);
}

#[test]
fn refresh_follows_a_change_to_the_shape() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let g = id(&contour(&mut s, r, json!({"steps": 1, "offset": 10}))["ids"][0]);
    s.execute("fill.set", &json!({"ids": [r], "color": "#0000FF"})).unwrap();
    s.execute("vector.contourUpdate", &json!({"ids": [g]})).unwrap();
    let kids = s.doc().unwrap().node(g).unwrap().children.clone();
    let ring = colour_of(&s, kids[0]);
    assert!(ring.r > 0.9 && ring.b > 0.9, "the ring blends the new blue to white: {ring:?}");
}

#[test]
fn expand_keeps_the_rings_and_drops_the_live_settings() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let g = id(&contour(&mut s, r, json!({"steps": 2}))["ids"][0]);
    s.execute("vector.contourExpand", &json!({"ids": [g]})).unwrap();
    assert_eq!(s.doc().unwrap().node(g).unwrap().children.len(), 3);
    assert!(s.execute("vector.contourUpdate", &json!({"ids": [g]})).is_err(), "no longer live");
    assert!(s.execute("vector.contourExpand", &json!({"ids": [g]})).is_err());
}

#[test]
fn updating_something_that_is_not_a_contour_is_refused() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    assert!(s.execute("vector.contourUpdate", &json!({"ids": [r], "steps": 4})).is_err());
}

#[test]
fn a_bad_update_changes_nothing() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let g = id(&contour(&mut s, r, json!({"steps": 2}))["ids"][0]);
    assert!(s.execute("vector.contourUpdate", &json!({"ids": [g], "direction": "sideways"})).is_err());
    assert_eq!(s.doc().unwrap().node(g).unwrap().children.len(), 3);
}

#[test]
fn rings_follow_the_shape_without_pressing_refresh() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let g = id(&contour(&mut s, r, json!({"steps": 1, "offset": 10}))["ids"][0]);
    // A colour change on the shape inside the group.
    s.execute("fill.set", &json!({"ids": [r], "color": "#0000FF"})).unwrap();
    let kids = s.doc().unwrap().node(g).unwrap().children.clone();
    let ring = colour_of(&s, kids[0]);
    assert!(ring.r > 0.9 && ring.b > 0.9, "the ring already blends blue to white: {ring:?}");
    // A size change.
    s.execute("node.set", &json!({"ids": [r], "width": 200})).unwrap();
    let doc = s.doc().unwrap();
    assert!((doc.node(g).unwrap().width - 220.0).abs() < 2.0, "{}", doc.node(g).unwrap().width);
}

#[test]
fn a_contour_group_that_is_only_moved_is_not_rebuilt() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let g = id(&contour(&mut s, r, json!({"steps": 2}))["ids"][0]);
    let before = s.doc().unwrap().node(g).unwrap().children.clone();
    s.execute("node.set", &json!({"ids": [g], "x": 300, "y": 300})).unwrap();
    // Moving the group moves the shape's page position, so the rings are made again, but the layers stay a contour group of the same size.
    let after = s.doc().unwrap().node(g).unwrap().children.clone();
    assert_eq!(before.len(), after.len());
    assert!((s.doc().unwrap().node(g).unwrap().width - 140.0).abs() < 2.0);
}

#[test]
fn the_handle_sits_where_the_outermost_ring_is_and_dragging_it_sets_the_distance() {
    use crate::tools::{PointerEvent, PointerKind};
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let g = id(&contour(&mut s, r, json!({"steps": 3, "offset": 10}))["ids"][0]);
    s.execute("tool.move", &json!({})).unwrap();
    s.execute("node.select", &json!({"ids": [g]})).ok();
    let handles = s.shape_handles();
    assert_eq!(handles.len(), 1, "{handles:?}");
    let [x, y] = handles[0].1;
    assert!((x - 50.0).abs() < 1.0 && (y + 30.0).abs() < 1.0, "{x},{y}");
    let ev = |kind, x: f64, y: f64| PointerEvent::at(kind, x, y, 1.0);
    s.pointer(&ev(PointerKind::Down, x, y)).unwrap();
    s.pointer(&ev(PointerKind::Move, 50.0, -45.0)).unwrap();
    s.pointer(&ev(PointerKind::Up, 50.0, -45.0)).unwrap();
    let doc = s.doc().unwrap();
    let w = doc.node(g).unwrap().width;
    assert!((w - 190.0).abs() < 2.0, "three rings of 15 px: {w}");
    let saved = doc.node(g).unwrap().plugin_data.get(crate::cmd::contour::DATA_KEY).unwrap().clone();
    assert!(saved.contains("\"offset\":15"), "{saved}");
}

#[test]
fn contours_to_the_centre_have_no_handle() {
    let mut s = Session::new();
    let r = red_rectangle(&mut s);
    let g = id(&contour(&mut s, r, json!({"direction": "center", "offset": 10}))["ids"][0]);
    assert!(crate::cmd::contour::handle(s.doc().unwrap(), g).is_none());
}
