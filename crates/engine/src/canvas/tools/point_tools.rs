//! The point tools: Circle, 3-point arc and Spiral. Each is made from points the user places, the
//! way the 3-point rectangle and ellipse are: press, drag and let go (the first two points), or click
//! one point after another; the last point wanted makes the shape. While points are placed, the
//! shape they would make shows with the pointer as the next one. What each tool makes from its points
//! is in `specs`; this file is what they share:
//!
//! - Shift keeps the second point at 45° steps from the first.
//! - Enter or a double-click makes the shape from the points so far, where there are enough (a circle
//!   on two points is its diameter).
//! - Escape or another tool drops the points. A point that makes no shape (a third point on the line
//!   of the first two) is not kept, and the points before it stay.
//! - A shape is one undo step, and the tool is used up as the other shape tools are.
//!
//! Behaviour ported from VectorCraft's Circle, Three-Point Arc and Spiral tools
//! (storytold/vectorcraft, MIT OR Apache-2.0), without its Smart Guides and Tool Options.

use figcraft_geom::Shape;
use std::f64::consts::{FRAC_PI_4, TAU};

use super::{
    Affine, Gesture, Node, NodeId, NodeKind, Point, PointerEvent, Result, Session, StrokeAlign, ToolId, VectorNetwork, at_angle_step, frame_at,
};

mod specs;
use specs::{Mods, PointShape, spec_of};

/// How near (screen pixels) the last point a press counts as on it, and how far a release must be
/// from the first point to make a drag rather than a click.
const REACH_PX: f64 = 3.0;

/// The points placed so far for the shape being drawn, and the frame or page it goes into.
#[derive(Clone, Debug)]
pub(crate) struct PointDraft {
    pub points: Vec<Point>,
    pub parent: NodeId,
}

impl Mods {
    fn of(ev: &PointerEvent) -> Mods {
        Mods { alt: ev.alt }
    }
}

impl Session {
    /// `p` as the pointer event gives it: `snap_draw` has already snapped it (objects, pixel grid).
    fn point_snap(&self, p: Point) -> Point {
        p
    }

    /// Where the next point goes for the pointer at `ev`, with `placed` already down: on the pixel
    /// grid, and with Shift the second point at a 45° step from the first.
    fn point_next(&self, ev: &PointerEvent, placed: &[Point]) -> Point {
        let p = self.point_snap(ev.p());
        match placed {
            [first] if ev.shift => at_angle_step(*first, p, FRAC_PI_4),
            _ => p,
        }
    }

