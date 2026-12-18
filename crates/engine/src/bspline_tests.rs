//! The B-Spline tool: click points, the curve through them is one vector layer and one undo step;
//! a click on the last point, Enter or Escape finishes it, a click on the first point (with three
//! or more) closes it.

use figcraft_doc::{Node, NodeKind};
use serde_json::json;

use crate::Session;
use crate::tools::{PointerEvent, PointerKind, ToolId};

fn click(s: &mut Session, x: f64, y: f64, shift: bool) {
    let ev = |kind| PointerEvent { shift, ..PointerEvent::at(kind, x, y, 1.0) };
    s.pointer(&ev(PointerKind::Down)).unwrap();
    s.pointer(&ev(PointerKind::Up)).unwrap();
}

fn start() -> Session {
    let mut s = Session::new();
    s.execute("tool.bspline", &json!({})).unwrap();
    s
}

fn vectors(s: &Session) -> Vec<Node> {
    s.doc().unwrap().nodes().filter(|n| matches!(n.kind, NodeKind::Vector { .. })).cloned().collect()
}

#[test]
fn the_tool_is_in_the_list_with_a_command() {
    assert!(ToolId::ALL.contains(&ToolId::Bspline));
    assert_eq!(start().tool.tool, ToolId::Bspline);
}

#[test]
fn one_point_makes_nothing_and_two_make_a_layer() {
    let mut s = start();
    click(&mut s, 10.0, 10.0, false);
    assert!(vectors(&s).is_empty());
    click(&mut s, 100.0, 60.0, false);
    assert_eq!(vectors(&s).len(), 1);
}

#[test]
fn more_clicks_reshape_the_same_layer() {
    let mut s = start();
    for (x, y) in [(10.0, 10.0), (100.0, 80.0), (200.0, 10.0), (300.0, 90.0)] {
        click(&mut s, x, y, false);
    }
    let v = vectors(&s);
    assert_eq!(v.len(), 1, "one layer for the whole curve");
    assert!(v[0].width > 250.0 && v[0].height > 40.0, "{} x {}", v[0].width, v[0].height);
    assert_eq!(s.selection(), vec![v[0].id]);
}

#[test]
fn a_click_on_the_last_point_ends_the_curve_and_the_next_click_starts_another() {
    let mut s = start();
    for (x, y) in [(10.0, 10.0), (100.0, 80.0), (200.0, 10.0)] {
        click(&mut s, x, y, false);
    }
    click(&mut s, 200.0, 10.0, false); // on the last point
    assert_eq!(vectors(&s).len(), 1);
    click(&mut s, 400.0, 400.0, false);
    click(&mut s, 500.0, 450.0, false);
    assert_eq!(vectors(&s).len(), 2, "a new curve, the first one untouched");
}

#[test]
fn a_click_on_the_first_point_closes_the_curve() {
    let mut s = start();
    for (x, y) in [(10.0, 10.0), (200.0, 10.0), (200.0, 150.0), (10.0, 150.0)] {
        click(&mut s, x, y, false);
    }
    click(&mut s, 10.0, 10.0, false);
    let v = vectors(&s);
    assert_eq!(v.len(), 1);
    assert!(!v[0].fills.is_empty(), "a closed curve gets a fill");
}

#[test]
fn escape_and_enter_end_the_curve_and_keep_it() {
    let mut s = start();
    click(&mut s, 10.0, 10.0, false);
    click(&mut s, 100.0, 80.0, false);
    s.escape().unwrap();
    assert!(s.tool.bspline.is_none());
    assert_eq!(vectors(&s).len(), 1);
    click(&mut s, 300.0, 300.0, false);
    click(&mut s, 400.0, 350.0, false);
    assert!(s.tool_key("Enter", false, false, false).unwrap());
    assert!(s.tool.bspline.is_none());
    assert_eq!(vectors(&s).len(), 2);
}

#[test]
fn the_whole_curve_is_one_undo_step() {
    let mut s = start();
    for (x, y) in [(10.0, 10.0), (100.0, 80.0), (200.0, 10.0), (300.0, 90.0)] {
        click(&mut s, x, y, false);
    }
    s.escape().unwrap();
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(vectors(&s).is_empty());
}

#[test]
fn switching_tool_ends_the_curve() {
    let mut s = start();
    click(&mut s, 10.0, 10.0, false);
    click(&mut s, 100.0, 80.0, false);
    s.execute("tool.move", &json!({})).unwrap();
    assert!(s.tool.bspline.is_none());
    assert_eq!(vectors(&s).len(), 1);
}

