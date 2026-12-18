//! Snapping for the drawing tools that place points: the point tools (Circle, 3-point arc, Spiral),
//! the 3-point rectangle and ellipse, the B-Spline, the Curvature tool and the Polyline. Their
//! pointer position snaps the way the Pen's does (`vectoredit::point_snap`): to the points and
//! segment midpoints of the vectors on the page, the edges and centres of the layers around it, the
//! guides and the pixel grid, with the guides it snapped to shown. The View menu's "Snap to
//! objects" and "Snap to pixel grid" switch it, and Ctrl/Cmd suppresses it while held. Shift, which
//! these tools use to constrain an angle or make a square, leaves only the pixel grid.
//!
//! It is done once, on the pointer event, before the tool sees it: a tool reads `ev.p()` and needs
//! no snapping of its own. The Pen and the shape tools snap themselves and are not in this list.

use super::{Point, PointerEvent, Session, ToolId};

impl ToolId {
    /// Whether the tool's pointer position is snapped by [`Session::snap_draw_event`].
    pub(super) fn snaps_points(self) -> bool {
        matches!(
            self,
            ToolId::Circle
                | ToolId::ThreePointArc
                | ToolId::Spiral
                | ToolId::ThreePointRectangle
                | ToolId::ThreePointEllipse
                | ToolId::Bspline
                | ToolId::Curvature
                | ToolId::Polyline
        )
    }
}

impl Session {
    /// `ev` with its position snapped for the active drawing tool (its guides go to the overlay), or
    /// `None` where the tool doesn't snap here or the snap targets can't be had (the event stands).
    pub(super) fn snap_draw_event(&mut self, ev: &PointerEvent) -> Option<PointerEvent> {
        if !self.acting_tool().snaps_points() {
            return None;
        }
        // The tool's own points are targets too, so that a point lines up with those already placed.
        let mut placed: Vec<Point> = Vec::new();
        if let Some(d) = &self.tool.point_draft {
            placed.extend(d.points.iter().copied());
        }
        if let Some(d) = &self.tool.three_point {
            placed.push(d.a);
            placed.extend(d.b);
        }
        let (p, guides) = if ev.shift {
            let pixel = self.ds().map(|d| d.view.snap_pixel).unwrap_or(true);
            (if pixel { Point::new(ev.x.round(), ev.y.round()) } else { ev.p() }, Vec::new())
        } else {
            self.snap_pen(ev, None, &placed).ok()?
        };
        self.tool.overlay.guides = guides;
        let mut snapped = ev.clone();
        snapped.x = p.x;
        snapped.y = p.y;
        Some(snapped)
    }
}
