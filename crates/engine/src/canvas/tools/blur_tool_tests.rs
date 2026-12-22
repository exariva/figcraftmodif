//! The Blur tool turns a drag into settings: by type, in the object's own unit box.

use figcraft_doc::blur_fx::{BlurFx, BlurKind, MAX_DISTANCE, MAX_PINS, Pin, RampMode};
use figcraft_geom::Point;
use serde_json::json;

use super::drag_settings;
use crate::Session;
use crate::cmd::blur_fx::merged;
use crate::params::id_of;

const SIZE: (f64, f64) = (200.0, 100.0);

#[test]
fn a_gaussian_drag_becomes_a_ramp_between_the_two_points_in_unit_coordinates() {
    let cur = BlurFx::default();
    let s = drag_settings(&cur, Point::new(0.0, 0.0), Point::new(100.0, 50.0), SIZE);
    assert_eq!(s["start"], json!([0.0, 0.0]));
    assert_eq!(s["end"], json!([0.5, 0.5]));
    assert_eq!(s["ramp"], json!(RampMode::Linear));
    // A tilt-shift ramp keeps its mode.
    let tilt = BlurFx { ramp: RampMode::Tilt, ..cur };
    assert_eq!(drag_settings(&tilt, Point::new(0.0, 0.0), Point::new(10.0, 0.0), SIZE)["ramp"], json!(RampMode::Tilt));
}

#[test]
fn spin_and_zoom_take_the_centre_and_a_clamped_amount() {
    let cur = BlurFx { kind: BlurKind::Spin, ..BlurFx::default() };
    let s = drag_settings(&cur, Point::new(100.0, 50.0), Point::new(100.0, 50.0), SIZE);
    assert_eq!(s["center"], json!([0.5, 0.5]));
    assert_eq!(s["amount"], json!(1.0), "no drag is the smallest amount");
    let far = drag_settings(&cur, Point::new(0.0, 0.0), Point::new(1e6, 0.0), SIZE);
    assert_eq!(far["amount"], json!(100.0));
}

#[test]
fn a_motion_drag_sets_the_angle_counter_clockwise_and_the_capped_distance() {
    let cur = BlurFx { kind: BlurKind::Motion, ..BlurFx::default() };
    // Up on screen is a decrease in y: 90 degrees.
    let up = drag_settings(&cur, Point::new(50.0, 50.0), Point::new(50.0, 20.0), SIZE);
    assert!((up["angle"].as_f64().unwrap() - 90.0).abs() < 1e-9, "{up}");
    assert_eq!(up["distance"], json!(30.0));
    let far = drag_settings(&cur, Point::new(0.0, 0.0), Point::new(1e6, 0.0), SIZE);
    assert_eq!(far["distance"], json!(MAX_DISTANCE));
}

/// `cur` with the settings a drag from `a` to `b` gives it laid over it, as `blurFx.set` does.
fn dragged(cur: &BlurFx, a: Point, b: Point) -> BlurFx {
    merged(cur, &drag_settings(cur, a, b, SIZE)).expect("a valid blur")
}

fn freeform() -> BlurFx {
    BlurFx { ramp: RampMode::Freeform, ..BlurFx::default() }
}

#[test]
fn a_freeform_drag_places_one_pin_and_the_drag_length_is_its_radius() {
    let a = Point::new(100.0, 50.0);
    let first = dragged(&freeform(), a, Point::new(110.0, 50.0));
    assert_eq!(first.pins, vec![Pin { x: 0.5, y: 0.5, radius: 10.0 }]);
    // The pointer keeps moving: the same pin changes, none is added.
    let later = dragged(&first, a, Point::new(100.0, 75.0));
    assert_eq!(later.pins, vec![Pin { x: 0.5, y: 0.5, radius: 25.0 }]);
    // A press near the pin takes it rather than adding another.
    let near = dragged(&later, Point::new(102.0, 51.0), Point::new(102.0, 61.0));
    assert_eq!(near.pins.len(), 1);
    assert_eq!(near.pins.first().map(|p| p.radius), Some(10.0));
    // Elsewhere adds a second.
    assert_eq!(dragged(&later, Point::new(20.0, 20.0), Point::new(20.0, 30.0)).pins.len(), 2);
}

#[test]
fn a_freeform_click_adds_a_pin_with_the_blur_radius_and_leaves_a_pin_it_lands_on() {
    let cur = BlurFx { radius: 14.0, ..freeform() };
    let a = Point::new(40.0, 40.0);
    let one = dragged(&cur, a, a);
    assert_eq!(one.pins, vec![Pin { x: 0.2, y: 0.4, radius: 14.0 }]);
    assert_eq!(drag_settings(&one, a, a, SIZE), json!({}), "a click on a pin changes nothing");
}

#[test]
fn a_full_pin_list_takes_no_more() {
    let pins = (0..MAX_PINS).map(|i| Pin { x: i as f64 / MAX_PINS as f64, y: 0.1, radius: 4.0 }).collect();
    let cur = BlurFx { pins, ..freeform() };
    assert_eq!(drag_settings(&cur, Point::new(100.0, 90.0), Point::new(120.0, 90.0), SIZE), json!({}));
}

#[test]
fn types_with_no_point_to_place_ignore_the_drag() {
    for kind in [BlurKind::Smart, BlurKind::Soften, BlurKind::Jagged, BlurKind::LowPass, BlurKind::Lens] {
        let cur = BlurFx { kind, ..BlurFx::default() };
        assert_eq!(drag_settings(&cur, Point::new(0.0, 0.0), Point::new(9.0, 9.0), SIZE), json!({}), "{kind:?}");
    }
}

#[test]
fn escape_takes_a_drag_back_and_a_release_keeps_it() {
    use super::super::{PointerKind, ToolId};
    let at = |k, x: f64, y: f64| super::PointerEvent::at(k, x, y, 1.0);
    let mut s = Session::new();
    let r = id_of(&s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 200, "height": 100})).unwrap()["id"]).unwrap();
    s.set_tool(ToolId::Blur);
    s.pointer(&at(PointerKind::Down, 100.0, 20.0)).unwrap();
    s.pointer(&at(PointerKind::Move, 100.0, 60.0)).unwrap();
    assert!(s.doc().unwrap().node(r).unwrap().blur_fx().is_some(), "the blur shows while dragging");
    s.escape().unwrap();
    assert!(!s.tool.busy());
    assert!(s.doc().unwrap().node(r).unwrap().blur_fx().is_none(), "Escape took it back");
    // The same drag released stays, as one undo step.
    s.pointer(&at(PointerKind::Down, 100.0, 20.0)).unwrap();
    s.pointer(&at(PointerKind::Move, 100.0, 60.0)).unwrap();
    s.pointer(&at(PointerKind::Up, 100.0, 60.0)).unwrap();
    assert!(s.doc().unwrap().node(r).unwrap().blur_fx().is_some());
}

#[test]
fn a_drag_result_is_a_valid_blur_set_command() {
    let mut s = Session::new();
    let r = id_of(&s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 200, "height": 100})).unwrap()["id"]).unwrap();
    let mut params = drag_settings(&BlurFx::default(), Point::new(0.0, 0.0), Point::new(100.0, 100.0), SIZE);
    params["ids"] = json!([r]);
    s.execute("blurFx.set", &params).unwrap();
    let b = s.doc().unwrap().node(r).unwrap().blur_fx().unwrap();
    assert_eq!((b.ramp, b.start, b.end), (RampMode::Linear, (0.0, 0.0), (0.5, 1.0)));
}
