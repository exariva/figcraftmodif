//! The Block shadow tool (TraceDraw's Block Shadow effect, as a tool). Press on a shape and drag:
//! the shadow runs from the press point to the pointer, so the drag sets its depth and direction
//! (a line shows it while you drag). Letting go casts a live block shadow (`vector.blockShadow`),
//! one undo step. On a shape that already has one it changes that shadow instead. A click without
//! a drag only selects. Escape during the drag casts nothing.

use figcraft_doc::geometry::select_target;
use figcraft_geom::Point;
use serde_json::json;

use super::{Gesture, PointerEvent, Result, Session};

/// How far (screen pixels) the pointer must travel before the press counts as a drag.
const SLOP_PX: f64 = 3.0;

impl Session {
    pub(super) fn shadow_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let (doc, sel, page) = {
            let ds = self.ds()?;
            (ds.doc.clone(), ds.selection.clone(), ds.page)
        };
        let leaf = self.hit_pick(&doc, page, ev.p(), ev.tol() * 2.0, false);
        let id = leaf.map(|leaf| select_target(&doc, leaf, &sel, false)).filter(|id| *id != page);
        self.tool.overlay.lasso.clear();
        if let Some(id) = id {
            self.set_selection(vec![id]);
            self.tool.gesture = Gesture::ShadowDrag { id, start: ev.p(), moved: false };
        }
        Ok(())
    }

    /// The drag: a line from the press to the pointer.
    pub(super) fn shadow_drag(&mut self, ev: &PointerEvent) -> Result<()> {
        let Gesture::ShadowDrag { id, start, mut moved } = std::mem::take(&mut self.tool.gesture) else { return Ok(()) };
        moved |= (ev.p() - start).hypot() * ev.zoom.max(1e-6) >= SLOP_PX;
        if moved {
            let end = self.shadow_snap(Some(id), start, ev.p(), ev);
            self.tool.overlay.lasso = vec![[start.x, start.y], [end.x, end.y]];
        }
        self.tool.gesture = Gesture::ShadowDrag { id, start, moved };
        Ok(())
    }

    pub(super) fn shadow_up(&mut self, id: figcraft_doc::NodeId, start: Point, moved: bool, ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.lasso.clear();
        let end = self.shadow_snap(Some(id), start, ev.p(), ev);
        self.tool.overlay.guides.clear();
        let v = end - start;
        if !moved || v.hypot() * ev.zoom.max(1e-6) < SLOP_PX {
            return Ok(());
        }
        let angle = (-v.y).atan2(v.x).to_degrees();
        self.execute("vector.blockShadow", &json!({"ids": [id], "depth": v.hypot(), "angle": angle}))?;
        Ok(())
    }
}
