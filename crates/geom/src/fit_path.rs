//! Fit objects to a path: the placement maths of TraceDraw's "Fit Objects to Path" (see its
//! `docs/behavior/fit-to-path.md`, which this follows), free of any document so it can be tested alone.
//!
//! Give it the path and the objects' boxes and it says where each placed object's reference point
//! goes and how far it turns. Coordinates are the page's (y down, pixels). Turns are in radians,
//! clockwise positive (what [`kurbo::Affine::rotate`] does); the settings' angles are in degrees
//! counterclockwise, as TraceDraw's panel shows them.

use kurbo::{BezPath, PathEl, Point, Vec2};
use serde::{Deserialize, Serialize};

/// The most objects one fit places.
pub const MAX_PLACED: usize = 1000;
/// How closely the path is flattened (pixels) before it is measured.
const FLATNESS: f64 = 0.1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Spacing {
    #[default]
    Evenly,
    Fixed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Between {
    #[default]
    Centers,
    Edges,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaceAt {
    #[default]
    Start,
    Middle,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Copies {
    /// Each selected object once.
    #[default]
    Once,
    /// A number of objects: the selected ones, then copies of them in turn.
    Number,
    /// As many as fit (fixed distance only).
    Fill,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Placement {
    #[default]
    On,
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reference {
    /// The middle of the object's box.
    #[default]
    Center,
    /// One of nine points of the box (see [`Settings::origin`]).
    Box,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rotation {
    /// Turn the objects to follow the path.
    Follow,
    /// Turn them by the angle only.
    #[default]
    Fixed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    #[default]
    None,
    Uniform,
    Progressive,
    Jitter,
    ProgressiveJitter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Order {
    #[default]
    AsSelected,
    Reversed,
    LeftToRight,
    RightToLeft,
    LargestFirst,
    SmallestFirst,
    LargeAndSmall,
    TopToBottom,
    BottomToTop,
    TallToShort,
    ShortToTall,
    WideToNarrow,
    NarrowToWide,
    Random,
}

/// Everything the panel sets. The defaults are TraceDraw's, with the distance in pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Place copies and leave the selected objects where they are.
    pub keep_originals: bool,
    /// Group the objects placed.
    pub group: bool,
    /// Walk all the path's subpaths one after another (else the first only).
    pub contiguous: bool,
    pub spacing: Spacing,
    /// The distance between objects for `Spacing::Fixed`.
    pub distance: f64,
    pub between: Between,
    pub start_offset: f64,
    /// Open paths only.
    pub end_offset: f64,
    /// Where a fixed-distance row sits on the path.
    pub place_at: PlaceAt,
    pub copies: Copies,
    /// The number of objects for `Copies::Number`.
    pub count: usize,
    pub placement: Placement,
    /// How far from the path for Above and Below.
    pub offset: f64,
    pub reference: Reference,
    /// Column and row (0 to 2, from the top left) of the box point for `Reference::Box`.
    pub origin: (usize, usize),
    pub rotation: Rotation,
    /// Degrees counterclockwise.
    pub angle: f64,
    /// Take the turn the objects already have off them first.
    pub ignore_initial: bool,
    pub style: Style,
    pub start_angle: f64,
    pub spin: f64,
    pub revolutions: f64,
    pub range: f64,
    pub clockwise: bool,
    pub order: Order,
    /// Start from the path's last point.
    pub reverse: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keep_originals: false,
            group: false,
            contiguous: true,
            spacing: Spacing::Evenly,
            distance: 20.0,
            between: Between::Centers,
            start_offset: 0.0,
            end_offset: 0.0,
            place_at: PlaceAt::Start,
            copies: Copies::Once,
            count: 10,
            placement: Placement::On,
            offset: 0.0,
            reference: Reference::Center,
            origin: (1, 1),
            rotation: Rotation::Fixed,
            angle: 0.0,
            ignore_initial: false,
            style: Style::None,
            start_angle: 0.0,
            spin: 360.0,
            revolutions: 1.0,
            range: 15.0,
            clockwise: false,
            order: Order::AsSelected,
            reverse: false,
        }
    }
}

/// An object to place, as the maths needs it.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    /// Any number that tells objects apart (the random order and jitter are worked out from it).
    pub id: u64,
    /// The middle of the object's box (page).
    pub centre: Point,
    /// The box of the object as it is.
    pub w: f64,
    pub h: f64,
    /// The box with the object's own turn taken off (used with `ignore_initial`).
    pub turned_back_w: f64,
    pub turned_back_h: f64,
    /// The turn the object already has (clockwise radians).
    pub init: f64,
}

/// Where one placed object goes. To move the object: turn it back about `centre` by `turn_back`, turn
/// it about `reference` by `turn`, then move it so `reference` lands on `target`.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// The place in the items given (the placed objects run through them in turn when copies are made).
    pub item: usize,
    pub centre: Point,
    /// The point of the object that goes on the path, before it turns.
    pub reference: Point,
    pub target: Point,
    pub turn_back: f64,
    pub turn: f64,
}

/// A segment of the flattened path and where it starts along it.
struct Seg {
    a: Point,
    b: Point,
    start: f64,
    len: f64,
}

/// The path flattened and measured, its subpaths one after another.
struct Walk {
    segs: Vec<Seg>,
    len: f64,
    closed: bool,
}

/// The flattened subpaths of `path` and whether each is closed.
fn subpaths(path: &BezPath) -> Vec<(Vec<Point>, bool)> {
    let mut out: Vec<(Vec<Point>, bool)> = Vec::new();
    kurbo::flatten(path.iter(), FLATNESS, |el| match el {
        PathEl::MoveTo(p) => out.push((vec![p], false)),
        PathEl::LineTo(p) => {
            if let Some(last) = out.last_mut() {
                last.0.push(p);
            }
        }
        PathEl::ClosePath => {
            if let Some(last) = out.last_mut() {
                last.1 = true;
            }
        }
        _ => {}
    });
    out.retain(|(pts, _)| pts.len() >= 2);
    for (pts, closed) in &mut out {
        if let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied())
            && pts.len() > 2
            && first.distance(last) < 1e-9
        {
            *closed = true;
            pts.pop();
        }
    }
    out
}

impl Walk {
    /// `None` when the path has no length.
    fn new(path: &BezPath, contiguous: bool, reverse: bool) -> Option<Self> {
        let mut subs = subpaths(path);
        if !contiguous {
            subs.truncate(1);
        }
        if reverse {
            subs.reverse();
            subs.iter_mut().for_each(|(pts, _)| pts.reverse());
        }
        let closed = !subs.is_empty() && subs.iter().all(|s| s.1);
        let mut segs = Vec::new();
        let mut at = 0.0;
        for (pts, is_closed) in &subs {
            let mut ring = pts.clone();
            if *is_closed && let Some(first) = pts.first() {
                ring.push(*first);
            }
            for w in ring.windows(2) {
                if let [a, b] = w {
                    let len = a.distance(*b);
                    if len > 1e-9 {
                        segs.push(Seg { a: *a, b: *b, start: at, len });
                        at += len;
                    }
                }
            }
        }
        (at > 1e-9).then_some(Self { segs, len: at, closed })
    }

    /// The point `d` along the path and the direction there (clockwise radians from +x). A closed path
    /// goes round; an open one stops at its ends.
    fn at(&self, d: f64) -> (Point, f64) {
        let d = if self.closed { d.rem_euclid(self.len) } else { d.clamp(0.0, self.len) };
        let i = self.segs.partition_point(|s| s.start + s.len <= d).min(self.segs.len().saturating_sub(1));
        let Some(s) = self.segs.get(i) else { return (Point::ORIGIN, 0.0) };
        let t = ((d - s.start) / s.len).clamp(0.0, 1.0);
        (s.a.lerp(s.b, t), (s.b - s.a).atan2())
    }
}

fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A number from -1 to 1 worked out from `i` alone, so a preview and an Apply agree.
fn jitter(i: u64) -> f64 {
    (splitmix64(i) as f64 / u64::MAX as f64) * 2.0 - 1.0
}

/// `sorted` taken from both ends in turn: the first, the last, the second, the one before the last...
fn interleaved(sorted: &[usize]) -> Vec<usize> {
    let (mut lo, mut hi) = (0usize, sorted.len());
    let mut mixed = Vec::with_capacity(sorted.len());
    while lo < hi {
        mixed.push(sorted[lo]);
        lo += 1;
        if lo < hi {
            hi -= 1;
            mixed.push(sorted[hi]);
        }
    }
    mixed
}

/// The indexes of `items` in the order they are placed.
fn ordered(items: &[Item], order: Order) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..items.len()).collect();
    let by = |idx: &mut Vec<usize>, key: &dyn Fn(&Item) -> f64, descending: bool| {
        idx.sort_by(|a, b| {
            let o = key(&items[*a]).total_cmp(&key(&items[*b]));
            if descending { o.reverse() } else { o }
        });
    };
    let area = |it: &Item| it.w * it.h;
    match order {
        Order::AsSelected => {}
        Order::Reversed => idx.reverse(),
        Order::LeftToRight => by(&mut idx, &|it| it.centre.x, false),
        Order::RightToLeft => by(&mut idx, &|it| it.centre.x, true),
        Order::LargestFirst => by(&mut idx, &area, true),
        Order::SmallestFirst => by(&mut idx, &area, false),
        Order::LargeAndSmall => {
            by(&mut idx, &area, true);
            idx = interleaved(&idx);
        }
        Order::TopToBottom => by(&mut idx, &|it| it.centre.y, false),
        Order::BottomToTop => by(&mut idx, &|it| it.centre.y, true),
        Order::TallToShort => by(&mut idx, &|it| it.h, true),
        Order::ShortToTall => by(&mut idx, &|it| it.h, false),
        Order::WideToNarrow => by(&mut idx, &|it| it.w, true),
        Order::NarrowToWide => by(&mut idx, &|it| it.w, false),
        Order::Random => idx.sort_by_key(|i| splitmix64(items[*i].id)),
    }
    idx
}

