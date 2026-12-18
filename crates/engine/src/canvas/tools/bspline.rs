//! The B-Spline tool. Click to place a control point, Shift-click to make it a "fixed" point
//! (the curve goes through it), click the first point (with 3 or more) to close, double-click or
//! press Enter or Escape to finish. Alt-click a point (or Backspace for the last one) takes it out.
//!
//! The curve itself comes from `figcraft_geom::bspline::bspline_path`; the tool wraps that in the
//! document's normal vector node so undo, save and export all work as they do for the Pen.
//! The control points are saved on the layer (in its own space), so with the tool active a click on
//! one of a finished curve's points picks it up again: drag a point to move it, Shift-click to
//! fix or free it, click elsewhere to extend. A curve edited by another tool (the Pen, node edit)
//! no longer matches what was saved, so it stays a plain curve.
//! Behaviour ported from TraceDraw's B-Spline tool (tracedraw/tracedraw, MIT OR Apache-2.0).

use figcraft_geom::{Affine, Point, Shape};
use serde_json::{Value, json};

use super::{Gesture, Node, NodeId, NodeKind, PointerEvent, Result, Session, StrokeAlign, VectorNetwork, frame_at};

/// Where a B-Spline layer keeps its control points (JSON, in the layer's own space) and a stamp of its
/// outline when they were saved.
pub(crate) const DATA_KEY: &str = "figcraft.bspline";

/// The B-Spline in progress: the points placed (with whether each is "fixed"), whether the curve
/// closes, where it lives, and the vector made for it (once two points are down, every later click
/// rewrites that node, so the whole curve is one undo step).
#[derive(Clone, Debug, Default)]
pub(crate) struct BsplineDraft {
    pub points: Vec<(Point, bool)>,
    pub closed: bool,
    pub parent: Option<NodeId>,
    pub id: Option<NodeId>,
    /// Picked up from a finished curve (its points drag; the ends do not finish or close it).
    pub resumed: bool,
    /// The undo step has been opened (the first change opens it).
    pub begun: bool,
}

/// A stamp of a vector's outline: when it differs from the saved one, someone else edited the path.
fn outline_stamp(n: &Node) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", n.kind).hash(&mut h);
    format!("{:x}", h.finish())
}

/// The draft a finished B-Spline layer saved, with its points in page space; None when the layer has
/// none or its outline was edited since.
fn draft_of(doc: &figcraft_doc::Document, id: NodeId) -> Option<BsplineDraft> {
    let n = doc.node(id)?;
    let saved: Value = serde_json::from_str(n.plugin_data.get(DATA_KEY)?).ok()?;
    if saved.get("stamp")?.as_str()? != outline_stamp(n) {
        return None;
    }
    let world = doc.world_transform(id);
    let points = saved
        .get("points")?
        .as_array()?
        .iter()
        .filter_map(|v| {
            let a = v.as_array()?;
            Some((world * Point::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?), a.get(2)?.as_bool()?))
        })
        .collect::<Vec<_>>();
    (points.len() >= 2).then(|| BsplineDraft {
        points,
        closed: saved.get("closed").and_then(Value::as_bool).unwrap_or(false),
        parent: n.parent,
        id: Some(id),
        resumed: true,
        begun: false,
    })
}

impl Session {
    /// The selected finished B-Spline's draft, if there is one.
    fn bspline_selected(&self) -> Option<BsplineDraft> {
        let ds = self.ds().ok()?;
        let [id] = ds.selection[..] else { return None };
        draft_of(&ds.doc, id)
    }

