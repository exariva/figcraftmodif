//! Path-building helpers the generators share.

use kurbo::{Arc, BezPath, Point, Vec2};
use std::f64::consts::TAU;

/// The point of the ellipse about `center` (radii `rx`, `ry`) at parameter `angle` (radians; the
/// angle grows clockwise on a page whose y axis runs down).
pub(super) fn point_on(center: Point, rx: f64, ry: f64, angle: f64) -> Point {
    center + Vec2::new(rx * angle.cos(), ry * angle.sin())
}

/// Continue `path` along an arc of an ellipse from parameter `start` through `sweep`. The path
/// must already be at the arc's first point (`point_on(center, rx, ry, start)`).
pub(super) fn arc_to(path: &mut BezPath, center: Point, rx: f64, ry: f64, start: f64, sweep: f64) {
    Arc::new(center, (rx, ry), start, sweep, 0.0).to_cubic_beziers(crate::arc_tolerance(rx.max(ry)), |p1, p2, p| path.curve_to(p1, p2, p));
}

/// A whole ellipse as a closed subpath, clockwise on the page, or the other way for a hole.
pub(super) fn ellipse(path: &mut BezPath, center: Point, rx: f64, ry: f64, clockwise: bool) {
    path.move_to(point_on(center, rx, ry, 0.0));
    arc_to(path, center, rx, ry, 0.0, if clockwise { TAU } else { -TAU });
    path.close_path();
}

/// A closed subpath of straight sides through `points` (nothing for fewer than two).
pub(super) fn polygon(path: &mut BezPath, points: &[Point]) {
    let Some((first, rest)) = points.split_first() else { return };
    if rest.is_empty() {
        return;
    }
    path.move_to(*first);
    for p in rest {
        path.line_to(*p);
    }
    path.close_path();
}

/// A rounded rectangle from (`x0`, `y0`) to (`x1`, `y1`) as a closed subpath, its corners rounded by
/// `radius` (at most half the shorter side).
pub(super) fn rounded_rect(path: &mut BezPath, x0: f64, y0: f64, x1: f64, y1: f64, radius: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    let r = radius.clamp(0.0, ((x1 - x0).min(y1 - y0) / 2.0).max(0.0));
    if r < 1e-9 {
        polygon(path, &[Point::new(x0, y0), Point::new(x1, y0), Point::new(x1, y1), Point::new(x0, y1)]);
        return;
    }
    path.move_to(Point::new(x0 + r, y0));
    path.line_to(Point::new(x1 - r, y0));
    arc_to(path, Point::new(x1 - r, y0 + r), r, r, -FRAC_PI_2, FRAC_PI_2);
    path.line_to(Point::new(x1, y1 - r));
    arc_to(path, Point::new(x1 - r, y1 - r), r, r, 0.0, FRAC_PI_2);
    path.line_to(Point::new(x0 + r, y1));
    arc_to(path, Point::new(x0 + r, y1 - r), r, r, FRAC_PI_2, FRAC_PI_2);
    path.line_to(Point::new(x0, y0 + r));
    arc_to(path, Point::new(x0 + r, y0 + r), r, r, PI, FRAC_PI_2);
    path.close_path();
}
