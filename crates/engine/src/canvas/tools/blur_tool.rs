//! The Blur tool (task T30): press on an object and drag to set its Blur FX
//! (`figcraft_doc::blur_fx`) on the canvas, with the blur showing live while you drag.
//!
//! What the drag sets depends on the object's blur type (a new blur starts as a Gaussian):
//! - Gaussian: a ramp from the press (sharp) to the pointer (full radius). A uniform Gaussian becomes
//!   a linear ramp; a radial or tilt-shift one keeps its mode and takes the new start and end.
//! - Gaussian with a Freeform ramp: the press places a pin there (landing on a pin takes that one),
//!   the drag length is its radius, and a click adds a pin with the blur's own radius. Moving a pin
//!   or taking one away is done in the panel.
//! - Spin and Zoom: the press is the centre, the drag length the amount.
//! - Motion: the drag direction is the angle, its length the distance.
//! - The other types have no point to place: a drag does nothing, a click adds or selects.
//!
//! A click without a drag selects the object, and gives it the default blur if it has none. The end
//! of the drag snaps through the shared snapper (Shift = 15 degree steps round the press, Ctrl = no
//! snapping). The whole drag is one undo step. The settings are made by `blurFx.set`; this file only
//! turns a drag into them ([`drag_settings`], pure and tested).
//!
//! Escape cancels a drag in progress (`Session::escape` cancels the open interaction of a busy
//! gesture). The handles that stay on the canvas afterwards are drawn and dragged by
//! `figcraft-ui-egui` (`canvas/blur_fx_handles.rs`).

use figcraft_doc::blur_fx::{BlurFx, BlurKind, MAX_DISTANCE, MAX_PINS, MAX_RADIUS, Pin, RampMode};
use figcraft_doc::geometry::select_target;
use figcraft_doc::{Document, NodeId};
use figcraft_geom::Point;
use serde_json::{Value, json};

use super::snapping::SnapSpec;
use super::{Gesture, PointerEvent, Result, Session};

/// How far (screen pixels) the pointer must travel before the press counts as a drag.
const SLOP_PX: f64 = 3.0;

/// A page point in the object's own space (units from its top-left), `None` if the object has no
/// usable box or transform.
fn local_point(doc: &Document, id: NodeId, p: Point) -> Option<Point> {
    let n = doc.node(id)?;
    if !(n.width.is_finite() && n.height.is_finite() && n.width > 0.0 && n.height > 0.0) {
        return None;
    }
    let q = doc.world_transform(id).inverse() * p;
    (q.x.is_finite() && q.y.is_finite()).then_some(q)
}

/// The settings a drag from `a` to `b` (points in the object's own space) gives a blur that has
/// `current`, for an object of `size`. An empty object when the type has nothing to place.
pub(crate) fn drag_settings(current: &BlurFx, a: Point, b: Point, size: (f64, f64)) -> Value {
    let unit = |p: Point| json!([p.x / size.0.max(1e-9), p.y / size.1.max(1e-9)]);
    let v = b - a;
    let len = v.hypot();
    match current.kind {
        k if k.uses_ramp() && current.ramp.uses_pins() => pin_settings(current, a, b, size),
        k if k.uses_ramp() => {
            let ramp = if current.ramp == RampMode::Uniform { RampMode::Linear } else { current.ramp };
            json!({"ramp": ramp, "start": unit(a), "end": unit(b)})
        }
        BlurKind::Spin | BlurKind::Zoom => {
            let diagonal = size.0.hypot(size.1).max(1e-9);
            json!({"center": unit(a), "amount": (len / diagonal * 100.0).clamp(1.0, 100.0)})
        }
        BlurKind::Motion => {
            // 0 = right, counter-clockwise, the way the panel shows it (the y axis points down).
            json!({"angle": (-v.y).atan2(v.x).to_degrees(), "distance": len.min(MAX_DISTANCE)})
        }
        _ => json!({}),
    }
}

/// How near (as a share of the object's longer side) a press must be to a pin to take it.
const PIN_GRAB: f64 = 0.03;

