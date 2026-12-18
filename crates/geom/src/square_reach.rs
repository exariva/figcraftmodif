//! The square a 3-point rectangle makes when Shift or Ctrl is held at its third point.

use kurbo::{Point, Vec2};

use crate::three_point::MIN_REACH;

/// The third point of a 3-point rectangle on base `a`–`b`, moved so that the rectangle is a square:
/// it reaches as far across the base as the base is long, to the side `c` is on (the side the base's
/// own across direction points to, where `c` lies on the base). `c` itself where the base has no
/// length or a point is not a number.
pub fn square_third(a: Point, b: Point, c: Point) -> Point {
    if ![a.x, a.y, b.x, b.y, c.x, c.y].iter().all(|v| v.is_finite()) {
        return c;
    }
    let base = b - a;
    let len = base.hypot();
    if len < MIN_REACH {
        return c;
    }
    let along = base / len;
    let across = Vec2::new(-along.y, along.x);
    let side = if (c - a).dot(across) < 0.0 { -1.0 } else { 1.0 };
    a + across * (side * len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::three_point::{ThreePointShape, three_point_box};

    #[test]
    fn the_square_reaches_as_far_as_the_base_is_long_on_the_side_of_the_pointer() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(100.0, 0.0));
        for c in [Point::new(40.0, 30.0), Point::new(-500.0, 7.0)] {
            let r = three_point_box(ThreePointShape::Rectangle, a, b, square_third(a, b, c), false).unwrap();
            assert_eq!((r.width, r.height), (100.0, 100.0));
            assert!(r.origin.y >= -1e-9, "below the base, as the pointer is");
        }
        let above = three_point_box(ThreePointShape::Rectangle, a, b, square_third(a, b, Point::new(40.0, -3.0)), false).unwrap();
        assert_eq!((above.width, above.height), (100.0, 100.0));
        assert!((above.origin.y + 100.0).abs() < 1e-9, "above the base, as the pointer is");
    }

    #[test]
    fn a_tilted_base_gives_a_tilted_square() {
        let (a, b) = (Point::new(10.0, 10.0), Point::new(40.0, 50.0));
        let r = three_point_box(ThreePointShape::Rectangle, a, b, square_third(a, b, Point::new(-30.0, 20.0)), false).unwrap();
        assert!((r.width - 50.0).abs() < 1e-9 && (r.height - 50.0).abs() < 1e-9, "{} x {}", r.width, r.height);
    }

    #[test]
    fn a_point_on_the_base_still_makes_a_square_and_bad_input_is_left_alone() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(100.0, 0.0));
        assert!(three_point_box(ThreePointShape::Rectangle, a, b, square_third(a, b, Point::new(50.0, 0.0)), false).is_some());
        let c = Point::new(1.0, 2.0);
        assert_eq!(square_third(a, a, c), c, "no base");
        assert!(square_third(a, b, Point::new(f64::NAN, 0.0)).x.is_nan());
    }
}