#[test]
fn a_fixed_point_pulls_the_curve_through_it() {
    // Same points; the middle one fixed makes a different outline than loose.
    let run = |fixed: bool| {
        let mut s = start();
        click(&mut s, 0.0, 0.0, false);
        click(&mut s, 100.0, 100.0, fixed);
        click(&mut s, 200.0, 0.0, false);
        s.escape().unwrap();
        let v = vectors(&s);
        (v[0].width, v[0].height)
    };
    let (loose, fixed) = (run(false), run(true));
    assert!(fixed.1 > loose.1 + 1.0, "loose {loose:?} fixed {fixed:?}");
}

fn hover(s: &mut Session, x: f64, y: f64) {
    s.pointer(&PointerEvent::at(PointerKind::Hover, x, y, 1.0)).unwrap();
}

#[test]
fn the_curve_shows_while_drawing_including_the_line_to_the_pointer() {
    let mut s = start();
    click(&mut s, 10.0, 10.0, false);
    hover(&mut s, 80.0, 40.0);
    assert!(s.tool.overlay.outline.len() >= 2, "a line from the first point to the pointer");
    click(&mut s, 100.0, 80.0, false);
    hover(&mut s, 200.0, 20.0);
    assert!(s.tool.overlay.outline.len() > 2, "the curve through the points and on to the pointer");
    assert_eq!(s.tool.overlay.pen.len(), 2, "the placed points show");
}

#[test]
fn a_finished_curve_can_be_picked_up_and_a_point_dragged() {
    let mut s = start();
    for (x, y) in [(0.0, 0.0), (100.0, 100.0), (200.0, 0.0)] {
        click(&mut s, x, y, false);
    }
    s.escape().unwrap();
    let id = vectors(&s)[0].id;
    let tall = |s: &Session| s.doc().unwrap().node(id).unwrap().height;
    let before = tall(&s);
    hover(&mut s, 300.0, 300.0);
    assert_eq!(s.tool.overlay.pen.len(), 3, "the selected curve's points show with the tool active");
    let ev = |kind, x: f64, y: f64| PointerEvent::at(kind, x, y, 1.0);
    s.pointer(&ev(PointerKind::Down, 100.0, 100.0)).unwrap();
    s.pointer(&ev(PointerKind::Move, 100.0, 200.0)).unwrap();
    s.pointer(&ev(PointerKind::Up, 100.0, 200.0)).unwrap();
    s.escape().unwrap();
    assert_eq!(vectors(&s).len(), 1, "the same layer");
    assert!(tall(&s) > before + 20.0, "{} then {}", before, tall(&s));
    s.execute("edit.undo", &json!({})).unwrap();
    assert!((tall(&s) - before).abs() < 1.0, "one undo undoes the whole drag");
}

#[test]
fn a_press_away_from_the_points_starts_a_new_curve() {
    let mut s = start();
    for (x, y) in [(0.0, 0.0), (100.0, 100.0), (200.0, 0.0)] {
        click(&mut s, x, y, false);
    }
    s.escape().unwrap();
    click(&mut s, 500.0, 500.0, false);
    click(&mut s, 600.0, 560.0, false);
    s.escape().unwrap();
    assert_eq!(vectors(&s).len(), 2);
}

#[test]
fn shift_click_on_a_point_fixes_it_and_changes_the_curve() {
    let mut s = start();
    for (x, y) in [(0.0, 0.0), (100.0, 100.0), (200.0, 0.0)] {
        click(&mut s, x, y, false);
    }
    s.escape().unwrap();
    let id = vectors(&s)[0].id;
    let h0 = s.doc().unwrap().node(id).unwrap().height;
    click(&mut s, 100.0, 100.0, true);
    s.escape().unwrap();
    assert!(s.doc().unwrap().node(id).unwrap().height > h0 + 1.0);
}

#[test]
fn a_curve_edited_by_another_tool_is_no_longer_picked_up() {
    let mut s = start();
    for (x, y) in [(0.0, 0.0), (100.0, 100.0), (200.0, 0.0)] {
        click(&mut s, x, y, false);
    }
    s.escape().unwrap();
    let id = vectors(&s)[0].id;
    // Another tool changes the outline.
    {
        let ds = s.ds_mut().unwrap();
        let n = ds.doc_mut().get_mut(id).unwrap();
        let mut p = figcraft_geom::BezPath::new();
        p.move_to((0.0, 0.0));
        p.line_to((50.0, 50.0));
        n.kind = NodeKind::Vector { network: figcraft_doc::VectorNetwork::from_path(&p).into() };
    }
    click(&mut s, 100.0, 100.0, false);
    assert!(s.tool.bspline.as_ref().is_some_and(|b| !b.resumed), "a press on the old point starts a new curve");
}
