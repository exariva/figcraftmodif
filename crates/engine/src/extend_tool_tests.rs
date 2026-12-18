//! The Extend path tool: drag an open end to carry the path on (straight, stretched curve or arc), on
//! any open path on the page whether it is selected or not, without entering vector edit mode.

use figcraft_doc::NodeId;
use serde_json::json;

use crate::Session;
use crate::params::id_of;
use crate::tools::{PointerEvent, PointerKind, ToolId};

/// A session with a line from (0, 0) to (100, 0) that is not selected, and the tool active.
fn with_line() -> (Session, NodeId) {
    let mut s = Session::new();
    let made = s.execute("vector.create", &json!({"path": "M0 0 L100 0", "select": false})).unwrap();
    let id = id_of(&made["id"]).unwrap();
    s.execute("tool.extendPath", &json!({})).unwrap();
    (s, id)
}

fn right(s: &Session, id: NodeId) -> f64 {
    s.doc().unwrap().world_bounds(id).unwrap().x1
}

fn ev(kind: PointerKind, x: f64, y: f64, shift: bool) -> PointerEvent {
    PointerEvent { shift, ..PointerEvent::at(kind, x, y, 1.0) }
}

/// Press the end at (100, 0), drag through `via` to `to`, and let go.
fn drag_end(s: &mut Session, via: (f64, f64), to: (f64, f64), shift: bool) {
    s.pointer(&ev(PointerKind::Hover, 100.0, 0.0, false)).unwrap();
    s.pointer(&ev(PointerKind::Down, 100.0, 0.0, false)).unwrap();
    s.pointer(&ev(PointerKind::Move, via.0, via.1, shift)).unwrap();
    s.pointer(&ev(PointerKind::Move, to.0, to.1, shift)).unwrap();
    s.pointer(&ev(PointerKind::Up, to.0, to.1, shift)).unwrap();
}

#[test]
fn the_tool_exists_and_its_mode_command_cycles_and_sets() {
    assert!(ToolId::ALL.contains(&ToolId::ExtendPath));
    let mut s = Session::new();
    s.execute("tool.extendPath", &json!({})).unwrap();
    assert_eq!(s.tool.tool, ToolId::ExtendPath);
    let first = s.execute("tool.extendMode", &json!({})).unwrap();
    let second = s.execute("tool.extendMode", &json!({})).unwrap();
    assert_ne!(first["mode"], second["mode"], "each call moves on to the next way");
    assert_eq!(s.execute("tool.extendMode", &json!({"mode": "arc"})).unwrap()["mode"], "arc");
    assert!(s.execute("tool.extendMode", &json!({"mode": "wavy"})).is_err());
    let before = s.tool.extend_mode;
    assert!(s.tool_key("E", false, false, false).unwrap(), "E is the tool's key");
    assert_ne!(s.tool.extend_mode, before);
}

#[test]
fn dragging_an_open_end_carries_the_path_on_even_when_it_is_not_selected() {
    let (mut s, id) = with_line();
    assert!(s.selection().is_empty());
    drag_end(&mut s, (115.0, 0.0), (130.0, 0.0), false);
    assert!((right(&s, id) - 130.0).abs() < 1e-6, "{}", right(&s, id));
    // With some other layer selected it still works on this one.
    let (mut s, id) = with_line();
    s.execute("shape.rectangle", &json!({"x": 0, "y": 300, "width": 20, "height": 20})).unwrap();
    assert_eq!(s.selection().len(), 1);
    drag_end(&mut s, (115.0, 0.0), (130.0, 0.0), false);
    assert!((right(&s, id) - 130.0).abs() < 1e-6);
}

#[test]
fn dragging_back_along_the_path_shortens_it() {
    let (mut s, id) = with_line();
    s.pointer(&ev(PointerKind::Down, 100.0, 0.0, false)).unwrap();
    s.pointer(&ev(PointerKind::Move, 70.0, 0.0, false)).unwrap();
    s.pointer(&ev(PointerKind::Up, 70.0, 0.0, false)).unwrap();
    assert!((right(&s, id) - 70.0).abs() < 1e-6, "{}", right(&s, id));
}

