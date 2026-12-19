//! Snapping for the Block shadow handle and tool, as the Gradient tool's handles snap: Shift puts
//! the end of the shadow on a 15 degree step round its start; otherwise it snaps to anchors and
//! edges of paths, to the layers' boxes and the page guides, and to whole pixels (the three global
//! snap switches); Ctrl turns it all off. The guides that were hit show while dragging.

use figcraft_doc::{Document, NodeId};
use figcraft_geom::Point;
use figcraft_geom::kurbo::{ParamCurve, ParamCurveNearest};

use super::{PointerEvent, Session, at_angle_step};

/// The angle step Shift snaps to.
const STEP: f64 = std::f64::consts::PI / 12.0;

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
    /// The end of a block shadow (page point `p` under the pointer) after snapping, for the shadow
    /// that starts at `anchor`. `skip` is the group being edited (its own parts are not targets).
    pub(super) fn shadow_snap(&mut self, skip: Option<NodeId>, anchor: Point, p: Point, ev: &PointerEvent) -> Point {
        self.tool.overlay.guides.clear();
        if ev.ctrl {
            return p;
        }
        if ev.shift {
            return at_angle_step(anchor, p, STEP);
        }
        let (geometry, objects, pixel) =
            self.ds().map(|d| (d.view.snap_geometry, d.view.snap_objects, d.view.snap_pixel)).unwrap_or((true, true, true));
        let reach = 6.0 / ev.zoom.max(1e-6);
        let (Ok(doc), Ok(page)) = (self.doc(), self.page()) else { return p };
        let (a, edge) = if geometry { outline_snap(doc, page, p, reach) } else { (None, None) };
        if let Some(a) = a {
            return a;
        }
        let skipped: Vec<NodeId> = skip.into_iter().collect();
        let targets = crate::snap::Targets::gather(doc, page, &skipped);
        // `snap_point` returns the correction to add to the point.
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
