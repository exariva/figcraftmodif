//! Graph paper: a grid of cells (rows by columns, each a closed rectangle that shares its edges with
//! the next), or rings and spokes about the middle. One path, to stroke or fill. Follows
//! TraceDraw's Graph Paper (tracedraw/tracedraw, MIT OR Apache-2.0).

use kurbo::{BezPath, Point};
use std::f64::consts::{FRAC_PI_2, TAU};

use super::util::{ellipse, point_on, polygon};

/// The most rows or columns, rings or spokes.
pub const MAX_DIVISIONS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphPaper {
    pub rows: usize,
    pub columns: usize,
    /// Rings and spokes instead of cells.
    pub radial: bool,
    pub rings: usize,
    pub spokes: usize,
}

impl Default for GraphPaper {
    fn default() -> Self {
        Self { rows: 4, columns: 3, radial: false, rings: 5, spokes: 8 }
    }
}

/// The graph paper in a `width` x `height` box (top left at the origin).
pub fn graph_paper(width: f64, height: f64, g: &GraphPaper) -> BezPath {
    let mut path = BezPath::new();
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return path;
    }
    if g.radial {
        let (rings, spokes) = (g.rings.clamp(1, MAX_DIVISIONS), g.spokes.min(MAX_DIVISIONS));
        let centre = Point::new(width / 2.0, height / 2.0);
        // From the outside in, each ring one step smaller.
        for i in 0..rings {
            let scale = (rings - i) as f64 / rings as f64;
            ellipse(&mut path, centre, width / 2.0 * scale, height / 2.0 * scale, true);
        }
        // From the top, clockwise on the page.
        for k in 0..spokes {
            let angle = -FRAC_PI_2 + TAU * k as f64 / spokes as f64;
            path.move_to(centre);
            path.line_to(point_on(centre, width / 2.0, height / 2.0, angle));
        }
    } else {
        let (rows, columns) = (g.rows.clamp(1, MAX_DIVISIONS), g.columns.clamp(1, MAX_DIVISIONS));
        // The same expression for a shared edge, so that neighbours meet exactly.
        let x = |c: usize| width * c as f64 / columns as f64;
        let y = |r: usize| height * r as f64 / rows as f64;
        for r in 0..rows {
            for c in 0..columns {
                let corners = [Point::new(x(c), y(r)), Point::new(x(c + 1), y(r)), Point::new(x(c + 1), y(r + 1)), Point::new(x(c), y(r + 1))];
                polygon(&mut path, &corners);
            }
        }
    }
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
    fn a_grid_is_rows_times_columns_closed_cells_that_fill_the_box() {
        let p = graph_paper(120.0, 80.0, &GraphPaper { rows: 4, columns: 3, ..GraphPaper::default() });
        assert_eq!(count(&p, |e| matches!(e, PathEl::ClosePath)), 12);
        let b = p.bounding_box();
        assert_eq!((b.x0, b.y0, b.x1, b.y1), (0.0, 0.0, 120.0, 80.0));
        assert!((p.area().abs() - 120.0 * 80.0).abs() < 1e-6, "the cells tile the box");
    }

    #[test]
    fn rings_and_spokes_stay_in_the_box() {
        let g = GraphPaper { radial: true, rings: 5, spokes: 8, ..GraphPaper::default() };
        let p = graph_paper(200.0, 100.0, &g);
        assert_eq!(count(&p, |e| matches!(e, PathEl::ClosePath)), 5, "a closed ring each");
        assert_eq!(count(&p, |e| matches!(e, PathEl::LineTo(_))), 8, "a spoke each");
        let b = p.bounding_box();
        assert!(b.x0 >= -0.05 && b.y0 >= -0.05 && b.x1 <= 200.0 + 0.05 && b.y1 <= 100.0 + 0.05, "{b:?}");
        assert!(b.x1 - b.x0 > 199.0 && b.y1 - b.y0 > 99.0, "the outer ring fills the box");
    }

    #[test]
    fn too_many_divisions_are_held_to_the_most_and_an_empty_box_makes_nothing() {
        let p = graph_paper(10.0, 10.0, &GraphPaper { rows: 100_000, columns: 1, ..GraphPaper::default() });
        assert_eq!(count(&p, |e| matches!(e, PathEl::ClosePath)), MAX_DIVISIONS);
        assert!(graph_paper(0.0, 10.0, &GraphPaper::default()).elements().is_empty());
    }
}