    /// A press: the first point, or the next one. A press on the last point places nothing (the
    /// second click of a double-click).
    pub(super) fn point_tool_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let Some(spec) = spec_of(self.tool.tool) else { return Ok(()) };
        match self.tool.point_draft.clone() {
            None => {
                let p = self.point_snap(ev.p());
                let ds = self.ds()?;
                let (doc, page) = (ds.doc.clone(), ds.page);
                let parent = frame_at(&doc, page, p, &[]).unwrap_or(page);
                self.tool.point_draft = Some(PointDraft { points: vec![p], parent });
                self.tool.gesture = Gesture::PointTool;
            }
            Some(mut draft) => {
                let p = self.point_next(ev, &draft.points);
                let on_last = draft.points.last().is_some_and(|q| q.distance(p) * ev.zoom < REACH_PX);
                if !on_last {
                    draft.points.push(p);
                    let placed = draft.points.len();
                    self.tool.point_draft = Some(draft);
                    if placed >= spec.wanted {
                        return self.point_tool_finish(Mods::of(ev));
                    }
                }
            }
        }
        self.point_tool_follow(ev);
        Ok(())
    }

    /// The release that ends the press of the first point: after a drag, where the button came up
    /// is the second point. A release without a drag was a click, and the next press places the
    /// second point.
    pub(super) fn point_tool_up(&mut self, ev: &PointerEvent) -> Result<()> {
        let Some(spec) = spec_of(self.tool.tool) else { return Ok(()) };
        let Some(mut draft) = self.tool.point_draft.clone() else { return Ok(()) };
        let first = match draft.points.as_slice() {
            [first] => Some(*first),
            _ => None,
        };
        if let Some(first) = first {
            let p = self.point_next(ev, &draft.points);
            if p.distance(first) * ev.zoom >= REACH_PX {
                draft.points.push(p);
                let placed = draft.points.len();
                self.tool.point_draft = Some(draft);
                if spec.drag_finishes || placed >= spec.wanted {
                    return self.point_tool_finish(Mods::of(ev));
                }
            }
        }
        self.point_tool_follow(ev);
        Ok(())
    }

    /// Show what the points placed so far, with the pointer as the next one, would make; where they
    /// make nothing yet, the line through them.
    pub(super) fn point_tool_follow(&mut self, ev: &PointerEvent) {
        let (Some(spec), Some(draft)) = (spec_of(self.tool.tool), self.tool.point_draft.clone()) else { return };
        self.tool.overlay.markers = draft.points.iter().map(|q| [q.x, q.y]).collect();
        let mut points = draft.points;
        let next = self.point_next(ev, &points);
        points.push(next);
        let (outline, closed) = match (spec.build)(&points, Mods::of(ev)) {
            Some(shape) => shape.outline(),
            None => (points.iter().map(|q| [q.x, q.y]).collect(), false),
        };
        self.tool.overlay.outline = outline;
        self.tool.overlay.outline_closed = closed;
    }

    /// Drop the points placed.
    pub(super) fn point_tool_cancel(&mut self) {
        self.tool.point_draft = None;
        self.tool.gesture = Gesture::None;
        self.tool.overlay.outline.clear();
        self.tool.overlay.markers.clear();
    }

    /// Enter or a double-click: make the shape from the points so far, if there are enough of them.
    pub(crate) fn point_tool_enter(&mut self) -> Result<()> {
        let Some(spec) = spec_of(self.tool.tool) else { return Ok(()) };
        let placed = self.tool.point_draft.as_ref().map_or(0, |d| d.points.len());
        if placed >= spec.min { self.point_tool_finish(Mods::default()) } else { Ok(()) }
    }

    /// Make the shape of the points placed. Points that make none keep the draft, less the last
    /// point, so that another click can try again.
    fn point_tool_finish(&mut self, mods: Mods) -> Result<()> {
        let Some(spec) = spec_of(self.tool.tool) else { return Ok(()) };
        let Some(draft) = self.tool.point_draft.clone() else { return Ok(()) };
        let Some(shape) = (spec.build)(&draft.points, mods) else {
            if let Some(d) = self.tool.point_draft.as_mut()
                && d.points.len() > 1
            {
                d.points.pop();
            }
            return Ok(());
        };
        self.point_tool_make(spec.tool, &draft, &shape)
    }

    /// Make `shape` in the draft's parent (one undo step), select it and end the draft.
    fn point_tool_make(&mut self, tool: ToolId, draft: &PointDraft, shape: &PointShape) -> Result<()> {
        let parent = draft.parent;
        let defaults = self.default_props.shape.clone();
        // The line a path gets: the pencil's ink weight, and its colour, which is white over a dark
        // page or frame (a black line would not show there).
        let weight = self.tool.pencil_ink.weight;
        let line_color = super::handles::pencil_color(self.doc()?, parent);
        self.begin_interaction(tool.label())?;
        self.preview(|doc, sel| {
            let pw = doc.world_transform(parent);
            match shape {
                PointShape::Circle { center, radius } => {
                    let nid = doc.alloc_id();
                    let size = radius * 2.0;
                    let kind = NodeKind::Ellipse { start: 0.0, sweep: TAU, inner: 0.0 };
                    let mut n = Node::new(nid, kind, "Circle".to_string(), size, size);
                    n.transform = pw.inverse() * Affine::translate((center.x - radius, center.y - radius));
                    doc.insert(n, parent, None)?;
                    if let Some(defaults) = &defaults {
                        // Best effort: a default the shape can't take leaves it as drawn.
                        let _ = crate::cmd::edit::apply_copied_props("edit.setDefaultProperties", doc, nid, defaults);
                    }
                    *sel = vec![nid];
                }
                PointShape::Path { path, name } => {
                    // Into the parent's space, then to the path's own corner (as the B-Spline does).
                    let mut path = path.clone();
                    path.apply_affine(pw.inverse());
                    let bb = path.bounding_box();
                    path.apply_affine(Affine::translate((-bb.x0, -bb.y0)));
                    let mut net = VectorNetwork::from_path(&path);
                    net.regions.clear();
                    let id = doc.alloc_id();
                    let mut n = Node::new(id, NodeKind::Vector { network: VectorNetwork::default().into() }, *name, 0.0, 0.0);
                    n.fills.clear();
                    n.strokes = vec![figcraft_color::Paint::solid(line_color)];
                    n.stroke.align = StrokeAlign::Center;
                    n.stroke.weight = weight;
                    n.stroke.cap_start = figcraft_doc::StrokeCap::Round;
                    n.stroke.cap_end = figcraft_doc::StrokeCap::Round;
                    n.stroke.join = figcraft_doc::StrokeJoin::Round;
                    doc.insert(n, parent, None)?;
                    let n = doc.get_mut(id)?;
                    n.kind = NodeKind::Vector { network: net.into() };
                    n.width = bb.width();
                    n.height = bb.height();
                    n.transform = Affine::translate((bb.x0, bb.y0));
                    *sel = vec![id];
                }
            }
            Ok(())
        })?;
        self.commit_interaction()?;
        self.tool.point_draft = None;
        self.tool.gesture = Gesture::None;
        self.tool.overlay.outline.clear();
        self.tool.overlay.markers.clear();
        self.tool.place_at = None;
        if !self.prefs.keep_tool {
            self.set_tool(ToolId::Move);
        }
        Ok(())
    }
}
