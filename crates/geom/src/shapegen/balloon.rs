//! Speech balloons: a speech balloon (an ellipse with a tail), a thought cloud (bumps, with bubbles
//! trailing to the tip), a shout (a burst with a tail) and a caption (a rounded box with a tail).
//! The parts come back apart: a tail overlaps its body, and joining them into one outline is the
//! caller's (it has the path operations). Follows TraceDraw's Speech Balloon (tracedraw/tracedraw,
//! MIT OR Apache-2.0).

use kurbo::{BezPath, PathEl, Point, Vec2};
use std::f64::consts::{FRAC_PI_2, TAU};

use super::util::{ellipse, point_on, polygon, rounded_rect};
use crate::arc_through::arc_through;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Speech,
    Thought,
    Shout,
    Caption,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balloon {
    pub style: Style,
    /// Where the tail points (in the balloon's box coordinates).
    pub tip: Point,
    /// 0.05 to 1: how wide the tail is where it starts, as a share of the box's shorter side.
    pub tail_width: f64,
    /// -1 to 1: how far the tail bows sideways, as a share of 0.35 of its length.
    pub bend: f64,
}

impl Balloon {
    pub fn new(style: Style, tip: Point) -> Self {
        Self { style, tip, tail_width: 0.25, bend: 0.0 }
    }
}

/// What a balloon is made of.
#[derive(Clone, Debug)]
pub struct Parts {
    pub body: BezPath,
    /// The tail (speech, shout and caption), when the tip is outside the body. It starts inside the
    /// body, so that joining it to the body leaves no gap.
    pub tail: Option<BezPath>,
    /// The bubbles that trail from a thought cloud to the tip, nearest first.
    pub bubbles: Vec<BezPath>,
}

/// How many bumps make a thought cloud.
const CLOUD_BUMPS: usize = 11;
/// How far out the points of a cloud lie (a share of the box's half size).
const CLOUD_RING: f64 = 0.80;
/// How far out the cloud reaches at its bumps' tops.
const CLOUD_REACH: f64 = 0.92;
/// Points a shout's burst has (every other one a notch).
const BURST_POINTS: usize = 32;

fn fract(v: f64) -> f64 {
    v - v.floor()
}

/// The balloon in a `width` x `height` box (top left at the origin), pointing at `b.tip`.
pub fn balloon(width: f64, height: f64, b: &Balloon) -> Parts {
    let mut parts = Parts { body: BezPath::new(), tail: None, bubbles: Vec::new() };
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 && b.tip.x.is_finite() && b.tip.y.is_finite()) {
        return parts;
    }
    let (hx, hy) = (width / 2.0, height / 2.0);
    let centre = Point::new(hx, hy);
    match b.style {
        Style::Speech => ellipse(&mut parts.body, centre, hx, hy, true),
        Style::Caption => rounded_rect(&mut parts.body, 0.0, 0.0, width, height, 0.2 * width.min(height)),
        Style::Shout => {
            let points: Vec<Point> = (0..BURST_POINTS)
                .map(|k| {
                    let f =
                        if k % 2 == 0 { 0.83 + 0.17 * fract(k as f64 * 0.618_033_988_7) } else { 0.72 + 0.08 * fract(k as f64 * 0.414_213_562_4) };
                    point_on(centre, hx * f, hy * f, -FRAC_PI_2 + TAU * k as f64 / BURST_POINTS as f64)
                })
                .collect();
            polygon(&mut parts.body, &points);
        }
        Style::Thought => parts.body = cloud(centre, hx, hy),
    }
    let inside = match b.style {
        Style::Caption => b.tip.x > 0.0 && b.tip.x < width && b.tip.y > 0.0 && b.tip.y < height,
        _ => ((b.tip.x - hx) / hx).powi(2) + ((b.tip.y - hy) / hy).powi(2) < 1.0,
    };
    if inside {
        return parts;
    }
    let toward = b.tip - centre;
    let length = toward.hypot();
    if length < 1e-9 {
        return parts;
    }
    let dir = toward / length;
    if b.style == Style::Thought {
        // Where the cloud's edge is in the tip's direction, then three bubbles shrinking toward the tip.
        let reach = CLOUD_REACH * hx * hy / (hy * dir.x).hypot(hx * dir.y);
        let rim = centre + dir * reach;
        let small = width.min(height);
        for (along, share) in [(0.30, 0.16), (0.62, 0.11), (0.92, 0.07)] {
            let mut bubble = BezPath::new();
            let at = rim + (b.tip - rim) * along;
            ellipse(&mut bubble, at, share * small, share * small, true);
            parts.bubbles.push(bubble);
        }
        return parts;
    }
    // The tail: two curves from either side of the middle (inside the body) to the tip.
    let across = Vec2::new(-dir.y, dir.x);
    let half = b.tail_width.clamp(0.05, 1.0) * width.min(height) / 2.0;
    let bow = across * (b.bend.clamp(-1.0, 1.0) * 0.35 * length);
    let (left, right) = (centre + across * half, centre - across * half);
    let mut tail = BezPath::new();
    tail.move_to(left);
    tail.curve_to(left + (b.tip - left) / 3.0 + bow, left + (b.tip - left) * (2.0 / 3.0) + bow, b.tip);
    tail.curve_to(right + (b.tip - right) * (2.0 / 3.0) + bow, right + (b.tip - right) / 3.0 + bow, right);
    tail.close_path();
    parts.tail = Some(tail);
    parts
}

