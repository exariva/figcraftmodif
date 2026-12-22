//! Width Pro's geometry: the nib rings, how a nib turns into a width and a turn, and baking rings into
//! an ordinary width profile.

use figcraft_geom::kurbo::{BezPath, Circle, Shape, Vec2};

use crate::width_pro::{Ring, bake, nib_at, path_samples, ring_at};

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn line(len: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((0.0, 0.0));
    p.line_to((len, 0.0));
    p
}

#[test]
fn a_flat_nib_that_follows_the_path_turns_the_cross_section_by_its_angle() {
    let (scale, turn) = nib_at(2.0, 0.0, 30.0, false, Vec2::new(1.0, 0.0));
    assert!(close(scale, 2.0) && close(turn, 30.0), "{scale} {turn}");
    let (scale, turn) = nib_at(2.0, 0.0, -20.0, false, Vec2::new(0.0, 1.0));
    assert!(close(scale, 2.0) && close(turn, -20.0), "any direction of the path: {scale} {turn}");
}

#[test]
fn a_circle_is_a_constant_width_whatever_the_direction_or_the_angle() {
    for dir in [Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(-3.0, 2.0)] {
        for fixed in [false, true] {
            let (scale, turn) = nib_at(1.5, 1.0, 40.0, fixed, dir);
            assert!(close(scale, 1.5) && close(turn, 0.0), "{dir:?} {fixed}: {scale} {turn}");
        }
    }
}

#[test]
fn a_fixed_flat_nib_gives_a_turn_that_depends_on_the_way_the_path_runs() {
    // A nib at 45 degrees from the x axis: on a path running right the cross-section is turned the one
    // way, on a path running down the other way, and the width is the nib's size in both.
    let (scale, turn) = nib_at(1.0, 0.0, 45.0, true, Vec2::new(1.0, 0.0));
    assert!(close(scale, 1.0) && close(turn, -45.0), "{scale} {turn}");
    let (scale, turn) = nib_at(1.0, 0.0, 45.0, true, Vec2::new(0.0, 1.0));
    assert!(close(scale, 1.0) && close(turn, 45.0), "{scale} {turn}");
}

#[test]
fn a_flat_nib_lying_along_the_path_has_no_width() {
    assert_eq!(nib_at(1.0, 0.0, 0.0, true, Vec2::new(1.0, 0.0)), (0.0, 0.0));
    assert_eq!(nib_at(0.0, 1.0, 0.0, false, Vec2::new(1.0, 0.0)), (0.0, 0.0), "no size");
}

#[test]
fn an_oval_nib_is_between_a_circle_and_a_flat_one() {
    // Across the nib's long axis the width is the long axis; along it, the short axis.
    let across = nib_at(2.0, 0.5, 0.0, false, Vec2::new(1.0, 0.0)).0;
    let along = nib_at(2.0, 0.5, 90.0, false, Vec2::new(1.0, 0.0)).0;
    assert!(close(across, 2.0) && close(along, 1.0), "{across} {along}");
}

#[test]
fn rings_are_interpolated_smoothly_and_never_overshoot() {
    let two = [Ring::new(0.0, 1.0), Ring::new(1.0, 3.0)];
    assert!(close(ring_at(&two, 0.5).0, 2.0));
    assert!(close(ring_at(&two, -1.0).0, 1.0) && close(ring_at(&two, 2.0).0, 3.0), "held outside");
    let three = [Ring::new(0.0, 1.0), Ring::new(0.5, 1.0), Ring::new(1.0, 3.0)];
    for i in 0..=100 {
        let size = ring_at(&three, f64::from(i) / 100.0).0;
        assert!((1.0 - 1e-9..=3.0 + 1e-9).contains(&size), "{i}: {size}");
    }
    assert_eq!(ring_at(&[], 0.3), (1.0, 1.0, 0.0, false), "no rings: a circle of one");
    let mut fixed = two;
    fixed[1].fixed = true;
    assert!(!ring_at(&fixed, 0.5).3 && ring_at(&fixed, 1.0).3, "fixed is not interpolated");
}

#[test]
fn a_path_is_sampled_evenly_with_its_direction() {
    let s = path_samples(&line(100.0), 11).unwrap();
    assert_eq!((s.ts.len(), s.dirs.len(), s.closed), (11, 11, false));
    assert!(close(s.length, 100.0) && close(s.ts[0], 0.0) && close(s.ts[10], 1.0) && close(s.ts[5], 0.5));
    assert!(s.dirs.iter().all(|d| close(d.x, 1.0) && close(d.y, 0.0)));
    // Only the first subpath counts.
    let mut two = line(100.0);
    two.move_to((0.0, 50.0));
    two.line_to((0.0, 250.0));
    assert!(close(path_samples(&two, 5).unwrap().length, 100.0));
    assert!(path_samples(&BezPath::new(), 5).is_none());
    assert!(path_samples(&line(0.0), 5).is_none());
    assert!(path_samples(&line(10.0), 1).is_none());
}

#[test]
fn a_closed_path_is_marked_closed() {
    let circle = Circle::new((0.0, 0.0), 50.0).to_path(0.1);
    let s = path_samples(&circle, 64).unwrap();
    assert!(s.closed && (s.length - 314.16).abs() < 1.0, "{}", s.length);
}

#[test]
fn a_circle_nib_bakes_to_a_plain_width() {
    let s = path_samples(&line(100.0), 64).unwrap();
    let p = bake(&[Ring::new(0.0, 2.0), Ring::new(1.0, 2.0)], &s);
    assert_eq!(p.points.len(), 2, "{:?}", p.points);
    assert!(p.points.iter().all(|q| close(q.scale, 2.0) && q.angle.abs() < 1e-9));
    assert_eq!(bake(&[], &s), figcraft_doc::WidthProfile::uniform());
}

#[test]
fn a_change_of_size_keeps_few_points() {
    let s = path_samples(&line(100.0), 64).unwrap();
    let p = bake(&[Ring::new(0.0, 1.0), Ring::new(1.0, 3.0)], &s);
    assert_eq!(p.points.len(), 2, "a straight change needs only its ends: {:?}", p.points);
    assert!(close(p.points[0].scale, 1.0) && close(p.points[1].scale, 3.0));
    assert!(close(p.points[0].t, 0.0) && close(p.points[1].t, 1.0));
}

#[test]
fn a_fixed_calligraphy_nib_changes_the_turn_round_a_curve_but_a_following_one_does_not() {
    let circle = Circle::new((0.0, 0.0), 50.0).to_path(0.1);
    let s = path_samples(&circle, 128).unwrap();
    let nib = |fixed| [Ring { t: 0.0, size: 0.8, round: 0.0, angle: 45.0, fixed }, Ring { t: 1.0, size: 0.8, round: 0.0, angle: 45.0, fixed }];
    let fixed = bake(&nib(true), &s);
    let (lo, hi) = fixed.points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q.angle), hi.max(q.angle)));
    assert!(fixed.points.len() > 8 && hi - lo > 100.0, "{} points, turn {lo}..{hi}", fixed.points.len());
    let following = bake(&nib(false), &s);
    assert!(following.points.len() <= 3, "{:?}", following.points);
    assert!(following.points.iter().all(|q| (q.angle - 45.0).abs() < 1.0), "{:?}", following.points);
}
