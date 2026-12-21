//! Fit objects to path (`object.fitToPath`): places the objects, and copies, along the path layer last.

use figcraft_doc::NodeId;
use figcraft_geom::Point;
use figcraft_geom::fit_path::{Copies, Settings, Spacing};
use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;

fn id(v: Value) -> NodeId {
    id_of(&v["id"]).expect("an id")
}

fn rect(s: &mut Session, x: f64, y: f64, w: f64, h: f64) -> NodeId {
    id(s.execute("shape.rectangle", &json!({"x": x, "y": y, "width": w, "height": h})).unwrap())
}

/// The middle of a layer's box in page space.
fn centre(s: &Session, id: NodeId) -> Point {
    let doc = s.doc().unwrap();
    let n = doc.node(id).unwrap();
    doc.world_transform(id) * Point::new(n.width / 2.0, n.height / 2.0)
}

/// Whether `p` is on the outline of the square (0, 0) to (100, 100).
fn on_square(p: Point) -> bool {
    let inside = (-1e-6..=100.0 + 1e-6).contains(&p.x) && (-1e-6..=100.0 + 1e-6).contains(&p.y);
    inside && (p.x.abs() < 1e-6 || (p.x - 100.0).abs() < 1e-6 || p.y.abs() < 1e-6 || (p.y - 100.0).abs() < 1e-6)
}

/// `n` small squares far from the path, and the big square (the path) last.
fn scene(s: &mut Session, n: usize) -> (Vec<NodeId>, NodeId) {
    let small: Vec<NodeId> = (0..n).map(|i| rect(s, 500.0 + 30.0 * i as f64, 500.0, 10.0, 10.0)).collect();
    let path = rect(s, 0.0, 0.0, 100.0, 100.0);
    (small, path)
}

fn fit(s: &mut Session, small: &[NodeId], path: NodeId, settings: &Settings) -> crate::Result<Value> {
    let mut ids = json!(small);
    ids.as_array_mut().unwrap().push(json!(path));
    s.execute("object.fitToPath", &json!({"ids": ids, "settings": settings}))
}

fn placed(done: &Value) -> Vec<NodeId> {
    done["ids"].as_array().unwrap().iter().map(|v| id_of(v).unwrap()).collect()
}

#[test]
fn the_objects_land_on_the_outline_of_the_path_and_the_path_stays() {
    let mut s = Session::new();
    let (small, path) = scene(&mut s, 3);
    let path_before = centre(&s, path);
    let done = fit(&mut s, &small, path, &Settings::default()).unwrap();
    let ids = placed(&done);
    assert_eq!(ids, small, "the originals were moved, in order");
    for id in &ids {
        assert!(on_square(centre(&s, *id)), "{:?}", centre(&s, *id));
    }
    assert!(centre(&s, path).distance(path_before) < 1e-9);
    assert_eq!(s.selection(), ids, "the placed objects are selected, not the path");
}

#[test]
fn the_first_object_goes_to_the_start_of_the_path() {
    let mut s = Session::new();
    let (small, path) = scene(&mut s, 2);
    fit(&mut s, &small, path, &Settings::default()).unwrap();
    // Evenly from end to end of a closed path: the first one on the start, the second half way round.
    let (a, b) = (centre(&s, small[0]), centre(&s, small[1]));
    assert!(on_square(a) && on_square(b));
    assert!(a.distance(b) > 90.0, "opposite sides: {a:?} {b:?}");
}

#[test]
fn a_number_makes_copies_of_the_objects_in_turn() {
    let mut s = Session::new();
    let (small, path) = scene(&mut s, 1);
    let settings = Settings { copies: Copies::Number, count: 5, ..Settings::default() };
    let ids = placed(&fit(&mut s, &small, path, &settings).unwrap());
    assert_eq!(ids.len(), 5);
    assert_eq!(ids[0], small[0], "the first place is the original");
    assert!(ids[1..].iter().all(|i| *i != small[0]), "the rest are copies");
    for id in &ids {
        assert!(on_square(centre(&s, *id)));
    }
}

