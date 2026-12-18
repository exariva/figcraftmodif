//! Virtual Segment Delete and Extend through the session.

use serde_json::json;

use super::tests::{click, drag, ex, net};
use super::*;
use crate::tools::PointerKind;

/// Two lines crossing, each its own layer: a plus.
fn plus(s: &mut Session) -> (NodeId, NodeId) {
    let h = ex(s, "vector.create", json!({"points": [[0, 50], [100, 50]], "closed": false}));
    let v = ex(s, "vector.create", json!({"points": [[50, 0], [50, 100]], "closed": false}));
    (crate::params::id_of(&h["id"]).unwrap(), crate::params::id_of(&v["id"]).unwrap())
}

#[test]
fn a_click_trims_one_layer_between_the_crossing_and_its_end_and_leaves_the_other_whole() {
    let mut s = Session::new();
    let (h, v) = plus(&mut s);
    s.set_selection(vec![]); // nothing selected: the whole page is cut
    ex(&mut s, "tool.trimCrossings", json!({}));
    click(&mut s, 25.0, 50.0);
    // The horizontal line was cut at the vertical one and its left half removed.
    assert_eq!(net(&s, h).segments.len(), 1);
    let b = s.doc().unwrap().world_bounds(h).unwrap();
    assert!((b.x0 - 50.0).abs() < 0.1 && (b.x1 - 100.0).abs() < 0.1, "{b:?}");
    // The vertical line is untouched (no point added).
    assert_eq!(net(&s, v).segments.len(), 1);
    s.undo().unwrap();
    let b = s.doc().unwrap().world_bounds(h).unwrap();
    assert!(b.x0 < 1.0 && b.x1 > 99.0, "{b:?}");
}

#[test]
fn a_click_on_nothing_changes_nothing_and_a_rectangle_takes_every_stretch_it_touches() {
    let mut s = Session::new();
    let (h, v) = plus(&mut s);
    s.set_selection(vec![]);
    ex(&mut s, "tool.trimCrossings", json!({}));
    click(&mut s, 300.0, 300.0);
    assert_eq!(net(&s, h).segments.len(), 1);
    // A box over the right of the horizontal line.
    drag(&mut s, (60.0, 40.0), (110.0, 60.0));
    assert!(s.doc().unwrap().world_bounds(h).unwrap().x1 <= 51.0);
    // Then the lower half of the vertical line.
    drag(&mut s, (40.0, 70.0), (60.0, 110.0));
    assert!(s.doc().unwrap().world_bounds(v).unwrap().y1 <= 51.0);
}

#[test]
fn a_freehand_line_removes_what_it_crosses() {
    let mut s = Session::new();
    let (h, _) = plus(&mut s);
    ex(&mut s, "tool.trimCrossings", json!({}));
    let r = ex(&mut s, "vector.trimCrossings", json!({"points": [[75, 20], [75, 80]]}));
    assert_eq!(r["deleted"], 1);
    assert!(s.doc().unwrap().world_bounds(h).unwrap().x1 <= 51.0);
}

#[test]
fn a_shape_is_turned_into_a_path_when_trimmed_and_other_layers_are_left_alone() {
    let mut s = Session::new();
    let (_, v) = plus(&mut s);
    let r = ex(&mut s, "node.create", json!({"type": "rectangle", "x": 20, "y": 20, "width": 60, "height": 60}));
    let rect = crate::params::id_of(&r["id"]).unwrap();
    // The rectangle's top edge crosses the vertical line at (50, 20): trim the stretch right of it.
    let r = ex(&mut s, "vector.trimCrossings", json!({"x": 65, "y": 20}));
    assert_eq!(r["deleted"], 1);
    assert!(matches!(s.doc().unwrap().node(rect).unwrap().kind, figcraft_doc::NodeKind::Vector { .. }));
    assert_eq!(net(&s, v).segments.len(), 1);
}

