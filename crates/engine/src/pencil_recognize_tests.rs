//! Shift and Ctrl together with the Pencil turn a rough stroke into the clean shape it was meant
//! to be (a rectangle, ellipse, line or regular polygon); any other stroke stays as drawn.

use serde_json::json;

use crate::Session;
use crate::tools::{PointerEvent, PointerKind};
use figcraft_doc::NodeKind;

fn ev(kind: PointerKind, p: (f64, f64), clean: bool) -> PointerEvent {
    PointerEvent { shift: clean, ctrl: clean, ..PointerEvent::at(kind, p.0, p.1, 1.0) }
}

/// Draws the stroke through `pts` with the Pencil, the modifiers held when `clean`, and returns
/// the kinds of the layers it made.
fn draw(pts: &[(f64, f64)], clean: bool) -> Vec<&'static str> {
    let mut s = Session::new();
    s.execute("tool.set", &json!({"tool": "pencil"})).unwrap();
    let (first, rest) = pts.split_first().unwrap();
    s.pointer(&ev(PointerKind::Down, *first, clean)).unwrap();
    for p in &rest[..rest.len() - 1] {
        s.pointer(&ev(PointerKind::Move, *p, clean)).unwrap();
    }
    s.pointer(&ev(PointerKind::Up, *rest.last().unwrap(), clean)).unwrap();
    s.doc()
        .unwrap()
        .nodes()
        .filter_map(|n| match n.kind {
            NodeKind::Ellipse { .. } => Some("ellipse"),
            NodeKind::Rectangle => Some("rectangle"),
            NodeKind::Vector { .. } => Some("vector"),
            _ => None,
        })
        .collect()
}

/// A hand-drawn circle: a little off round and not quite closed.
fn wobbly_circle() -> Vec<(f64, f64)> {
    (0..=60)
        .map(|i| {
            let a = f64::from(i) / 60.0 * std::f64::consts::TAU * 0.98;
            let r = 80.0 + (a * 3.0).sin() * 3.0;
            (200.0 + r * a.cos(), 200.0 + r * a.sin())
        })
        .collect()
}

/// A hand-drawn rectangle, wider than tall, with slightly bowed sides.
fn wobbly_rectangle() -> Vec<(f64, f64)> {
    let corners = [(100.0, 100.0), (300.0, 100.0), (300.0, 200.0), (100.0, 200.0), (102.0, 104.0)];
    let mut out = Vec::new();
    for w in corners.windows(2) {
        for i in 0..20 {
            let t = f64::from(i) / 20.0;
            let bow = (t * std::f64::consts::PI).sin() * 2.0;
            out.push((w[0].0 + (w[1].0 - w[0].0) * t + bow, w[0].1 + (w[1].1 - w[0].1) * t + bow));
        }
    }
    out.push(corners[4]);
    out
}

#[test]
fn a_rough_circle_becomes_an_ellipse() {
    assert_eq!(draw(&wobbly_circle(), true), ["ellipse"]);
}

#[test]
fn a_rough_rectangle_becomes_a_rectangle() {
    assert_eq!(draw(&wobbly_rectangle(), true), ["rectangle"]);
}

#[test]
fn without_both_keys_the_stroke_is_kept_as_drawn() {
    assert_eq!(draw(&wobbly_circle(), false), ["vector"]);
}

#[test]
fn a_stroke_that_is_no_shape_is_kept_as_drawn() {
    // A long S: not a line, not closed.
    let s: Vec<(f64, f64)> = (0..=40).map(|i| (f64::from(i) * 5.0, (f64::from(i) / 40.0 * std::f64::consts::TAU).sin() * 60.0)).collect();
    assert_eq!(draw(&s, true), ["vector"]);
}