#[test]
fn keeping_the_originals_places_only_copies() {
    let mut s = Session::new();
    let (small, path) = scene(&mut s, 2);
    let before: Vec<Point> = small.iter().map(|i| centre(&s, *i)).collect();
    let settings = Settings { keep_originals: true, ..Settings::default() };
    let ids = placed(&fit(&mut s, &small, path, &settings).unwrap());
    assert_eq!(ids.len(), 2);
    assert!(ids.iter().all(|i| !small.contains(i)));
    for (i, b) in small.iter().zip(before) {
        assert!(centre(&s, *i).distance(b) < 1e-9, "the originals did not move");
    }
}

#[test]
fn a_fixed_distance_with_fill_covers_the_path() {
    let mut s = Session::new();
    let (small, path) = scene(&mut s, 1);
    // The path is 400 long: every 50 gives 8 places.
    let settings = Settings { spacing: Spacing::Fixed, distance: 50.0, copies: Copies::Fill, ..Settings::default() };
    let ids = placed(&fit(&mut s, &small, path, &settings).unwrap());
    assert_eq!(ids.len(), 8);
}

#[test]
fn grouping_returns_the_group() {
    let mut s = Session::new();
    let (small, path) = scene(&mut s, 3);
    let settings = Settings { group: true, ..Settings::default() };
    let done = fit(&mut s, &small, path, &settings).unwrap();
    assert_eq!(placed(&done).len(), 1, "the group is what is selected");
    assert_eq!(done["placed"].as_array().map(Vec::len), Some(3));
}

#[test]
fn one_layer_is_refused_and_nothing_changes() {
    let mut s = Session::new();
    let r = rect(&mut s, 0.0, 0.0, 10.0, 10.0);
    let before = centre(&s, r);
    assert!(s.execute("object.fitToPath", &json!({"ids": [r]})).is_err());
    assert!(s.execute("object.fitToPath", &json!({"ids": []})).is_err());
    assert!(centre(&s, r).distance(before) < 1e-9);
}

#[test]
fn a_bad_setting_is_refused() {
    let mut s = Session::new();
    let (small, path) = scene(&mut s, 1);
    let mut ids = json!(small);
    ids.as_array_mut().unwrap().push(json!(path));
    assert!(s.execute("object.fitToPath", &json!({"ids": ids, "settings": {"spacing": "sideways"}})).is_err());
}

#[test]
fn it_is_one_undo_step() {
    let mut s = Session::new();
    let (small, path) = scene(&mut s, 3);
    let before: Vec<Point> = small.iter().map(|i| centre(&s, *i)).collect();
    let settings = Settings { copies: Copies::Number, count: 6, ..Settings::default() };
    fit(&mut s, &small, path, &settings).unwrap();
    s.execute("edit.undo", &json!({})).unwrap();
    for (i, b) in small.iter().zip(before) {
        assert!(centre(&s, *i).distance(b) < 1e-9, "back where it was");
    }
}

#[test]
fn the_preview_gives_one_box_per_object_and_none_for_a_bad_selection() {
    let mut s = Session::new();
    let (small, path) = scene(&mut s, 3);
    let mut ids = small.clone();
    ids.push(path);
    let doc = s.doc().unwrap();
    let boxes = crate::cmd::fit_path::preview(doc, &ids, &Settings::default());
    assert_eq!(boxes.len(), 3);
    assert!(crate::cmd::fit_path::preview(doc, &small[..1], &Settings::default()).is_empty());
    assert_eq!(crate::cmd::fit_path::summary(doc, &ids), Some((3, "shape")));
}

#[test]
fn the_settings_round_trip_through_json_and_missing_fields_take_defaults() {
    let s = Settings { spacing: Spacing::Fixed, origin: (2, 0), count: 7, ..Settings::default() };
    let back: Settings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(back, s);
    let empty: Settings = serde_json::from_value(json!({})).unwrap();
    assert_eq!(empty, Settings::default());
}