/// The extra turn of placed object `i` of `m` (degrees counterclockwise).
fn extra_turn(s: &Settings, i: usize, m: usize, closed: bool) -> f64 {
    let k = (if closed { m } else { m.saturating_sub(1) }).max(1) as f64;
    let progressive = s.start_angle + s.spin * s.revolutions * i as f64 / k;
    let random = s.range * jitter(i as u64);
    let e = match s.style {
        Style::None => 0.0,
        Style::Uniform => s.start_angle,
        Style::Progressive => progressive,
        Style::Jitter => s.start_angle + random,
        Style::ProgressiveJitter => progressive + random,
    };
    if s.clockwise { -e } else { e }
}

/// What the layout needs to know about one placed object at a direction `phi` of the path.
struct Geo {
    /// Its turn (clockwise radians) and how far it reaches across the path from its middle.
    turn: f64,
    across: f64,
    /// The reference point's offset from the middle, along and across the path (across: to the left).
    v_along: f64,
    v_across: f64,
    /// The length of the object before and after its reference point along the path.
    before: f64,
    after: f64,
}

fn geo(it: &Item, s: &Settings, i: usize, m: usize, closed: bool, phi: f64) -> Geo {
    let (w, h) = if s.ignore_initial { (it.turned_back_w, it.turned_back_h) } else { (it.w, it.h) };
    let ang = (s.angle + extra_turn(s, i, m, closed)).to_radians();
    let (turn, rel) = match s.rotation {
        Rotation::Follow => (phi - ang, ang),
        Rotation::Fixed => (-ang, ang + phi),
    };
    let half_along = w / 2.0 * rel.cos().abs() + h / 2.0 * rel.sin().abs();
    let across = w / 2.0 * rel.sin().abs() + h / 2.0 * rel.cos().abs();
    let v = reference_offset(s, w, h);
    let (sin, cos) = turn.sin_cos();
    let vp = Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
    let (t, n) = (Vec2::new(phi.cos(), phi.sin()), Vec2::new(phi.sin(), -phi.cos()));
    let (v_along, v_across) = (vp.dot(t), vp.dot(n));
    Geo { turn, across, v_along, v_across, before: half_along + v_along, after: half_along - v_along }
}

