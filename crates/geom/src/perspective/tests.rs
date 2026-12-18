use super::*;

fn near(a: Point, b: Point) -> bool {
    a.distance(b) < 1e-6
}

fn square() -> Rect {
    Rect::new(0.0, 0.0, 100.0, 100.0)
}

/// The square with its top edge pulled in to half its length: a symmetric trapezoid.
fn trapezoid() -> [Point; 4] {
    narrowed(square(), Edge::Top, 0.5, 0.0)
}

#[test]
fn the_rectangle_itself_changes_nothing() {
    let r = square();
    let q = [Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(100.0, 100.0), Point::new(0.0, 100.0)];
    let m = Perspective::new(r, q).map(|m| (m.is_affine(), m));
    let Some((affine, m)) = m else { panic!("the identity quad is valid") };
    assert!(affine);
    for p in [Point::new(0.0, 0.0), Point::new(30.0, 70.0), Point::new(100.0, 100.0)] {
        assert!(m.map(p).is_some_and(|q| near(q, p)));
    }
}

#[test]
fn the_four_corners_land_on_the_four_corners() {
    let q = trapezoid();
    let Some(m) = Perspective::new(square(), q) else { panic!("a trapezoid is valid") };
    assert!(!m.is_affine());
    let corners = [Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(100.0, 100.0), Point::new(0.0, 100.0)];
    for (c, want) in corners.into_iter().zip(q) {
        assert!(m.map(c).is_some_and(|got| near(got, want)), "{c:?}");
    }
}

#[test]
fn a_trapezoid_keeps_the_centre_line_and_squeezes_the_far_half() {
    let Some(m) = Perspective::new(square(), trapezoid()) else { panic!("valid") };
    // The centre of the square lands on the centre line, nearer the narrow (far) edge.
    let centre = m.map(Point::new(50.0, 50.0));
    assert!(centre.is_some_and(|c| (c.x - 50.0).abs() < 1e-6 && (c.y - 100.0 / 3.0).abs() < 1e-6), "{centre:?}");
    // A horizontal line stays horizontal.
    let (l, r) = (m.map(Point::new(0.0, 50.0)), m.map(Point::new(100.0, 50.0)));
    assert!(matches!((l, r), (Some(l), Some(r)) if (l.y - r.y).abs() < 1e-6));
}

#[test]
fn a_straight_line_stays_straight() {
    let Some(m) = Perspective::new(square(), narrowed(square(), Edge::Left, 0.4, 0.1)) else { panic!("valid") };
    let at = |t: f64| m.map(Point::new(10.0 + 80.0 * t, 20.0 + 60.0 * t));
    let (Some(a), Some(b), Some(c)) = (at(0.0), at(0.5), at(1.0)) else { panic!("inside the rectangle") };
    // The middle point is on the line through the ends.
    assert!((b - a).cross(c - a).abs() < 1e-6);
}

#[test]
fn a_parallelogram_is_a_plain_skew() {
    let q = [Point::new(20.0, 0.0), Point::new(120.0, 0.0), Point::new(100.0, 100.0), Point::new(0.0, 100.0)];
    let Some(m) = Perspective::new(square(), q) else { panic!("valid") };
    assert!(m.is_affine());
    assert!(m.map(Point::new(50.0, 50.0)).is_some_and(|c| near(c, Point::new(60.0, 50.0))));
}

#[test]
fn a_folded_or_flat_quad_or_an_empty_rectangle_is_refused() {
    let r = square();
    // A bow tie.
    let bow = [Point::new(0.0, 0.0), Point::new(100.0, 100.0), Point::new(100.0, 0.0), Point::new(0.0, 100.0)];
    assert!(Perspective::new(r, bow).is_none());
    // A dent: one corner pushed inside.
    let dent = [Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(20.0, 20.0), Point::new(0.0, 100.0)];
    assert!(Perspective::new(r, dent).is_none());
    // All on a line.
    let flat = [Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(20.0, 0.0), Point::new(30.0, 0.0)];
    assert!(Perspective::new(r, flat).is_none());
    // A rectangle with no height.
    assert!(Perspective::new(Rect::new(0.0, 0.0, 100.0, 0.0), trapezoid()).is_none());
}

#[test]
fn narrowed_pulls_the_named_edge_in_and_slides_it() {
    let r = Rect::new(0.0, 0.0, 200.0, 100.0);
    let top = narrowed(r, Edge::Top, 0.5, 0.0);
    assert!(near(top[0], Point::new(50.0, 0.0)) && near(top[1], Point::new(150.0, 0.0)));
    assert!(near(top[2], Point::new(200.0, 100.0)) && near(top[3], Point::new(0.0, 100.0)));
    let bottom = narrowed(r, Edge::Bottom, 0.5, 0.0);
    assert!(near(bottom[3], Point::new(50.0, 100.0)) && near(bottom[2], Point::new(150.0, 100.0)));
    let left = narrowed(r, Edge::Left, 0.5, 0.0);
    assert!(near(left[0], Point::new(0.0, 25.0)) && near(left[3], Point::new(0.0, 75.0)));
    let right = narrowed(r, Edge::Right, 0.5, 0.0);
    assert!(near(right[1], Point::new(200.0, 25.0)) && near(right[2], Point::new(200.0, 75.0)));
    // Slide moves both ends of the edge the same way (a fraction of its length).
    let slid = narrowed(r, Edge::Top, 0.0, 0.25);
    assert!(near(slid[0], Point::new(50.0, 0.0)) && near(slid[1], Point::new(250.0, 0.0)));
}

#[test]
fn bad_numbers_are_kept_in_range() {
    let r = square();
    let q = narrowed(r, Edge::Top, f64::NAN, f64::INFINITY);
    assert!(near(q[0], Point::new(0.0, 0.0)) && near(q[1], Point::new(100.0, 0.0)));
    // An amount past the limit stops at 95 percent, so the quad never collapses.
    let q = narrowed(r, Edge::Top, 5.0, 0.0);
    assert!((q[1].x - q[0].x - 5.0).abs() < 1e-9);
}
