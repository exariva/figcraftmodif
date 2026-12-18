//! The circle a Circle tool draws: on two points (the ends of a diameter), through three points, or
//! about a centre through a point of its outline. Behaviour follows VectorCraft's Circle tool
//! (storytold/vectorcraft, MIT OR Apache-2.0).

use kurbo::{Point, Vec2};
use std::f64::consts::TAU;

/// Points on the outline of a previewed circle.
const OUTLINE_STEPS: usize = 72;

/// A circle: its centre and radius (always finite, above zero and within [`crate::MAX_COORD`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub center: Point,
    pub radius: f64,
}

impl Circle {
    /// The points round the circle, in order (a polygon close enough to show it).
    pub fn outline(&self) -> Vec<Point> {
        (0..OUTLINE_STEPS)
            .map(|i| {
                let t = TAU * i as f64 / OUTLINE_STEPS as f64;
                self.center + Vec2::new(self.radius * t.cos(), self.radius * t.sin())
            })
            .collect()
    }
}

fn usable(c: Circle) -> Option<Circle> {
    let ok = c.center.x.is_finite() && c.center.y.is_finite() && c.radius.is_finite() && c.radius > 0.0;
    let reach = c.center.x.abs().max(c.center.y.abs()) + c.radius;
    (ok && reach <= crate::MAX_COORD).then_some(c)
}

/// The circle through `points`: two are the ends of a diameter, three lie on the circle. `None` for
/// any other number of points, for points that coincide, for three on one line (no circle passes
/// through them) and for a circle too large to draw.
pub fn circle_through(points: &[Point]) -> Option<Circle> {
    match *points {
        [a, b] => usable(Circle { center: Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), radius: a.distance(b) / 2.0 }),
        [a, b, c] => {
            // Measured from `a`, which keeps the numbers small when the points are far from the origin.
            let (u, v) = (b - a, c - a);
            let d = 2.0 * (u.x * v.y - u.y * v.x);
            let (lu, lv) = (u.hypot(), v.hypot());
            if lu < 1e-9 || lv < 1e-9 || d.abs() <= 1e-9 * lu * lv {
                return None;
            }
            let (u2, v2) = (u.x * u.x + u.y * u.y, v.x * v.x + v.y * v.y);
            let offset = Vec2::new((v.y * u2 - u.y * v2) / d, (u.x * v2 - v.x * u2) / d);
            usable(Circle { center: a + offset, radius: offset.hypot() })
        }
        _ => None,
    }
}

/// The circle about `center` whose outline passes through `on_outline`.
pub fn circle_from_center(center: Point, on_outline: Point) -> Option<Circle> {
    usable(Circle { center, radius: center.distance(on_outline) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_points_are_a_diameter() {
        let c = circle_through(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0)]).unwrap();
        assert_eq!((c.center, c.radius), (Point::new(5.0, 0.0), 5.0));
    }

    #[test]
    fn the_circle_passes_through_all_three_points_wherever_they_are() {
        for off in [0.0, 1.0e6] {
            let pts = [Point::new(off, off), Point::new(off + 30.0, off + 10.0), Point::new(off + 5.0, off + 40.0)];
            let c = circle_through(&pts).unwrap();
            for p in pts {
                assert!((p.distance(c.center) - c.radius).abs() < 1e-6 * c.radius.max(1.0), "{p:?} off the circle at offset {off}");
            }
        }
    }

    #[test]
    fn no_circle_where_none_passes() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(10.0, 10.0));
        assert!(circle_through(&[a, b, Point::new(20.0, 20.0)]).is_none(), "three on a line");
        assert!(circle_through(&[a, a, b]).is_none(), "two the same");
        assert!(circle_through(&[a, a]).is_none(), "no diameter");
        assert!(circle_through(&[a]).is_none() && circle_through(&[]).is_none());
        assert!(circle_through(&[a, Point::new(f64::NAN, 0.0)]).is_none());
        assert!(circle_through(&[a, Point::new(1e12, 0.0)]).is_none(), "past the canvas");
    }

    #[test]
    fn a_centre_and_a_point_make_a_circle_of_that_radius() {
        let c = circle_from_center(Point::new(1.0, 1.0), Point::new(4.0, 5.0)).unwrap();
        assert_eq!(c.radius, 5.0);
        assert!(circle_from_center(Point::new(1.0, 1.0), Point::new(1.0, 1.0)).is_none());
    }

    #[test]
    fn the_outline_lies_on_the_circle() {
        let c = circle_from_center(Point::new(0.0, 0.0), Point::new(20.0, 0.0)).unwrap();
        assert!(c.outline().iter().all(|p| (p.distance(c.center) - 20.0).abs() < 1e-9));
    }
}
