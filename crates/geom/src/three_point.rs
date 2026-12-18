//! The box a 3-point rectangle or ellipse takes.
//!
//! The first two points make the base. The third point says how far the shape reaches across it.
//! A rectangle has the base as one side and reaches that far to the side the third point is on. An
//! ellipse has the base as its centre line (one of its two axes) and reaches that far on both
//! sides. With `circle` set, an ellipse becomes the circle that has the base as its diameter,
//! wherever the third point is. The rules follow TraceDraw's 3-point tools.

use kurbo::{Point, Vec2};

/// Below this reach (in page units) the third point has made no shape yet.
pub const MIN_REACH: f64 = 0.05;
/// Points on the outline of a previewed ellipse.
const ELLIPSE_STEPS: usize = 72;

/// Which shape the three points make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreePointShape {
    Rectangle,
    Ellipse,
}

/// A box turned to point along the base: `origin` is its top-left corner as seen when the base runs
/// left to right, `angle` the turn of the base in radians (from the x axis toward y), and `width`
/// and `height` its size. A layer with this size, moved to `origin` and turned by `angle` about it,
/// is the shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreePointBox {
    pub origin: Point,
    pub angle: f64,
    pub width: f64,
    pub height: f64,
}

/// The box for base `a`–`b` and third point `c`, or `None` while there is no shape yet (the base
/// has no length, the third point lies on the base, or a point is not a number).
pub fn three_point_box(shape: ThreePointShape, a: Point, b: Point, c: Point, circle: bool) -> Option<ThreePointBox> {
    if ![a.x, a.y, b.x, b.y, c.x, c.y].iter().all(|v| v.is_finite()) {
        return None;
    }
    let base = b - a;
    let len = base.hypot();
    if len < MIN_REACH {
        return None;
    }
    let along = base / len;
    let across = Vec2::new(-along.y, along.x);
    let mut reach = (c - a).dot(across);
    if shape == ThreePointShape::Ellipse && circle {
        reach = if reach < 0.0 { -len / 2.0 } else { len / 2.0 };
    }
    if reach.abs() < MIN_REACH {
        return None;
    }
    // The extent across the base, measured from it: a rectangle on one side, an ellipse both.
    let (low, high) = match shape {
        ThreePointShape::Rectangle => (reach.min(0.0), reach.max(0.0)),
        ThreePointShape::Ellipse => (-reach.abs(), reach.abs()),
    };
    Some(ThreePointBox { origin: a + across * low, angle: along.y.atan2(along.x), width: len, height: high - low })
}

impl ThreePointBox {
    /// The outline of the shape, as points in order: the four corners of a rectangle, or the
    /// points round an ellipse.
    pub fn outline(&self, shape: ThreePointShape) -> Vec<Point> {
        let (sin, cos) = self.angle.sin_cos();
        let at = |x: f64, y: f64| self.origin + Vec2::new(x * cos - y * sin, x * sin + y * cos);
        match shape {
            ThreePointShape::Rectangle => vec![at(0.0, 0.0), at(self.width, 0.0), at(self.width, self.height), at(0.0, self.height)],
            ThreePointShape::Ellipse => (0..ELLIPSE_STEPS)
                .map(|i| {
                    let t = std::f64::consts::TAU * i as f64 / ELLIPSE_STEPS as f64;
                    at(self.width / 2.0 * (1.0 + t.cos()), self.height / 2.0 * (1.0 + t.sin()))
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point) -> bool {
        a.distance(b) < 1e-9
    }

    #[test]
    fn a_rectangle_stands_on_its_base_on_the_side_of_the_third_point() {
        let below = three_point_box(ThreePointShape::Rectangle, Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(40.0, 30.0), false).unwrap();
        assert!(close(below.origin, Point::new(0.0, 0.0)));
        assert_eq!((below.width, below.height, below.angle), (100.0, 30.0, 0.0));
        let above =
            three_point_box(ThreePointShape::Rectangle, Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(40.0, -20.0), false).unwrap();
        assert!(close(above.origin, Point::new(0.0, -20.0)));
        assert_eq!((above.width, above.height), (100.0, 20.0));
    }

    #[test]
    fn a_tilted_base_tilts_the_rectangle() {
        // A base running straight down: the box is turned a quarter, and the third point to the left
        // of it (across is to the left of the base's direction) makes the height reach left.
        let b = three_point_box(ThreePointShape::Rectangle, Point::new(10.0, 0.0), Point::new(10.0, 50.0), Point::new(-20.0, 25.0), false).unwrap();
        assert!((b.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert_eq!((b.width, b.height), (50.0, 30.0));
        let corners = b.outline(ThreePointShape::Rectangle);
        for (got, want) in corners.iter().zip([(10.0, 0.0), (10.0, 50.0), (-20.0, 50.0), (-20.0, 0.0)]) {
            assert!(close(*got, Point::new(want.0, want.1)), "{got:?} {want:?}");
        }
    }

    #[test]
    fn an_ellipse_has_the_base_as_its_axis_and_reaches_both_sides() {
        let e = three_point_box(ThreePointShape::Ellipse, Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(50.0, 20.0), false).unwrap();
        assert_eq!((e.width, e.height), (100.0, 40.0));
        assert!(close(e.origin, Point::new(0.0, -20.0)));
        // Its outline passes through both ends of the base.
        let pts = e.outline(ThreePointShape::Ellipse);
        assert!(pts.iter().any(|p| close(*p, Point::new(0.0, 0.0))));
        assert!(pts.iter().any(|p| (p.x - 100.0).abs() < 1e-9 && p.y.abs() < 1e-9));
    }

    #[test]
    fn the_circle_option_makes_the_base_its_diameter_wherever_the_third_point_is() {
        let c = three_point_box(ThreePointShape::Ellipse, Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(3.0, 5.0), true).unwrap();
        assert_eq!((c.width, c.height), (100.0, 100.0));
        // Rectangles ignore it.
        let r = three_point_box(ThreePointShape::Rectangle, Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(3.0, 5.0), true).unwrap();
        assert_eq!(r.height, 5.0);
    }

    #[test]
    fn no_shape_until_the_points_make_one() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(100.0, 0.0));
        assert!(three_point_box(ThreePointShape::Rectangle, a, a, Point::new(0.0, 10.0), false).is_none(), "no base");
        assert!(three_point_box(ThreePointShape::Rectangle, a, b, Point::new(50.0, 0.0), false).is_none(), "on the base");
        assert!(three_point_box(ThreePointShape::Ellipse, a, b, Point::new(f64::NAN, 5.0), false).is_none(), "not a number");
        assert!(three_point_box(ThreePointShape::Ellipse, Point::new(f64::INFINITY, 0.0), b, Point::new(5.0, 5.0), false).is_none());
    }
}
