//! Blur FX settings: defaults read from a file that lacks them, hostile values are made safe, the
//! reach covers the radius, easing keeps its ends.

use super::*;

#[test]
fn a_file_with_few_fields_opens_with_defaults() {
    let b: BlurFx = serde_json::from_str(r#"{"kind":"motion","distance":30}"#).unwrap();
    assert_eq!((b.kind, b.distance, b.visible), (BlurKind::Motion, 30.0, true));
    assert_eq!(b.radius, BlurFx::default().radius);
    let none: BlurFx = serde_json::from_str("{}").unwrap();
    assert_eq!(none, BlurFx::default());
}

#[test]
fn settings_round_trip_in_camel_case() {
    let b = BlurFx {
        kind: BlurKind::Gaussian,
        ramp: RampMode::Tilt,
        ease: RampEase::EaseInOut,
        start_radius: 2.0,
        start: (0.1, 0.2),
        end: (0.9, 0.8),
        focus: 0.3,
        ..BlurFx::default()
    };
    let text = serde_json::to_string(&b).unwrap();
    assert!(text.contains("startRadius") && text.contains("easeInOut"), "{text}");
    assert_eq!(serde_json::from_str::<BlurFx>(&text).unwrap(), b);
}

#[test]
fn hostile_values_are_made_safe() {
    let b = BlurFx {
        radius: f64::INFINITY,
        amount: f64::NAN,
        distance: 1e300,
        angle: f64::NEG_INFINITY,
        center: (f64::NAN, 1e9),
        focus: 5.0,
        width: -3.0,
        height: 99.0,
        ..BlurFx::default()
    }
    .sanitized();
    assert_eq!((b.radius, b.amount, b.distance, b.angle), (0.0, BlurFx::default().amount, MAX_DISTANCE, 0.0));
    assert_eq!((b.center, b.focus, b.width, b.height), ((0.5, 1000.0), 0.95, 1.0, MAX_WINDOW));
    let huge = BlurFx { radius: 1e300, ..BlurFx::default() };
    assert_eq!(huge.sanitized().radius, MAX_RADIUS);
}

#[test]
fn reach_covers_the_largest_radius_and_a_noop_is_noticed() {
    let ramp = BlurFx { radius: 2.0, start_radius: 30.0, ramp: RampMode::Linear, ..BlurFx::default() };
    assert_eq!(ramp.max_radius(), 30.0);
    // A uniform blur ignores the start radius.
    let uniform = BlurFx { ramp: RampMode::Uniform, ..ramp.clone() };
    assert_eq!(uniform.max_radius(), 2.0);
    assert!(ramp.reach() > uniform.reach());
    assert!(ramp.reach() >= 30.0, "three sigma of radius 30 is 45, never less than the radius");
    assert!(BlurFx { radius: 0.0, ..BlurFx::default() }.is_noop());
    assert!(BlurFx { visible: false, ..BlurFx::default() }.is_noop());
    assert!(!BlurFx::default().is_noop());
    assert!(BlurFx { kind: BlurKind::Motion, distance: 0.0, ..BlurFx::default() }.is_noop());
}

#[test]
fn plugin_data_text_round_trips_and_bad_text_is_refused() {
    let b = BlurFx { kind: BlurKind::Zoom, amount: 70.0, center: (0.2, 0.8), ..BlurFx::default() };
    assert_eq!(BlurFx::from_json(&b.to_json()), Some(b));
    assert_eq!(BlurFx::from_json("not json"), None);
    // Values out of range come back made safe.
    let safe = BlurFx::from_json(r#"{"radius":1e99}"#).unwrap();
    assert_eq!(safe.radius, MAX_RADIUS);
}

#[test]
fn scaling_scales_sizes_not_points_or_percent() {
    let b = BlurFx { radius: 4.0, start_radius: 2.0, distance: 10.0, amount: 40.0, ..BlurFx::default() };
    let s = b.scaled(2.0);
    assert_eq!((s.radius, s.start_radius, s.distance), (8.0, 4.0, 20.0));
    assert_eq!((s.amount, s.center, s.start, s.end), (40.0, b.center, b.start, b.end));
}

#[test]
fn easing_keeps_its_ends_and_never_leaves_the_range() {
    for e in RampEase::ALL {
        assert_eq!((e.apply(0.0), e.apply(1.0)), (0.0, 1.0), "{e:?}");
        assert_eq!((e.apply(-5.0), e.apply(5.0), e.apply(f64::NAN)), (0.0, 1.0, 0.0), "{e:?}");
        let mid = e.apply(0.5);
        assert!((0.0..=1.0).contains(&mid));
    }
    assert!(RampEase::EaseIn.apply(0.5) < 0.5 && RampEase::EaseOut.apply(0.5) > 0.5);
}

#[test]
fn pins_are_kept_in_order_made_safe_and_limited() {
    let pins: Vec<Pin> = (0..40).map(|i| Pin { x: f64::from(i) / 40.0, y: 0.5, radius: 4.0 }).collect();
    let b = BlurFx { ramp: RampMode::Freeform, pins, ..BlurFx::default() }.sanitized();
    assert_eq!(b.pins.len(), MAX_PINS);
    assert_eq!(b.pins.get(1).map(|p| p.x), Some(1.0 / 40.0), "the first ones are kept, in order");
    let hostile = BlurFx { pins: vec![Pin { x: f64::NAN, y: 1e9, radius: f64::INFINITY }], ..BlurFx::default() }.sanitized();
    assert_eq!(hostile.pins, vec![Pin { x: 0.5, y: 1000.0, radius: 0.0 }]);
}

#[test]
fn a_freeform_ramp_reaches_as_far_as_its_largest_pin() {
    let free = BlurFx {
        ramp: RampMode::Freeform,
        radius: 3.0,
        pins: vec![Pin { x: 0.0, y: 0.0, radius: 2.0 }, Pin { x: 1.0, y: 1.0, radius: 30.0 }],
        ..BlurFx::default()
    };
    assert_eq!(free.max_radius(), 30.0);
    assert!(free.reach() >= 30.0);
    // With no pins it blurs by the plain radius.
    assert_eq!(BlurFx { pins: Vec::new(), ..free.clone() }.max_radius(), 3.0);
    // Pins that all have no radius blur nothing.
    assert!(BlurFx { pins: vec![Pin { radius: 0.0, ..Pin::default() }], ..free }.is_noop());
}

#[test]
fn pins_round_trip_and_scale_with_the_object() {
    let b = BlurFx { ramp: RampMode::Freeform, pins: vec![Pin { x: 0.25, y: 0.75, radius: 6.0 }], ..BlurFx::default() };
    let text = serde_json::to_string(&b).unwrap();
    assert!(text.contains("\"pins\"") && text.contains("freeform"), "{text}");
    assert_eq!(serde_json::from_str::<BlurFx>(&text).unwrap(), b);
    // A file with a pin that lacks fields opens with the pin's defaults.
    let loose: BlurFx = serde_json::from_str(r#"{"pins":[{"x":0.1}]}"#).unwrap();
    assert_eq!(loose.pins, vec![Pin { x: 0.1, ..Pin::default() }]);
    let s = b.scaled(2.0);
    assert_eq!(s.pins, vec![Pin { x: 0.25, y: 0.75, radius: 12.0 }]);
}

#[test]
fn ramp_modes_say_which_controls_they_use() {
    for m in RampMode::ALL {
        assert!(!m.label().is_empty());
        assert!(!(m.has_line() && m.uses_pins()), "{m:?} is a line or pins, not both");
        assert!(!m.has_focus() || m.has_line(), "{m:?} has a sharp share but no line");
    }
    assert!(RampMode::Linear.has_line() && !RampMode::Linear.has_focus());
    for m in [RampMode::Radial, RampMode::Tilt, RampMode::Angular, RampMode::Diamond] {
        assert!(m.has_line() && m.has_focus(), "{m:?}");
    }
    assert!(RampMode::Freeform.uses_pins() && !RampMode::Uniform.has_line() && !RampMode::Uniform.uses_pins());
}

#[test]
fn a_lens_has_a_radius_and_a_boost_and_reaches_its_radius() {
    let lens = BlurFx { kind: BlurKind::Lens, radius: 12.0, boost: 500.0, ..BlurFx::default() };
    assert!(lens.kind.uses_radius() && lens.kind.uses_boost() && !lens.kind.uses_amount() && !lens.kind.uses_ramp());
    assert_eq!(lens.sanitized().boost, 100.0);
    assert!(lens.reach() >= 12.0 && lens.reach() < 12.0 * 1.5);
    assert!(BlurFx { radius: 0.0, ..lens }.is_noop());
}

#[test]
fn spin_zoom_and_jagged_grow_the_layer_so_their_spread_is_not_cut_off() {
    let base = BlurFx::default();
    let zoom = BlurFx { kind: BlurKind::Zoom, amount: 100.0, ..base.clone() };
    // The far corner of a 100 by 100 box is ~70.7 from the centre; 30 % in spreads it a further 30/70 of that.
    assert!(zoom.reach_in(100.0, 100.0) > 25.0, "{}", zoom.reach_in(100.0, 100.0));
    assert!(zoom.reach_in(100.0, 100.0) > zoom.reach_in(10.0, 10.0));
    let spin = BlurFx { kind: BlurKind::Spin, amount: 100.0, ..base.clone() };
    assert!(spin.reach_in(100.0, 100.0) > 2.0 + 5.0, "corners sweep outside the box");
    assert!(spin.reach_in(100.0, 100.0) > spin.reach_in(20.0, 20.0));
    let jagged = BlurFx { kind: BlurKind::Jagged, width: 6.0, height: 3.0, ..base.clone() };
    assert!(jagged.reach_in(50.0, 50.0) >= 6.0);
    assert!(BlurFx { kind: BlurKind::Smart, ..base.clone() }.reach_in(50.0, 50.0) > 0.0);
    assert!(BlurFx { kind: BlurKind::Directional, ..base }.reach_in(50.0, 50.0) > 0.0);
}

#[test]
fn the_mode_defaults_to_layer_and_survives_a_round_trip() {
    assert_eq!(BlurFx::default().mode, BlurMode::Layer);
    let none: BlurFx = serde_json::from_str(r#"{"radius":5}"#).unwrap();
    assert_eq!(none.mode, BlurMode::Layer, "a file from before the mode opens as a layer blur");
    let back = BlurFx { mode: BlurMode::Background, ..BlurFx::default() };
    let text = back.to_json();
    assert!(text.contains("\"background\""), "{text}");
    assert_eq!(BlurFx::from_json(&text).map(|b| b.mode), Some(BlurMode::Background));
    for m in BlurMode::ALL {
        assert!(!m.label().is_empty());
    }
}

#[test]
fn every_kind_uses_something_and_has_a_name() {
    for k in BlurKind::ALL {
        assert!(!k.label().is_empty());
        let any = k.uses_radius() || k.uses_amount() || k.uses_distance() || k.uses_center() || k.uses_ramp() || k.uses_window() || k.uses_boost();
        assert!(any, "{k:?} has no setting for the panel to show");
    }
}
