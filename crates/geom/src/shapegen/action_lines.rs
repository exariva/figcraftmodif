//! Action lines: the lines that mark speed or a blow, drawn as one path. They run side by side
//! (parallel) or as rays round an empty middle (radial), as thin open lines or as filled strokes with
//! square, pointed or doubly pointed ends. Lengths, widths and spacing vary at random from a seed.
//! Follows TraceDraw's Action Lines (tracedraw/tracedraw, MIT OR Apache-2.0).

use kurbo::{Affine, BezPath, Point, Vec2};
use std::f64::consts::TAU;

use super::rng::Rng;

/// The most lines one drawing has.
pub const MAX_LINES: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Lines side by side, across the box.
    Parallel,
    /// Rays out from the middle.
    Radial,
}

/// How a filled line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    Square,
    /// A point at the start (the middle, for radial lines) and the full width at the far end.
    Pointed,
    /// A point at both ends, widest in the middle.
    Both,
}

/// Where parallel lines end (their far end has the full width; the thin end points away from it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
    /// Centred on the box: pointed lines come out pointed at both ends.
    Centre,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActionLines {
    pub kind: Kind,
    /// How many lines (1 to [`MAX_LINES`]).
    pub lines: usize,
    /// 0 to 1: how much shorter than the longest a line may come out (0: all as long as the box, or
    /// reaching its edge).
    pub length: f64,
    /// 0 to 0.9, radial: the empty middle as a share of the radius.
    pub middle: f64,
    /// A line's width where it is widest, in the box's units; 0 draws thin open lines.
    pub thickness: f64,
    /// 0 to 1: how much thinner a line may come out.
    pub thickness_variation: f64,
    pub ends: Ends,
    /// 0 to 1: how far a line may stray from even spacing, as a share of a step.
    pub spacing: f64,
    /// Degrees. Parallel lines turn about the box's middle; radial lines' first direction.
    pub angle: f64,
    /// Radial: reach the box's ellipse rather than the circle in it.
    pub oval: bool,
    pub side: Side,
    pub seed: u64,
}

impl Default for ActionLines {
    fn default() -> Self {
        Self {
            kind: Kind::Parallel,
            lines: 12,
            length: 0.7,
            middle: 0.3,
            thickness: 0.0,
            thickness_variation: 0.5,
            ends: Ends::Pointed,
            spacing: 0.0,
            angle: 0.0,
            oval: false,
            side: Side::Right,
            seed: 1,
        }
    }
}

fn share(v: f64, most: f64) -> f64 {
    if v.is_finite() { v.clamp(0.0, most) } else { 0.0 }
}

/// One line from `from` to `to`, `thickness` wide at its widest. Thin (0) it is an open segment.
fn push_line(path: &mut BezPath, from: Point, to: Point, thickness: f64, ends: Ends) {
    if thickness <= 0.0 {
        path.move_to(from);
        path.line_to(to);
        return;
    }
    let d = to - from;
    let len = d.hypot();
    if len < 1e-9 {
        return;
    }
    // Half the width, sideways to the line.
    let side = Vec2::new(-d.y, d.x) * (thickness / 2.0 / len);
    let mid = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    let points: Vec<Point> = match ends {
        Ends::Square => vec![from + side, to + side, to - side, from - side],
        Ends::Pointed => vec![from, to + side, to - side],
        Ends::Both => vec![from, mid + side, to, mid - side],
    };
    super::util::polygon(path, &points);
}

