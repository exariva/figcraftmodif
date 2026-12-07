//! The B-Spline tool. Click to place a control point, Shift-click to make it a "fixed" point
//! (the curve goes through it), click the first point (with 3 or more) to close, double-click or
//! press Enter to finish, Escape to drop what is being drawn.
//!
//! The curve itself comes from `figcraft_geom::bspline::bspline_path`; the tool wraps that in the
//! document's normal vector node so undo, save and export all work as they do for the Pen.
//! Behaviour ported from TraceDraw's B-Spline tool (tracedraw/tracedraw, MIT OR Apache-2.0).

use figcraft_geom::Point;
use serde_json::json;

use super::{Gesture, PointerEvent, Result, Session};

/// The B-Spline in progress: the points placed, whether the curve closes, and the id of the
/// vector that has been made (once two points are down, every later click rewrites that node, so
/// the whole path is one undo step).
#[derive(Clone, Debug, Default)]
pub(crate) struct BsplineDraft {
    pub points: Vec<(Point, bool)>,
    pub closed: bool,
    pub id: Option<figcraft_doc::NodeId>,
}

impl Session {
    pub(super) fn bspline_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let p = ev.p();
        let near = 6.0 / ev.zoom.max(1e-6);
        let on_first = self.tool.bspline.as_ref().is_some_and(|b| b.points.first().is_some_and(|(q, _)| (*q - p).hypot() < near));
        let on_last = self.tool.bspline.as_ref().and_then(|b| b.points.last()).is_some_and(|(q, _)| (*q - p).hypot() < near);
        if on_first && self.tool.bspline.as_ref().is_some_and(|b| b.points.len() >= 3) {
            if let Some(b) = self.tool.bspline.as_mut() {
                b.closed = true;
            }
            return self.bspline_update();
        }
        if on_last {
            return self.bspline_finish();
        }
        let draft = self.tool.bspline.get_or_insert_with(BsplineDraft::default);
        draft.points.push((p, ev.shift));
        self.tool.gesture = Gesture::PenDrag { anchor: p, press: p };
        self.bspline_update()
    }

    pub(super) fn bspline_update(&mut self) -> Result<()> {
        let Some(draft) = self.tool.bspline.clone() else { return Ok(()) };
        self.tool.overlay.pen = draft.points.iter().map(|(p, _)| [p.x, p.y]).collect();
        if draft.points.len() < 2 {
            return Ok(());
        }
        let cps: Vec<figcraft_geom::bspline::ControlPoint> =
            draft.points.iter().map(|(p, fixed)| figcraft_geom::bspline::ControlPoint { p: *p, fixed: *fixed }).collect();
        let path = figcraft_geom::bspline::bspline_path(&cps, draft.closed);
        if path.elements().is_empty() {
            return Ok(());
        }
        let svg = path.to_svg();
        let page = self.page()?;
        let parent = self.doc()?.node(page).map(|n| n.id).unwrap_or(page);
        match draft.id {
            Some(id) if self.doc()?.contains(id) => {
                self.execute("node.setPath", &json!({"id": id, "path": svg, "closed": draft.closed}))?;
            }
            _ => {
                let r = self.execute(
                    "node.create",
                    &json!({"type": "vector", "path": svg, "closed": draft.closed, "parent": parent, "name": "B-Spline"}),
                )?;
                if let Some(id) = r.get("id").and_then(|v| v.as_u64()).and_then(|n| u32::try_from(n).ok()) {
                    let id = figcraft_doc::NodeId::from(id);
                    if let Some(b) = self.tool.bspline.as_mut() {
                        b.id = Some(id);
                    }
                    self.set_selection(vec![id]);
                }
            }
        }
        Ok(())
    }

    pub(super) fn bspline_finish(&mut self) -> Result<()> {
        self.tool.bspline = None;
        self.tool.overlay.pen.clear();
        self.tool.gesture = Gesture::None;
        Ok(())
    }
}