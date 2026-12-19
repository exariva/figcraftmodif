//! Block shadow (`vector.blockShadow`): a live, solid shadow grouped with its shape.

use figcraft_doc::NodeId;
use serde_json::{Value, json};

use crate::Session;
use crate::cmd::block_shadow::DATA_KEY;
use crate::params::id_of;

fn id(v: &Value) -> NodeId {
    id_of(v).expect("an id")
}

fn square(s: &mut Session) -> NodeId {
    id(&s.execute("shape.rectangle", &json!({"x": 100, "y": 100, "width": 20, "height": 20})).unwrap()["id"])
}

fn cast(s: &mut Session, r: NodeId, p: Value) -> NodeId {
    let mut p = p;
    p["ids"] = json!([r]);
    id(&s.execute("vector.blockShadow", &p).unwrap()["ids"][0])
}

#[test]
fn the_shadow_covers_the_shape_its_copy_and_the_way_between() {
    let mut s = Session::new();
    let r = square(&mut s);
    let g = cast(&mut s, r, json!({"depth": 10, "angle": 0}));
    let doc = s.doc().unwrap();
    let kids = doc.node(g).unwrap().children.clone();
    assert_eq!(kids.len(), 2, "the shadow and the shape");
    assert_eq!(kids[1], r, "the shape is in front");
    let b = doc.world_bounds(kids[0]).unwrap();
    // Straight right by 10: 100..130 across, the height of the square.
    assert!((b.x0 - 100.0).abs() < 0.1 && (b.x1 - 130.0).abs() < 0.1, "{b:?}");
    assert!((b.y0 - 100.0).abs() < 0.1 && (b.y1 - 120.0).abs() < 0.1, "{b:?}");
}

#[test]
fn a_diagonal_shadow_grows_toward_the_direction_and_a_gap_leaves_a_clear_band() {
    let mut s = Session::new();
    let r = square(&mut s);
    // Down and to the right.
    let g = cast(&mut s, r, json!({"depth": 10, "angle": -45}));
    let kid = s.doc().unwrap().node(g).unwrap().children[0];
    let b = s.doc().unwrap().world_bounds(kid).unwrap();
    assert!(b.x1 > 126.0 && b.y1 > 126.0 && b.x0 < 100.1 && b.y0 < 100.1, "{b:?}");
    // The same with a gap: the band next to the shape is clear, so the shadow starts later.
    s.execute("vector.blockShadowUpdate", &json!({"id": g, "angle": 0, "gap": 4})).unwrap();
    let kid = s.doc().unwrap().node(g).unwrap().children[0];
    let b = s.doc().unwrap().world_bounds(kid).unwrap();
    assert!(b.x0 > 120.0 && (b.x1 - 130.0).abs() < 0.2, "{b:?}");
}

#[test]
fn the_shadow_follows_the_shape_until_it_is_broken_apart() {
    let mut s = Session::new();
    let r = square(&mut s);
    let g = cast(&mut s, r, json!({"depth": 10, "angle": 0}));
    s.execute("node.set", &json!({"ids": [r], "width": 40})).unwrap();
    let doc = s.doc().unwrap();
    let kid = doc.node(g).unwrap().children[0];
    let b = doc.world_bounds(kid).unwrap();
    assert!(b.width() > 49.0, "the shadow grew with the shape: {b:?}");
    // Break apart: no longer live, the layers stay.
    s.execute("vector.blockShadowBreak", &json!({"ids": [g]})).unwrap();
    assert!(!s.doc().unwrap().node(g).unwrap().plugin_data.contains_key(DATA_KEY));
    assert_eq!(s.doc().unwrap().node(g).unwrap().children.len(), 2);
    s.execute("node.set", &json!({"ids": [r], "width": 60})).unwrap();
    let doc = s.doc().unwrap();
    let kid = doc.node(g).unwrap().children[0];
    assert!(doc.world_bounds(kid).unwrap().width() < 55.0, "broken apart, it no longer follows");
}

#[test]
fn casting_again_changes_the_shadow_and_clear_takes_it_away() {
    let mut s = Session::new();
    let r = square(&mut s);
    let g = cast(&mut s, r, json!({"depth": 10, "angle": 0}));
    let again = cast(&mut s, r, json!({"depth": 30}));
    assert_eq!(again, g, "the same group, not a second one");
    let kid = s.doc().unwrap().node(g).unwrap().children[0];
    assert!((s.doc().unwrap().world_bounds(kid).unwrap().x1 - 150.0).abs() < 0.2);
    s.execute("vector.blockShadowClear", &json!({"ids": [r]})).unwrap();
    let doc = s.doc().unwrap();
    assert!(doc.node(g).is_none() || doc.node(g).unwrap().children.is_empty());
    assert!(doc.node(r).is_some());
}

