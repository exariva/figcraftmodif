//! Perspective (`vector.perspective`): lays the selection onto a four-sided plane; a shape becomes
//! a path first; a refused set of corners changes nothing.

use figcraft_doc::{NodeId, NodeKind};
use figcraft_geom::{Rect, Shape};
use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;

fn id(v: Value) -> NodeId {
    id_of(&v["id"]).expect("an id")
}

fn rectangle(s: &mut Session) -> NodeId {
    id(s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 100, "height": 60})).unwrap())
}

/// The layer's outline box in page space (it must be a vector).
fn page_box(s: &Session, id: NodeId) -> Rect {
    let doc = s.doc().unwrap();
    let n = doc.node(id).unwrap();
    match &n.kind {
        NodeKind::Vector { network } => (doc.world_transform(id) * network.stroke_path()).bounding_box(),
        other => panic!("not a vector: {other:?}"),
    }
}

fn has_vertex(s: &Session, id: NodeId, x: f64, y: f64) -> bool {
    let doc = s.doc().unwrap();
    match &doc.node(id).unwrap().kind {
        NodeKind::Vector { network } => network.vertices.iter().any(|v| (v.x - x).abs() < 1e-6 && (v.y - y).abs() < 1e-6),
        _ => false,
    }
}

fn run(s: &mut Session, r: NodeId, mut params: Value) -> crate::Result<Value> {
    params["ids"] = json!([r]);
    s.execute("vector.perspective", &params)
}

#[test]
fn pulling_the_top_edge_in_makes_a_trapezoid_and_a_path() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    let done = run(&mut s, r, json!({"edge": "top", "amount": 0.5})).unwrap();
    let ids: Vec<NodeId> = done["ids"].as_array().unwrap().iter().map(|v| id_of(v).unwrap()).collect();
    assert_eq!(ids, vec![r], "the layer keeps its id");
    assert!(has_vertex(&s, r, 25.0, 0.0) && has_vertex(&s, r, 75.0, 0.0), "the top corners moved in");
    assert!(has_vertex(&s, r, 0.0, 60.0) && has_vertex(&s, r, 100.0, 60.0), "the bottom corners stayed");
    assert_eq!(s.selection(), ids);
}

#[test]
fn the_default_is_a_quarter_off_the_top_edge() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    run(&mut s, r, json!({})).unwrap();
    assert!(has_vertex(&s, r, 12.5, 0.0) && has_vertex(&s, r, 87.5, 0.0));
}

#[test]
fn explicit_corners_send_the_box_to_that_quad() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    run(&mut s, r, json!({"corners": [[10, 10], [90, 0], [100, 60], [0, 50]]})).unwrap();
    let b = page_box(&s, r);
    assert!(b.x0.abs() < 1e-6 && b.y0.abs() < 1e-6 && (b.x1 - 100.0).abs() < 1e-6 && (b.y1 - 60.0).abs() < 1e-6, "{b:?}");
}

#[test]
fn a_folded_quad_is_refused_and_nothing_changes() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    let bow = json!({"corners": [[0, 0], [100, 60], [100, 0], [0, 60]]});
    assert!(run(&mut s, r, bow).is_err());
    assert!(matches!(s.doc().unwrap().node(r).unwrap().kind, NodeKind::Rectangle), "still a rectangle");
}

#[test]
fn wrong_corner_lists_and_edge_names_are_refused() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    assert!(run(&mut s, r, json!({"corners": [[0, 0], [1, 1]]})).is_err());
    assert!(run(&mut s, r, json!({"edge": "diagonal"})).is_err());
    assert!(matches!(s.doc().unwrap().node(r).unwrap().kind, NodeKind::Rectangle));
}

#[test]
fn nothing_selected_is_refused() {
    let mut s = Session::new();
    assert!(s.execute("vector.perspective", &json!({})).is_err());
}

