//! The Trim and join tool and its commands: trimming stretches between crossings, joining the open
//! ends that meet, joining by hand, and trimming without joining (Shift or Alt).

use figcraft_doc::{Node, NodeKind};
use serde_json::json;

use crate::Session;
use crate::tools::{PointerEvent, PointerKind, ToolId};
use crate::vectoredit::join_ends::open_ends;

/// Two squares that overlap: A (0,0)-(100,100) and B (50,50)-(150,150). Their outlines cross at
/// (100, 50) and (50, 100). A's stretch inside B runs round A's corner (100, 100); B's stretch inside A
/// runs round B's corner (50, 50). Nothing is selected, so the tool works on the whole page.
fn two_squares() -> Session {
    let mut s = Session::new();
    for (x, y) in [(0, 0), (50, 50)] {
        s.execute("shape.rectangle", &json!({"x": x, "y": y, "width": 100, "height": 100, "select": false})).unwrap();
    }
    s
}

fn open_count(s: &Session) -> usize {
    let page = s.ds().unwrap().page;
    open_ends(s.doc().unwrap(), page, &[], None).len()
}

fn paths(s: &Session) -> Vec<Node> {
    s.doc().unwrap().nodes().filter(|n| matches!(n.kind, NodeKind::Vector { .. })).cloned().collect()
}

fn at(kind: PointerKind, x: f64, y: f64, alt: bool) -> PointerEvent {
    PointerEvent { alt, ..PointerEvent::at(kind, x, y, 1.0) }
}

fn click(s: &mut Session, x: f64, y: f64, alt: bool) {
    s.pointer(&at(PointerKind::Hover, x, y, alt)).unwrap();
    s.pointer(&at(PointerKind::Down, x, y, alt)).unwrap();
    s.pointer(&at(PointerKind::Up, x, y, alt)).unwrap();
}

#[test]
fn the_tool_and_the_commands_exist() {
    assert!(ToolId::ALL.contains(&ToolId::TrimJoin));
    let mut s = Session::new();
    s.execute("tool.trimJoin", &json!({})).unwrap();
    assert_eq!(s.tool.tool, ToolId::TrimJoin);
    assert_eq!(ToolId::TrimCrossings.label(), "Virtual segment delete", "the old tool stays as it was");
}

#[test]
fn trimming_both_inner_stretches_joins_the_pieces_into_one_closed_outline() {
    let mut s = two_squares();
    let first = s.execute("vector.trimJoin", &json!({"x": 100, "y": 75})).unwrap();
    assert_eq!((first["deleted"].as_u64(), first["joined"].as_u64()), (Some(1), Some(0)), "A's inner stretch goes; nothing is open to meet yet");
    assert_eq!(open_count(&s), 2);
    let second = s.execute("vector.trimJoin", &json!({"x": 50, "y": 75})).unwrap();
    assert_eq!((second["deleted"].as_u64(), second["joined"].as_u64()), (Some(1), Some(2)), "B's inner stretch goes and both crossings join");
    assert_eq!(paths(&s).len(), 1, "the two layers are one now");
    assert_eq!(open_count(&s), 0, "a closed outline: no open ends");
}

#[test]
fn join_false_only_trims() {
    let mut s = two_squares();
    s.execute("vector.trimJoin", &json!({"x": 100, "y": 75})).unwrap();
    let r = s.execute("vector.trimJoin", &json!({"x": 50, "y": 75, "join": false})).unwrap();
    assert_eq!((r["deleted"].as_u64(), r["joined"].as_u64()), (Some(1), Some(0)));
    assert_eq!(paths(&s).len(), 2);
    assert_eq!(open_count(&s), 4, "two open ends on each layer, left as they were");
}

#[test]
fn join_ends_joins_two_far_ends_with_a_straight_segment_and_closes_the_path() {
    let mut s = two_squares();
    s.execute("vector.trimJoin", &json!({"x": 100, "y": 75, "join": false})).unwrap();
    assert_eq!(open_count(&s), 2);
    let r = s.execute("vector.joinEnds", &json!({"ax": 100, "ay": 50, "bx": 50, "by": 100})).unwrap();
    assert_eq!(r["joined"].as_u64(), Some(1));
    assert_eq!(open_count(&s), 0);
    assert!(s.execute("vector.joinEnds", &json!({"ax": 1000, "ay": 1000, "bx": 2000, "by": 2000})).is_err(), "nothing there to join");
}

