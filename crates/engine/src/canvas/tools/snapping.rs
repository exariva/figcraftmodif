//! ONE place for a tool to snap a point it is dragging. A tool calls [`Session::snap_drag_point`] and
//! gets back the snapped page point; it never reads the snap switches, the guides or the angle step
//! itself. Order of what it does:
//!   Ctrl            no snapping at all (and the guides are cleared)
//!   Shift + anchor  the point on a multiple of [`ANGLE_STEP`] round `anchor`
//!   otherwise       path anchors and edges (View > Snap to geometry), the boxes and guides of the
//!                   layers, frames and the page (Snap to objects), whole pixels (Snap to pixel grid).
//! The guides that were hit are put in `overlay.guides` for the canvas to draw.

use figcraft_doc::{Document, NodeId};
use figcraft_geom::Point;
use figcraft_geom::kurbo::{ParamCurve, ParamCurveNearest};

use super::{PointerEvent, Session, at_angle_step};

/// The angle step Shift snaps to (radians): 15 degrees, as the Gradient tool and the Pen use. The one
/// place to change it, or to read it from a preference.
pub(crate) const ANGLE_STEP: f64 = std::f64::consts::PI / 12.0;

/// What a tool tells the snapper about its drag.
#[derive(Clone, Debug, Default)]
pub(crate) struct SnapSpec {
    /// Layers that are being edited: their own boxes are not snap targets.
    pub skip: Vec<NodeId>,
    /// The fixed end of what is dragged (a line's start). With it, Shift snaps the angle.
    pub anchor: Option<Point>,
    /// Extra points to snap to (the edited layer's corners and middles, say).
    pub points: Vec<Point>,
}

/// The nearest path anchor and the nearest point on a path outline, each within `reach`.
fn outline_snap(doc: &Document, page: NodeId, p: Point, reach: f64) -> (Option<Point>, Option<Point>) {
    let mut anchor: Option<(f64, Point)> = None;
    let mut edge: Option<(f64, Point)> = None;
    for c in crate::vectoredit::trim_crossings::outline_curves(doc, page) {
        for a in [c.p0, c.p3] {
            let d = a.distance(p);
            if d <= reach && anchor.is_none_or(|b| d < b.0) {
                anchor = Some((d, a));
            }
        }
        let near = c.nearest(p, 1e-3);
        let d = near.distance_sq.sqrt();
        if d <= reach && edge.is_none_or(|b| d < b.0) {
            edge = Some((d, c.eval(near.t)));
        }
    }
    (anchor.map(|a| a.1), edge.map(|e| e.1))
}

impl Session {
    /// `p` (a page point under the pointer) after snapping, for the drag described by `spec`.
    pub(crate) fn snap_drag_point(&mut self, spec: &SnapSpec, p: Point, ev: &PointerEvent) -> Point {
        self.tool.overlay.guides.clear();
        if ev.ctrl {
            return p;
        }
        if let (true, Some(anchor)) = (ev.shift, spec.anchor) {
            return at_angle_step(anchor, p, ANGLE_STEP);
        }
        let (geometry, objects, pixel) =
            self.ds().map(|d| (d.view.snap_geometry, d.view.snap_objects, d.view.snap_pixel)).unwrap_or((true, true, true));
        let reach = 6.0 / ev.zoom.max(1e-6);
        let (Ok(doc), Ok(page)) = (self.doc(), self.page()) else { return p };
        let (anchor, edge) = if geometry { outline_snap(doc, page, p, reach) } else { (None, None) };
        if let Some(a) = anchor {
            return a;
        }
        let mut targets = crate::snap::Targets::gather(doc, page, &spec.skip);
        for q in spec.points.iter().copied().chain(super::snap_modes::points(doc, page, &spec.skip, true)) {
            targets.add_point(q);
        }
        // `snap_point` returns the correction to add to the point, not the snapped point.
        let (dx, dy, guides) = if objects { targets.snap_point(p.x, p.y, reach) } else { (0.0, 0.0, Vec::new()) };
        if guides.is_empty() {
            if let Some(e) = edge {
                return e;
            }
            return if pixel { Point::new(p.x.round(), p.y.round()) } else { p };
        }
        self.tool.overlay.guides = guides;
        Point::new(p.x + dx, p.y + dy)
    }
}
