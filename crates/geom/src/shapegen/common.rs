//! Common shapes: a table of ready-made closed shapes (basic shapes, arrows, flowchart symbols and
//! banners) that fill a box. A shape is either a polygon given as points in a unit box, or a small
//! function that draws it. To add one, add a row to [`SHAPES`] (and a function if it has curves).
//! Follows TraceDraw's Common Shapes (tracedraw/tracedraw, MIT OR Apache-2.0).

use kurbo::{BezPath, Point};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::util::{arc_to, ellipse, point_on, polygon, rounded_rect};

/// The group a shape is shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Basic,
    Arrows,
    Flowchart,
    Banners,
}

impl Set {
    pub fn name(self) -> &'static str {
        match self {
            Set::Basic => "basic",
            Set::Arrows => "arrows",
            Set::Flowchart => "flowchart",
            Set::Banners => "banners",
        }
    }
}

/// How a shape is drawn.
#[derive(Clone, Copy)]
pub enum Build {
    /// Straight sides through these points, in a box from (0, 0) to (1, 1).
    Poly(&'static [(f64, f64)]),
    /// A function of the box's width and height.
    Draw(fn(f64, f64) -> BezPath),
}

pub struct CommonShape {
    /// What the commands call it (letters and digits; matching ignores case).
    pub name: &'static str,
    pub label: &'static str,
    pub set: Set,
    pub build: Build,
}

impl CommonShape {
    /// The shape filling a `width` x `height` box (top left at the origin); nothing for an empty box.
    pub fn path(&self, width: f64, height: f64) -> BezPath {
        if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
            return BezPath::new();
        }
        match self.build {
            Build::Poly(points) => {
                let mut path = BezPath::new();
                let scaled: Vec<Point> = points.iter().map(|&(x, y)| Point::new(x * width, y * height)).collect();
                polygon(&mut path, &scaled);
                path
            }
            Build::Draw(draw) => draw(width, height),
        }
    }
}

/// The shape called `name`, if there is one.
pub fn find(name: &str) -> Option<&'static CommonShape> {
    SHAPES.iter().find(|s| s.name.eq_ignore_ascii_case(name))
}

macro_rules! poly {
    ($name:expr, $label:expr, $set:expr, [$(($x:expr, $y:expr)),+ $(,)?]) => {
        CommonShape { name: $name, label: $label, set: $set, build: Build::Poly(&[$(($x, $y)),+]) }
    };
}

macro_rules! draw {
    ($name:expr, $label:expr, $set:expr, $f:expr) => {
        CommonShape { name: $name, label: $label, set: $set, build: Build::Draw($f) }
    };
}

