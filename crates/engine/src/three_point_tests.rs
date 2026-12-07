//! The 3-point rectangle and ellipse tools: two points for the base (a drag or two clicks), a third
//! click for how far the shape reaches; Ctrl makes the ellipse a circle; Escape drops the draft.

use figcraft_doc::{Node, NodeKind};
use serde_json::json;

use crate::Session;
use crate::tools::{PointerEvent, PointerKind, ToolId};

fn at(kind: PointerKind, x: f64, y: f64, ctrl: bool) -> PointerEvent {
    PointerEvent { ctrl, ..PointerEvent::at(kind, x, y, 1.0) }
}

fn start(tool: &str) -> Session {
    let mut s = Session::new();
    s.execute(tool, &json!({})).unwrap();
    s
}

/// Press at `a`, drag to `b`, let go: the base. Then hover to and click `c`: the third point.
fn draw(s: &mut Session, a: (f64, f64), b: (f64, f64), c: (f64, f64), ctrl: bool) {
    s.pointer(&at(PointerKind::Down, a.0, a.1, false)).unwrap();
    s.pointer(&at(PointerKind::Move, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, false)).unwrap();
    s.pointer(&at(PointerKind::Move, b.0, b.1, false)).unwrap();
    s.pointer(&at(PointerKind::Up, b.0, b.1, false)).unwrap();
    s.pointer(&at(PointerKind::Hover, c.0, c.1, ctrl)).unwrap();
    s.pointer(&at(PointerKind::Down, c.0, c.1, ctrl)).unwrap();
    s.pointer(&at(PointerKind::Up, c.0, c.1, ctrl)).unwrap();
}

fn made(s: &Session) -> Vec<Node> {
    s.doc().unwrap().nodes().filter(|n| matches!(n.kind, NodeKind::Rectangle | NodeKind::Ellipse { .. })).cloned().collect()
}

fn turn(n: &Node) -> f64 {
    let c = n.transform.as_coeffs();
    c[1].atan2(c[0])
}

#[test]
fn the_tools_are_in_the_list_with_commands() {
    assert!(ToolId::ALL.contains(&ToolId::ThreePointRectangle) && ToolId::ALL.contains(&ToolId::ThreePointEllipse));
    let mut s = start("tool.threePointEllipse");
    assert_eq!(s.tool.tool, ToolId::ThreePointEllipse);
    s.execute("tool.threePointRectangle", &json!({})).unwrap();
    assert_eq!(s.tool.tool, ToolId::ThreePointRectangle);
}

#[test]
fn a_dragged_base_and_a_click_make_a_rectangle() {
    let mut s = start("tool.threePointRectangle");
    draw(&mut s, (0.0, 0.0), (100.0, 0.0), (40.0, 30.0), false);
    let rects = made(&s);
    assert_eq!(rects.len(), 1);
    let r = &rects[0];
    assert!(matches!(r.kind, NodeKind::Rectangle));
    assert_eq!((r.width, r.height), (100.0, 30.0));
    assert!(turn(r).abs() < 1e-9);
    assert_eq!(s.selection(), vec![r.id]);
    assert_eq!(s.tool.tool, ToolId::Move, "the tool is used up, as the other shape tools are");
}

#[test]
fn a_tilted_base_makes_a_tilted_shape_and_an_ellipse_reaches_both_sides() {
    let mut s = start("tool.threePointEllipse");
    // The base runs straight down; 30 to its left or right makes an ellipse 60 across.
    draw(&mut s, (200.0, 0.0), (200.0, 100.0), (170.0, 50.0), false);
    let e = made(&s).remove(0);
    assert!(matches!(e.kind, NodeKind::Ellipse { .. }));
    assert_eq!((e.width, e.height), (100.0, 60.0));
    assert!((turn(&e) - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
}

#[test]
fn ctrl_at_the_third_point_makes_a_circle_on_the_base() {
    let mut s = start("tool.threePointEllipse");
    draw(&mut s, (0.0, 0.0), (100.0, 0.0), (10.0, 5.0), true);
    let e = made(&s).remove(0);
    assert_eq!((e.width, e.height), (100.0, 100.0));
}

#[test]
fn two_clicks_then_a_third_also_work() {
    let mut s = start("tool.threePointRectangle");
    for (x, y) in [(0.0, 0.0), (80.0, 0.0), (20.0, -40.0)] {
        s.pointer(&at(PointerKind::Down, x, y, false)).unwrap();
        s.pointer(&at(PointerKind::Up, x, y, false)).unwrap();
        s.pointer(&at(PointerKind::Hover, x, y, false)).unwrap();
    }
    let r = made(&s).remove(0);
    assert_eq!((r.width, r.height), (80.0, 40.0));
}

#[test]
fn the_outline_follows_the_pointer_until_the_shape_is_made() {
    let mut s = start("tool.threePointRectangle");
    s.pointer(&at(PointerKind::Down, 0.0, 0.0, false)).unwrap();
    s.pointer(&at(PointerKind::Move, 100.0, 0.0, false)).unwrap();
    assert_eq!(s.tool.overlay.outline.len(), 2, "the base alone");
    s.pointer(&at(PointerKind::Up, 100.0, 0.0, false)).unwrap();
    s.pointer(&at(PointerKind::Hover, 50.0, 25.0, false)).unwrap();
    assert_eq!(s.tool.overlay.outline.len(), 4, "the rectangle it would make");
    assert!(s.tool.overlay.outline_closed);
    assert!(made(&s).is_empty(), "nothing is made before the third click");
}

#[test]
fn escape_and_a_change_of_tool_drop_the_draft() {
    let mut s = start("tool.threePointRectangle");
    s.pointer(&at(PointerKind::Down, 0.0, 0.0, false)).unwrap();
    s.pointer(&at(PointerKind::Move, 100.0, 0.0, false)).unwrap();
    s.pointer(&at(PointerKind::Up, 100.0, 0.0, false)).unwrap();
    s.escape().unwrap();
    assert!(s.tool.overlay.outline.is_empty());
    assert_eq!(s.tool.tool, ToolId::ThreePointRectangle, "the tool stays; only the draft goes");
    // The next click begins again.
    s.pointer(&at(PointerKind::Down, 5.0, 5.0, false)).unwrap();
    s.pointer(&at(PointerKind::Up, 5.0, 5.0, false)).unwrap();
    s.execute("tool.move", &json!({})).unwrap();
    s.pointer(&at(PointerKind::Hover, 50.0, 20.0, false)).unwrap();
    assert!(s.tool.overlay.outline.is_empty());
    assert!(made(&s).is_empty());
}

#[test]
fn a_third_point_on_the_base_makes_nothing_and_keeps_the_draft() {
    let mut s = start("tool.threePointRectangle");
    draw(&mut s, (0.0, 0.0), (100.0, 0.0), (50.0, 0.0), false);
    assert!(made(&s).is_empty());
    s.pointer(&at(PointerKind::Down, 50.0, 20.0, false)).unwrap();
    assert_eq!(made(&s).len(), 1, "the next click makes it");
}

#[test]
fn making_a_shape_is_one_undo_step() {
    let mut s = start("tool.threePointRectangle");
    draw(&mut s, (0.0, 0.0), (100.0, 0.0), (40.0, 30.0), false);
    assert_eq!(made(&s).len(), 1);
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(made(&s).is_empty());
}
