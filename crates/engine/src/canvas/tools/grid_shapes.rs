//! Vector path generators for **Rectangular Grid**, **Polar Grid**, and **Arc** tools
//! (VectorCraft / TraceDraw shape tools).

use std::f64::consts::{FRAC_PI_2, TAU};

use figcraft_geom::{BezPath, Point, Shape, kurbo};

/// Default divisions for a rectangular grid (4 columns × 4 rows).
pub const DEFAULT_GRID_COLS: usize = 4;
pub const DEFAULT_GRID_ROWS: usize = 4;

/// Default concentric rings and radial spokes for a polar grid.
pub const DEFAULT_POLAR_RINGS: usize = 4;
pub const DEFAULT_POLAR_SPOKES: usize = 8;

/// Build an open/closed vector path for a rectangular grid of `cols × rows` cells inside `(0, 0)..(w, h)`.
pub fn rect_grid_path(w: f64, h: f64, cols: usize, rows: usize) -> BezPath {
    let w = w.max(0.0);
    let h = h.max(0.0);
    let cols = cols.max(1);
    let rows = rows.max(1);
    let mut path = BezPath::new();
    // Outer rectangle.
    path.move_to(Point::new(0.0, 0.0));
    path.line_to(Point::new(w, 0.0));
    path.line_to(Point::new(w, h));
    path.line_to(Point::new(0.0, h));
    path.close_path();
    // Interior vertical dividers.
    for c in 1..cols {
        let x = w * c as f64 / cols as f64;
        path.move_to(Point::new(x, 0.0));
        path.line_to(Point::new(x, h));
    }
    // Interior horizontal dividers.
    for r in 1..rows {
        let y = h * r as f64 / rows as f64;
        path.move_to(Point::new(0.0, y));
        path.line_to(Point::new(w, y));
    }
    path
}

/// Build a vector path for a polar grid with `rings` concentric ellipses and `spokes` radial lines
/// inscribed inside `(0, 0)..(w, h)`.
pub fn polar_grid_path(w: f64, h: f64, rings: usize, spokes: usize) -> BezPath {
    let w = w.max(0.0);
    let h = h.max(0.0);
    let rx = w * 0.5;
    let ry = h * 0.5;
    let cx = rx;
    let cy = ry;
    let rings = rings.max(1);
    let spokes = spokes.max(0);
    let mut path = BezPath::new();

    // Concentric ellipses from outer to inner.
    for i in 1..=rings {
        let t = i as f64 / rings as f64;
        let ell = kurbo::Ellipse::new((cx, cy), (rx * t, ry * t), 0.0);
        for el in ell.path_elements(0.25) {
            path.push(el);
        }
    }

    // Radial spokes from center to outer ellipse.
    for j in 0..spokes {
        let ang = TAU * j as f64 / spokes as f64;
        let ex = cx + rx * ang.cos();
        let ey = cy + ry * ang.sin();
        path.move_to(Point::new(cx, cy));
        path.line_to(Point::new(ex, ey));
    }
    path
}

/// Build a smooth quarter-ellipse vector arc inside `(0, 0)..(w, h)` from top-left to bottom-right.
pub fn arc_path(w: f64, h: f64) -> BezPath {
    let w = w.max(0.0);
    let h = h.max(0.0);
    let arc = kurbo::Arc::new((0.0, h), (w, h), -FRAC_PI_2, FRAC_PI_2, 0.0);
    let mut path = BezPath::new();
    for el in arc.path_elements(0.25) {
        path.push(el);
    }
    path
}

