//! The open circular arc a Three-Point Arc tool draws: from a start to an end, passing through a
//! third point. Behaviour follows VectorCraft's Three-Point Arc tool (storytold/vectorcraft,
//! MIT OR Apache-2.0).

use kurbo::{BezPath, Point, Vec2};
use std::f64::consts::TAU;

use crate::circle_through::circle_through;

/// An arc of a circle: angles in radians as `kurbo::Arc` takes them (`x = cx + r·cos`, `y = cy +
/// r·sin`), `sweep` positive when the angle grows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcThrough {
    pub center: Point,
    pub radius: f64,
    pub start_angle: f64,
    pub sweep: f64,
}

/// The arc from `start` to `end` that passes through `third`. `None` where no circle passes through
/// the three (two are the same, or they lie on one line) or the circle is too large to draw.
pub fn arc_through(start: Point, end: Point, third: Point) -> Option<ArcThrough> {
    let circle = circle_through(&[start, end, third])?;
    let angle = |p: Point| (p.y - circle.center.y).atan2(p.x - circle.center.x);
    let (a0, a1, at) = (angle(start), angle(end), angle(third));
    // Going the way the angle grows from the start to the end, and whether `third` is on that way.
    let forward = (a1 - a0).rem_euclid(TAU);
    if forward < 1e-12 {
        return None;
    }
    let to_third = (at - a0).rem_euclid(TAU);
    let sweep = if to_third < forward { forward } else { forward - TAU };
    Some(ArcThrough { center: circle.center, radius: circle.radius, start_angle: a0, sweep })
}

impl ArcThrough {
    /// The point of the arc a `t` (0 to 1) of the way from its start to its end.
    pub fn point_at(&self, t: f64) -> Point {
        let a = self.start_angle + self.sweep * t;
        self.center + Vec2::new(self.radius * a.cos(), self.radius * a.sin())
    }

    /// The arc as an open path of cubic curves.
    pub fn path(&self) -> BezPath {
        let mut path = BezPath::new();
        path.move_to(self.point_at(0.0));
        kurbo::Arc::new(self.center, (self.radius, self.radius), self.start_angle, self.sweep, 0.0)
            .to_cubic_beziers(crate::arc_tolerance(self.radius), |p1, p2, p| path.curve_to(p1, p2, p));
        path
    }

    /// Points along the arc, in order from its start to its end, close enough to show it.
    pub fn outline(&self) -> Vec<Point> {
        let steps = ((self.sweep.abs() / TAU) * 96.0).ceil().max(8.0) as usize;
        (0..=steps).map(|i| self.point_at(i as f64 / steps as f64)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point) -> bool {
        a.distance(b) < 1e-6
    }

    #[test]
    fn the_arc_runs_from_the_start_to_the_end_through_the_third_point() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(10.0, 0.0));
        for third in [Point::new(5.0, 5.0), Point::new(5.0, -5.0), Point::new(2.0, 4.0), Point::new(30.0, 8.0)] {
            let arc = arc_through(a, b, third).unwrap();
            assert!(close(arc.point_at(0.0), a) && close(arc.point_at(1.0), b), "ends for {third:?}");
            assert!(arc.outline().iter().any(|p| p.distance(third) < arc.radius * 0.07), "passes {third:?}");
        }
    }

    #[test]
    fn the_third_point_decides_which_way_round() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(10.0, 0.0));
        let below = arc_through(a, b, Point::new(5.0, 5.0)).unwrap();
        let above = arc_through(a, b, Point::new(5.0, -5.0)).unwrap();
        assert!(below.sweep.signum() != above.sweep.signum());
        assert!(below.outline().iter().all(|p| p.y >= -1e-9) && above.outline().iter().all(|p| p.y <= 1e-9));
    }

    #[test]
    fn a_far_third_point_makes_the_long_way_round() {
        let arc = arc_through(Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(5.0, 100.0)).unwrap();
        assert!(arc.sweep.abs() > std::f64::consts::PI, "more than half a circle: {}", arc.sweep);
    }

    #[test]
    fn no_arc_where_none_fits() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(10.0, 0.0));
        assert!(arc_through(a, b, Point::new(5.0, 0.0)).is_none(), "third on the line");
        assert!(arc_through(a, a, Point::new(5.0, 5.0)).is_none(), "no ends");
        assert!(arc_through(a, b, b).is_none(), "third on an end");
    }

    #[test]
    fn the_path_is_open_and_ends_where_the_arc_does() {
        let arc = arc_through(Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(5.0, 5.0)).unwrap();
        let path = arc.path();
        assert!(!path.elements().iter().any(|e| matches!(e, kurbo::PathEl::ClosePath)));
        let end = match path.elements().last() {
            Some(kurbo::PathEl::CurveTo(_, _, p)) => *p,
            _ => Point::new(f64::NAN, f64::NAN),
        };
        assert!(close(end, Point::new(10.0, 0.0)), "{end:?}");
    }
}