#[test]
fn it_can_be_undone() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    run(&mut s, r, json!({"edge": "top", "amount": 0.5})).unwrap();
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(matches!(s.doc().unwrap().node(r).unwrap().kind, NodeKind::Rectangle), "back to the rectangle");
}

/// The layer's points in page space.
fn page_vertices(s: &Session, id: NodeId) -> Vec<(f64, f64)> {
    let doc = s.doc().unwrap();
    let world = doc.world_transform(id);
    match &doc.node(id).unwrap().kind {
        NodeKind::Vector { network } => network
            .vertices
            .iter()
            .map(|v| {
                let p = world * v.point();
                (p.x, p.y)
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn has_page_vertex(s: &Session, id: NodeId, x: f64, y: f64) -> bool {
    page_vertices(s, id).iter().any(|v| (v.0 - x).abs() < 1e-6 && (v.1 - y).abs() < 1e-6)
}

fn saved(s: &Session, id: NodeId) -> bool {
    s.doc().unwrap().node(id).unwrap().plugin_data.contains_key("figcraft.perspective")
}

#[test]
fn applying_again_changes_the_effect_and_does_not_compound() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    run(&mut s, r, json!({"edge": "top", "amount": 0.5})).unwrap();
    assert!(saved(&s, r));
    run(&mut s, r, json!({"edge": "top", "amount": 0.2})).unwrap();
    assert!(has_page_vertex(&s, r, 10.0, 0.0) && has_page_vertex(&s, r, 90.0, 0.0), "worked out from the original rectangle");
    assert!(!has_page_vertex(&s, r, 25.0, 0.0));
}

#[test]
fn reset_puts_the_original_back_and_forgets_the_effect() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    run(&mut s, r, json!({"edge": "left", "amount": 0.5})).unwrap();
    s.execute("vector.perspectiveReset", &json!({"ids": [r]})).unwrap();
    assert!(!saved(&s, r));
    for (x, y) in [(0.0, 0.0), (100.0, 0.0), (100.0, 60.0), (0.0, 60.0)] {
        assert!(has_page_vertex(&s, r, x, y), "({x}, {y})");
    }
    assert!(s.execute("vector.perspectiveReset", &json!({"ids": [r]})).is_err(), "nothing left to reset");
}

#[test]
fn release_keeps_the_result_and_the_next_one_builds_on_it() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    run(&mut s, r, json!({"edge": "top", "amount": 0.5})).unwrap();
    s.execute("vector.perspectiveRelease", &json!({"ids": [r]})).unwrap();
    assert!(!saved(&s, r));
    assert!(has_page_vertex(&s, r, 25.0, 0.0), "the result stayed");
    run(&mut s, r, json!({"edge": "top", "amount": 0.5})).unwrap();
    assert!(has_page_vertex(&s, r, 37.5, 0.0) && has_page_vertex(&s, r, 62.5, 0.0), "now the trapezoid is the original");
}

#[test]
fn copy_gives_another_layer_the_same_plane_scaled_to_its_box() {
    let mut s = Session::new();
    let a = rectangle(&mut s);
    let b = id(s.execute("shape.rectangle", &json!({"x": 300, "y": 0, "width": 200, "height": 100})).unwrap());
    run(&mut s, a, json!({"edge": "top", "amount": 0.5})).unwrap();
    s.execute("vector.perspectiveCopy", &json!({"ids": [b], "from": a})).unwrap();
    for (x, y) in [(350.0, 0.0), (450.0, 0.0), (500.0, 100.0), (300.0, 100.0)] {
        assert!(has_page_vertex(&s, b, x, y), "({x}, {y})");
    }
    assert!(s.execute("vector.perspectiveCopy", &json!({"ids": [a], "from": b})).is_ok());
    let plain = id(s.execute("shape.rectangle", &json!({"x": 0, "y": 200, "width": 10, "height": 10})).unwrap());
    assert!(s.execute("vector.perspectiveCopy", &json!({"ids": [a], "from": plain})).is_err(), "a plain layer has no perspective to copy");
}
