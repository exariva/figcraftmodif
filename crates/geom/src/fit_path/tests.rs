use std::f64::consts::FRAC_PI_2;

use super::*;

fn near(a: Point, b: Point) -> bool {
    a.distance(b) < 1e-6
}

/// A box `w` by `h` centred at (`x`, `y`), not turned.
fn item(id: u64, x: f64, y: f64, w: f64, h: f64) -> Item {
    Item { id, centre: Point::new(x, y), w, h, turned_back_w: w, turned_back_h: h, init: 0.0 }
}

fn line(a: (f64, f64), b: (f64, f64)) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}

fn square() -> BezPath {
    let mut p = BezPath::new();
    p.move_to((0.0, 0.0));
    p.line_to((100.0, 0.0));
    p.line_to((100.0, 100.0));
    p.line_to((0.0, 100.0));
    p.close_path();
    p
}

fn targets(places: &[Place]) -> Vec<Point> {
    places.iter().map(|p| p.target).collect()
}

fn ten() -> [Item; 1] {
    [item(1, 0.0, 0.0, 10.0, 10.0)]
}

#[test]
fn evenly_by_centres_spreads_the_objects_from_end_to_end() {
    let items = [item(1, 0.0, 0.0, 10.0, 10.0), item(2, 0.0, 0.0, 10.0, 10.0), item(3, 0.0, 0.0, 10.0, 10.0)];
    let t = targets(&layout(&line((0.0, 0.0), (100.0, 0.0)), &items, &Settings::default()));
    assert_eq!(t.len(), 3);
    assert!(near(t[0], Point::new(0.0, 0.0)) && near(t[1], Point::new(50.0, 0.0)) && near(t[2], Point::new(100.0, 0.0)));
}

#[test]
fn one_object_goes_to_the_middle() {
    let t = targets(&layout(&line((0.0, 0.0), (100.0, 0.0)), &ten(), &Settings::default()));
    assert!(near(t[0], Point::new(50.0, 0.0)));
}

#[test]
fn a_closed_path_is_walked_all_the_way_round() {
    let items: Vec<Item> = (0..4).map(|i| item(i, 0.0, 0.0, 10.0, 10.0)).collect();
    let t = targets(&layout(&square(), &items, &Settings::default()));
    let want = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
    assert_eq!(t.len(), 4);
    for (got, w) in t.iter().zip(want) {
        assert!(near(*got, Point::new(w.0, w.1)), "{got:?} vs {w:?}");
    }
}

#[test]
fn a_fixed_distance_steps_from_the_start_and_numbers_make_copies() {
    let s = Settings { spacing: Spacing::Fixed, distance: 20.0, copies: Copies::Number, count: 4, ..Settings::default() };
    let t = targets(&layout(&line((0.0, 0.0), (100.0, 0.0)), &ten(), &s));
    let xs: Vec<f64> = t.iter().map(|p| p.x).collect();
    assert_eq!(xs, vec![0.0, 20.0, 40.0, 60.0]);
}

#[test]
fn a_fixed_row_can_sit_in_the_middle_or_at_the_end() {
    let path = line((0.0, 0.0), (100.0, 0.0));
    let at = |place_at| {
        let s = Settings { spacing: Spacing::Fixed, distance: 20.0, copies: Copies::Number, count: 3, place_at, ..Settings::default() };
        targets(&layout(&path, &ten(), &s)).iter().map(|p| p.x).collect::<Vec<_>>()
    };
    assert_eq!(at(PlaceAt::Middle), vec![30.0, 50.0, 70.0]);
    assert_eq!(at(PlaceAt::End), vec![60.0, 80.0, 100.0]);
}

#[test]
fn filling_the_path_places_as_many_as_fit() {
    let s = Settings { spacing: Spacing::Fixed, distance: 30.0, copies: Copies::Fill, ..Settings::default() };
    // 100 / 30 = 3, plus the first: 0, 30, 60, 90.
    assert_eq!(layout(&line((0.0, 0.0), (100.0, 0.0)), &ten(), &s).len(), 4);
    // Round a closed path of 400 the same objects fit 13 times (400 / 30), the last one short of the first.
    assert_eq!(layout(&square(), &ten(), &s).len(), 13);
}

#[test]
fn measuring_between_edges_lets_the_objects_touch_the_ends() {
    let items = [item(1, 0.0, 0.0, 10.0, 10.0), item(2, 0.0, 0.0, 10.0, 10.0)];
    let s = Settings { between: Between::Edges, ..Settings::default() };
    let xs: Vec<f64> = targets(&layout(&line((0.0, 0.0), (100.0, 0.0)), &items, &s)).iter().map(|p| p.x).collect();
    assert_eq!(xs, vec![5.0, 95.0]);
}

#[test]
fn above_and_below_move_the_object_off_the_path_by_half_its_height_and_the_offset() {
    let path = line((0.0, 0.0), (100.0, 0.0));
    let place = |placement, offset| {
        let s = Settings { placement, offset, ..Settings::default() };
        layout(&path, &ten(), &s)[0].target
    };
    // The page's y grows downward, so above a path drawn left to right is a smaller y.
    assert!(near(place(Placement::Above, 0.0), Point::new(50.0, -5.0)));
    assert!(near(place(Placement::Above, 3.0), Point::new(50.0, -8.0)));
    assert!(near(place(Placement::Below, 0.0), Point::new(50.0, 5.0)));
}

