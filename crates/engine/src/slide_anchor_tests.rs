//! The Slide anchor along path tool through the session: a drag slides a point along its outline
//! (one undo step), ends and clicks change nothing, Escape puts it back, and the point snaps.

use figcraft_doc::{NodeId, NodeKind};
use figcraft_geom::Point;
use serde_json::json;

use crate::Session;
use crate::params::id_of;
use crate::tools::{PointerEvent, PointerKind};

fn line(s: &mut Session, points: &[[f64; 2]]) -> NodeId {
    id_of(&s.execute("vector.create", &json!({"points": points, "closed": false})).unwrap()["id"]).unwrap()
}

fn ev(kind: PointerKind, x: f64, y: f64) -> PointerEvent {
    PointerEvent::at(kind, x, y, 1.0)
}

/// Point `i` of the layer, on the page.
fn vertex(s: &Session, id: NodeId, i: usize) -> Point {
    let doc = s.doc().unwrap();
    match &doc.node(id).unwrap().kind {
        NodeKind::Vector { network } => doc.world_transform(id) * network.vertices[i].point(),
        other => panic!("not a vector: {other:?}"),
    }
}

fn net(s: &Session, id: NodeId) -> figcraft_doc::VectorNetwork {
    match &s.doc().unwrap().node(id).unwrap().kind {
        NodeKind::Vector { network } => (**network).clone(),
        other => panic!("not a vector: {other:?}"),
    }
}

fn point_count(s: &Session, id: NodeId) -> (usize, usize) {
    match &s.doc().unwrap().node(id).unwrap().kind {
        NodeKind::Vector { network } => (network.vertices.len(), network.segments.len()),
        _ => (0, 0),
    }
}

/// A session with the tool chosen, the layer drawn and the snapping off (turn it on per test).
fn setup(points: &[[f64; 2]]) -> (Session, NodeId) {
    let mut s = Session::new();
    let id = line(&mut s, points);
    s.set_selection(vec![]);
    s.execute("tool.slideAnchor", &json!({})).unwrap();
    let view = &mut s.ds_mut().unwrap().view;
    view.snap_objects = false;
    view.snap_pixel = false;
    (s, id)
}

fn slide_to(s: &mut Session, from: (f64, f64), to: (f64, f64)) {
    s.pointer(&ev(PointerKind::Down, from.0, from.1)).unwrap();
    s.pointer(&ev(PointerKind::Move, to.0, to.1)).unwrap();
    s.pointer(&ev(PointerKind::Up, to.0, to.1)).unwrap();
}

#[test]
fn dragging_a_point_slides_it_along_the_line_in_one_undo_step() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    // The pointer ends off the line: the point goes to the nearest place on it.
    slide_to(&mut s, (100.0, 0.0), (160.0, 20.0));
    let p = vertex(&s, id, 1);
    assert!((p.x - 160.0).abs() < 0.01 && p.y.abs() < 1e-6, "{p:?}");
    assert_eq!(point_count(&s, id), (3, 2), "no point is added");
    assert_eq!((vertex(&s, id, 0).x, vertex(&s, id, 2).x), (0.0, 200.0), "the ends stay");
    s.undo().unwrap();
    assert!((vertex(&s, id, 1).x - 100.0).abs() < 1e-6, "one undo puts it back");
}

#[test]
fn an_end_a_click_and_empty_canvas_change_nothing() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    let before = net(&s, id);
    slide_to(&mut s, (0.0, 0.0), (50.0, 0.0));
    slide_to(&mut s, (200.0, 0.0), (150.0, 0.0));
    slide_to(&mut s, (100.0, 90.0), (150.0, 90.0));
    // A press and release on the point without moving.
    s.pointer(&ev(PointerKind::Down, 100.0, 0.0)).unwrap();
    s.pointer(&ev(PointerKind::Up, 100.0, 0.0)).unwrap();
    assert_eq!(net(&s, id), before);
}

#[test]
fn escape_puts_the_point_back() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    s.pointer(&ev(PointerKind::Down, 100.0, 0.0)).unwrap();
    s.pointer(&ev(PointerKind::Move, 150.0, 0.0)).unwrap();
    assert!((vertex(&s, id, 1).x - 150.0).abs() < 0.01, "the preview shows it");
    s.escape().unwrap();
    assert!((vertex(&s, id, 1).x - 100.0).abs() < 1e-6);
}

#[test]
fn a_point_of_a_layer_that_is_not_selected_slides() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    assert!(s.selection().is_empty());
    slide_to(&mut s, (100.0, 0.0), (130.0, 0.0));
    assert!((vertex(&s, id, 1).x - 130.0).abs() < 0.01);
}