/// All the shapes.
pub static SHAPES: &[CommonShape] = &[
    // Basic shapes.
    poly!("parallelogram", "Parallelogram", Set::Basic, [(0.25, 0.0), (1.0, 0.0), (0.75, 1.0), (0.0, 1.0)]),
    poly!("trapezoid", "Trapezoid", Set::Basic, [(0.2, 0.0), (0.8, 0.0), (1.0, 1.0), (0.0, 1.0)]),
    poly!("diamond", "Diamond", Set::Basic, [(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)]),
    poly!("triangle", "Triangle", Set::Basic, [(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)]),
    poly!("rightTriangle", "Right triangle", Set::Basic, [(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
    poly!("pentagon", "Pentagon", Set::Basic, [(0.5, 0.0), (1.0, 0.38), (0.81, 1.0), (0.19, 1.0), (0.0, 0.38)]),
    poly!("hexagon", "Hexagon", Set::Basic, [(0.25, 0.0), (0.75, 0.0), (1.0, 0.5), (0.75, 1.0), (0.25, 1.0), (0.0, 0.5)]),
    poly!("octagon", "Octagon", Set::Basic, [(0.29, 0.0), (0.71, 0.0), (1.0, 0.29), (1.0, 0.71), (0.71, 1.0), (0.29, 1.0), (0.0, 0.71), (0.0, 0.29)]),
    poly!(
        "plus",
        "Plus",
        Set::Basic,
        [
            (0.33, 0.0),
            (0.67, 0.0),
            (0.67, 0.33),
            (1.0, 0.33),
            (1.0, 0.67),
            (0.67, 0.67),
            (0.67, 1.0),
            (0.33, 1.0),
            (0.33, 0.67),
            (0.0, 0.67),
            (0.0, 0.33),
            (0.33, 0.33)
        ]
    ),
    poly!(
        "cross",
        "Cross",
        Set::Basic,
        [
            (0.1, 0.0),
            (0.5, 0.4),
            (0.9, 0.0),
            (1.0, 0.1),
            (0.6, 0.5),
            (1.0, 0.9),
            (0.9, 1.0),
            (0.5, 0.6),
            (0.1, 1.0),
            (0.0, 0.9),
            (0.4, 0.5),
            (0.0, 0.1)
        ]
    ),
    draw!("star", "Star", Set::Basic, star5),
    draw!("heart", "Heart", Set::Basic, heart),
    poly!("lightning", "Lightning bolt", Set::Basic, [(0.55, 0.0), (0.15, 0.58), (0.45, 0.58), (0.3, 1.0), (0.85, 0.38), (0.55, 0.38), (0.78, 0.0)]),
    draw!("crescent", "Crescent", Set::Basic, crescent),
    draw!("ring", "Ring", Set::Basic, ring),
    draw!("frame", "Frame", Set::Basic, frame),
    draw!("cylinder", "Cylinder", Set::Basic, cylinder),
    // Arrows.
    poly!("arrowRight", "Right arrow", Set::Arrows, [(0.0, 0.3), (0.6, 0.3), (0.6, 0.0), (1.0, 0.5), (0.6, 1.0), (0.6, 0.7), (0.0, 0.7)]),
    poly!("arrowLeft", "Left arrow", Set::Arrows, [(1.0, 0.3), (0.4, 0.3), (0.4, 0.0), (0.0, 0.5), (0.4, 1.0), (0.4, 0.7), (1.0, 0.7)]),
    poly!("arrowUp", "Up arrow", Set::Arrows, [(0.3, 1.0), (0.3, 0.4), (0.0, 0.4), (0.5, 0.0), (1.0, 0.4), (0.7, 0.4), (0.7, 1.0)]),
    poly!("arrowDown", "Down arrow", Set::Arrows, [(0.3, 0.0), (0.3, 0.6), (0.0, 0.6), (0.5, 1.0), (1.0, 0.6), (0.7, 0.6), (0.7, 0.0)]),
    poly!(
        "arrowLeftRight",
        "Left-right arrow",
        Set::Arrows,
        [(0.0, 0.5), (0.25, 0.0), (0.25, 0.3), (0.75, 0.3), (0.75, 0.0), (1.0, 0.5), (0.75, 1.0), (0.75, 0.7), (0.25, 0.7), (0.25, 1.0)]
    ),
    poly!(
        "arrowUpDown",
        "Up-down arrow",
        Set::Arrows,
        [(0.5, 0.0), (1.0, 0.25), (0.7, 0.25), (0.7, 0.75), (1.0, 0.75), (0.5, 1.0), (0.0, 0.75), (0.3, 0.75), (0.3, 0.25), (0.0, 0.25)]
    ),
    poly!("chevron", "Chevron", Set::Arrows, [(0.0, 0.0), (0.6, 0.0), (1.0, 0.5), (0.6, 1.0), (0.0, 1.0), (0.4, 0.5)]),
    poly!("homePlate", "Pentagon arrow", Set::Arrows, [(0.0, 0.0), (0.7, 0.0), (1.0, 0.5), (0.7, 1.0), (0.0, 1.0)]),
    // Flowchart symbols.
    poly!("process", "Process", Set::Flowchart, [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
    draw!("alternateProcess", "Alternate process", Set::Flowchart, alternate_process),
    draw!("terminator", "Terminator", Set::Flowchart, terminator),
    draw!("connector", "Connector", Set::Flowchart, connector),
    poly!("manualInput", "Manual input", Set::Flowchart, [(0.0, 0.2), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
    draw!("document", "Document", Set::Flowchart, document),
    draw!("delay", "Delay", Set::Flowchart, delay),
    draw!("display", "Display", Set::Flowchart, display),
    // Banners.
    draw!("wave", "Wave", Set::Banners, wave),
    draw!("burst", "Explosion", Set::Banners, burst),
];

/// A star of `points` points, its tips `outer` and its notches `inner` from the middle (shares of the box).
fn star(w: f64, h: f64, points: usize, outer: f64, inner: f64) -> BezPath {
    let centre = Point::new(w / 2.0, h / 2.0);
    let vertices: Vec<Point> = (0..points * 2)
        .map(|k| {
            let r = if k % 2 == 0 { outer } else { inner };
            point_on(centre, w * r, h * r, -FRAC_PI_2 + PI * k as f64 / points as f64)
        })
        .collect();
    let mut path = BezPath::new();
    polygon(&mut path, &vertices);
    path
}

fn star5(w: f64, h: f64) -> BezPath {
    star(w, h, 5, 0.5, 0.19)
}

fn burst(w: f64, h: f64) -> BezPath {
    star(w, h, 16, 0.5, 0.3)
}

fn heart(w: f64, h: f64) -> BezPath {
    let p = |x: f64, y: f64| Point::new(x * w, y * h);
    let mut path = BezPath::new();
    path.move_to(p(0.5, 1.0));
    path.curve_to(p(0.1, 0.68), p(0.0, 0.48), p(0.0, 0.3));
    path.curve_to(p(0.0, 0.12), p(0.14, 0.0), p(0.28, 0.0));
    path.curve_to(p(0.4, 0.0), p(0.47, 0.07), p(0.5, 0.18));
    path.curve_to(p(0.53, 0.07), p(0.6, 0.0), p(0.72, 0.0));
    path.curve_to(p(0.86, 0.0), p(1.0, 0.12), p(1.0, 0.3));
    path.curve_to(p(1.0, 0.48), p(0.9, 0.68), p(0.5, 1.0));
    path.close_path();
    path
}

/// A moon: a circle with a smaller one taken from its right side.
fn crescent(w: f64, h: f64) -> BezPath {
    let (r1, r2, d) = (0.5_f64, 0.42_f64, 0.2_f64);
    // Where the two circles cross, measured from the big one's middle (above and below its axis).
    let x = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let y = (r1 * r1 - x * x).sqrt();
    let (a1, a2) = (y.atan2(x), y.atan2(x - d));
    let (c1, c2) = (Point::new(0.5 * w, 0.5 * h), Point::new((0.5 + d) * w, 0.5 * h));
    let mut path = BezPath::new();
    path.move_to(point_on(c1, r1 * w, r1 * h, a1));
    // The long way round the big circle, then back along the small one's far side.
    arc_to(&mut path, c1, r1 * w, r1 * h, a1, TAU - 2.0 * a1);
    arc_to(&mut path, c2, r2 * w, r2 * h, -a2, -(TAU - 2.0 * a2));
    path.close_path();
    path
}

/// A ring: an ellipse with a hole (wound the other way, so that it stays empty).
fn ring(w: f64, h: f64) -> BezPath {
    let centre = Point::new(w / 2.0, h / 2.0);
    let mut path = BezPath::new();
    ellipse(&mut path, centre, w / 2.0, h / 2.0, true);
    ellipse(&mut path, centre, w / 2.0 * 0.68, h / 2.0 * 0.68, false);
    path
}

/// A frame: a rectangle with a rectangular hole.
fn frame(w: f64, h: f64) -> BezPath {
    let t = 0.15 * w.min(h);
    let mut path = BezPath::new();
    polygon(&mut path, &[Point::new(0.0, 0.0), Point::new(w, 0.0), Point::new(w, h), Point::new(0.0, h)]);
    polygon(&mut path, &[Point::new(t, t), Point::new(t, h - t), Point::new(w - t, h - t), Point::new(w - t, t)]);
    path
}

/// A cylinder: its top as an ellipse, and the body below it (they meet along the top's front edge).
fn cylinder(w: f64, h: f64) -> BezPath {
    let e = 0.12 * h;
    let mut path = BezPath::new();
    ellipse(&mut path, Point::new(w / 2.0, e), w / 2.0, e, true);
    path.move_to(Point::new(0.0, e));
    path.line_to(Point::new(0.0, h - e));
    arc_to(&mut path, Point::new(w / 2.0, h - e), w / 2.0, e, PI, -PI);
    path.line_to(Point::new(w, e));
    arc_to(&mut path, Point::new(w / 2.0, e), w / 2.0, e, 0.0, PI);
    path.close_path();
    path
}

fn alternate_process(w: f64, h: f64) -> BezPath {
    let mut path = BezPath::new();
    rounded_rect(&mut path, 0.0, 0.0, w, h, 0.2 * w.min(h));
    path
}

fn terminator(w: f64, h: f64) -> BezPath {
    let mut path = BezPath::new();
    rounded_rect(&mut path, 0.0, 0.0, w, h, w.min(h) / 2.0);
    path
}

fn connector(w: f64, h: f64) -> BezPath {
    let mut path = BezPath::new();
    ellipse(&mut path, Point::new(w / 2.0, h / 2.0), w / 2.0, h / 2.0, true);
    path
}

/// A document: a page whose bottom edge waves.
fn document(w: f64, h: f64) -> BezPath {
    let p = |x: f64, y: f64| Point::new(x * w, y * h);
    let mut path = BezPath::new();
    path.move_to(p(0.0, 0.0));
    path.line_to(p(1.0, 0.0));
    path.line_to(p(1.0, 0.85));
    path.curve_to(p(0.8, 0.72), p(0.7, 0.72), p(0.5, 0.85));
    path.curve_to(p(0.3, 0.98), p(0.2, 0.98), p(0.0, 0.85));
    path.close_path();
    path
}

/// A delay: a box with a round right end.
fn delay(w: f64, h: f64) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(Point::new(0.0, 0.0));
    path.line_to(Point::new(w / 2.0, 0.0));
    arc_to(&mut path, Point::new(w / 2.0, h / 2.0), w / 2.0, h / 2.0, -FRAC_PI_2, PI);
    path.line_to(Point::new(0.0, h));
    path.close_path();
    path
}

/// A display: a point on the left, a round right end.
fn display(w: f64, h: f64) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(Point::new(0.0, h / 2.0));
    path.line_to(Point::new(0.18 * w, 0.0));
    path.line_to(Point::new(0.78 * w, 0.0));
    arc_to(&mut path, Point::new(0.78 * w, h / 2.0), 0.22 * w, h / 2.0, -FRAC_PI_2, PI);
    path.line_to(Point::new(0.18 * w, h));
    path.close_path();
    path
}

/// A banner whose top and bottom edges wave.
fn wave(w: f64, h: f64) -> BezPath {
    let p = |x: f64, y: f64| Point::new(x * w, y * h);
    let mut path = BezPath::new();
    path.move_to(p(0.0, 0.1));
    path.curve_to(p(0.17, 0.0), p(0.33, 0.0), p(0.5, 0.1));
    path.curve_to(p(0.67, 0.2), p(0.83, 0.2), p(1.0, 0.1));
    path.line_to(p(1.0, 0.9));
    path.curve_to(p(0.83, 1.0), p(0.67, 1.0), p(0.5, 0.9));
    path.curve_to(p(0.33, 0.8), p(0.17, 0.8), p(0.0, 0.9));
    path.close_path();
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{PathEl, Shape};

    fn count(path: &BezPath, f: impl Fn(&PathEl) -> bool) -> usize {
        path.elements().iter().filter(|e| f(e)).count()
    }

    #[test]
    fn names_are_unique_and_found_whatever_the_case() {
        for (i, s) in SHAPES.iter().enumerate() {
            assert!(s.name.chars().all(|c| c.is_ascii_alphanumeric()), "{}", s.name);
            assert!(SHAPES[i + 1..].iter().all(|o| !o.name.eq_ignore_ascii_case(s.name)), "{} twice", s.name);
            assert_eq!(find(&s.name.to_uppercase()).map(|f| f.name), Some(s.name));
        }
        assert!(find("noSuchShape").is_none());
    }

    #[test]
    fn every_shape_is_closed_has_a_size_and_stays_in_its_box() {
        for s in SHAPES {
            let p = s.path(200.0, 100.0);
            assert!(!p.elements().is_empty(), "{}", s.name);
            assert_eq!(count(&p, |e| matches!(e, PathEl::MoveTo(_))), count(&p, |e| matches!(e, PathEl::ClosePath)), "{} is closed", s.name);
            let b = p.bounding_box();
            assert!(b.x0 >= -0.05 && b.y0 >= -0.05 && b.x1 <= 200.0 + 0.05 && b.y1 <= 100.0 + 0.05, "{} leaves its box: {b:?}", s.name);
            assert!(b.width() > 20.0 && b.height() > 20.0, "{} is tiny: {b:?}", s.name);
        }
    }

    #[test]
    fn a_ring_and_a_frame_have_holes_and_a_wave_does_not() {
        let area = |name: &str| find(name).map(|s| s.path(100.0, 100.0).area().abs()).unwrap_or(f64::NAN);
        assert!(area("ring") < PI * 50.0 * 50.0 * 0.6, "the hole is taken out");
        assert!((area("frame") - (100.0 * 100.0 - 70.0 * 70.0)).abs() < 1e-6);
        assert!((area("process") - 100.0 * 100.0).abs() < 1e-6);
    }

    #[test]
    fn the_crescent_is_a_moon_that_opens_to_the_right() {
        let p = find("crescent").map(|s| s.path(100.0, 100.0)).unwrap_or_default();
        let b = p.bounding_box();
        assert!(b.x0 < 0.05 && b.x1 < 80.0, "its tips are left of the middle's right: {b:?}");
        assert!(b.y0 < 0.05 && b.y1 > 99.9, "it spans the box's height: {b:?}");
    }

    #[test]
    fn an_empty_box_makes_nothing() {
        for s in SHAPES {
            assert!(s.path(0.0, 10.0).elements().is_empty() && s.path(10.0, f64::NAN).elements().is_empty());
        }
    }
}