#[test]
fn shift_steps_the_length_in_nudge_amounts() {
    let (mut s, id) = with_line();
    s.prefs.nudge_small = 8.0;
    drag_end(&mut s, (120.0, 0.0), (131.0, 0.0), true);
    assert!((right(&s, id) - 132.0).abs() < 1e-6, "31 rounds to 4 steps of 8: {}", right(&s, id));
}

#[test]
fn dragging_back_over_the_end_changes_nothing_and_escape_drops_a_drag() {
    let (mut s, id) = with_line();
    drag_end(&mut s, (140.0, 0.0), (101.0, 0.0), false);
    assert!((right(&s, id) - 100.0).abs() < 1e-6);

    let (mut s, id) = with_line();
    s.pointer(&ev(PointerKind::Down, 100.0, 0.0, false)).unwrap();
    s.pointer(&ev(PointerKind::Move, 130.0, 0.0, false)).unwrap();
    assert!((right(&s, id) - 130.0).abs() < 1e-6, "shown while dragging");
    s.escape().unwrap();
    s.pointer(&ev(PointerKind::Up, 130.0, 0.0, false)).unwrap();
    assert!((right(&s, id) - 100.0).abs() < 1e-6, "dropped");
}

#[test]
fn one_extension_is_one_undo_step() {
    let (mut s, id) = with_line();
    drag_end(&mut s, (115.0, 0.0), (130.0, 0.0), false);
    s.execute("edit.undo", &json!({})).unwrap();
    assert!((right(&s, id) - 100.0).abs() < 1e-6, "{}", right(&s, id));
}

#[test]
fn the_end_snaps_to_the_edge_of_another_object() {
    let (mut s, id) = with_line();
    s.execute("shape.rectangle", &json!({"x": 200, "y": 100, "width": 50, "height": 50, "select": false})).unwrap();
    drag_end(&mut s, (150.0, 0.0), (198.0, 0.0), false);
    assert!((right(&s, id) - 200.0).abs() < 1e-6, "{}", right(&s, id));
}

#[test]
fn a_press_away_from_every_end_does_nothing() {
    let (mut s, id) = with_line();
    s.pointer(&ev(PointerKind::Down, 50.0, 0.0, false)).unwrap();
    s.pointer(&ev(PointerKind::Move, 90.0, 0.0, false)).unwrap();
    s.pointer(&ev(PointerKind::Up, 90.0, 0.0, false)).unwrap();
    assert!((right(&s, id) - 100.0).abs() < 1e-6);
}

#[test]
fn hovering_an_end_marks_it_and_shows_where_it_would_go() {
    let (mut s, _) = with_line();
    s.pointer(&ev(PointerKind::Hover, 100.0, 0.0, false)).unwrap();
    assert_eq!(s.tool.overlay.markers.len(), 1);
    assert!(s.tool.overlay.outline.len() >= 2, "a line ahead of the end");
    s.pointer(&ev(PointerKind::Hover, 300.0, 300.0, false)).unwrap();
    assert!(s.tool.overlay.markers.is_empty() && s.tool.overlay.outline.is_empty());
}

#[test]
fn the_modes_carry_a_curve_on_differently() {
    let result = |mode: &str| {
        let mut s = Session::new();
        let made = s.execute("vector.create", &json!({"path": "M0 0 C 30 0 60 20 80 50", "select": false})).unwrap();
        let id = id_of(&made["id"]).unwrap();
        s.execute("tool.extendPath", &json!({})).unwrap();
        s.execute("tool.extendMode", &json!({"mode": mode})).unwrap();
        s.pointer(&ev(PointerKind::Down, 80.0, 50.0, false)).unwrap();
        s.pointer(&ev(PointerKind::Move, 100.0, 90.0, false)).unwrap();
        s.pointer(&ev(PointerKind::Up, 100.0, 90.0, false)).unwrap();
        format!("{:?}", s.doc().unwrap().world_bounds(id))
    };
    let (straight, bezier, arc) = (result("straight"), result("bezier"), result("arc"));
    assert!(straight != bezier || bezier != arc, "{straight} {bezier} {arc}");
}
