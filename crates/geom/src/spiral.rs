//! The open spiral a Spiral tool draws: it starts at the centre and winds out to a point, which
//! is where its outer end lies. Behaviour follows VectorCraft's Spiral (storytold/vectorcraft,
//! MIT OR Apache-2.0): four cubic segments make a wind, and with a decay below 1 the winds are that
//! fraction of the one after them, so they crowd toward the centre.

use kurbo::{BezPath, Point, Vec2};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_8};

/// The most winds a spiral takes (each is four cubic segments).
pub const MAX_TURNS: f64 = 50.0;

/// What shapes a spiral besides its centre and outer end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiralParams {
    /// Winds from the centre to the outer end (a quarter at least).
    pub turns: f64,
    /// Each wind's size as a fraction of the next one out (0.1 to 1; 1 spaces the winds evenly).
    pub decay: f64,
    /// Whether the spiral winds clockwise as it goes out, on a page whose y axis points down.
    pub clockwise: bool,
}

impl Default for SpiralParams {
    fn default() -> Self {
        Self { turns: 4.0, decay: 0.8, clockwise: true }
    }
}

/// The spiral about `center` whose outer end is at `outer`, as an open path from the centre.
/// `None` where `outer` is on `center` or a point is not a number.
pub fn spiral_path(center: Point, outer: Point, params: SpiralParams) -> Option<BezPath> {
    let reach = center.distance(outer);
    let finite = [center.x, center.y, outer.x, outer.y, params.turns, params.decay].iter().all(|v| v.is_finite());
    if !finite || reach < 1e-6 || reach > crate::MAX_COORD {
        return None;
    }
    let segments = ((params.turns.clamp(0.25, MAX_TURNS)) * 4.0).round().max(1.0);
    let decay = params.decay.clamp(0.1, 1.0);
    let sign = if params.clockwise { 1.0 } else { -1.0 };
    let end_angle = (outer.y - center.y).atan2(outer.x - center.x);
    // The radius `u` segments from the centre: 0 at the centre and `reach` at the outer end, and with
    // a decay it grows by the same factor every wind (shifted so that it starts at 0).
    let even = (1.0 - decay).abs() < 1e-3;
    let inner = decay.powf(segments / 4.0);
    let radius = |u: f64| if even { reach * u / segments } else { reach * (decay.powf((segments - u) / 4.0) - inner) / (1.0 - inner) };
    let slope = |u: f64| {
        if even { reach / segments } else { reach * (-decay.ln() / 4.0) * decay.powf((segments - u) / 4.0) / (1.0 - inner) }
    };
    let angle = |u: f64| end_angle + sign * (u - segments) * FRAC_PI_2;
    let at = |u: f64| center + Vec2::new(radius(u) * angle(u).cos(), radius(u) * angle(u).sin());
    // The direction and speed of the curve at `u`.
    let velocity = |u: f64| {
        let (a, w) = (angle(u), sign * FRAC_PI_2);
        Vec2::new(slope(u) * a.cos() - radius(u) * w * a.sin(), slope(u) * a.sin() + radius(u) * w * a.cos())
    };
    // A cubic's handles for a quarter turn are 4/3·tan(¼ of it) of the radius long.
    let handle = 4.0 / 3.0 * FRAC_PI_8.tan() / FRAC_PI_2;
    let mut path = BezPath::new();
    path.move_to(at(0.0));
    let mut k = 0.0;
    while k < segments {
        let (v0, v1) = (velocity(k), velocity(k + 1.0));
        path.curve_to(at(k) + v0 * handle, at(k + 1.0) - v1 * handle, at(k + 1.0));
        k += 1.0;
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{PathEl, Shape};

    fn end_of(path: &BezPath) -> Point {
        match path.elements().last() {
            Some(PathEl::CurveTo(_, _, p)) => *p,
            _ => Point::new(f64::NAN, f64::NAN),
        }
    }

    fn start_of(path: &BezPath) -> Point {
        match path.elements().first() {
            Some(PathEl::MoveTo(p)) => *p,
            _ => Point::new(f64::NAN, f64::NAN),
        }
    }

    #[test]
    fn it_starts_at_the_centre_and_ends_at_the_outer_point() {
        let (c, o) = (Point::new(10.0, 20.0), Point::new(110.0, 20.0));
        let path = spiral_path(c, o, SpiralParams::default()).unwrap();
        assert!(start_of(&path).distance(c) < 1e-9);
        assert!(end_of(&path).distance(o) < 1e-9);
        assert!(!path.elements().iter().any(|e| matches!(e, PathEl::ClosePath)), "open");
    }

    #[test]
    fn a_wind_is_four_segments() {
        let curves = |turns| {
            let p = SpiralParams { turns, ..SpiralParams::default() };
            spiral_path(Point::ORIGIN, Point::new(50.0, 0.0), p).unwrap().elements().iter().filter(|e| matches!(e, PathEl::CurveTo(..))).count()
        };
        assert_eq!((curves(1.0), curves(4.0), curves(2.5)), (4, 16, 10));
    }

    #[test]
    fn it_stays_inside_the_circle_of_its_outer_point() {
        for decay in [0.3, 0.8, 1.0] {
            for clockwise in [true, false] {
                let p = SpiralParams { decay, clockwise, ..SpiralParams::default() };
                let b = spiral_path(Point::ORIGIN, Point::new(100.0, 0.0), p).unwrap().bounding_box();
                assert!(b.x0 >= -101.0 && b.x1 <= 101.0 && b.y0 >= -101.0 && b.y1 <= 101.0, "{decay} {clockwise}: {b:?}");
            }
        }
    }

    #[test]
    fn the_direction_option_mirrors_the_spiral() {
        let cw = spiral_path(Point::ORIGIN, Point::new(100.0, 0.0), SpiralParams { clockwise: true, ..SpiralParams::default() }).unwrap();
        let ccw = spiral_path(Point::ORIGIN, Point::new(100.0, 0.0), SpiralParams { clockwise: false, ..SpiralParams::default() }).unwrap();
        let (a, b) = (cw.bounding_box(), ccw.bounding_box());
        assert!((a.y0 + b.y1).abs() < 1e-6 && (a.y1 + b.y0).abs() < 1e-6, "{a:?} {b:?}");
    }

    #[test]
    fn a_stronger_decay_crowds_the_winds_toward_the_centre() {
        // Half way along (by segments), the radius is smaller the smaller the decay.
        let reach_at_half = |decay: f64| {
            let p = SpiralParams { decay, ..SpiralParams::default() };
            let path = spiral_path(Point::ORIGIN, Point::new(100.0, 0.0), p).unwrap();
            match path.elements().get(8) {
                Some(PathEl::CurveTo(_, _, q)) => q.distance(Point::ORIGIN),
                _ => f64::NAN,
            }
        };
        assert!(reach_at_half(0.5) < reach_at_half(0.9) && reach_at_half(0.9) < reach_at_half(1.0));
    }

    #[test]
    fn no_spiral_without_a_radius_or_with_a_bad_point() {
        assert!(spiral_path(Point::ORIGIN, Point::ORIGIN, SpiralParams::default()).is_none());
        assert!(spiral_path(Point::ORIGIN, Point::new(f64::NAN, 1.0), SpiralParams::default()).is_none());
        assert!(spiral_path(Point::ORIGIN, Point::new(1e12, 0.0), SpiralParams::default()).is_none());
    }
}