#[test]
fn extend_runs_an_end_on_and_refuses_a_middle_point() {
    let mut s = Session::new();
    let r = ex(&mut s, "vector.create", json!({"points": [[0, 0], [100, 0]], "closed": false}));
    let id = crate::params::id_of(&r["id"]).unwrap();
    ex(&mut s, "vector.edit.begin", json!({"id": id}));
    let n = net(&s, id);
    let end = n.vertices.iter().position(|v| (v.x - 100.0).abs() < 1e-6).unwrap();
    let r = ex(&mut s, "vector.edit.extend", json!({"length": 40, "vertices": [end]}));
    assert_eq!(r["vertices"].as_array().unwrap().len(), 1);
    let n = net(&s, id);
    assert_eq!(n.segments.len(), 2);
    assert!(s.execute("vector.edit.extend", &json!({"length": 40, "vertices": [end]})).is_err(), "the old end is now in the middle");
}

#[test]
fn the_extend_tool_drags_an_end_on_previews_and_is_one_undo_step() {
    let mut s = Session::new();
    let r = ex(&mut s, "vector.create", json!({"points": [[0, 0], [100, 0]], "closed": false}));
    let id = crate::params::id_of(&r["id"]).unwrap();
    ex(&mut s, "vector.edit.begin", json!({"id": id}));
    ex(&mut s, "vector.edit.tool", json!({"tool": "extend"}));
    // Over the end, the way it would go on shows.
    s.pointer(&super::tests::ev(PointerKind::Hover, 100.0, 0.0)).unwrap();
    assert!(s.tool.overlay.outline.len() >= 2);
    drag(&mut s, (100.0, 0.0), (160.0, 4.0));
    let n = net(&s, id);
    assert_eq!(n.segments.len(), 2);
    let end = n.vertices.iter().map(|v| v.point().x).fold(f64::MIN, f64::max);
    assert!((end - 160.0).abs() < 0.5, "{end}");
    s.undo().unwrap();
    assert_eq!(net(&s, id).segments.len(), 1);
    // Away from an end nothing happens; back over the end keeps nothing.
    drag(&mut s, (50.0, 0.0), (80.0, 0.0));
    assert_eq!(net(&s, id).segments.len(), 1);
    drag(&mut s, (100.0, 0.0), (100.0, 0.0));
    assert_eq!(net(&s, id).segments.len(), 1);
    // E changes how it carries on.
    assert_eq!(s.tool.extend_mode, extend_path::ExtendMode::Straight);
    assert!(key(&mut s, "E", false, false, false).unwrap());
    assert_eq!(s.tool.extend_mode, extend_path::ExtendMode::Bezier);
}

#[test]
fn a_stretch_goes_whole_past_the_corners_it_runs_through() {
    let mut s = Session::new();
    ex(&mut s, "vector.create", json!({"points": [[50, 0], [50, 100]], "closed": false}));
    let r = ex(&mut s, "node.create", json!({"type": "rectangle", "x": 20, "y": 20, "width": 60, "height": 60}));
    let rect = crate::params::id_of(&r["id"]).unwrap();
    // The vertical line cuts the rectangle's top and bottom edges at x 50; the stretch right of it
    // is the top-right half, the right edge and the bottom-right half: two corners, one stretch.
    let r = ex(&mut s, "vector.trimCrossings", json!({"x": 80, "y": 50}));
    assert_eq!(r["deleted"], 1);
    let b = s.doc().unwrap().world_bounds(rect).unwrap();
    assert!((b.x0 - 20.0).abs() < 0.1 && (b.x1 - 50.0).abs() < 0.1, "only the left U is left: {b:?}");
}

