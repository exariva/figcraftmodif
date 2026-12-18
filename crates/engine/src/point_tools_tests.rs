//! The point tools (Circle, 3-point arc, Spiral): a press-drag or clicks place the points, the last
//! one wanted makes the shape, Enter or a double-click makes it from what is placed, Escape drops it.

use figcraft_doc::{Node, NodeKind};
use serde_json::json;

use crate::Session;
use crate::tools::{PointerEvent, PointerKind, ToolId};

fn at(kind: PointerKind, x: f64, y: f64, alt: bool) -> PointerEvent {
    PointerEvent { alt, ..PointerEvent::at(kind, x, y, 1.0) }
}

fn start(tool: &str) -> Session {
    let mut s = Session::new();
    s.execute(tool, &json!({})).unwrap();
    s
}

fn drag(s: &mut Session, a: (f64, f64), b: (f64, f64), alt: bool) {
    s.pointer(&at(PointerKind::Down, a.0, a.1, false)).unwrap();
    s.pointer(&at(PointerKind::Move, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, alt)).unwrap();
    s.pointer(&at(PointerKind::Move, b.0, b.1, alt)).unwrap();
    s.pointer(&at(PointerKind::Up, b.0, b.1, alt)).unwrap();
}

fn click(s: &mut Session, p: (f64, f64)) {
    s.pointer(&at(PointerKind::Hover, p.0, p.1, false)).unwrap();
    s.pointer(&at(PointerKind::Down, p.0, p.1, false)).unwrap();
    s.pointer(&at(PointerKind::Up, p.0, p.1, false)).unwrap();
}

fn circles(s: &Session) -> Vec<Node> {
    s.doc().unwrap().nodes().filter(|n| matches!(n.kind, NodeKind::Ellipse { .. })).cloned().collect()
}

fn paths(s: &Session) -> Vec<Node> {
    s.doc().unwrap().nodes().filter(|n| matches!(n.kind, NodeKind::Vector { .. })).cloned().collect()
}

#[test]
fn the_tools_are_in_the_list_with_commands() {
    for (cmd, tool) in [("tool.circle", ToolId::Circle), ("tool.threePointArc", ToolId::ThreePointArc), ("tool.spiral", ToolId::Spiral)] {
        assert!(ToolId::ALL.contains(&tool));
        assert_eq!(start(cmd).tool.tool, tool);
    }
}

#[test]
fn a_drag_is_a_diameter_and_alt_draws_from_the_centre() {
    let mut s = start("tool.circle");
    drag(&mut s, (0.0, 0.0), (100.0, 0.0), false);
    let c = circles(&s).remove(0);
    assert_eq!((c.width, c.height), (100.0, 100.0));
    assert_eq!(s.selection(), vec![c.id]);
    assert_eq!(s.tool.tool, ToolId::Move, "the tool is used up, as the other shape tools are");

    let mut s = start("tool.circle");
    drag(&mut s, (50.0, 50.0), (80.0, 50.0), true);
    let c = circles(&s).remove(0);
    assert_eq!((c.width, c.height), (60.0, 60.0));
}

#[test]
fn three_clicks_make_the_circle_through_them() {
    let mut s = start("tool.circle");
    for p in [(0.0, 0.0), (100.0, 0.0), (50.0, 50.0)] {
        click(&mut s, p);
    }
    let c = circles(&s).remove(0);
    assert_eq!((c.width, c.height), (100.0, 100.0), "centre (50, 0), radius 50");
}

#[test]
fn a_double_click_on_the_second_point_makes_the_diameter_circle() {
    let mut s = start("tool.circle");
    click(&mut s, (0.0, 0.0));
    click(&mut s, (100.0, 0.0));
    assert!(circles(&s).is_empty(), "two points wait for a third");
    s.pointer(&at(PointerKind::Down, 100.0, 0.0, false)).unwrap();
    s.pointer(&at(PointerKind::Up, 100.0, 0.0, false)).unwrap();
    s.pointer(&at(PointerKind::DoubleClick, 100.0, 0.0, false)).unwrap();
    assert_eq!(circles(&s).len(), 1);
}

#[test]
fn a_third_point_on_the_line_makes_nothing_and_keeps_the_draft() {
    let mut s = start("tool.circle");
    for p in [(0.0, 0.0), (100.0, 0.0), (50.0, 0.0)] {
        click(&mut s, p);
    }
    assert!(circles(&s).is_empty());
    click(&mut s, (50.0, 50.0));
    assert_eq!(circles(&s).len(), 1, "the next click makes it");
}

#[test]
fn the_arc_waits_for_its_third_point_and_is_an_open_path() {
    let mut s = start("tool.threePointArc");
    drag(&mut s, (0.0, 0.0), (100.0, 0.0), false);
    assert!(paths(&s).is_empty(), "nothing before the third point");
    click(&mut s, (50.0, 40.0));
    let a = paths(&s).remove(0);
    assert_eq!(s.selection(), vec![a.id]);
    assert!(a.fills.is_empty(), "an arc is a line, not a filled shape");
    assert!(a.width > 99.0 && a.height > 39.0 && a.height < 41.0, "{} x {}", a.width, a.height);
}