#[test]
fn the_handle_sits_at_the_end_of_the_shadow_and_dragging_it_sets_depth_and_direction() {
    let mut s = Session::new();
    let r = square(&mut s);
    let g = cast(&mut s, r, json!({"depth": 10, "angle": 0}));
    let h = crate::cmd::block_shadow::handle(s.doc().unwrap(), g).unwrap();
    assert!((h.anchor.x - 110.0).abs() < 1e-6 && (h.at.x - 120.0).abs() < 1e-6 && (h.at.y - 110.0).abs() < 1e-6, "{:?} {:?}", h.anchor, h.at);
    crate::cmd::block_shadow::drag_handle(s.doc_mut().unwrap(), g, figcraft_geom::Point::new(110.0, 90.0)).unwrap();
    let h = crate::cmd::block_shadow::handle(s.doc().unwrap(), g).unwrap();
    assert!((h.at.x - 110.0).abs() < 0.1 && (h.at.y - 90.0).abs() < 0.1, "straight up by 20: {:?}", h.at);
}

#[test]
fn a_group_casts_one_shadow_of_all_its_layers_and_follows_them() {
    let mut s = Session::new();
    // Two overlapping squares grouped: one shadow with no gap between them.
    let a = id(&s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 20, "height": 20})).unwrap()["id"]);
    let b = id(&s.execute("shape.rectangle", &json!({"x": 10, "y": 10, "width": 20, "height": 20})).unwrap()["id"]);
    let g = id(&s.execute("object.group", &json!({"ids": [a, b]})).unwrap()["id"]);
    let w = cast(&mut s, g, json!({"depth": 10, "angle": 0}));
    let kids = s.doc().unwrap().node(w).unwrap().children.clone();
    assert_eq!(kids.len(), 2, "the shadow and the group");
    let bb = s.doc().unwrap().world_bounds(kids[0]).unwrap();
    assert!((bb.x0 - 0.0).abs() < 0.1 && (bb.x1 - 40.0).abs() < 0.1 && (bb.y1 - 30.0).abs() < 0.1, "{bb:?}");
    // A layer inside the group changes: the shadow follows it.
    s.execute("node.set", &json!({"ids": [b], "width": 40})).unwrap();
    let bb = s.doc().unwrap().world_bounds(s.doc().unwrap().node(w).unwrap().children[0]).unwrap();
    assert!((bb.x1 - 60.0).abs() < 0.2, "{bb:?}");
}

#[test]
fn a_big_outline_is_cast_quickly() {
    let mut s = Session::new();
    // A 1500-sided polygon.
    let pts: Vec<Value> = (0..1500)
        .map(|i| {
            let t = f64::from(i) / 1500.0 * std::f64::consts::TAU;
            json!([200.0 + 100.0 * t.cos(), 200.0 + 100.0 * t.sin()])
        })
        .collect();
    let r = id(&s.execute("vector.create", &json!({"points": pts, "closed": true})).unwrap()["id"]);
    let start = std::time::Instant::now();
    let g = cast(&mut s, r, json!({"depth": 40, "angle": 30}));
    let took = start.elapsed();
    assert!(took.as_secs_f64() < 4.0, "took {took:?}");
    let kid = s.doc().unwrap().node(g).unwrap().children[0];
    let b = s.doc().unwrap().world_bounds(kid).unwrap();
    assert!(b.x1 > 330.0 && b.y0 < 101.0, "{b:?}");
}

#[test]
fn a_rings_hole_stays_open_where_neither_the_ring_nor_its_sweep_reaches() {
    use figcraft_geom::{BezPath, Point, Shape, Vec2};
    let mut ring = BezPath::new();
    // An outer square 0..100 and a hole 20..80 (the other way round).
    ring.move_to((0.0, 0.0));
    for p in [(100.0, 0.0), (100.0, 100.0), (0.0, 100.0)] {
        ring.line_to(p);
    }
    ring.close_path();
    ring.move_to((20.0, 20.0));
    for p in [(20.0, 80.0), (80.0, 80.0), (80.0, 20.0)] {
        ring.line_to(p);
    }
    ring.close_path();
    let out = crate::cmd::block_shadow::shadow_path(&ring, false, Vec2::new(30.0, 0.0), 0.0).unwrap();
    // The hole and its moved copy overlap at x 50..80: the ring and the strips leave that open.
    assert_eq!(out.winding(Point::new(65.0, 50.0)), 0, "open");
    // The strip of the hole's left edge covers x 20..50.
    assert_ne!(out.winding(Point::new(35.0, 50.0)), 0, "covered");
}

