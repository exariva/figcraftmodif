//! The Polyline tool. Click to place a node: the segments between nodes are straight. Shift keeps
//! the segment being placed on a multiple of 15° around the last node. Click the first node (with
//! three or more) to close the shape, click the last node, double-click, or press Enter or Escape
//! to finish. Alt-click a node (or Backspace for the last one) takes it out.
//!
//! The path is the document's normal vector node, so undo, save and export work as they do for the
//! Pen. Every click rewrites that one node, so the whole polyline is one undo step.
//! Behaviour ported from TraceDraw's Polyline tool (tracedraw/tracedraw, MIT OR Apache-2.0).

use figcraft_geom::{Affine, Point, Shape};

use super::{Gesture, Node, NodeId, NodeKind, PointerEvent, Result, Session, StrokeAlign, VectorNetwork, frame_at};

/// The polyline in progress: the nodes placed, whether the shape closes, where it lives, and the
/// vector made for it (once two nodes are down, every later click rewrites that node).
#[derive(Clone, Debug, Default)]
pub(crate) struct PolylineDraft {
    pub points: Vec<Point>,
    pub closed: bool,
    pub parent: Option<NodeId>,
    pub id: Option<NodeId>,
    /// The undo step has been opened (the first change opens it).
    pub begun: bool,
}

/// `to`, moved onto the nearest multiple of 15° around `from`, at the same distance.
pub(crate) fn snap_angle(from: Point, to: Point) -> Point {
    let d = to - from;
    let len = d.hypot();
    if len < 1e-9 {
        return to;
    }
    let step = std::f64::consts::PI / 12.0;
    let a = (d.y.atan2(d.x) / step).round() * step;
    Point::new(from.x + len * a.cos(), from.y + len * a.sin())
}

impl Session {
    /// Where the next node goes: the pointer, or with Shift the pointer snapped to 15° steps
    /// around the last node.
    fn polyline_next(&self, ev: &PointerEvent) -> Point {
        let p = ev.p();
        match self.tool.polyline.as_ref().and_then(|d| d.points.last()) {
            Some(last) if ev.shift => snap_angle(*last, p),
            _ => p,
        }
    }

