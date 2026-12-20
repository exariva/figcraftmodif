//! The points objects offer for snapping, by mode (TraceDraw's Options > Snapping): node, midpoint,
//! quadrant, centre, intersection. (Edge is the nearest point of an outline: `snapping.rs` does it.)
//! Each mode has an on/off switch ([`set`]/[`is_on`]); all are on at first. `points` gives the page
//! points of the modes that are on; the snappers add them to their targets, so a tool never needs
//! to know the modes. Everything here is page space, capped so a huge page stays responsive.

use std::sync::atomic::{AtomicU8, Ordering};

use figcraft_doc::{Document, NodeId, NodeKind};
use figcraft_geom::kurbo::{CubicBez, ParamCurve};
use figcraft_geom::Point;

/// A snapping mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Node = 1,
    Midpoint = 2,
    Quadrant = 4,
    Centre = 8,
    Intersection = 16,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::Node, Mode::Midpoint, Mode::Quadrant, Mode::Centre, Mode::Intersection];

    /// The English name (the key a panel shows).
    pub fn name(self) -> &'static str {
        match self {
            Mode::Node => "Node",
            Mode::Midpoint => "Midpoint",
            Mode::Quadrant => "Quadrant",
            Mode::Centre => "Center",
            Mode::Intersection => "Intersection",
        }
    }
}

/// Which modes are on (bits of [`Mode`]); all at first.
static MODES: AtomicU8 = AtomicU8::new(31);

pub fn is_on(m: Mode) -> bool {
    MODES.load(Ordering::Relaxed) & m as u8 != 0
}

pub fn set(m: Mode, on: bool) {
    if on {
        MODES.fetch_or(m as u8, Ordering::Relaxed);
    } else {
        MODES.fetch_and(!(m as u8), Ordering::Relaxed);
    }
}

const MAX_POINTS: usize = 20_000;
const MAX_NODES: usize = 100_000;
/// Most curves tested against each other for crossings (pairs grow with the square).
const MAX_CROSS_CURVES: usize = 400;
const FLAT: usize = 12;

/// The page points the modes that are on offer, from the visible, unlocked layers but `skip`.
/// `nodes_too`: false when the caller already has the nodes and midpoints (the point editor does).
pub fn points(doc: &Document, page: NodeId, skip: &[NodeId], nodes_too: bool) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    let mut curves: Vec<CubicBez> = Vec::new();
    let want_cross = is_on(Mode::Intersection);
    let mut stack: Vec<(NodeId, usize)> = doc.node(page).map(|n| n.children.iter().map(|c| (*c, 1)).collect()).unwrap_or_default();
    let mut visited = 0;
    while let Some((id, depth)) = stack.pop() {
        visited += 1;
        if visited > MAX_NODES || out.len() >= MAX_POINTS {
            break;
        }
        let Some(n) = doc.node(id).filter(|n| n.visible && !n.locked) else { continue };
        if depth < 64 {
            stack.extend(n.children.iter().map(|c| (*c, depth + 1)));
        }
        if skip.contains(&id) || !n.kind.is_shape() {
            continue;
        }
        let w = doc.world_transform(id);
        let (bw, bh) = (n.width, n.height);
        if is_on(Mode::Centre) && bw > 0.0 && bh > 0.0 {
            out.push(w * Point::new(bw / 2.0, bh / 2.0));
        }
        if is_on(Mode::Quadrant) {
            match n.kind {
                NodeKind::Ellipse { sweep, .. } if sweep >= 1.0 => {
                    for q in [(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)] {
                        out.push(w * Point::new(q.0 * bw, q.1 * bh));
                    }
                }
                _ => {}
            }
        }
        if let Some(net) = crate::vectoredit::network(doc, id) {
            if nodes_too {
                if is_on(Mode::Node) {
                    out.extend(net.vertices.iter().map(|v| w * v.point()));
                }
                if is_on(Mode::Midpoint) {
                    out.extend((0..net.segments.len()).filter_map(|i| net.cubic(i)).map(|c| w * c.eval(0.5)));
                }
            }
            if want_cross && curves.len() < MAX_CROSS_CURVES {
                curves.extend((0..net.segments.len()).filter_map(|i| net.cubic(i)).map(|c| w * c));
            }
        }
    }
    if want_cross {
        out.extend(crossings(&curves));
    }
    out.retain(|p| p.x.is_finite() && p.y.is_finite());
    out.truncate(MAX_POINTS);
    out
}

/// Where the curves cross each other (each curve cut into short straight pieces; a few tenths of a
/// pixel off at worst, which a snap radius swallows).
pub fn crossings(curves: &[CubicBez]) -> Vec<Point> {
    let polys: Vec<Vec<Point>> = curves
        .iter()
        .take(MAX_CROSS_CURVES)
        .map(|c| (0..=FLAT).map(|i| c.eval(i as f64 / FLAT as f64)).collect())
        .collect();
    let boxes: Vec<[f64; 4]> = polys
        .iter()
        .map(|p| {
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for q in p {
                x0 = x0.min(q.x);
                y0 = y0.min(q.y);
                x1 = x1.max(q.x);
                y1 = y1.max(q.y);
            }
            [x0, y0, x1, y1]
        })
        .collect();
    let mut out = Vec::new();
    for i in 0..polys.len() {
        for j in i + 1..polys.len() {
            let (a, b) = (boxes[i], boxes[j]);
            if a[0] > b[2] || b[0] > a[2] || a[1] > b[3] || b[1] > a[3] {
                continue;
            }
            for s in polys[i].windows(2) {
                for t in polys[j].windows(2) {
                    if let Some(p) = seg_cross(s[0], s[1], t[0], t[1]) {
                        out.push(p);
                        if out.len() >= MAX_POINTS {
                            return out;
                        }
                    }
                }
            }
        }
    }
    out
}

/// Where segment a-b crosses segment c-d, if it does.
fn seg_cross(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let (r, s) = (b - a, d - c);
    let den = r.x * s.y - r.y * s.x;
    if den.abs() < 1e-12 {
        return None;
    }
    let q = c - a;
    let t = (q.x * s.y - q.y * s.x) / den;
    let u = (q.x * r.y - q.y * r.x) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then(|| a + r * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_crossing_lines_meet_in_one_point() {
        let l = |a: (f64, f64), b: (f64, f64)| {
            CubicBez::new(a, (a.0 + (b.0 - a.0) / 3.0, a.1 + (b.1 - a.1) / 3.0), (a.0 + 2.0 * (b.0 - a.0) / 3.0, a.1 + 2.0 * (b.1 - a.1) / 3.0), b)
        };
        let p = crossings(&[l((0.0, 0.0), (10.0, 10.0)), l((0.0, 10.0), (10.0, 0.0))]);
        assert!(!p.is_empty());
        assert!(p.iter().all(|q| (q.x - 5.0).abs() < 0.01 && (q.y - 5.0).abs() < 0.01));
    }

    #[test]
    fn parallel_lines_never_cross() {
        let l = |y: f64| CubicBez::new((0.0, y), (3.0, y), (7.0, y), (10.0, y));
        assert!(crossings(&[l(0.0), l(5.0)]).is_empty());
    }
}