#[test]
fn the_tool_trims_and_joins_and_shift_or_alt_trims_only() {
    let mut s = two_squares();
    s.execute("tool.trimJoin", &json!({})).unwrap();
    click(&mut s, 100.0, 75.0, false);
    assert_eq!(open_count(&s), 2);
    click(&mut s, 50.0, 75.0, false);
    assert_eq!((paths(&s).len(), open_count(&s)), (1, 0), "trimmed and joined");

    let mut s = two_squares();
    s.execute("tool.trimJoin", &json!({})).unwrap();
    click(&mut s, 100.0, 75.0, false);
    click(&mut s, 50.0, 75.0, true);
    assert_eq!((paths(&s).len(), open_count(&s)), (2, 4), "Alt held: trimmed, not joined");

    let mut s = two_squares();
    s.execute("tool.trimJoin", &json!({})).unwrap();
    click(&mut s, 100.0, 75.0, false);
    s.pointer(&at(PointerKind::Hover, 50.0, 75.0, false)).unwrap();
    s.pointer(&PointerEvent { shift: true, ..PointerEvent::at(PointerKind::Down, 50.0, 75.0, 1.0) }).unwrap();
    s.pointer(&PointerEvent { shift: true, ..PointerEvent::at(PointerKind::Up, 50.0, 75.0, 1.0) }).unwrap();
    assert_eq!((paths(&s).len(), open_count(&s)), (2, 4), "Shift held: trimmed, not joined");
}

#[test]
fn a_trim_and_join_is_one_undo_step() {
    let mut s = two_squares();
    s.execute("tool.trimJoin", &json!({})).unwrap();
    click(&mut s, 100.0, 75.0, false);
    click(&mut s, 50.0, 75.0, false);
    assert_eq!(paths(&s).len(), 1);
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(paths(&s).len(), 1, "the second trim and its join are undone together: A (trimmed) is left");
    assert_eq!(open_count(&s), 2);
}

#[test]
fn two_clicks_on_ends_join_them_and_a_click_away_or_escape_lets_go() {
    let mut s = two_squares();
    s.execute("vector.trimJoin", &json!({"x": 100, "y": 75, "join": false})).unwrap();
    s.execute("tool.trimJoin", &json!({})).unwrap();
    click(&mut s, 100.0, 50.0, false);
    assert!(s.tool.join_first.is_some(), "the end is picked");
    assert_eq!(s.tool.overlay.markers.len(), 1);
    click(&mut s, 50.0, 100.0, false);
    assert!(s.tool.join_first.is_none());
    assert_eq!(open_count(&s), 0, "joined");

    let mut s = two_squares();
    s.execute("vector.trimJoin", &json!({"x": 100, "y": 75, "join": false})).unwrap();
    s.execute("tool.trimJoin", &json!({})).unwrap();
    click(&mut s, 100.0, 50.0, false);
    s.escape().unwrap();
    assert!(s.tool.join_first.is_none() && s.tool.overlay.markers.is_empty());
    click(&mut s, 100.0, 50.0, false);
    click(&mut s, 400.0, 400.0, false);
    assert!(s.tool.join_first.is_none(), "a click away lets go");
    assert_eq!(open_count(&s), 2, "and joins nothing");
}

#[test]
fn a_stroke_from_an_end_over_another_joins_them() {
    let mut s = two_squares();
    s.execute("vector.trimJoin", &json!({"x": 100, "y": 75, "join": false})).unwrap();
    s.execute("tool.trimJoin", &json!({})).unwrap();
    s.pointer(&at(PointerKind::Down, 100.0, 50.0, false)).unwrap();
    s.pointer(&at(PointerKind::Move, 75.0, 75.0, false)).unwrap();
    s.pointer(&at(PointerKind::Move, 50.0, 100.0, false)).unwrap();
    s.pointer(&at(PointerKind::Up, 50.0, 100.0, false)).unwrap();
    assert_eq!(open_count(&s), 0);
}

#[test]
fn virtual_segment_delete_still_only_trims() {
    let mut s = two_squares();
    s.execute("tool.trimCrossings", &json!({})).unwrap();
    click(&mut s, 100.0, 75.0, false);
    click(&mut s, 50.0, 75.0, false);
    assert_eq!((paths(&s).len(), open_count(&s)), (2, 4), "no joining in the original tool");
}