    pub(super) fn polyline_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let p = ev.p();
        let near = 6.0 / ev.zoom.max(1e-6);
        let (count, on_point) = match &self.tool.polyline {
            Some(d) => (d.points.len(), d.points.iter().position(|q| (*q - p).hypot() < near)),
            None => (0, None),
        };
        if let Some(i) = on_point {
            if ev.alt {
                // Alt on a node takes it out.
                return self.polyline_remove(i);
            }
            // The first node (with three or more) closes the shape, the last one ends it.
            if i == 0 && count >= 3 {
                if let Some(d) = self.tool.polyline.as_mut() {
                    d.closed = true;
                }
                self.polyline_update()?;
                return self.polyline_finish();
            }
            if i + 1 == count {
                return self.polyline_finish();
            }
            return Ok(());
        }
        if self.tool.polyline.is_none() {
            let page = self.page()?;
            let parent = frame_at(self.doc()?, page, p, &[]).unwrap_or(page);
            self.tool.polyline = Some(PolylineDraft { parent: Some(parent), ..PolylineDraft::default() });
        }
        let next = self.polyline_next(ev);
        if let Some(d) = self.tool.polyline.as_mut() {
            d.points.push(next);
        }
        self.tool.gesture = Gesture::None;
        self.polyline_update()
    }

    /// Take node `i` out of the polyline in progress. A polyline keeps at least two nodes: with
    /// fewer the whole new shape goes. A closed one with fewer than three opens.
    pub(crate) fn polyline_remove(&mut self, i: usize) -> Result<()> {
        let Some(d) = self.tool.polyline.as_mut() else { return Ok(()) };
        if i >= d.points.len() {
            return Ok(());
        }
        if d.points.len() <= 2 {
            let begun = d.begun;
            self.tool.polyline = None;
            self.tool.overlay.pen.clear();
            self.tool.overlay.outline.clear();
            self.tool.gesture = Gesture::None;
            if begun {
                self.cancel_interaction()?;
            }
            return Ok(());
        }
        d.points.remove(i);
        if d.closed && d.points.len() < 3 {
            d.closed = false;
        }
        self.tool.gesture = Gesture::None;
        self.polyline_update()
    }

    /// Back off the last node (Backspace or Delete while drawing). True when a polyline was being
    /// drawn.
    pub(crate) fn polyline_remove_last(&mut self) -> Result<bool> {
        let Some(d) = self.tool.polyline.as_ref() else { return Ok(false) };
        let last = d.points.len().saturating_sub(1);
        self.polyline_remove(last)?;
        Ok(true)
    }

    /// The nodes placed and the rubber band from the last node to the pointer.
    pub(super) fn polyline_follow(&mut self, ev: &PointerEvent) {
        let Some(d) = self.tool.polyline.clone() else {
            self.tool.overlay.pen.clear();
            self.tool.overlay.outline.clear();
            return;
        };
        self.tool.overlay.pen = d.points.iter().map(|p| [p.x, p.y]).collect();
        self.tool.overlay.outline.clear();
        self.tool.overlay.outline_closed = false;
        if d.closed {
            return;
        }
        if let Some(last) = d.points.last() {
            let q = self.polyline_next(ev);
            self.tool.overlay.outline = vec![[last.x, last.y], [q.x, q.y]];
        }
    }

    /// Rebuild the polyline's vector node from the nodes placed so far.
    pub(super) fn polyline_update(&mut self) -> Result<()> {
        let Some(draft) = self.tool.polyline.clone() else { return Ok(()) };
        self.tool.overlay.pen = draft.points.iter().map(|p| [p.x, p.y]).collect();
        if draft.points.len() < 2 {
            if let Ok(ds) = self.ds_mut() {
                ds.revision += 1;
            }
            return Ok(());
        }
        let mut path = figcraft_geom::kurbo::BezPath::new();
        for (i, p) in draft.points.iter().enumerate() {
            if i == 0 {
                path.move_to(*p);
            } else {
                path.line_to(*p);
            }
        }
        if draft.closed {
            path.close_path();
        }
        let page = self.page()?;
        let parent = draft.parent.unwrap_or(page);
        if !draft.begun {
            self.begin_interaction("Polyline")?;
        }
        // The line a new polyline gets: the pencil's ink weight, and its colour, which is white over
        // a dark page or frame (a black line would not show there).
        let weight = self.tool.pencil_ink.weight;
        let line_color = super::handles::pencil_color(self.doc()?, parent);
        let mut made = None;
        let stored_id = draft.id;
        // Each change is a live preview of the whole polyline, rebuilt from the start of the gesture.
        self.preview(|doc, sel| {
            // Into the parent's space, then to the path's own corner.
            path.apply_affine(doc.world_transform(parent).inverse());
            let bb = path.bounding_box();
            path.apply_affine(Affine::translate((-bb.x0, -bb.y0)));
            let mut net = VectorNetwork::from_path(&path);
            if !draft.closed {
                net.regions.clear();
            }
            let id = match stored_id {
                Some(id) if doc.contains(id) => id,
                _ => {
                    let id = doc.alloc_id();
                    let mut n = Node::new(id, NodeKind::Vector { network: VectorNetwork::default().into() }, "Polyline", 0.0, 0.0);
                    n.fills.clear();
                    n.strokes = vec![figcraft_color::Paint::solid(line_color)];
                    n.stroke.align = StrokeAlign::Center;
                    n.stroke.weight = weight;
                    n.stroke.cap_start = figcraft_doc::StrokeCap::Round;
                    n.stroke.cap_end = figcraft_doc::StrokeCap::Round;
                    n.stroke.join = figcraft_doc::StrokeJoin::Round;
                    doc.insert(n, parent, None)?;
                    id
                }
            };
            let n = doc.get_mut(id)?;
            n.kind = NodeKind::Vector { network: net.into() };
            n.width = bb.width();
            n.height = bb.height();
            n.transform = Affine::translate((bb.x0, bb.y0));
            if draft.closed && n.fills.is_empty() {
                n.fills = vec![figcraft_color::Paint::solid(figcraft_color::Color::DEFAULT_SHAPE)];
            }
            *sel = vec![id];
            made = Some(id);
            Ok(())
        })?;
        if let Some(d) = self.tool.polyline.as_mut() {
            d.id = made;
            d.begun = true;
        }
        Ok(())
    }

    /// End the polyline (keeping what was drawn): a click on the last node, double-click, Enter,
    /// Escape, a tool switch.
    pub(crate) fn polyline_finish(&mut self) -> Result<()> {
        let changed = self.tool.polyline.take().is_some_and(|d| d.begun);
        self.tool.overlay.pen.clear();
        self.tool.overlay.outline.clear();
        self.tool.gesture = Gesture::None;
        if changed {
            self.commit_interaction()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_keeps_the_distance_and_lands_on_a_15_degree_step() {
        let from = Point::new(10.0, 20.0);
        for to in [Point::new(110.0, 25.0), Point::new(-40.0, 90.0), Point::new(12.0, -80.0), Point::new(60.0, 61.0)] {
            let s = snap_angle(from, to);
            assert!(((s - from).hypot() - (to - from).hypot()).abs() < 1e-9);
            let deg = (s.y - from.y).atan2(s.x - from.x).to_degrees();
            assert!((deg / 15.0 - (deg / 15.0).round()).abs() < 1e-9, "{deg} is not a multiple of 15");
        }
    }

    #[test]
    fn snap_leaves_a_point_on_the_last_node_alone() {
        let p = Point::new(5.0, 5.0);
        assert_eq!(snap_angle(p, p), p);
    }
}