/// The reference point less the middle of the box (in the box's own, unturned directions).
fn reference_offset(s: &Settings, w: f64, h: f64) -> Vec2 {
    match s.reference {
        Reference::Center => Vec2::ZERO,
        Reference::Box => Vec2::new((s.origin.0.min(2) as f64 - 1.0) * w / 2.0, (s.origin.1.min(2) as f64 - 1.0) * h / 2.0),
    }
}

/// The steps from a first reference point: each next one is `gap` past the end of the one before.
fn run(first: f64, gap: f64, ba: &[(f64, f64)]) -> Vec<f64> {
    let mut d = Vec::with_capacity(ba.len());
    d.push(first);
    for i in 1..ba.len() {
        let prev = d[i - 1];
        d.push(prev + ba[i - 1].1 + gap + ba[i].0);
    }
    d
}

/// Where along the path each placed object's reference point goes. `ba` is each object's length before
/// and after its reference point; `span` is `(s0, s1)`; `len` the path's length.
fn distances(s: &Settings, ba: &[(f64, f64)], span: (f64, f64), len: f64, closed: bool) -> Vec<f64> {
    let m = ba.len();
    let (s0, s1) = span;
    let mf = m as f64;
    if m == 1 && s.spacing == Spacing::Evenly && !closed {
        return vec![(s0 + s1) / 2.0];
    }
    match (s.spacing, s.between) {
        (Spacing::Evenly, Between::Centers) => {
            (0..m).map(|i| if closed { s0 + len * i as f64 / mf } else { s0 + (s1 - s0) * i as f64 / (mf - 1.0) }).collect()
        }
        (Spacing::Evenly, Between::Edges) => {
            let total: f64 = ba.iter().map(|(b, f)| b + f).sum();
            let (first, gap) = if closed { (s0, (len - total) / mf) } else { (s0 + ba[0].0, (s1 - s0 - total) / (mf - 1.0)) };
            run(first, gap, ba)
        }
        (Spacing::Fixed, Between::Centers) => {
            let hi = s.distance * (mf - 1.0);
            let base = row_base(s.place_at, hi, span);
            (0..m).map(|i| base + s.distance * i as f64).collect()
        }
        (Spacing::Fixed, Between::Edges) => {
            let rel = run(ba[0].0, s.distance, ba);
            let hi = rel.last().copied().unwrap_or(0.0) + ba[m - 1].1;
            let base = row_base(s.place_at, hi, span);
            rel.into_iter().map(|d| base + d).collect()
        }
    }
}