#[test]
fn following_the_path_turns_the_object_with_its_direction() {
    let s = Settings { rotation: Rotation::Follow, ..Settings::default() };
    let down = layout(&line((0.0, 0.0), (0.0, 100.0)), &ten(), &s);
    assert!((down[0].turn - FRAC_PI_2).abs() < 1e-9, "{}", down[0].turn);
    let across = layout(&line((0.0, 0.0), (100.0, 0.0)), &ten(), &s);
    assert!(across[0].turn.abs() < 1e-9);
}

#[test]
fn a_fixed_angle_is_counterclockwise_on_the_screen() {
    let s = Settings { angle: 90.0, ..Settings::default() };
    let p = layout(&line((0.0, 0.0), (100.0, 0.0)), &ten(), &s);
    // The page's y grows downward, so a counterclockwise quarter turn is a clockwise turn of -90 degrees.
    assert!((p[0].turn + FRAC_PI_2).abs() < 1e-9, "{}", p[0].turn);
}

#[test]
fn progressive_turns_step_from_the_first_to_the_last() {
    let items = [item(1, 0.0, 0.0, 10.0, 10.0), item(2, 0.0, 0.0, 10.0, 10.0), item(3, 0.0, 0.0, 10.0, 10.0)];
    let s = Settings { style: Style::Progressive, start_angle: 0.0, spin: 90.0, revolutions: 1.0, ..Settings::default() };
    let p = layout(&line((0.0, 0.0), (100.0, 0.0)), &items, &s);
    // An open path of 3: k = 2, so 0, 45 and 90 degrees counterclockwise.
    let turns: Vec<f64> = p.iter().map(|x| -x.turn.to_degrees()).collect();
    assert!((turns[0]).abs() < 1e-9 && (turns[1] - 45.0).abs() < 1e-9 && (turns[2] - 90.0).abs() < 1e-9, "{turns:?}");
}

#[test]
fn the_order_sorts_by_place_size_or_a_fixed_shuffle() {
    let items = [item(10, 30.0, 0.0, 10.0, 10.0), item(11, 10.0, 0.0, 40.0, 5.0), item(12, 20.0, 0.0, 5.0, 40.0)];
    let order = |o| {
        let s = Settings { order: o, ..Settings::default() };
        layout(&line((0.0, 0.0), (100.0, 0.0)), &items, &s).iter().map(|p| p.item).collect::<Vec<_>>()
    };
    assert_eq!(order(Order::AsSelected), vec![0, 1, 2]);
    assert_eq!(order(Order::Reversed), vec![2, 1, 0]);
    assert_eq!(order(Order::LeftToRight), vec![1, 2, 0]);
    assert_eq!(order(Order::RightToLeft), vec![0, 2, 1]);
    assert_eq!(order(Order::WideToNarrow), vec![1, 0, 2]);
    assert_eq!(order(Order::TallToShort), vec![2, 0, 1]);
    let a = order(Order::Random);
    assert_eq!(a, order(Order::Random), "the shuffle is the same each time");
    let mut sorted = a;
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 1, 2], "and it is a permutation");
}

#[test]
fn several_subpaths_are_walked_one_after_another_unless_asked_not_to() {
    let mut p = line((0.0, 0.0), (50.0, 0.0));
    p.move_to((0.0, 100.0));
    p.line_to((50.0, 100.0));
    let items: Vec<Item> = (0..5).map(|i| item(i, 0.0, 0.0, 4.0, 4.0)).collect();
    let all = targets(&layout(&p, &items, &Settings::default()));
    // 100 long in all: 0, 25 on the first line; 50 is the start of the second; 75 and 100 along it.
    assert!(near(all[1], Point::new(25.0, 0.0)));
    assert!(near(all[3], Point::new(25.0, 100.0)));
    let first_only = targets(&layout(&p, &items, &Settings { contiguous: false, ..Settings::default() }));
    assert!(first_only.iter().all(|t| t.y == 0.0), "{first_only:?}");
}

#[test]
fn reversing_walks_from_the_last_point() {
    let s = Settings { reverse: true, spacing: Spacing::Fixed, copies: Copies::Number, count: 2, ..Settings::default() };
    let t = targets(&layout(&line((0.0, 0.0), (100.0, 0.0)), &ten(), &s));
    assert!(near(t[0], Point::new(100.0, 0.0)) && near(t[1], Point::new(80.0, 0.0)));
}

#[test]
fn a_box_reference_puts_that_point_of_the_box_on_the_path() {
    // The top-left point of a 10 by 10 box centred at (0, 0) is (-5, -5) from its middle.
    let s = Settings { reference: Reference::Box, origin: (0, 0), ..Settings::default() };
    let p = layout(&line((0.0, 0.0), (100.0, 0.0)), &ten(), &s);
    assert!(near(p[0].reference, Point::new(-5.0, -5.0)), "{:?}", p[0].reference);
    assert!(near(p[0].target, Point::new(50.0, 0.0)));
}

#[test]
fn nothing_to_place_on_gives_nothing() {
    assert!(layout(&BezPath::new(), &ten(), &Settings::default()).is_empty());
    assert!(layout(&line((5.0, 5.0), (5.0, 5.0)), &ten(), &Settings::default()).is_empty());
    assert!(layout(&line((0.0, 0.0), (100.0, 0.0)), &[], &Settings::default()).is_empty());
}

#[test]
fn never_more_than_the_limit_is_placed() {
    let s = Settings { copies: Copies::Number, count: 5000, ..Settings::default() };
    assert_eq!(layout(&line((0.0, 0.0), (100.0, 0.0)), &ten(), &s).len(), MAX_PLACED);
}
