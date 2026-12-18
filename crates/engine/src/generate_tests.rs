//! Generated shapes (`shape.actionLines`, `shape.graphPaper`, `shape.speechBalloon`, `shape.common`):
//! each makes one selected vector layer in one undo step, and unusual settings are refused.

use figcraft_doc::{Node, NodeKind};
use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;

fn vectors(s: &Session) -> Vec<Node> {
    s.doc().unwrap().nodes().filter(|n| matches!(n.kind, NodeKind::Vector { .. })).cloned().collect()
}

fn run(cmd: &str, p: Value) -> (Session, Value) {
    let mut s = Session::new();
    let r = s.execute(cmd, &p).unwrap();
    (s, r)
}

#[test]
fn each_generator_makes_one_selected_vector_layer_with_a_name() {
    for (cmd, name) in [
        ("shape.actionLines", "Action lines"),
        ("shape.graphPaper", "Graph paper"),
        ("shape.speechBalloon", "Speech balloon"),
        ("shape.common", "Hexagon"),
    ] {
        let (s, r) = run(cmd, json!({}));
        let made = vectors(&s);
        assert_eq!(made.len(), 1, "{cmd}");
        assert_eq!(made[0].name, name, "{cmd}");
        assert_eq!(s.selection(), vec![id_of(&r["id"]).unwrap()], "{cmd}");
        assert!(made[0].width > 1.0 && made[0].height > 1.0, "{cmd}: {} x {}", made[0].width, made[0].height);
    }
}

#[test]
fn a_generated_layer_is_one_undo_step_and_selecting_can_be_turned_off() {
    let (mut s, _) = run("shape.graphPaper", json!({"select": false}));
    assert!(s.selection().is_empty());
    assert_eq!(vectors(&s).len(), 1);
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(vectors(&s).is_empty(), "one undo takes the whole layer away");
}

#[test]
fn the_box_is_where_x_y_and_the_size_say() {
    let (s, _) = run("shape.common", json!({"shape": "process", "x": 30, "y": 40, "width": 200, "height": 80}));
    let n = &vectors(&s)[0];
    let b = s.doc().unwrap().world_bounds(n.id).unwrap();
    assert_eq!((b.x0, b.y0, b.x1, b.y1), (30.0, 40.0, 230.0, 120.0));
}

#[test]
fn the_same_seed_draws_the_same_action_lines_and_another_seed_others() {
    let svg = |seed: u32| {
        let (s, _) = run("shape.actionLines", json!({"seed": seed, "x": 0, "y": 0}));
        match &vectors(&s)[0].kind {
            NodeKind::Vector { network } => format!("{:?}", network),
            _ => String::new(),
        }
    };
    assert_eq!(svg(5), svg(5));
    assert_ne!(svg(5), svg(6));
}

#[test]
fn thin_action_lines_are_stroked_and_thick_ones_filled() {
    let (thin, _) = run("shape.actionLines", json!({"thickness": 0}));
    let n = &vectors(&thin)[0];
    assert!(n.fills.is_empty() && !n.strokes.is_empty());
    let (thick, _) = run("shape.actionLines", json!({"thickness": 6}));
    let n = &vectors(&thick)[0];
    assert!(!n.fills.is_empty() && n.strokes.is_empty());
}

#[test]
fn a_balloon_with_a_tip_below_it_is_taller_than_its_box_and_a_thought_has_bubbles() {
    let (s, _) = run("shape.speechBalloon", json!({"x": 0, "y": 0, "width": 200, "height": 100, "tipX": 40, "tipY": 220}));
    let b = s.doc().unwrap().world_bounds(vectors(&s)[0].id).unwrap();
    assert!((b.y1 - 220.0).abs() < 2.0, "the tail reaches the tip: {b:?}");
    let (s, _) = run("shape.speechBalloon", json!({"style": "thought", "x": 0, "y": 0, "width": 200, "height": 100, "tipX": 100, "tipY": 260}));
    let b = s.doc().unwrap().world_bounds(vectors(&s)[0].id).unwrap();
    assert!(b.y1 > 200.0, "the bubbles trail toward the tip: {b:?}");
}

#[test]
fn every_common_shape_can_be_made_and_the_list_names_them() {
    let mut s = Session::new();
    let list = s.execute("shape.commonList", &json!({})).unwrap();
    let names: Vec<String> = list["shapes"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect();
    assert!(names.len() >= 30, "{}", names.len());
    for name in &names {
        let r = s.execute("shape.common", &json!({"shape": name, "select": false}));
        assert!(r.is_ok(), "{name}: {r:?}");
    }
    assert_eq!(vectors(&s).len(), names.len());
    let arrows = s.execute("shape.commonList", &json!({"set": "arrows"})).unwrap();
    assert!(arrows["shapes"].as_array().unwrap().iter().all(|v| v["set"] == "arrows"));
}

#[test]
fn unknown_names_and_values_are_refused_and_nothing_is_made() {
    let mut s = Session::new();
    for (cmd, p) in [
        ("shape.common", json!({"shape": "noSuchShape"})),
        ("shape.actionLines", json!({"kind": "spiral"})),
        ("shape.speechBalloon", json!({"style": "whisper"})),
        ("shape.commonList", json!({"set": "nope"})),
        ("shape.graphPaper", json!({"bogus": 1})),
    ] {
        assert!(s.execute(cmd, &p).is_err(), "{cmd} {p}");
    }
    assert!(vectors(&s).is_empty());
}