/// The lines in a `width` x `height` box (top left at the origin).
pub fn action_lines(width: f64, height: f64, a: &ActionLines) -> BezPath {
    let mut path = BezPath::new();
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return path;
    }
    let n = a.lines.clamp(1, MAX_LINES);
    let (length, middle, spacing) = (share(a.length, 1.0), share(a.middle, 0.9), share(a.spacing, 1.0));
    let variation = share(a.thickness_variation, 1.0);
    let widest = share(a.thickness, width.max(height));
    let ends = if a.side == Side::Centre && a.kind == Kind::Parallel && a.ends == Ends::Pointed { Ends::Both } else { a.ends };
    let centre = Point::new(width / 2.0, height / 2.0);
    let mut rng = Rng::new(a.seed);
    for i in 0..n {
        // The same three numbers for every line, so that changing one setting keeps the others' lines.
        let (u_length, u_width, u_stray) = (rng.unit(), rng.unit(), rng.unit());
        let thickness = widest * (1.0 - variation * u_width);
        match a.kind {
            Kind::Parallel => {
                let y = height / n as f64 * (i as f64 + 0.5 + (u_stray - 0.5) * spacing);
                let len = width * (1.0 - length * u_length);
                // From the thin end to the far end.
                let (x0, x1) = match a.side {
                    Side::Right => (width - len, width),
                    Side::Left => (len, 0.0),
                    Side::Centre => ((width - len) / 2.0, (width + len) / 2.0),
                };
                push_line(&mut path, Point::new(x0, y), Point::new(x1, y), thickness, ends);
            }
            Kind::Radial => {
                let (rx, ry) = if a.oval {
                    (width / 2.0, height / 2.0)
                } else {
                    let r = width.min(height) / 2.0;
                    (r, r)
                };
                let angle = if a.angle.is_finite() { a.angle.to_radians() } else { 0.0 };
                let theta = angle + TAU * (i as f64 + (u_stray - 0.5) * spacing) / n as f64;
                let (c, s) = (theta.cos(), theta.sin());
                // How far from the middle the circle or oval is in this direction.
                let reach = rx * ry / (ry * c).hypot(rx * s);
                let inner = reach * middle;
                let start = inner + (reach - inner) * length * u_length;
                let dir = Vec2::new(c, s);
                push_line(&mut path, centre + dir * start, centre + dir * reach, thickness, ends);
            }
        }
    }
    if a.kind == Kind::Parallel && a.angle.is_finite() && a.angle != 0.0 {
        let turn = Affine::translate(centre.to_vec2()) * Affine::rotate(a.angle.to_radians()) * Affine::translate(-centre.to_vec2());
        path.apply_affine(turn);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{PathEl, Shape};

    fn thin(kind: Kind) -> ActionLines {
        ActionLines { kind, lines: 20, length: 0.5, ..ActionLines::default() }
    }

    fn count(path: &BezPath, f: impl Fn(&PathEl) -> bool) -> usize {
        path.elements().iter().filter(|e| f(e)).count()
    }

    #[test]
    fn the_same_settings_give_the_same_lines_and_a_seed_gives_others() {
        let a = action_lines(200.0, 100.0, &thin(Kind::Parallel));
        assert_eq!(a.to_svg(), action_lines(200.0, 100.0, &thin(Kind::Parallel)).to_svg());
        let other = ActionLines { seed: 2, ..thin(Kind::Parallel) };
        assert_ne!(a.to_svg(), action_lines(200.0, 100.0, &other).to_svg());
    }

    #[test]
    fn thin_lines_are_one_open_segment_each() {
        for kind in [Kind::Parallel, Kind::Radial] {
            let p = action_lines(200.0, 100.0, &thin(kind));
            assert_eq!(count(&p, |e| matches!(e, PathEl::MoveTo(_))), 20);
            assert_eq!(count(&p, |e| matches!(e, PathEl::LineTo(_))), 20);
            assert_eq!(count(&p, |e| matches!(e, PathEl::ClosePath)), 0);
        }
    }

    #[test]
    fn parallel_lines_end_at_the_side_they_come_from() {
        let ends_at = |side, f: &dyn Fn(Point) -> bool| {
            let a = ActionLines { side, ..thin(Kind::Parallel) };
            action_lines(200.0, 100.0, &a).elements().iter().filter_map(|e| if let PathEl::LineTo(p) = e { Some(*p) } else { None }).all(f)
        };
        assert!(ends_at(Side::Right, &|p| p.x == 200.0));
        assert!(ends_at(Side::Left, &|p| p.x == 0.0));
        // Centred lines run from x to the mirror image of x about the middle.
        let c = ActionLines { side: Side::Centre, ..thin(Kind::Parallel) };
        let p = action_lines(200.0, 100.0, &c);
        let xs: Vec<f64> = p.elements().iter().filter_map(|e| if let PathEl::MoveTo(q) | PathEl::LineTo(q) = e { Some(q.x) } else { None }).collect();
        assert!(xs.chunks(2).all(|w| ((w[0] + w[1]) / 2.0 - 100.0).abs() < 1e-9));
    }

    #[test]
    fn no_shortening_makes_every_line_as_long_as_the_box() {
        let a = ActionLines { length: 0.0, ..thin(Kind::Parallel) };
        let b = action_lines(200.0, 100.0, &a).bounding_box();
        assert_eq!((b.x0, b.x1), (0.0, 200.0));
    }

    #[test]
    fn radial_lines_leave_the_middle_empty_and_reach_the_circle_or_the_oval() {
        let a = ActionLines { middle: 0.4, ..thin(Kind::Radial) };
        let p = action_lines(200.0, 100.0, &a);
        let mid = Point::new(100.0, 50.0);
        let pts: Vec<Point> =
            p.elements().iter().filter_map(|e| if let PathEl::MoveTo(q) | PathEl::LineTo(q) = e { Some(*q) } else { None }).collect();
        assert!(pts.iter().all(|q| q.distance(mid) >= 0.4 * 50.0 - 1e-9), "nothing nearer than the empty middle");
        assert!(pts.chunks(2).all(|w| (w[1].distance(mid) - 50.0).abs() < 1e-9), "the circle in the box");
        let oval = ActionLines { oval: true, ..a };
        let q = action_lines(200.0, 100.0, &oval);
        let ends: Vec<Point> = q.elements().iter().filter_map(|e| if let PathEl::LineTo(r) = e { Some(*r) } else { None }).collect();
        assert!(ends.iter().all(|r| (((r.x - 100.0) / 100.0).powi(2) + ((r.y - 50.0) / 50.0).powi(2) - 1.0).abs() < 1e-9), "the box's ellipse");
    }

    #[test]
    fn a_square_stroke_has_twice_the_area_of_a_pointed_one() {
        let base = ActionLines { lines: 5, length: 0.0, thickness: 4.0, thickness_variation: 0.0, ..ActionLines::default() };
        let area = |ends| action_lines(100.0, 100.0, &ActionLines { ends, ..base }).area().abs();
        assert!((area(Ends::Square) - 2.0 * area(Ends::Pointed)).abs() < 1e-6);
        assert!((area(Ends::Both) - area(Ends::Pointed)).abs() < 1e-6, "two points, the same area");
    }

    #[test]
    fn the_angle_turns_parallel_lines_about_the_middle() {
        let one = ActionLines { lines: 1, length: 0.0, angle: 90.0, ..ActionLines::default() };
        let b = action_lines(100.0, 50.0, &one).bounding_box();
        assert!(b.width() < 1e-9 && (b.height() - 100.0).abs() < 1e-9, "{b:?}");
        assert!((b.x0 - 50.0).abs() < 1e-9, "about the box's middle");
    }

    #[test]
    fn nothing_is_drawn_in_an_empty_or_unreal_box() {
        for (w, h) in [(0.0, 10.0), (10.0, -1.0), (f64::NAN, 10.0)] {
            assert!(action_lines(w, h, &ActionLines::default()).elements().is_empty());
        }
    }
}
