//! The Block shadow's end point snaps through the shared snapper (`snapping.rs`): Shift = angle step
//! round the start, otherwise the global snap switches, Ctrl = none.

use figcraft_doc::NodeId;
use figcraft_geom::Point;

use super::snapping::SnapSpec;
use super::{PointerEvent, Session};

impl Session {
    /// The end of a block shadow (page point `p` under the pointer) after snapping, for the shadow
    /// that starts at `anchor`. `skip` is the shape being shadowed.
    pub(super) fn shadow_snap(&mut self, skip: Option<NodeId>, anchor: Point, p: Point, ev: &PointerEvent) -> Point {
        let spec = SnapSpec { skip: skip.into_iter().collect(), anchor: Some(anchor), points: Vec::new() };
        self.snap_drag_point(&spec, p, ev)
    }
}