    pub(super) fn bspline_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let p = ev.p();
        let near = 6.0 / ev.zoom.max(1e-6);
        let hit = |b: &BsplineDraft| b.points.iter().position(|(q, _)| (*q - p).hypot() < near);
        // With no curve in progress, a press on a point of the selected finished curve picks it up.
        if self.tool.bspline.is_none()
            && let Some(d) = self.bspline_selected()
            && hit(&d).is_some()
        {
            self.tool.bspline = Some(d);
        }
        let (count, on_point, resumed) = match &self.tool.bspline {
            Some(b) => (b.points.len(), hit(b), b.resumed),
            None => (0, None, false),
        };
        if let Some(i) = on_point {
            if ev.alt {
                // Alt on a point takes it out.
                return self.bspline_remove(i);
            }
            if ev.shift {
                // Shift on a point fixes or frees it.
                if let Some(b) = self.tool.bspline.as_mut() {
                    b.points[i].1 = !b.points[i].1;
                }
                return self.bspline_update();
            }
            if !resumed {
                // A new curve: the first point (with three or more) closes it, the last ends it.
                if i == 0 && count >= 3 {
                    if let Some(b) = self.tool.bspline.as_mut() {
                        b.closed = true;
                    }
                    self.bspline_update()?;
                    return self.bspline_finish();
                }
                if i + 1 == count {
                    return self.bspline_finish();
                }
            }
            self.tool.gesture = Gesture::BsplineDrag { index: i };
            return Ok(());
        }
        if self.tool.bspline.is_none() {
            let page = self.page()?;
            let parent = frame_at(self.doc()?, page, p, &[]).unwrap_or(page);
            self.tool.bspline = Some(BsplineDraft { parent: Some(parent), ..BsplineDraft::default() });
        }
        if let Some(b) = self.tool.bspline.as_mut() {
            b.points.push((p, ev.shift));
        }
        self.tool.gesture = Gesture::None;
        self.bspline_update()
    }

    /// Take point `i` out of the curve in progress or the picked-up one. A curve keeps at least two
    /// points (a new curve with fewer is dropped); a closed one with fewer than three opens.
    pub(crate) fn bspline_remove(&mut self, i: usize) -> Result<()> {
        let Some(b) = self.tool.bspline.as_mut() else { return Ok(()) };
        if i >= b.points.len() {
            return Ok(());
        }
        if b.points.len() <= 2 {
            if b.resumed {
                return Ok(());
            }
            // The whole new curve goes.
            let begun = b.begun;
            self.tool.bspline = None;
            self.tool.overlay.pen.clear();
            self.tool.overlay.outline.clear();
            self.tool.gesture = Gesture::None;
            if begun {
                self.cancel_interaction()?;
            }
            return Ok(());
        }
        b.points.remove(i);
        if b.closed && b.points.len() < 3 {
            b.closed = false;
        }
        self.tool.gesture = Gesture::None;
        self.bspline_update()
    }

    /// Undo while a new curve is drawn: the last point goes. False when no curve is being drawn.
    pub(crate) fn bspline_undo(&mut self) -> Result<bool> {
        let Some(b) = self.tool.bspline.as_ref() else { return Ok(false) };
        if b.resumed {
            return Ok(false);
        }
        let last = b.points.len().saturating_sub(1);
        self.bspline_remove(last)?;
        Ok(true)
    }

    /// A point of the curve in progress follows the pointer.
    pub(super) fn bspline_drag(&mut self, index: usize, ev: &PointerEvent) -> Result<()> {
        if let Some(b) = self.tool.bspline.as_mut()
            && let Some(point) = b.points.get_mut(index)
        {
            point.0 = ev.p();
        }
        self.bspline_update()
    }

    /// The line to the pointer and the control points, so the curve shows while it is drawn; with no
    /// curve in progress, the points of the selected finished one.
    pub(super) fn bspline_follow(&mut self, ev: &PointerEvent) {
        let draft = self.tool.bspline.clone().or_else(|| self.bspline_selected());
        let Some(d) = draft else {
            self.tool.overlay.pen.clear();
            self.tool.overlay.outline.clear();
            return;
        };
        self.tool.overlay.pen = d.points.iter().map(|(p, _)| [p.x, p.y]).collect();
        self.tool.overlay.outline.clear();
        if self.tool.bspline.is_none() || matches!(self.tool.gesture, Gesture::BsplineDrag { .. }) {
            return;
        }
        // The curve as it would be with one more point where the pointer is.
        let mut cps: Vec<figcraft_geom::bspline::ControlPoint> =
            d.points.iter().map(|(p, fixed)| figcraft_geom::bspline::ControlPoint { p: *p, fixed: *fixed }).collect();
        if !d.closed {
            cps.push(figcraft_geom::bspline::ControlPoint { p: ev.p(), fixed: false });
        }
        let path = figcraft_geom::bspline::bspline_path(&cps, d.closed);
        let mut line = Vec::new();
        figcraft_geom::kurbo::flatten(path.iter(), 0.4, |el| match el {
            figcraft_geom::kurbo::PathEl::MoveTo(p) | figcraft_geom::kurbo::PathEl::LineTo(p) => line.push([p.x, p.y]),
            _ => {}
        });
        if line.len() < 2
            && let Some((last, _)) = d.points.last()
        {
            line = vec![[last.x, last.y], [ev.p().x, ev.p().y]];
        }
        self.tool.overlay.outline = line;
        self.tool.overlay.outline_closed = false;
    }

    /// Rebuild the curve's vector node from the points placed so far, and save the points on it.
    pub(super) fn bspline_update(&mut self) -> Result<()> {
        let Some(draft) = self.tool.bspline.clone() else { return Ok(()) };
        self.tool.overlay.pen = draft.points.iter().map(|(p, _)| [p.x, p.y]).collect();
        if draft.points.len() < 2 {
            if let Ok(ds) = self.ds_mut() {
                ds.revision += 1;
            }
            return Ok(());
        }
        let cps: Vec<figcraft_geom::bspline::ControlPoint> =
            draft.points.iter().map(|(p, fixed)| figcraft_geom::bspline::ControlPoint { p: *p, fixed: *fixed }).collect();
        let mut path = figcraft_geom::bspline::bspline_path(&cps, draft.closed);
        if path.elements().is_empty() {
            return Ok(());
        }
        let page = self.page()?;
        let parent = draft.parent.unwrap_or(page);
        if !draft.begun {
            self.begin_interaction("B-Spline")?;
        }
        // The line a new curve gets: the pencil's ink weight, and its colour, which is white over a dark
        // page or frame (a black line would not show there).
        let weight = self.tool.pencil_ink.weight;
        let line_color = super::handles::pencil_color(self.doc()?, parent);
        let mut made = None;
        let stored_id = draft.id;
        // Each change is a live preview of the whole curve, rebuilt from the start of the gesture.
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
                    let mut n = Node::new(id, NodeKind::Vector { network: VectorNetwork::default().into() }, "B-Spline", 0.0, 0.0);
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
            // The points in the layer's own space, with a stamp of the outline they made.
            let back = doc.world_transform(id).inverse();
            let points: Vec<Value> = draft
                .points
                .iter()
                .map(|(p, fixed)| {
                    let q = back * *p;
                    json!([q.x, q.y, fixed])
                })
                .collect();
            let n = doc.get_mut(id)?;
            let stamp = outline_stamp(n);
            n.plugin_data.insert(DATA_KEY.into(), json!({"points": points, "closed": draft.closed, "stamp": stamp}).to_string());
            *sel = vec![id];
            made = Some(id);
            Ok(())
        })?;
        if let Some(b) = self.tool.bspline.as_mut() {
            b.id = made;
            b.begun = true;
        }
        Ok(())
    }

    /// End the curve (keeping what was drawn): a click on the last point, double-click, Enter, Escape,
    /// a tool switch.
    pub(crate) fn bspline_finish(&mut self) -> Result<()> {
        let changed = self.tool.bspline.take().is_some_and(|b| b.begun);
        self.tool.overlay.pen.clear();
        self.tool.overlay.outline.clear();
        self.tool.gesture = Gesture::None;
        if changed {
            self.commit_interaction()?;
        }
        Ok(())
    }
}
