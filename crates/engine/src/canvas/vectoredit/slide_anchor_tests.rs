//! Sliding a point along its outline: the geometry in `slide_anchor.rs`.

use figcraft_doc::{Segment, VectorNetwork, Vertex};
use figcraft_geom::kurbo::{CubicBez, ParamCurve};
use figcraft_geom::{Affine, Point};

use super::slide_anchor::{MAX_SLIDE, at_neighbour, axis_hits, grip, point_at, remove_keep_shape, slide, stops, t_at, t_at_unclamped};

const R: f64 = 100.0;

/// The arc of the circle of radius `R` from angle `a` to `b` (degrees) as one cubic.
fn arc(a: f64, b: f64) -> CubicBez {
    let (a, b) = (a.to_radians(), b.to_radians());
    let k = 4.0 / 3.0 * ((b - a) / 4.0).tan() * R;
    let (p0, p3) = (Point::new(R * a.cos(), R * a.sin()), Point::new(R * b.cos(), R * b.sin()));
    let (t0, t3) = ((-a.sin(), a.cos()), (-b.sin(), b.cos()));
    CubicBez::new(p0, Point::new(p0.x + t0.0 * k, p0.y + t0.1 * k), Point::new(p3.x - t3.0 * k, p3.y - t3.1 * k), p3)
}

/// An open chain along the circle with a point at each of `angles` (degrees).
fn arcs(angles: &[f64]) -> VectorNetwork {
    let mut net = VectorNetwork::default();
    for a in angles {
        net.vertices.push(Vertex::new(R * a.to_radians().cos(), R * a.to_radians().sin()));
    }
    for (i, w) in angles.windows(2).enumerate() {
        let c = arc(w[0], w[1]);
        net.segments.push(Segment { a: i, b: i + 1, ta: (c.p1.x - c.p0.x, c.p1.y - c.p0.y), tb: (c.p2.x - c.p3.x, c.p2.y - c.p3.y) });
    }
    net
}

fn angle(p: Point) -> f64 {
    p.y.atan2(p.x).to_degrees()
}

/// How far segment `s` of `net` runs from the circle, at most.
fn off_circle(net: &VectorNetwork, s: usize) -> f64 {
    let c = net.cubic(s).unwrap();
    (0..=40).map(|i| (c.eval(f64::from(i) / 40.0).to_vec2().hypot() - R).abs()).fold(0.0, f64::max)
}

fn on_circle(deg: f64) -> Point {
    Point::new(R * deg.to_radians().cos(), R * deg.to_radians().sin())
}

#[test]
fn a_point_slides_along_a_circle_and_the_outline_stays_on_it() {
    let net = arcs(&[0.0, 45.0, 90.0]);
    let g = grip(&net, 1).unwrap();
    let legs = g.legs(&net, Affine::IDENTITY).unwrap();
    // Towards either end: the point lands there and both segments still run on the circle.
    for target in [67.5, 22.5] {
        let (slid, stray) = slide(&net, &g, t_at(&legs, on_circle(target))).unwrap();
        assert_eq!((slid.vertices.len(), slid.segments.len()), (3, 2), "no point or segment is added or lost");
        assert!((angle(slid.vertices[1].point()) - target).abs() < 0.1, "{target}: {:?}", slid.vertices[1]);
        assert!(stray < 0.05, "{target}: the outline strayed {stray}");
        for s in 0..2 {
            assert!(off_circle(&slid, s) < 0.05, "{target}: segment {s} left the circle by {}", off_circle(&slid, s));
        }
        // The ends stay where they were.
        assert_eq!((slid.vertices[0], slid.vertices[2]), (net.vertices[0], net.vertices[2]));
    }
}

#[test]
fn a_straight_chain_stays_straight() {
    let net = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(200.0, 0.0)], false);
    let g = grip(&net, 1).unwrap();
    let legs = g.legs(&net, Affine::IDENTITY).unwrap();
    let (slid, stray) = slide(&net, &g, t_at(&legs, Point::new(150.0, 0.0))).unwrap();
    assert!((slid.vertices[1].x - 150.0).abs() < 1e-4 && slid.vertices[1].y.abs() < 1e-6, "{:?}", slid.vertices[1]);
    assert!(slid.segments.iter().all(Segment::is_straight), "{:?}", slid.segments);
    assert!(stray < 1e-6, "{stray}");
}

#[test]
fn a_corner_that_slides_is_cut_off_and_the_stray_says_so() {
    let net = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(100.0, 100.0)], false);
    let g = grip(&net, 1).unwrap();
    let legs = g.legs(&net, Affine::IDENTITY).unwrap();
    let (slid, stray) = slide(&net, &g, t_at(&legs, Point::new(100.0, 50.0))).unwrap();
    assert!((slid.vertices[1].x - 100.0).abs() < 1e-6 && (slid.vertices[1].y - 50.0).abs() < 1e-4, "{:?}", slid.vertices[1]);
    // The segment slid onto is still a straight line; the other now has to bend round the old corner.
    assert!(stray > 1.0, "the corner is gone, so the outline moved: {stray}");
    assert_eq!(slid.segments.iter().filter(|s| s.is_straight()).count(), 1);
}