/// Build a closed speech balloon (rounded body + bottom-left tail) inside `(0, 0)..(w, h)`.
pub fn speech_balloon_path(w: f64, h: f64) -> BezPath {
    let w = w.max(1.0);
    let h = h.max(1.0);
    let body_h = h * 0.78;
    let r = (w.min(body_h) * 0.2).max(1.0);
    let mut p = BezPath::new();
    p.move_to(Point::new(r, 0.0));
    p.line_to(Point::new(w - r, 0.0));
    p.quad_to(Point::new(w, 0.0), Point::new(w, r));
    p.line_to(Point::new(w, body_h - r));
    p.quad_to(Point::new(w, body_h), Point::new(w - r, body_h));
    // Tail notch along bottom edge.
    let tx_r = (w * 0.42).max(r + 4.0).min(w - r);
    let tx_l = (w * 0.26).max(r).min(tx_r - 2.0);
    let tx_tip = (w * 0.16).clamp(0.0, w);
    p.line_to(Point::new(tx_r, body_h));
    p.line_to(Point::new(tx_tip, h));
    p.line_to(Point::new(tx_l, body_h));
    p.line_to(Point::new(r, body_h));
    p.quad_to(Point::new(0.0, body_h), Point::new(0.0, body_h - r));
    p.line_to(Point::new(0.0, r));
    p.quad_to(Point::new(0.0, 0.0), Point::new(r, 0.0));
    p.close_path();
    p
}

/// Build an angled leader callout shape (box + pointer line) inside `(0, 0)..(w, h)`.
pub fn callout_path(w: f64, h: f64) -> BezPath {
    let w = w.max(1.0);
    let h = h.max(1.0);
    let bx0 = w * 0.28;
    let bh = h * 0.62;
    let r = ((w - bx0).min(bh) * 0.12).max(0.5);
    let mut p = BezPath::new();
    // Leader line from bottom-left tip to elbow then box midpoint.
    p.move_to(Point::new(0.0, h));
    p.line_to(Point::new(bx0 * 0.55, bh * 0.5));
    p.line_to(Point::new(bx0, bh * 0.5));
    // Callout rectangle body.
    p.move_to(Point::new(bx0 + r, 0.0));
    p.line_to(Point::new(w - r, 0.0));
    p.quad_to(Point::new(w, 0.0), Point::new(w, r));
    p.line_to(Point::new(w, bh - r));
    p.quad_to(Point::new(w, bh), Point::new(w - r, bh));
    p.line_to(Point::new(bx0 + r, bh));
    p.quad_to(Point::new(bx0, bh), Point::new(bx0, bh - r));
    p.line_to(Point::new(bx0, r));
    p.quad_to(Point::new(bx0, 0.0), Point::new(bx0 + r, 0.0));
    p.close_path();
    p
}

/// Build a closed diamond (4-point rhombus) inside `(0, 0)..(w, h)`.
pub fn diamond_path(w: f64, h: f64) -> BezPath {
    let w = w.max(0.0);
    let h = h.max(0.0);
    let mut p = BezPath::new();
    p.move_to(Point::new(w * 0.5, 0.0));
    p.line_to(Point::new(w, h * 0.5));
    p.line_to(Point::new(w * 0.5, h));
    p.line_to(Point::new(0.0, h * 0.5));
    p.close_path();
    p
}

/// Build a closed plus/cross shape inside `(0, 0)..(w, h)`.
pub fn cross_path(w: f64, h: f64) -> BezPath {
    let w = w.max(0.0);
    let h = h.max(0.0);
    let (x1, x2) = (w * 0.34, w * 0.66);
    let (y1, y2) = (h * 0.34, h * 0.66);
    let mut p = BezPath::new();
    p.move_to(Point::new(x1, 0.0));
    p.line_to(Point::new(x2, 0.0));
    p.line_to(Point::new(x2, y1));
    p.line_to(Point::new(w, y1));
    p.line_to(Point::new(w, y2));
    p.line_to(Point::new(x2, y2));
    p.line_to(Point::new(x2, h));
    p.line_to(Point::new(x1, h));
    p.line_to(Point::new(x1, y2));
    p.line_to(Point::new(0.0, y2));
    p.line_to(Point::new(0.0, y1));
    p.line_to(Point::new(x1, y1));
    p.close_path();
    p
}

