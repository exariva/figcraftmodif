//! The Perspective tool (CorelDRAW's Add Perspective, TraceDraw's perspective effect, as a tool).
//! With shapes selected it shows the four corners of their plane; drag a corner and the shapes
//! follow it live, one undo step when you let go. The effect stays open: pick the tool on the same
//! shapes later and the corners are where you left them (see `cmd/perspective.rs`).
//!
//! Click a shape to select it, click empty canvas to deselect. Alt-click another shape that has a
//! perspective to copy its plane onto the selection. While dragging a corner: Shift keeps it on the
//! row or column it started on, Ctrl moves the corner beside it the mirror way (one-point
//! perspective), Alt does the same with the corner above or below it. Escape cancels the drag.

use figcraft_doc::NodeId;
use figcraft_doc::geometry::select_target;
use figcraft_geom::perspective::{Edge, narrowed};
use figcraft_geom::{Point, Vec2};
use serde_json::json;

use super::{Gesture, PointerEvent, Result, Session};

/// How far (screen pixels) the pointer must travel before a press on a corner counts as a drag.
const SLOP_PX: f64 = 3.0;
/// How near (screen pixels) the pointer must be to a corner to take it.
const GRAB_PX: f64 = 9.0;

/// The plane with corner `corner` moved by `delta` from `origin`. `keys` is (Shift, Ctrl, Alt): Shift
/// keeps the corner on its row or column (the axis it moved further along); Ctrl moves the corner on
/// the same row the mirror way about the plane's centre line (one-point perspective); Alt does that
/// with the corner in the same column. The corners are top-left, top-right, bottom-right, bottom-left.
pub fn dragged_quad(quad: [Point; 4], corner: usize, origin: Point, delta: Vec2, keys: (bool, bool, bool)) -> [Point; 4] {
    let (shift, ctrl, alt) = keys;
    let mut d = delta;
    if shift {
        if d.x.abs() >= d.y.abs() {
            d.y = 0.0;
        } else {
            d.x = 0.0;
        }
    }
    let p = origin + d;
    let mut q = quad;
    let Some(slot) = q.get_mut(corner) else { return quad };
    *slot = p;
    let cx = quad.iter().map(|c| c.x).sum::<f64>() / 4.0;
    let cy = quad.iter().map(|c| c.y).sum::<f64>() / 4.0;
    // The corner on the same row (0 with 1, 2 with 3) and the one in the same column (0 with 3, 1 with 2).
    let (row, column) = (corner ^ 1, 3 - corner);
    if ctrl && let Some(o) = q.get_mut(row) {
        *o = Point::new(2.0 * cx - p.x, p.y);
    }
    if alt && let Some(o) = q.get_mut(column) {
        *o = Point::new(p.x, 2.0 * cy - p.y);
    }
    q
}

impl Session {
    /// The layers the tool works on (the selection) and the plane they are on now: what the canvas
    /// draws the four corner handles from.
    pub fn perspective_plane(&self) -> Option<(Vec<NodeId>, [Point; 4])> {
        let doc = self.doc().ok()?;
        let ids = self.selection();
        if ids.is_empty() {
            return None;
        }
        let (_, quad) = crate::cmd::perspective::plane_of(doc, &ids)?;
        Some((ids, quad))
    }

    pub(super) fn perspective_down(&mut self, ev: &PointerEvent) -> Result<()> {
        // A corner of the current plane: take it.
        if let Some((ids, quad)) = self.perspective_plane() {
            let reach = GRAB_PX / ev.zoom.max(1e-6);
            if let Some((corner, origin)) = quad.iter().copied().enumerate().find(|(_, q)| q.distance(ev.p()) <= reach) {
                self.begin_interaction("Perspective")?;
                self.tool.gesture = Gesture::PerspectiveDrag { ids, corner, origin, quad, start: ev.p(), moved: false };
                return Ok(());
            }
        }
        // Otherwise pick a shape.
        let (doc, sel, page) = {
            let ds = self.ds()?;
            (ds.doc.clone(), ds.selection.clone(), ds.page)
        };
        let leaf = self.hit_pick(&doc, page, ev.p(), ev.tol() * 2.0, false);
        let id = leaf.map(|leaf| select_target(&doc, leaf, &sel, false)).filter(|id| *id != page);
        self.tool.overlay.lasso.clear();
        match id {
            Some(id) if ev.alt && !sel.is_empty() && !sel.contains(&id) => {
                self.execute("vector.perspectiveCopy", &json!({"ids": sel, "from": id}))?;
            }
            Some(id) => self.set_selection(vec![id]),
            None => self.set_selection(Vec::new()),
        }
        Ok(())
    }

    /// The drag: every move puts the layers' original geometry through the new plane.
    pub(super) fn perspective_drag(&mut self, ev: &PointerEvent) -> Result<()> {
        let Gesture::PerspectiveDrag { ids, corner, origin, quad, start, mut moved } = std::mem::take(&mut self.tool.gesture) else { return Ok(()) };
        moved |= (ev.p() - start).hypot() * ev.zoom.max(1e-6) >= SLOP_PX;
        if moved {
            let q = dragged_quad(quad, corner, origin, ev.p() - start, (ev.shift, ev.ctrl, ev.alt));
            // A corner set that is not a convex shape is refused: the last good plane stays.
            let _ = self.preview(|doc, _| crate::cmd::perspective::set_corners(doc, &ids, q).map(|_| ()));
        }
        self.tool.gesture = Gesture::PerspectiveDrag { ids, corner, origin, quad, start, moved };
        Ok(())
    }

    /// Let go: one undo step (none when the corner was only clicked).
    pub(super) fn perspective_up(&mut self) -> Result<()> {
        self.commit_interaction()
    }

    /// The bar's Edge (0 top, 1 bottom, 2 left, 3 right), Amount and Slide (percent): put the selection
    /// on that plane, worked out from its original geometry. Live while `done` is false, one undo
    /// step when it is true.
    pub fn perspective_params(&mut self, edge: usize, amount: f64, slide: f64, done: bool) -> Result<()> {
        let ids = self.selection();
        let edge = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right].get(edge).copied().unwrap_or(Edge::Top);
        self.begin_interaction("Perspective")?;
        let applied =
            self.preview(|doc, _| crate::cmd::perspective::apply(doc, &ids, &|r| Ok(narrowed(r, edge, amount / 100.0, slide / 100.0))).map(|_| ()));
        if done {
            self.commit_interaction()?;
        }
        applied
    }

    /// Put the selection on exactly this plane (the panel's corner fields). Live while `done` is
    /// false, one undo step when it is true.
    pub fn perspective_corners(&mut self, quad: [Point; 4], done: bool) -> Result<()> {
        let ids = self.selection();
        self.begin_interaction("Perspective")?;
        let applied = self.preview(|doc, _| crate::cmd::perspective::set_corners(doc, &ids, quad).map(|_| ()));
        if done {
            self.commit_interaction()?;
        }
        applied
    }
}
