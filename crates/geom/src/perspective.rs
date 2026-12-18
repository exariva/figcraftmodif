//! Perspective: lay a rectangle's contents onto a four-sided plane, as CorelDRAW's "Add Perspective",
//! TraceDraw's perspective effect and VectorCraft's perspective distort do.
//!
//! The rectangle `src` goes to the quad `q` (top-left, top-right, bottom-right, bottom-left) by the
//! one projective map that does it: straight lines stay straight, and edges that were parallel
//! meet at a vanishing point. The formulas are Heckbert's unit-square-to-quad map ("Fundamentals
//! of Texture Mapping and Image Warping", 1989), with the rectangle first scaled to the unit square.

use kurbo::{Point, Rect};

/// The map from a rectangle to a four-sided plane.
#[derive(Clone, Copy, Debug)]
pub struct Perspective {
    src: Rect,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
    g: f64,
    h: f64,
}

/// Which edge of the rectangle [`narrowed`] pulls in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Whether the four points, in order, make a convex shape with some area (all turns the same way).
fn convex(q: &[Point; 4]) -> bool {
    let mut positive: Option<bool> = None;
    for i in 0..4 {
        let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
        let turn = (b - a).cross(c - b);
        if !turn.is_finite() || turn.abs() < 1e-9 {
            return false;
        }
        let sign = turn > 0.0;
        if positive.is_some_and(|p| p != sign) {
            return false;
        }
        positive = Some(sign);
    }
    true
}

impl Perspective {
    /// The map from `src` to the quad `q` (top-left, top-right, bottom-right, bottom-left). `None`
    /// when `src` has no area or the quad is not convex with some area: a folded or crossed quad
    /// would send part of the plane through its horizon.
    pub fn new(src: Rect, q: [Point; 4]) -> Option<Self> {
        if !(src.width() > 1e-9 && src.height() > 1e-9) || !convex(&q) {
            return None;
        }
        let [p0, p1, p2, p3] = q;
        let (sx, sy) = (p0.x - p1.x + p2.x - p3.x, p0.y - p1.y + p2.y - p3.y);
        let (g, h) = if sx.abs() < 1e-12 && sy.abs() < 1e-12 {
            (0.0, 0.0)
        } else {
            let (dx1, dx2, dy1, dy2) = (p1.x - p2.x, p3.x - p2.x, p1.y - p2.y, p3.y - p2.y);
            let den = dx1 * dy2 - dx2 * dy1;
            if den.abs() < 1e-12 {
                return None;
            }
            ((sx * dy2 - dx2 * sy) / den, (dx1 * sy - sx * dy1) / den)
        };
        Some(Self {
            src,
            a: p1.x - p0.x + g * p1.x,
            b: p3.x - p0.x + h * p3.x,
            c: p0.x,
            d: p1.y - p0.y + g * p1.y,
            e: p3.y - p0.y + h * p3.y,
            f: p0.y,
            g,
            h,
        })
    }

    /// Where `p` lands. `None` for a point on or beyond the plane's horizon (it cannot be drawn).
    pub fn map(&self, p: Point) -> Option<Point> {
        let (u, v) = ((p.x - self.src.x0) / self.src.width(), (p.y - self.src.y0) / self.src.height());
        let w = self.g * u + self.h * v + 1.0;
        if w < 1e-6 {
            return None;
        }
        Some(Point::new((self.a * u + self.b * v + self.c) / w, (self.d * u + self.e * v + self.f) / w))
    }

    /// Whether the map is only a stretch and skew (no vanishing points).
    pub fn is_affine(&self) -> bool {
        self.g.abs() < 1e-12 && self.h.abs() < 1e-12
    }
}

/// The four corners of `r` with one edge pulled in by `amount` (0 to 0.95 of its length, half from
/// each end) and slid along itself by `slide` (-1 to 1 of its length). The order is top-left,
/// top-right, bottom-right, bottom-left. This is what the bar's Edge, Amount and Slide controls make.
pub fn narrowed(r: Rect, edge: Edge, amount: f64, slide: f64) -> [Point; 4] {
    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
    let (amount, slide) = (finite(amount).clamp(0.0, 0.95), finite(slide).clamp(-1.0, 1.0));
    let mut q = [Point::new(r.x0, r.y0), Point::new(r.x1, r.y0), Point::new(r.x1, r.y1), Point::new(r.x0, r.y1)];
    // The two corners of the edge, whether it runs across (x) or down (y), and its length.
    let (i, j, across, len) = match edge {
        Edge::Top => (0, 1, true, r.width()),
        Edge::Bottom => (3, 2, true, r.width()),
        Edge::Left => (0, 3, false, r.height()),
        Edge::Right => (1, 2, false, r.height()),
    };
    let (inset, shift) = (amount * len / 2.0, slide * len);
    if across {
        q[i].x += inset + shift;
        q[j].x += shift - inset;
    } else {
        q[i].y += inset + shift;
        q[j].y += shift - inset;
    }
    q
}

#[cfg(test)]
mod tests;