/// Build a closed block arrow pointing right inside `(0, 0)..(w, h)`.
pub fn block_arrow_path(w: f64, h: f64) -> BezPath {
    let w = w.max(0.0);
    let h = h.max(0.0);
    let shaft_y0 = h * 0.28;
    let shaft_y1 = h * 0.72;
    let head_x = w * 0.58;
    let mut p = BezPath::new();
    p.move_to(Point::new(0.0, shaft_y0));
    p.line_to(Point::new(head_x, shaft_y0));
    p.line_to(Point::new(head_x, 0.0));
    p.line_to(Point::new(w, h * 0.5));
    p.line_to(Point::new(head_x, h));
    p.line_to(Point::new(head_x, shaft_y1));
    p.line_to(Point::new(0.0, shaft_y1));
    p.close_path();
    p
}

/// Build a closed symmetric heart shape inside `(0, 0)..(w, h)`.
pub fn heart_path(w: f64, h: f64) -> BezPath {
    let w = w.max(0.0);
    let h = h.max(0.0);
    let mut p = BezPath::new();
    p.move_to(Point::new(w * 0.5, h));
    p.curve_to(Point::new(w * 0.12, h * 0.72), Point::new(0.0, h * 0.48), Point::new(0.0, h * 0.30));
    p.curve_to(Point::new(0.0, h * 0.10), Point::new(w * 0.16, 0.0), Point::new(w * 0.30, 0.0));
    p.curve_to(Point::new(w * 0.42, 0.0), Point::new(w * 0.48, h * 0.08), Point::new(w * 0.5, h * 0.18));
    p.curve_to(Point::new(w * 0.52, h * 0.08), Point::new(w * 0.58, 0.0), Point::new(w * 0.70, 0.0));
    p.curve_to(Point::new(w * 0.84, 0.0), Point::new(w, h * 0.10), Point::new(w, h * 0.30));
    p.curve_to(Point::new(w, h * 0.48), Point::new(w * 0.88, h * 0.72), Point::new(w * 0.5, h));
    p.close_path();
    p
}

/// Build a closed badge/shield shape inside `(0, 0)..(w, h)`.
pub fn shield_path(w: f64, h: f64) -> BezPath {
    let w = w.max(0.0);
    let h = h.max(0.0);
    let mut p = BezPath::new();
    p.move_to(Point::new(w * 0.5, 0.0));
    p.line_to(Point::new(w, h * 0.16));
    p.line_to(Point::new(w, h * 0.52));
    p.curve_to(Point::new(w, h * 0.76), Point::new(w * 0.78, h * 0.90), Point::new(w * 0.5, h));
    p.curve_to(Point::new(w * 0.22, h * 0.90), Point::new(0.0, h * 0.76), Point::new(0.0, h * 0.52));
    p.line_to(Point::new(0.0, h * 0.16));
    p.close_path();
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_grid_has_expected_bounds_and_segments() {
        let p = rect_grid_path(200.0, 100.0, 4, 2);
        let bb = p.bounding_box();
        assert!((bb.width() - 200.0).abs() < 1e-6);
        assert!((bb.height() - 100.0).abs() < 1e-6);
        // 1 outer subpath + 3 vertical + 1 horizontal = 5 MoveTo commands.
        let moves = p.elements().iter().filter(|e| matches!(e, kurbo::PathEl::MoveTo(_))).count();
        assert_eq!(moves, 5);
    }

    #[test]
    fn polar_grid_has_rings_and_spokes_inside_box() {
        let p = polar_grid_path(120.0, 80.0, 3, 6);
        let bb = p.bounding_box();
        assert!((bb.width() - 120.0).abs() < 0.5);
        assert!((bb.height() - 80.0).abs() < 0.5);
        let moves = p.elements().iter().filter(|e| matches!(e, kurbo::PathEl::MoveTo(_))).count();
        assert_eq!(moves, 9);
    }

    #[test]
    fn arc_path_spans_bounding_box() {
        let p = arc_path(100.0, 60.0);
        let bb = p.bounding_box();
        assert!((bb.width() - 100.0).abs() < 0.5);
        assert!((bb.height() - 60.0).abs() < 0.5);
    }
}