#[test]
fn cuts_land_exactly_on_the_crossing_for_rotated_shapes_in_groups() {
    let mut s = Session::new();
    ex(&mut s, "vector.create", json!({"points": [[0, 0], [200, 120]], "closed": false}));
    let r = ex(&mut s, "node.create", json!({"type": "rectangle", "x": 60, "y": 20, "width": 80, "height": 50}));
    let rect = crate::params::id_of(&r["id"]).unwrap();
    ex(&mut s, "node.set", json!({"id": rect, "props": {"rotation": 25}}));
    ex(&mut s, "object.group", json!({"ids": [rect]}));
    // The line y = 0.6 x crosses the rotated rectangle at (60.06, 36.04) and (111.80, 67.08); a click on the
    // line between them takes just that stretch, and the line's ends are cut exactly there.
    let r = ex(&mut s, "vector.trimCrossings", json!({"x": 85.0, "y": 51.0}));
    assert_eq!(r["deleted"], 1);
    let doc = s.doc().unwrap();
    let mut ends = Vec::new();
    for id in doc.node(s.ds().unwrap().page).unwrap().children.clone() {
        if let Some(n) = net_opt(&s, id) {
            let w = doc.world_transform(id);
            for i in 0..n.segments.len() {
                let c = w * n.cubic(i).unwrap();
                if c.p0.x.hypot(c.p0.y) < 1e-6 || (c.p3.x - 200.0).abs() < 1e-6 {
                    ends.push((c.p0, c.p3));
                }
            }
        }
    }
    let near = |p: figcraft_geom::Point, x: f64, y: f64| (p.x - x).abs() < 0.05 && (p.y - y).abs() < 0.05;
    assert!(ends.iter().any(|(_, b)| near(*b, 60.06, 36.04)), "{ends:?}");
    assert!(ends.iter().any(|(a, _)| near(*a, 111.80, 67.08)), "{ends:?}");
}

#[test]
fn with_a_selection_only_the_selected_layers_are_cut() {
    let mut s = Session::new();
    let (h, v) = plus(&mut s);
    // Selecting the vertical line only: the horizontal line is no cutter and cannot be cut.
    s.set_selection(vec![v]);
    ex(&mut s, "tool.trimCrossings", json!({}));
    click(&mut s, 25.0, 50.0);
    assert_eq!(net(&s, h).segments.len(), 1);
    assert!(s.doc().unwrap().world_bounds(h).unwrap().x0 < 1.0);
    // Selecting both: the click trims as usual.
    s.set_selection(vec![h, v]);
    click(&mut s, 25.0, 50.0);
    assert!(s.doc().unwrap().world_bounds(h).unwrap().x0 >= 49.0);
}

fn net_opt(s: &Session, id: NodeId) -> Option<figcraft_doc::VectorNetwork> {
    match &s.doc().ok()?.node(id)?.kind {
        figcraft_doc::NodeKind::Vector { network } => Some((**network).clone()),
        _ => None,
    }
}

#[test]
fn a_busy_page_stays_quick() {
    let mut s = Session::new();
    // 150 overlapping rectangles and ellipses.
    for i in 0..150 {
        let (x, y) = (f64::from(i % 15) * 40.0, f64::from(i / 15) * 40.0);
        let kind = if i % 2 == 0 { "rectangle" } else { "ellipse" };
        ex(&mut s, "node.create", json!({"type": kind, "x": x, "y": y, "width": 90, "height": 70}));
    }
    ex(&mut s, "tool.trimCrossings", json!({}));
    let t = std::time::Instant::now();
    let (doc, page) = (s.doc().unwrap().clone(), s.ds().unwrap().page);
    for k in 0..30 {
        let at = figcraft_geom::Point::new(100.0 + f64::from(k) * 3.0, 100.0);
        let _ = super::trim_crossings::preview_cached(&doc, page, &super::trim_crossings::Pick::Click { at, tol: 4.0 }, 1u64);
    }
    assert!(t.elapsed().as_secs_f64() < 8.0, "30 hovers took {:?}", t.elapsed());
    let t = std::time::Instant::now();
    ex(&mut s, "vector.trimCrossings", json!({"x": 100, "y": 70}));
    assert!(t.elapsed().as_secs_f64() < 8.0, "a click took {:?}", t.elapsed());
}