#[test]
fn the_tool_drag_casts_a_shadow_and_a_click_does_not() {
    use crate::{PointerEvent, PointerKind};
    let mut s = Session::new();
    let r = square(&mut s);
    s.execute("tool.blockShadow", &json!({})).unwrap();
    let at = |s: &mut Session, k, x: f64, y: f64| s.pointer(&PointerEvent::at(k, x, y, 1.0)).unwrap();
    // A click: nothing cast.
    at(&mut s, PointerKind::Down, 110.0, 110.0);
    at(&mut s, PointerKind::Up, 110.0, 110.0);
    let doc = s.doc().unwrap();
    assert!(doc.node(r).unwrap().parent.is_some_and(|p| doc.node(p).is_some_and(|n| !n.plugin_data.contains_key(DATA_KEY))));
    // A drag to the right by 30.
    at(&mut s, PointerKind::Down, 110.0, 110.0);
    at(&mut s, PointerKind::Move, 125.0, 110.0);
    at(&mut s, PointerKind::Move, 140.0, 110.0);
    at(&mut s, PointerKind::Up, 140.0, 110.0);
    let doc = s.doc().unwrap();
    let g = doc.node(r).unwrap().parent.unwrap();
    assert!(doc.node(g).unwrap().plugin_data.contains_key(DATA_KEY));
    let h = crate::cmd::block_shadow::handle(doc, g).unwrap();
    assert!(((h.at - h.anchor).hypot() - 30.0).abs() < 0.1, "{:?}", (h.at, h.anchor));
}

#[test]
fn the_panel_reads_the_saved_settings_and_reset_takes_the_shadow_away() {
    let mut s = Session::new();
    let r = square(&mut s);
    let g = cast(&mut s, r, json!({"depth": 12, "angle": 30, "gap": 2}));
    let (depth, angle, color, gap) = crate::cmd::block_shadow::settings_of(s.doc().unwrap(), g).expect("settings");
    assert!((depth - 12.0).abs() < 1e-9 && (angle - 30.0).abs() < 1e-9 && (gap - 2.0).abs() < 1e-9);
    assert!(!color.is_empty());
    s.execute("vector.blockShadowUpdate", &json!({"id": g, "depth": 5})).unwrap();
    assert!((crate::cmd::block_shadow::settings_of(s.doc().unwrap(), g).unwrap().0 - 5.0).abs() < 1e-9);
    s.execute("vector.blockShadowClear", &json!({"ids": [g]})).unwrap();
    assert!(crate::cmd::block_shadow::settings_of(s.doc().unwrap(), g).is_none(), "the group is gone");
}

#[test]
fn shift_puts_the_shadow_direction_on_a_15_degree_step() {
    use crate::{PointerEvent, PointerKind};
    let mut s = Session::new();
    let r = square(&mut s);
    s.execute("tool.blockShadow", &json!({})).unwrap();
    let mut at = |s: &mut Session, k, x: f64, y: f64, shift: bool| {
        let mut ev = PointerEvent::at(k, x, y, 1.0);
        ev.shift = shift;
        s.pointer(&ev).unwrap()
    };
    // Up and right, a little off 15 degrees: Shift lands it on a 15 degree step, depth kept.
    at(&mut s, PointerKind::Down, 110.0, 110.0, false);
    at(&mut s, PointerKind::Move, 130.0, 100.0, true);
    at(&mut s, PointerKind::Move, 150.0, 95.0, true);
    at(&mut s, PointerKind::Up, 150.0, 95.0, true);
    let doc = s.doc().unwrap();
    let g = doc.node(r).unwrap().parent.unwrap();
    let (depth, angle, _, _) = crate::cmd::block_shadow::settings_of(doc, g).expect("a shadow");
    let step = (angle / 15.0).round() * 15.0;
    assert!((angle - step).abs() < 0.01, "angle {angle} is not a multiple of 15");
    assert!((depth - (40.0f64.hypot(15.0))).abs() < 0.5, "depth {depth}");
}
