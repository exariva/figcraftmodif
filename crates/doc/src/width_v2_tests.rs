//! Width points with an angle, a join and a cusp (width tool v2): files without them load and save
//! as before, and the new fields do what they say.

use crate::{WidthJoin, WidthPoint, WidthProfile};

fn profile(points: Vec<WidthPoint>) -> WidthProfile {
    WidthProfile { points }
}

fn at(p: &WidthProfile, t: f64) -> f64 {
    p.sides_at(t).0
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn two(join: WidthJoin) -> WidthProfile {
    let mut a = WidthPoint::new(0.0, 1.0);
    a.join = join;
    profile(vec![a, WidthPoint::new(1.0, 3.0)])
}

#[test]
fn a_plain_point_saves_as_before_and_old_files_load() {
    let json = serde_json::to_string(&WidthPoint::new(0.5, 2.0)).unwrap();
    assert!(!json.contains("angle") && !json.contains("join") && !json.contains("cusp"), "{json}");
    let old: WidthPoint = serde_json::from_str(r#"{"t":0.25,"scale":1.5}"#).unwrap();
    assert_eq!((old.angle, old.join, old.cusp), (0.0, WidthJoin::Smooth, false));
}

#[test]
fn the_new_fields_round_trip() {
    let mut p = WidthPoint::new(0.5, 2.0);
    p.angle = 30.0;
    p.join = WidthJoin::Ease;
    p.cusp = true;
    let back: WidthPoint = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(back, p);
}

#[test]
fn join_ids_round_trip() {
    for j in WidthJoin::ALL {
        assert_eq!(WidthJoin::from_id(j.id()), Some(j));
    }
    assert_eq!(WidthJoin::from_id(" Straight "), Some(WidthJoin::Straight));
    assert_eq!(WidthJoin::from_id("nope"), None);
}

#[test]
fn straight_ease_and_step_change_the_width_as_named() {
    let straight = two(WidthJoin::Straight);
    assert!(close(at(&straight, 0.25), 1.5) && close(at(&straight, 0.5), 2.0));
    let ease = two(WidthJoin::Ease);
    assert!(close(at(&ease, 0.5), 2.0), "the middle of an S is the middle");
    assert!(at(&ease, 0.25) < 1.5 && at(&ease, 0.75) > 2.5, "flat at both ends: slower first, faster later");
    let step = two(WidthJoin::Step);
    assert!(close(at(&step, 0.5), 1.0) && close(at(&step, 0.999), 1.0), "holds");
    assert!(close(at(&step, 1.0), 3.0), "jumps at the next point");
}

#[test]
fn a_cusp_keeps_a_slope_of_its_own_on_each_side() {
    let smooth = profile(vec![WidthPoint::new(0.0, 0.0), WidthPoint::new(0.5, 1.0), WidthPoint::new(1.0, 4.0)]);
    let slopes = |p: &WidthProfile| {
        let h = 1e-4;
        ((at(p, 0.5) - at(p, 0.5 - h)) / h, (at(p, 0.5 + h) - at(p, 0.5)) / h)
    };
    let (l, r) = slopes(&smooth);
    assert!((l - r).abs() < 0.01, "smooth: one slope through the point: {l} {r}");
    let mut cusp = smooth.clone();
    cusp.points[1].cusp = true;
    let (l, r) = slopes(&cusp);
    assert!(r - l > 1.0, "cusp: the slope changes at the point: {l} {r}");
}

#[test]
fn angles_are_interpolated_held_and_limited() {
    let mut a = WidthPoint::new(0.0, 1.0);
    a.angle = -30.0;
    a.join = WidthJoin::Straight;
    let mut b = WidthPoint::new(1.0, 1.0);
    b.angle = 30.0;
    let p = profile(vec![a, b]);
    assert!(close(p.angle_at(0.5), 0.0) && close(p.angle_at(0.25), -15.0), "signed, straight");
    assert!(close(p.angle_at(-1.0), -30.0) && close(p.angle_at(2.0), 30.0), "held outside the points");
    assert!(p.has_angle());
    let plain = profile(vec![WidthPoint::new(0.0, 1.0), WidthPoint::new(1.0, 2.0)]);
    assert!(!plain.has_angle() && plain.angle_at(0.5) == 0.0);
    assert!(profile(Vec::new()).angle_at(0.5) == 0.0, "no points, no turn");
    let mut wild = WidthPoint::new(0.5, 1.0);
    wild.angle = 500.0;
    assert!(close(profile(vec![wild]).sanitized().points[0].angle, 89.0));
    wild.angle = f64::NAN;
    assert!(profile(vec![wild]).sanitized().points[0].angle == 0.0);
}

#[test]
fn a_point_inserted_continues_the_span_it_lands_in() {
    let mut a = WidthPoint::new(0.0, 1.0);
    a.angle = 10.0;
    a.join = WidthJoin::Straight;
    let mut b = WidthPoint::new(1.0, 3.0);
    b.angle = 50.0;
    let mut p = profile(vec![a, b]);
    let i = p.insert_here(0.5);
    assert!(close(p.points[i].angle, 30.0), "{:?}", p.points[i]);
    assert_eq!(p.points[i].join, WidthJoin::Straight);
    assert!(!p.points[i].cusp);
}

#[test]
fn the_setters_refuse_a_missing_point_and_limit_the_angle() {
    let mut p = profile(vec![WidthPoint::new(0.0, 1.0), WidthPoint::new(1.0, 1.0)]);
    assert!(p.set_angle(1, 30.0) && p.set_join(0, WidthJoin::Ease) && p.set_cusp(1, true));
    assert_eq!((p.points[1].angle, p.points[0].join, p.points[1].cusp), (30.0, WidthJoin::Ease, true));
    assert!(!p.set_angle(5, 1.0) && !p.set_join(5, WidthJoin::Step) && !p.set_cusp(5, true));
    assert!(p.set_angle(0, 1000.0) && close(p.points[0].angle, 89.0));
    assert!(p.set_angle(0, f64::NAN) && close(p.points[0].angle, 89.0), "not a number: unchanged");
}
