//! Roughen (`vector.roughen`): redraws an outline with small random bumps; shapes are flattened
//! first; the same seed gives the same result; bad sizes are refused.

use figcraft_doc::{NodeId, NodeKind};
use figcraft_geom::{BezPath, Shape};
use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;

fn id(v: Value) -> NodeId {
    id_of(&v["id"]).expect("an id")
}

fn rectangle(s: &mut Session) -> NodeId {
    id(s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 100, "height": 60})).unwrap())
}

/// The outline of vector layer `id` in its own space.
fn outline(s: &Session, id: NodeId) -> BezPath {
    let doc = s.doc().unwrap();
    let n = doc.node(id).unwrap();
    match &n.kind {
        NodeKind::Vector { network } => network.stroke_path(),
        other => panic!("not a vector: {other:?}"),
    }
}

fn roughen(s: &mut Session, id: NodeId, params: Value) -> Value {
    let mut p = params;
    p["ids"] = json!([id]);
    s.execute("vector.roughen", &p).unwrap()
}

#[test]
fn a_rectangle_becomes_a_rough_vector_near_where_it_was() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    let done = roughen(&mut s, r, json!({"size": 3}));
    let ids: Vec<NodeId> = done["ids"].as_array().unwrap().iter().map(|v| id_of(v).unwrap()).collect();
    assert_eq!(ids.len(), 1);
    let path = outline(&s, ids[0]);
    assert!(path.elements().len() > 20, "many small pieces, not four sides: {}", path.elements().len());
    let b = path.bounding_box();
    assert!(b.x0 > -4.0 && b.y0 > -4.0 && b.x1 < 104.0 && b.y1 < 64.0 && b.width() > 90.0, "{b:?}");
    assert_eq!(s.selection(), ids, "the rough layer is selected");
}

#[test]
fn the_same_seed_gives_the_same_result_and_another_seed_a_different_one() {
    let draw = |seed: u32| {
        let mut s = Session::new();
        let r = rectangle(&mut s);
        let done = roughen(&mut s, r, json!({"size": 3, "seed": seed}));
        let v = id_of(&done["ids"][0]).unwrap();
        outline(&s, v).to_svg()
    };
    assert_eq!(draw(7), draw(7));
    assert_ne!(draw(7), draw(8));
}

#[test]
fn size_zero_keeps_the_outline_and_a_bad_size_is_refused() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    let done = roughen(&mut s, r, json!({"size": 0}));
    let v = id_of(&done["ids"][0]).unwrap();
    let b = outline(&s, v).bounding_box();
    assert!((b.width() - 100.0).abs() < 1e-6 && (b.height() - 60.0).abs() < 1e-6, "{b:?}");
    let v2 = rectangle(&mut s);
    assert!(s.execute("vector.roughen", &json!({"ids": [v2], "size": -1})).is_err());
}

#[test]
fn an_open_line_stays_open_with_its_ends_where_they_were() {
    let mut s = Session::new();
    let v = id(s.execute("node.create", &json!({"type": "vector", "path": "M0 0 L100 0", "closed": false})).unwrap());
    let done = roughen(&mut s, v, json!({"size": 4, "smooth": false}));
    let v = id_of(&done["ids"][0]).unwrap();
    let doc = s.doc().unwrap();
    let NodeKind::Vector { network } = &doc.node(v).unwrap().kind else { panic!("vector") };
    assert!(network.regions.is_empty(), "a line gets no fill");
    let path = network.stroke_path();
    let els = path.elements();
    assert!(els.len() > 10);
    let first = match els[0] {
        figcraft_geom::kurbo::PathEl::MoveTo(p) => p,
        _ => panic!("starts with a move"),
    };
    assert!(first.distance(figcraft_geom::Point::new(0.0, 0.0)) < 1e-6, "{first:?}");
}

#[test]
fn it_is_one_undo_step() {
    let mut s = Session::new();
    let r = rectangle(&mut s);
    let before = s.doc().unwrap().nodes().count();
    roughen(&mut s, r, json!({"size": 3}));
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc().unwrap().nodes().count(), before);
    assert!(matches!(s.doc().unwrap().node(r).unwrap().kind, NodeKind::Rectangle));
}
