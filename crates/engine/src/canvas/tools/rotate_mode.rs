//! Rotate mode (TraceDraw's "click the selection again"): a second click on the selected layers
//! turns their box into rotate handles: the corners turn the selection, the middles of the sides
//! skew it, and the centre mark (the rotation origin, `canvas/rotation_origin.rs`) can be moved
//! freely; it is where the turn and the skew hold still. Another click on the selection, Escape or a
//! new selection leaves the mode. The mode IS the origin handle showing, so Alt+R enters it too.

use figcraft_doc::{Document, NodeId};
use figcraft_geom::Point;
use figcraft_geom::kurbo::{Affine, Vec2};

use super::handles::{selection_box, shared_rotation_degrees};
use super::{Gesture, PointerEvent, Result, Session, roots};

/// How near (screen pixels) a press must be to a corner or the middle of a side to take it.
const GRAB_PX: f64 = 12.0;

/// A skew in progress.
#[derive(Clone, Debug)]
pub(crate) struct SkewStart {
    /// The layers and their page transforms when the press began.
    base: Vec<(NodeId, Affine)>,
    /// What stays put: the rotation origin.
    origin: Point,
    /// The unit direction of the dragged side, and the unit direction across it.
    along: Vec2,
    across: Vec2,
    /// How far the side's middle is from the origin, across the side (never near zero).
    lever: f64,
    start: Point,
}

/// The page transform that shears points parallel to `along` by `k` per unit of distance from the
/// line through `origin` along `along`.
pub(crate) fn shear_about(origin: Point, along: Vec2, across: Vec2, k: f64) -> Affine {
    let (a, b, c, d) = (1.0 + k * along.x * across.x, k * along.y * across.x, k * along.x * across.y, 1.0 + k * along.y * across.y);
    Affine::translate(origin.to_vec2()) * Affine::new([a, b, c, d, 0.0, 0.0]) * Affine::translate(-origin.to_vec2())
}

fn unit(v: Vec2) -> Option<Vec2> {
    let l = v.hypot();
    (l.is_finite() && l > 1e-9).then(|| v / l)
}

impl Session {
    /// A press while rotate mode shows: on a corner it starts turning, on the middle of a side it
    /// starts skewing. True when the press was one of those.
    pub(super) fn rotate_mode_down(&mut self, doc: &Document, sel: &[NodeId], ev: &PointerEvent) -> Result<bool> {
        let ds = self.ds()?;
        if ds.origin_handle().is_none() {
            return Ok(false);
        }
        let ids = roots(doc, sel);
        let Some(b) = selection_box(doc, &ids) else { return Ok(false) };
        let origin = ds.origin_point().unwrap_or(b[0].midpoint(b[2]));
        let reach = GRAB_PX / ev.zoom.max(1e-6);
        // Corners turn.
        if b.iter().any(|c| (*c - ev.p()).hypot() <= reach) {
            self.begin_interaction("Rotate")?;
            self.tool.gesture =
                Gesture::Rotate { center: origin, start_angle: (ev.p() - origin).atan2(), base: shared_rotation_degrees(doc, &ids), ids };
            return Ok(true);
        }
        // The middles of the sides skew.
        for i in 0..4 {
            let (p, q) = (b[i], b[(i + 1) % 4]);
            let mid = p.midpoint(q);
            if (mid - ev.p()).hypot() > reach {
                continue;
            }
            let Some(along) = unit(q - p) else { continue };
            let across = Vec2::new(-along.y, along.x);
            let lever = (mid - origin).dot(across);
            if lever.abs() < 1e-6 {
                continue;
            }
            let base = ids.iter().map(|i| (*i, doc.world_transform(*i))).collect();
            self.begin_interaction("Skew")?;
            self.tool.gesture = Gesture::Skew(Box::new(SkewStart { base, origin, along, across, lever, start: ev.p() }));
            return Ok(true);
        }
        Ok(false)
    }

    /// The skew follows the pointer: the dragged side moves along itself, the origin holds still.
    pub(super) fn skew_to(&mut self, s: &SkewStart, ev: &PointerEvent) -> Result<()> {
        let mut k = (ev.p() - s.start).dot(s.along) / s.lever;
        if ev.shift {
            // Steps of 15 degrees of skew.
            let step = 15f64.to_radians();
            k = ((k.atan() / step).round() * step).tan();
        }
        if !k.is_finite() {
            return Ok(());
        }
        let m = shear_about(s.origin, s.along, s.across, k);
        let base = s.base.clone();
        self.preview(|doc, _| {
            for (id, w) in &base {
                doc.set_world_transform(*id, m * *w)?;
            }
            Ok(())
        })
    }

    /// A click (not a drag) on the already selected layers: rotate mode on, or off if it showed.
    pub(super) fn second_click(&mut self) -> Result<()> {
        let showing = self.ds()?.origin_handle().is_some();
        self.edit_rotation_origin(Some(!showing)).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;
    use crate::params::id_of;
    use crate::tools::{PointerEvent, PointerKind};
    use serde_json::json;

    #[test]
    fn a_shear_holds_the_origin_line_and_slides_the_far_side() {
        let m = shear_about(Point::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), 0.5);
        assert!((m * Point::new(7.0, 0.0) - Point::new(7.0, 0.0)).hypot() < 1e-9);
        assert!((m * Point::new(0.0, 10.0) - Point::new(5.0, 10.0)).hypot() < 1e-9);
    }

    #[test]
    fn a_shear_about_another_point_keeps_that_point() {
        let o = Point::new(3.0, 4.0);
        let m = shear_about(o, Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.0), 1.0);
        assert!((m * o - o).hypot() < 1e-9);
    }

    fn ptr(s: &mut Session, kind: PointerKind, x: f64, y: f64) {
        s.pointer(&PointerEvent::at(kind, x, y, 1.0)).unwrap();
    }

    #[test]
    fn a_second_click_shows_the_origin_corners_turn_and_sides_skew() {
        let mut s = Session::new();
        let r = id_of(&s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 100, "height": 100})).unwrap()["id"]).unwrap();
        s.execute("select.set", &json!({"ids": [r]})).unwrap();
        assert!(s.ds().unwrap().origin_handle().is_none());
        ptr(&mut s, PointerKind::Down, 30.0, 30.0);
        ptr(&mut s, PointerKind::Up, 30.0, 30.0);
        assert!(s.ds().unwrap().origin_handle().is_some(), "the second click shows rotate mode");
        // The middle of the top side dragged 25 to the right: the top slides 25 right, the bottom 25 left.
        ptr(&mut s, PointerKind::Down, 50.0, 0.0);
        ptr(&mut s, PointerKind::Move, 75.0, 0.0);
        ptr(&mut s, PointerKind::Up, 75.0, 0.0);
        let w = s.doc().unwrap().world_transform(r);
        assert!((w * Point::new(0.0, 0.0) - Point::new(25.0, 0.0)).hypot() < 1e-6, "{:?}", w * Point::new(0.0, 0.0));
        assert!((w * Point::new(0.0, 100.0) - Point::new(-25.0, 100.0)).hypot() < 1e-6);
        // One undo step takes the skew back.
        s.undo().unwrap();
        assert!((s.doc().unwrap().world_transform(r) * Point::new(0.0, 0.0) - Point::ZERO).hypot() < 1e-6);
        // Clicking the selection again leaves the mode.
        ptr(&mut s, PointerKind::Down, 30.0, 30.0);
        ptr(&mut s, PointerKind::Up, 30.0, 30.0);
        assert!(s.ds().unwrap().origin_handle().is_none());
    }
}