#[test]
fn ends_and_junctions_cannot_slide() {
    let mut net = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(200.0, 0.0)], false);
    assert!(grip(&net, 0).is_none() && grip(&net, 2).is_none(), "the ends of an open chain");
    assert!(grip(&net, 1).is_some());
    assert!(grip(&net, 9).is_none(), "no such point");
    net.vertices.push(Vertex::new(100.0, 80.0));
    net.segments.push(Segment::line(1, 3));
    assert!(grip(&net, 1).is_none(), "three segments meet there");
}

#[test]
fn a_closed_shape_has_no_ends() {
    let net = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(100.0, 100.0), Point::new(0.0, 100.0)], true);
    for v in 0..4 {
        assert!(grip(&net, v).is_some(), "corner {v}");
    }
    // Slide corner 0 along the edge towards corner 1: it stays on the square's outline.
    let g = grip(&net, 0).unwrap();
    let legs = g.legs(&net, Affine::IDENTITY).unwrap();
    let (slid, _) = slide(&net, &g, t_at(&legs, Point::new(40.0, 0.0))).unwrap();
    assert_eq!(slid.segments.len(), 4);
    assert!((slid.vertices[0].x - 40.0).abs() < 1e-4 && slid.vertices[0].y.abs() < 1e-6, "{:?}", slid.vertices[0]);
}

#[test]
fn a_slide_past_the_limit_or_not_a_number_does_nothing() {
    let net = arcs(&[0.0, 45.0, 90.0]);
    let g = grip(&net, 1).unwrap();
    assert!(slide(&net, &g, MAX_SLIDE + 0.01).is_none());
    assert!(slide(&net, &g, -MAX_SLIDE - 0.01).is_none());
    assert!(slide(&net, &g, f64::NAN).is_none());
    assert_eq!(slide(&net, &g, 0.0).unwrap().0, net, "no slide, no change");
}

#[test]
fn a_tangent_stop_is_where_the_outline_runs_at_45_degrees() {
    // A point at 30 degrees on a quarter circle: between it and the end at 90 the tangent is at a
    // multiple of 45 degrees only where the point is at 45 degrees.
    let net = arcs(&[0.0, 30.0, 90.0]);
    let g = grip(&net, 1).unwrap();
    let legs = g.legs(&net, Affine::IDENTITY).unwrap();
    let found = stops(&legs, 0.0, 45.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!((angle(point_at(&legs, found[0])) - 45.0).abs() < 0.3, "{found:?}");
    let (slid, _) = slide(&net, &g, found[0]).unwrap();
    assert!((angle(slid.vertices[1].point()) - 45.0).abs() < 0.3);
    // Turned by 45 degrees the stops move with it.
    assert!(stops(&legs, 45.0, 45.0).len() == 1 && (angle(point_at(&legs, stops(&legs, 45.0, 45.0)[0])) - 45.0).abs() < 0.3);
    // Straight segments have none.
    let line = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 30.0), Point::new(200.0, 0.0)], false);
    let lg = grip(&line, 1).unwrap();
    assert!(stops(&lg.legs(&line, Affine::IDENTITY).unwrap(), 0.0, 45.0).is_empty());
}

#[test]
fn the_outline_crosses_a_line_where_the_axis_hits_say() {
    let net = arcs(&[0.0, 30.0, 90.0]);
    let g = grip(&net, 1).unwrap();
    let legs = g.legs(&net, Affine::IDENTITY).unwrap();
    let hits = axis_hits(&legs, true, 50.0);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!((point_at(&legs, hits[0]).x - 50.0).abs() < 1e-6);
    assert!((angle(point_at(&legs, hits[0])) - 60.0).abs() < 0.3);
    let rows = axis_hits(&legs, false, 20.0);
    assert!(rows.iter().all(|t| (point_at(&legs, *t).y - 20.0).abs() < 1e-6), "{rows:?}");
    assert!(axis_hits(&legs, true, 500.0).is_empty(), "a line far away");
}

