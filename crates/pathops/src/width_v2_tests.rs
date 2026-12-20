//! Variable width strokes with an angle (width tool v2): the cross-section turned from square to the
//! path.

use figcraft_doc::{StrokeCap, StrokeProps, WidthJoin, WidthPoint, WidthProfile};
use figcraft_geom::kurbo::{BezPath, Point, Shape};

use crate::width::variable_outline;

fn line() -> BezPath {
    let mut p = BezPath::new();
    p.move_to((0.0, 0.0));
    p.line_to((100.0, 0.0));
    p
}

/// Every point turned by `degrees`, width 1 times the stroke's.
fn turned(degrees: f64) -> WidthProfile {
    let mut a = WidthPoint::new(0.0, 1.0);
    let mut b = WidthPoint::new(1.0, 1.0);
    (a.angle, b.angle) = (degrees, degrees);
    a.join = WidthJoin::Straight;
    WidthProfile { points: vec![a, b] }
}

fn butt() -> StrokeProps {
    StrokeProps { cap_start: StrokeCap::None, cap_end: StrokeCap::None, ..Default::default() }
}

#[test]
fn a_turned_width_slants_the_ends_into_a_parallelogram() {
    // Width 10 (half 5), turned 30 degrees: the edges sit 5*cos(30) = 4.33 off the line and the ends
    // are cut along the turned line, 5*sin(30) = 2.5 either way along it.
    let out = variable_outline(&line(), 10.0, &butt(), &turned(30.0)).unwrap();
    let b = out.bounding_box();
    assert!((b.x0 + 2.5).abs() < 0.05 && (b.x1 - 102.5).abs() < 0.05, "{b:?}");
    assert!((b.y0 + 4.330).abs() < 0.05 && (b.y1 - 4.330).abs() < 0.05, "{b:?}");
    // A parallelogram: its length times the thickness square to the path.
    assert!((out.area().abs() - 100.0 * 8.660).abs() < 1.0, "{}", out.area());
}

#[test]
fn the_turn_is_clockwise_when_positive_and_mirrors_when_negative() {
    let cw = variable_outline(&line(), 10.0, &butt(), &turned(30.0)).unwrap();
    let ccw = variable_outline(&line(), 10.0, &butt(), &turned(-30.0)).unwrap();
    // Positive: the lower (y > 0) edge is shifted back along the path, the upper one forward.
    assert!(cw.winding(Point::new(-2.0, 4.0)) != 0 && cw.winding(Point::new(-2.0, -4.0)) == 0);
    assert!(ccw.winding(Point::new(-2.0, -4.0)) != 0 && ccw.winding(Point::new(-2.0, 4.0)) == 0);
    assert!((cw.area().abs() - ccw.area().abs()).abs() < 1e-6);
}

#[test]
fn no_angle_is_the_old_outline_exactly() {
    let mut plain = WidthProfile { points: vec![WidthPoint::new(0.0, 1.0), WidthPoint::new(0.5, 2.0), WidthPoint::new(1.0, 1.0)] };
    let before = variable_outline(&line(), 10.0, &butt(), &plain).unwrap();
    plain.points[1].join = WidthJoin::Smooth;
    assert_eq!(variable_outline(&line(), 10.0, &butt(), &plain).unwrap(), before);
    // Turned by zero degrees is not turned.
    let zero = turned(0.0);
    assert!(!zero.has_angle());
}

#[test]
fn the_angle_changes_along_the_stroke() {
    let mut a = WidthPoint::new(0.0, 1.0);
    let mut b = WidthPoint::new(1.0, 1.0);
    (a.angle, b.angle) = (0.0, 60.0);
    a.join = WidthJoin::Straight;
    let out = variable_outline(&line(), 10.0, &butt(), &WidthProfile { points: vec![a, b] }).unwrap();
    let bb = out.bounding_box();
    // The start is square, the end is cut at 60 degrees (5*sin(60) = 4.33 along the path).
    assert!(bb.x0 > -0.5 && bb.x1 > 103.0, "{bb:?}");
}

#[test]
fn round_caps_and_a_closed_path_stay_finite() {
    let round = StrokeProps { cap_start: StrokeCap::Round, cap_end: StrokeCap::Round, ..Default::default() };
    let out = variable_outline(&line(), 10.0, &round, &turned(40.0)).unwrap();
    let b = out.bounding_box();
    assert!(b.x0 > -9.0 && b.x1 < 109.0 && b.y0 > -6.0 && b.y1 < 6.0, "{b:?}");
    let mut square = BezPath::new();
    square.move_to((0.0, 0.0));
    square.line_to((100.0, 0.0));
    square.line_to((100.0, 100.0));
    square.line_to((0.0, 100.0));
    square.close_path();
    let ring = variable_outline(&square, 10.0, &butt(), &turned(30.0)).unwrap();
    assert!(!ring.elements().is_empty() && ring.bounding_box().width() > 100.0);
}