#[test]
fn the_point_snaps_to_where_the_outline_crosses_another_layers_point_line() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    // Another layer has a point at x = 155: a line the outline crosses at (155, 0).
    line(&mut s, &[[155.0, 40.0], [155.0, 80.0]]);
    s.ds_mut().unwrap().view.snap_objects = true;
    slide_to(&mut s, (100.0, 0.0), (153.0, 0.0));
    let p = vertex(&s, id, 1);
    assert!((p.x - 155.0).abs() < 0.01 && p.y.abs() < 1e-6, "snapped: {p:?}");
    // Ctrl/Cmd suppresses it.
    s.undo().unwrap();
    s.pointer(&ev(PointerKind::Down, 100.0, 0.0)).unwrap();
    s.pointer(&PointerEvent { cmd: true, ..ev(PointerKind::Move, 153.0, 0.0) }).unwrap();
    s.pointer(&PointerEvent { cmd: true, ..ev(PointerKind::Up, 153.0, 0.0) }).unwrap();
    assert!((vertex(&s, id, 1).x - 153.0).abs() < 0.01, "not snapped: {:?}", vertex(&s, id, 1));
}

#[test]
fn a_clicked_point_is_selected_and_shift_delete_takes_it_out_keeping_the_shape() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    // Click the middle point (no drag): it is selected, and nothing changes yet.
    s.pointer(&ev(PointerKind::Down, 100.0, 0.0)).unwrap();
    s.pointer(&ev(PointerKind::Up, 100.0, 0.0)).unwrap();
    assert_eq!(point_count(&s, id), (3, 2));
    // Shift+Delete takes the point out, the line stays whole.
    assert!(s.tool_key("Delete", true, false, false).unwrap());
    assert_eq!(point_count(&s, id), (2, 1));
    assert!(vertex(&s, id, 0).x.abs() < 1e-6 && (vertex(&s, id, 1).x - 200.0).abs() < 1e-6);
    // One undo step brings it back.
    s.undo().unwrap();
    assert_eq!(point_count(&s, id), (3, 2));
}

#[test]
fn an_end_can_be_selected_but_shift_delete_keeps_it_and_the_layer() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    s.pointer(&ev(PointerKind::Down, 0.0, 0.0)).unwrap();
    s.pointer(&ev(PointerKind::Up, 0.0, 0.0)).unwrap();
    assert!(s.tool_key("Backspace", true, false, false).unwrap(), "the key is used, the layer is not deleted");
    assert_eq!(point_count(&s, id), (3, 2), "an end cannot go without changing the shape");
}

#[test]
fn a_point_slid_onto_its_neighbour_merges_into_it_in_one_undo_step() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    slide_to(&mut s, (100.0, 0.0), (198.0, 2.0));
    assert_eq!(point_count(&s, id), (2, 1), "one point is left");
    assert!(vertex(&s, id, 0).x.abs() < 1e-6 && (vertex(&s, id, 1).x - 200.0).abs() < 1e-6, "the neighbour stayed");
    s.undo().unwrap();
    assert_eq!(point_count(&s, id), (3, 2));
}

#[test]
fn alt_keeps_a_point_from_merging() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    s.pointer(&ev(PointerKind::Down, 100.0, 0.0)).unwrap();
    s.pointer(&PointerEvent { alt: true, ..ev(PointerKind::Move, 198.0, 0.0) }).unwrap();
    s.pointer(&PointerEvent { alt: true, ..ev(PointerKind::Up, 198.0, 0.0) }).unwrap();
    assert_eq!(point_count(&s, id), (3, 2), "still three points");
    assert!(vertex(&s, id, 1).x > 190.0 && vertex(&s, id, 1).x < 200.0, "{:?}", vertex(&s, id, 1));
}

#[test]
fn the_snap_switches_govern_it_and_the_pixel_grid_lands_on_whole_pixels() {
    let (mut s, id) = setup(&[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]]);
    line(&mut s, &[[155.0, 40.0], [155.0, 80.0]]);
    // Object snapping off: nothing pulls it to 155.
    slide_to(&mut s, (100.0, 0.0), (153.0, 0.0));
    assert!((vertex(&s, id, 1).x - 153.0).abs() < 0.01, "{:?}", vertex(&s, id, 1));
    s.undo().unwrap();
    // The pixel grid on: a place between pixels goes to the whole one.
    s.ds_mut().unwrap().view.snap_pixel = true;
    slide_to(&mut s, (100.0, 0.0), (160.4, 0.0));
    let p = vertex(&s, id, 1);
    assert!((p.x - 160.0).abs() < 1e-6, "{p:?}");
}
