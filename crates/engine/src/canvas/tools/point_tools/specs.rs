//! What each point tool makes from the points it was given. This is the one place a point tool is
//! described: to add one, write its geometry in `figcraft_geom`, give it a `ToolId` (and the
//! registration a `ToolId` needs: command, menu entry, icon, toolbar slot) and add a row to
//! [`SPECS`]. The clicking, preview, undo and making of the layer are shared (`super`).
//!
//! The tools are ported from VectorCraft (storytold/vectorcraft, MIT OR Apache-2.0).

use figcraft_geom::arc_through::arc_through;
use figcraft_geom::circle_through::{Circle, circle_from_center, circle_through};
use figcraft_geom::spiral::{SpiralParams, spiral_path};
use figcraft_geom::{BezPath, Point};

use super::super::ToolId;

/// The keys held while the shape is made.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mods {
    /// What Alt does is the tool's: a circle draws from its centre, a spiral turns the other way.
    /// (Shift, which keeps the second point at 45° steps, is handled where points are placed.)
    pub alt: bool,
}

/// What the points make.
pub(super) enum PointShape {
    /// A circle: made as an Ellipse layer, so it stays a live shape (corner and arc handles).
    Circle { center: Point, radius: f64 },
    /// An open path: made as a vector layer with the line the Pencil and the B-Spline draw.
    Path { path: BezPath, name: &'static str },
}

impl PointShape {
    /// The shape as points to draw while it is previewed (page x, y), and whether it closes.
    pub(super) fn outline(&self) -> (Vec<[f64; 2]>, bool) {
        match self {
            PointShape::Circle { center, radius } => {
                (Circle { center: *center, radius: *radius }.outline().iter().map(|p| [p.x, p.y]).collect(), true)
            }
            PointShape::Path { path, .. } => {
                let mut line = Vec::new();
                figcraft_geom::kurbo::flatten(path.iter(), 0.4, |el| match el {
                    figcraft_geom::kurbo::PathEl::MoveTo(p) | figcraft_geom::kurbo::PathEl::LineTo(p) => line.push([p.x, p.y]),
                    _ => {}
                });
                (line, false)
            }
        }
    }
}

/// A point tool.
pub(super) struct PointSpec {
    pub tool: ToolId,
    /// The points that make the shape: placing the last one makes it.
    pub wanted: usize,
    /// The fewest points Enter (or a double-click) makes the shape from.
    pub min: usize,
    /// A press dragged from the first point and let go makes the shape on those two points at once.
    pub drag_finishes: bool,
    /// The shape the points make, or `None` where they make none (three on a line, no radius).
    pub build: fn(&[Point], Mods) -> Option<PointShape>,
}

/// The point tools.
pub(super) static SPECS: [PointSpec; 3] = [
    PointSpec { tool: ToolId::Circle, wanted: 3, min: 2, drag_finishes: true, build: build_circle },
    PointSpec { tool: ToolId::ThreePointArc, wanted: 3, min: 3, drag_finishes: false, build: build_arc },
    PointSpec { tool: ToolId::Spiral, wanted: 2, min: 2, drag_finishes: true, build: build_spiral },
];

/// The spec of `tool`, if it is a point tool.
pub(super) fn spec_of(tool: ToolId) -> Option<&'static PointSpec> {
    SPECS.iter().find(|s| s.tool == tool)
}

/// Circle: two points are a diameter (Alt: the centre and a point of the outline), three lie on it.
fn build_circle(points: &[Point], mods: Mods) -> Option<PointShape> {
    let circle = match points {
        [center, on_outline] if mods.alt => circle_from_center(*center, *on_outline)?,
        _ => circle_through(points)?,
    };
    Some(PointShape::Circle { center: circle.center, radius: circle.radius })
}

/// 3-point arc: from the first point to the second, through the third.
fn build_arc(points: &[Point], _: Mods) -> Option<PointShape> {
    let [start, end, third] = points else { return None };
    Some(PointShape::Path { path: arc_through(*start, *end, *third)?.path(), name: "Arc" })
}

/// Spiral: from the first point (its centre) out to the second; Alt winds it the other way.
fn build_spiral(points: &[Point], mods: Mods) -> Option<PointShape> {
    let [center, outer] = points else { return None };
    let params = SpiralParams { clockwise: !mods.alt, ..SpiralParams::default() };
    Some(PointShape::Path { path: spiral_path(*center, *outer, params)?, name: "Spiral" })
}