#[test]
fn the_spiral_stays_within_the_circle_of_its_outer_point() {
    let mut s = start("tool.spiral");
    drag(&mut s, (0.0, 0.0), (100.0, 0.0), false);
    let sp = paths(&s).remove(0);
    assert!(sp.width > 0.0 && sp.height > 0.0 && sp.width <= 201.0 && sp.height <= 201.0, "{} x {}", sp.width, sp.height);
}

#[test]
fn the_preview_follows_the_pointer_and_escape_drops_it() {
    let mut s = start("tool.spiral");
    s.pointer(&at(PointerKind::Down, 0.0, 0.0, false)).unwrap();
    s.pointer(&at(PointerKind::Move, 60.0, 0.0, false)).unwrap();
    assert!(s.tool.overlay.outline.len() > 8, "the spiral it would make");
    s.escape().unwrap();
    assert!(s.tool.overlay.outline.is_empty());
    assert_eq!(s.tool.tool, ToolId::Spiral, "the tool stays; only the draft goes");
    s.pointer(&at(PointerKind::Up, 60.0, 0.0, false)).unwrap();
    assert!(paths(&s).is_empty());
}

#[test]
fn a_shape_is_one_undo_step() {
    let mut s = start("tool.circle");
    drag(&mut s, (0.0, 0.0), (100.0, 0.0), false);
    assert_eq!(circles(&s).len(), 1);
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(circles(&s).is_empty());
}

fn with_rect(tool: &str) -> Session {
    let mut s = Session::new();
    s.execute("shape.rectangle", &json!({"x": 200, "y": 200, "width": 50, "height": 50})).unwrap();
    s.execute(tool, &json!({})).unwrap();
    s
}

#[test]
fn the_circle_snaps_to_the_edge_of_an_object_and_the_menu_switch_turns_it_off() {
    let mut s = with_rect("tool.circle");
    drag(&mut s, (0.0, 0.0), (198.0, 0.0), false);
    let c = circles(&s).into_iter().last().unwrap();
    assert!((c.width - 200.0).abs() < 1e-6, "the second point snapped to the rectangle's left edge: {}", c.width);

    let mut s = Session::new();
    s.execute("shape.rectangle", &json!({"x": 200, "y": 200, "width": 50, "height": 50})).unwrap();
    s.execute("view.snapObjects", &json!({"on": false})).unwrap();
    s.execute("tool.circle", &json!({})).unwrap();
    drag(&mut s, (0.0, 0.0), (198.0, 0.0), false);
    let c = circles(&s).into_iter().last().unwrap();
    assert!((c.width - 198.0).abs() < 1e-6, "no snapping with Snap to objects off: {}", c.width);
}

#[test]
fn the_points_dropped_show_as_markers_until_the_shape_is_made() {
    let mut s = start("tool.circle");
    s.pointer(&at(PointerKind::Down, 10.0, 10.0, false)).unwrap();
    assert_eq!(s.tool.overlay.markers.len(), 1);
    s.pointer(&at(PointerKind::Up, 10.0, 10.0, false)).unwrap();
    click(&mut s, (110.0, 10.0));
    assert_eq!(s.tool.overlay.markers.len(), 2, "both dropped points are marked");
    click(&mut s, (60.0, 60.0));
    assert!(s.tool.overlay.markers.is_empty(), "the shape is made");
    assert_eq!(circles(&s).len(), 1);
}

fn shifted(kind: PointerKind, x: f64, y: f64) -> PointerEvent {
    PointerEvent { shift: true, ..PointerEvent::at(kind, x, y, 1.0) }
}

fn rectangles(s: &Session) -> Vec<Node> {
    s.doc().unwrap().nodes().filter(|n| matches!(n.kind, NodeKind::Rectangle)).cloned().collect()
}

#[test]
fn shift_makes_the_3_point_rectangle_a_square_and_the_ellipse_a_circle() {
    for (tool, third) in [("tool.threePointRectangle", (40.0, 30.0)), ("tool.threePointRectangle", (40.0, -20.0))] {
        let mut s = start(tool);
        drag(&mut s, (0.0, 0.0), (100.0, 0.0), false);
        s.pointer(&shifted(PointerKind::Down, third.0, third.1)).unwrap();
        let r = rectangles(&s).remove(0);
        assert_eq!((r.width, r.height), (100.0, 100.0), "a square on the base, on the side of the pointer");
    }
    // Without Shift the third point decides.
    let mut s = start("tool.threePointRectangle");
    drag(&mut s, (0.0, 0.0), (100.0, 0.0), false);
    click(&mut s, (40.0, 30.0));
    assert_eq!((rectangles(&s)[0].width, rectangles(&s)[0].height), (100.0, 30.0));
    // The ellipse becomes a circle with Shift, as it does with Ctrl.
    let mut s = start("tool.threePointEllipse");
    drag(&mut s, (0.0, 0.0), (100.0, 0.0), false);
    s.pointer(&shifted(PointerKind::Down, 40.0, 30.0)).unwrap();
    let e = circles(&s).remove(0);
    assert_eq!((e.width, e.height), (100.0, 100.0));
}