/// The pins a press at `a` and a drag to `b` give a Freeform ramp. The same call repeated through a
/// drag gives the same result: the pin the first call placed is found again by its place, so the
/// pin list does not grow while the pointer moves. A press without a drag (`a` is `b`) adds a pin
/// with the blur's own radius, or leaves a pin it lands on alone. `{}` when the list is full.
fn pin_settings(current: &BlurFx, a: Point, b: Point, size: (f64, f64)) -> Value {
    let (w, h) = (size.0.max(1e-9), size.1.max(1e-9));
    let len = (b - a).hypot();
    let click = len < 1e-9;
    let mut pins = current.pins.clone();
    let grab = PIN_GRAB * w.max(h);
    let landed = pins.iter().position(|p| (p.x * w - a.x).hypot(p.y * h - a.y) <= grab);
    match landed {
        Some(_) if click => return json!({}),
        Some(i) => {
            if let Some(p) = pins.get_mut(i) {
                p.radius = len.min(MAX_RADIUS);
            }
        }
        None if pins.len() >= MAX_PINS => return json!({}),
        None => pins.push(Pin { x: a.x / w, y: a.y / h, radius: if click { current.radius } else { len.min(MAX_RADIUS) } }),
    }
    json!({"pins": pins})
}

impl Session {
    pub(super) fn blur_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let (doc, sel, page) = {
            let ds = self.ds()?;
            (ds.doc.clone(), ds.selection.clone(), ds.page)
        };
        let leaf = self.hit_pick(&doc, page, ev.p(), ev.tol() * 2.0, false);
        let id = leaf.map(|leaf| select_target(&doc, leaf, &sel, false)).filter(|id| *id != page);
        self.tool.overlay.lasso.clear();
        if let Some(id) = id {
            self.set_selection(vec![id]);
            self.tool.gesture = Gesture::BlurDrag { id, start: ev.p(), moved: false, last_apply: None };
        }
        Ok(())
    }

    /// The drag: a line from the press to the (snapped) pointer, and the blur following it.
    pub(super) fn blur_drag(&mut self, ev: &PointerEvent) -> Result<()> {
        let Gesture::BlurDrag { id, start, mut moved, mut last_apply } = std::mem::take(&mut self.tool.gesture) else { return Ok(()) };
        moved |= (ev.p() - start).hypot() * ev.zoom.max(1e-6) >= SLOP_PX;
        if moved {
            let end = self.blur_snap(id, start, ev.p(), ev);
            self.tool.overlay.lasso = vec![[start.x, start.y], [end.x, end.y]];
            let step_px = last_apply.map_or(f64::INFINITY, |prev| (end - prev).hypot() * ev.zoom.max(1e-6));
            if step_px >= 6.0 {
                // A live preview: one interaction, throttled to >= 6px moves and committed on release.
                let _ = self.begin_interaction("Blur");
                let _ = self.blur_apply(id, start, end);
                last_apply = Some(end);
            }
        }
        self.tool.gesture = Gesture::BlurDrag { id, start, moved, last_apply };
        Ok(())
    }

    pub(super) fn blur_up(&mut self, id: NodeId, start: Point, moved: bool, ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.lasso.clear();
        self.tool.overlay.guides.clear();
        let end = self.blur_snap(id, start, ev.p(), ev);
        if moved && (end - start).hypot() * ev.zoom.max(1e-6) >= SLOP_PX {
            let _ = self.begin_interaction("Blur");
            self.blur_apply(id, start, end)?;
            let _ = self.commit_interaction();
            return Ok(());
        }
        // A click: the default blur for an object that has none, a new pin on a Freeform ramp.
        let current = self.doc()?.node(id).and_then(|n| n.blur_fx());
        match current {
            None => {
                self.execute("blurFx.set", &json!({"ids": [id]}))?;
            }
            Some(b) if b.kind.uses_ramp() && b.ramp.uses_pins() => self.blur_apply(id, start, start)?,
            Some(_) => {}
        }
        Ok(())
    }

    /// Set the blur of `id` for a drag from page point `start` to `end`.
    fn blur_apply(&mut self, id: NodeId, start: Point, end: Point) -> Result<()> {
        let doc = self.ds()?.doc.clone();
        let (Some(a), Some(b)) = (local_point(&doc, id, start), local_point(&doc, id, end)) else { return Ok(()) };
        let Some(n) = doc.node(id) else { return Ok(()) };
        let current = n.blur_fx().unwrap_or_default();
        let mut params = drag_settings(&current, a, b, (n.width, n.height));
        if let Value::Object(m) = &mut params {
            m.insert("ids".into(), json!([id]));
        }
        self.execute("blurFx.set", &params)?;
        Ok(())
    }

    /// The end of a drag (page point `p` under the pointer) after snapping, for a drag that starts
    /// at `anchor` on object `skip`.
    fn blur_snap(&mut self, skip: NodeId, anchor: Point, p: Point, ev: &PointerEvent) -> Point {
        let spec = SnapSpec { skip: vec![skip], anchor: Some(anchor), points: Vec::new() };
        self.snap_drag_point(&spec, p, ev)
    }
}

#[cfg(test)]
#[path = "blur_tool_tests.rs"]
mod tests;