#[test]
fn a_vertical_tangency_is_found_and_the_point_lands_on_it() {
    // A point at 30 degrees on a circle with the ends at -30 and 60: going towards -30 the outline
    // passes the place where its tangent is vertical, at 0 degrees (the rightmost point).
    let net = arcs(&[-30.0, 30.0, 60.0]);
    let g = grip(&net, 1).unwrap();
    let legs = g.legs(&net, Affine::IDENTITY).unwrap();
    let found = stops(&legs, 0.0, 90.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(angle(point_at(&legs, found[0])).abs() < 0.3, "{found:?}");
    let (slid, stray) = slide(&net, &g, found[0]).unwrap();
    assert!(angle(slid.vertices[1].point()).abs() < 0.3 && (slid.vertices[1].x - R).abs() < 0.05, "{:?}", slid.vertices[1]);
    assert!(stray < 0.05, "{stray}");
}

#[test]
fn points_are_removed_and_the_outline_stays_on_the_circle() {
    let net = arcs(&[0.0, 30.0, 60.0, 90.0]);
    let (out, stray, n) = remove_keep_shape(&net, &[1]).unwrap();
    assert_eq!((n, out.vertices.len(), out.segments.len()), (1, 3, 2));
    assert!(stray < 0.1, "{stray}");
    for s in 0..2 {
        assert!(off_circle(&out, s) < 0.1, "segment {s}: {}", off_circle(&out, s));
    }
    // Two at once: one segment is left, a single cubic over 90 degrees.
    let (out, _, n) = remove_keep_shape(&net, &[1, 2]).unwrap();
    assert_eq!((n, out.vertices.len(), out.segments.len()), (2, 2, 1));
    assert!(off_circle(&out, 0) < 0.3, "{}", off_circle(&out, 0));
    assert_eq!((out.vertices[0], out.vertices[1]), (net.vertices[0], net.vertices[3]), "the ends stay");
}

#[test]
fn a_straight_chain_loses_a_point_and_stays_straight() {
    let net = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(200.0, 0.0)], false);
    let (out, stray, n) = remove_keep_shape(&net, &[1]).unwrap();
    assert_eq!((n, out.vertices.len(), out.segments.len()), (1, 2, 1));
    assert!(out.segments[0].is_straight() && stray < 1e-6, "{:?} {stray}", out.segments);
}

#[test]
fn ends_and_junctions_are_not_removed_and_a_corner_reports_its_stray() {
    let mut net = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(200.0, 0.0)], false);
    assert!(remove_keep_shape(&net, &[0]).is_none() && remove_keep_shape(&net, &[2]).is_none(), "the ends");
    assert!(remove_keep_shape(&net, &[9]).is_none(), "no such point");
    net.vertices.push(Vertex::new(100.0, 80.0));
    net.segments.push(Segment::line(1, 3));
    assert!(remove_keep_shape(&net, &[1]).is_none(), "three segments meet there");
    // A corner of a square can go, but the shape changes, which the stray shows; the region stays valid.
    let square = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(100.0, 100.0), Point::new(0.0, 100.0)], true);
    let (out, stray, n) = remove_keep_shape(&square, &[1]).unwrap();
    assert_eq!((n, out.vertices.len(), out.segments.len()), (1, 3, 3));
    assert!(stray > 1.0, "{stray}");
    assert!(out.regions.iter().all(|r| r.loops.iter().flatten().all(|i| *i < out.segments.len())), "{:?}", out.regions);
}

#[test]
fn the_neighbour_is_reached_only_near_its_end() {
    let net = VectorNetwork::from_points(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(200.0, 0.0)], false);
    let g = grip(&net, 1).unwrap();
    let legs = g.legs(&net, Affine::IDENTITY).unwrap();
    let near_end = t_at_unclamped(&legs, Point::new(198.0, 3.0));
    assert!(near_end.abs() > 0.95 && at_neighbour(&legs, near_end, 6.0), "{near_end}");
    assert!(!at_neighbour(&legs, t_at_unclamped(&legs, Point::new(150.0, 0.0)), 6.0), "halfway along");
    assert!(!at_neighbour(&legs, t_at_unclamped(&legs, Point::new(100.0, 0.0)), 6.0), "on the point itself");
    assert!(!at_neighbour(&legs, t_at_unclamped(&legs, Point::new(180.0, 0.0)), 6.0), "20 away is not near");
    // The merge is the point removed, the outline kept.
    let (merged, _, n) = remove_keep_shape(&net, &[1]).unwrap();
    assert_eq!((n, merged.vertices.len(), merged.segments.len()), (1, 2, 1));
}

#[test]
fn the_slide_is_the_same_in_any_space() {
    // The page space is the network's space stretched: the same place has the same slide.
    let net = arcs(&[0.0, 45.0, 90.0]);
    let g = grip(&net, 1).unwrap();
    let world = Affine::scale_non_uniform(2.0, 0.5) * Affine::translate((30.0, -10.0));
    let (local, page) = (g.legs(&net, Affine::IDENTITY).unwrap(), g.legs(&net, world).unwrap());
    let want = on_circle(60.0);
    let (a, b) = (t_at(&local, want), t_at(&page, world * want));
    assert!((a - b).abs() < 1e-4, "{a} vs {b}");
    assert!(g.fits(&net));
    assert!(!g.fits(&arcs(&[0.0, 45.0])), "a network without the point's two segments");
}