/// A cloud of bumps about `centre`: round arcs between points on an ellipse, each bulging outward.
fn cloud(centre: Point, hx: f64, hy: f64) -> BezPath {
    let ring: Vec<Point> =
        (0..CLOUD_BUMPS).map(|k| point_on(centre, CLOUD_RING * hx, CLOUD_RING * hy, -FRAC_PI_2 + TAU * k as f64 / CLOUD_BUMPS as f64)).collect();
    let mut path = BezPath::new();
    path.move_to(ring[0]);
    for (k, &from) in ring.iter().enumerate() {
        let to = ring[(k + 1) % CLOUD_BUMPS];
        let mid = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
        let out = mid - centre;
        let chord = (to - from).hypot();
        let top = if out.hypot() > 1e-9 { mid + out / out.hypot() * (0.25 * chord) } else { mid };
        match arc_through(from, to, top) {
            Some(arc) => {
                for el in arc.path().elements() {
                    if let PathEl::CurveTo(a, b, c) = el {
                        path.curve_to(*a, *b, *c);
                    }
                }
            }
            None => path.line_to(to),
        }
    }
    path.close_path();
    path
}

// (tests)
#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Shape;

    fn count(path: &BezPath, f: impl Fn(&PathEl) -> bool) -> usize {
        path.elements().iter().filter(|e| f(e)).count()
    }

    fn closed(path: &BezPath) -> bool {
        count(path, |e| matches!(e, PathEl::MoveTo(_))) == count(path, |e| matches!(e, PathEl::ClosePath))
    }

    #[test]
    fn a_speech_balloon_has_a_tail_that_reaches_the_tip() {
        let tip = Point::new(40.0, 160.0);
        let p = balloon(200.0, 100.0, &Balloon::new(Style::Speech, tip));
        let tail = p.tail.expect("the tip is outside the body");
        assert!(p.bubbles.is_empty() && closed(&p.body) && closed(&tail));
        let b = tail.bounding_box();
        assert!((b.y1 - 160.0).abs() < 1e-9 && b.x0 <= 40.0 && b.x1 >= 40.0, "{b:?}");
        let body = p.body.bounding_box();
        assert!(body.x0 >= -0.05 && body.y0 >= -0.05 && body.x1 <= 200.0 + 0.05 && body.y1 <= 100.0 + 0.05);
    }

    #[test]
    fn a_tip_inside_the_body_makes_no_tail_and_every_style_draws_a_closed_body() {
        for style in [Style::Speech, Style::Thought, Style::Shout, Style::Caption] {
            let p = balloon(200.0, 100.0, &Balloon::new(style, Point::new(100.0, 50.0)));
            assert!(p.tail.is_none() && p.bubbles.is_empty(), "{style:?}");
            assert!(closed(&p.body) && !p.body.elements().is_empty(), "{style:?}");
            let b = p.body.bounding_box();
            assert!(b.x0 >= -0.05 && b.y0 >= -0.05 && b.x1 <= 200.0 + 0.05 && b.y1 <= 100.0 + 0.05, "{style:?} {b:?}");
        }
    }

    #[test]
    fn a_thought_cloud_trails_three_shrinking_bubbles_to_the_tip_and_has_no_tail() {
        let tip = Point::new(100.0, 220.0);
        let p = balloon(200.0, 100.0, &Balloon::new(Style::Thought, tip));
        assert!(p.tail.is_none());
        assert_eq!(p.bubbles.len(), 3);
        let radius = |b: &BezPath| b.bounding_box().width() / 2.0;
        assert!(radius(&p.bubbles[0]) > radius(&p.bubbles[1]) && radius(&p.bubbles[1]) > radius(&p.bubbles[2]));
        let last = p.bubbles[2].bounding_box().center();
        assert!(last.distance(tip) < 0.1 * 120.0, "the last bubble is by the tip: {last:?}");
    }

    #[test]
    fn a_shout_is_a_burst_of_straight_sides() {
        let p = balloon(200.0, 100.0, &Balloon::new(Style::Shout, Point::new(100.0, 50.0)));
        assert_eq!(count(&p.body, |e| matches!(e, PathEl::MoveTo(_) | PathEl::LineTo(_))), BURST_POINTS);
    }

    #[test]
    fn the_bend_bows_the_tail_sideways() {
        let tip = Point::new(100.0, 200.0);
        let straight = balloon(200.0, 100.0, &Balloon::new(Style::Speech, tip)).tail.unwrap().bounding_box();
        let bent = balloon(200.0, 100.0, &Balloon { bend: 1.0, ..Balloon::new(Style::Speech, tip) }).tail.unwrap().bounding_box();
        assert!((bent.x0 - straight.x0).abs() > 1.0 || (bent.x1 - straight.x1).abs() > 1.0);
    }

    #[test]
    fn an_empty_box_or_a_bad_tip_makes_nothing() {
        assert!(balloon(0.0, 10.0, &Balloon::new(Style::Speech, Point::ORIGIN)).body.elements().is_empty());
        assert!(balloon(10.0, 10.0, &Balloon::new(Style::Speech, Point::new(f64::NAN, 0.0))).body.elements().is_empty());
    }
}