/// Where a fixed-distance row of length `hi` starts along the path.
fn row_base(at: PlaceAt, hi: f64, (s0, s1): (f64, f64)) -> f64 {
    match at {
        PlaceAt::Start => s0,
        PlaceAt::Middle => (s0 + s1) / 2.0 - hi / 2.0,
        PlaceAt::End => s1 - hi,
    }
}

/// How many objects to place.
fn count(s: &Settings, n: usize, span: (f64, f64), len: f64, closed: bool, length_of: &dyn Fn(usize) -> f64) -> usize {
    let m = match s.copies {
        Copies::Once => n,
        Copies::Number => s.count.max(n),
        Copies::Fill if s.spacing == Spacing::Fixed && s.distance > 1e-9 => fill(s, span, len, closed, length_of),
        Copies::Fill => n,
    };
    m.max(n).min(MAX_PLACED)
}

/// How many objects fit along the path at the fixed distance.
fn fill(s: &Settings, (s0, s1): (f64, f64), len: f64, closed: bool, length_of: &dyn Fn(usize) -> f64) -> usize {
    if s.between == Between::Centers {
        return if closed { (len / s.distance).floor() as usize } else { ((s1 - s0) / s.distance).floor() as usize + 1 };
    }
    // Between edges: add objects while the next one, with its gap, still fits (round a closed path, the gap
    // back to the first counts too).
    let room = if closed { len } else { s1 - s0 };
    let (mut used, mut m) = (0.0, 0usize);
    while m < MAX_PLACED {
        let l = length_of(m);
        let need = if m == 0 { l } else { used + s.distance + l };
        let back = if closed { s.distance } else { 0.0 };
        if need + back > room {
            break;
        }
        used = need;
        m += 1;
    }
    m
}

/// Where every placed object goes. Empty when there is no path length or no object.
pub fn layout(path: &BezPath, items: &[Item], s: &Settings) -> Vec<Place> {
    let Some(walk) = Walk::new(path, s.contiguous, s.reverse) else { return Vec::new() };
    let order: Vec<usize> = ordered(items, s.order).into_iter().take(MAX_PLACED).collect();
    let n = order.len();
    if n == 0 {
        return Vec::new();
    }
    let (len, closed) = (walk.len, walk.closed);
    let span = if closed { (s.start_offset, s.start_offset + len) } else { (s.start_offset, len - s.end_offset) };
    let length_of = |i: usize| items.get(order[i % n]).map_or(0.0, |it| 2.0 * geo(it, s, i, i + 1, closed, 0.0).before.max(0.0));
    let m = count(s, n, span, len, closed, &length_of);
    let seq: Vec<usize> = (0..m).map(|i| order[i % n]).collect();
    // With a fixed angle (or a reference off the middle) the lengths depend on where each object lands:
    // work the layout out three times, each with the directions the last one found.
    let mut phi = vec![0.0; m];
    let mut d = vec![0.0; m];
    let mut geos: Vec<Geo> = Vec::new();
    for _ in 0..3 {
        geos = seq.iter().enumerate().map(|(i, it)| geo(&items[*it], s, i, m, closed, phi[i])).collect();
        let ba: Vec<(f64, f64)> = geos.iter().map(|g| (g.before, g.after)).collect();
        d = distances(s, &ba, span, len, closed);
        phi = d.iter().map(|x| walk.at(*x).1).collect();
    }
    seq.iter()
        .enumerate()
        .map(|(i, it)| {
            let item = &items[*it];
            let g = &geos[i];
            let (p, dir) = walk.at(d[i]);
            let n = Vec2::new(dir.sin(), -dir.cos());
            let target = match s.placement {
                Placement::On => p,
                Placement::Above => p + n * (g.across + s.offset + g.v_across),
                Placement::Below => p + n * (g.v_across - g.across - s.offset),
            };
            let v = reference_offset(
                s,
                if s.ignore_initial { item.turned_back_w } else { item.w },
                if s.ignore_initial { item.turned_back_h } else { item.h },
            );
            let turn_back = if s.ignore_initial { -item.init } else { 0.0 };
            Place { item: *it, centre: item.centre, reference: item.centre + v, target, turn_back, turn: g.turn }
        })
        .collect()
}

#[cfg(test)]
mod tests;
