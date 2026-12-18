//! The 3-point rectangle and ellipse tools. The first two points make the base: press, drag and
//! let go, or click, then click. The third point, a click, says how far the shape reaches across
//! it; the shape is made there. Shift or Ctrl at the third point makes the rectangle a square on the
//! base and the ellipse a circle on it.
//! Escape or another tool drops the draft. The maths is `figcraft_geom::three_point`.

use figcraft_geom::square_reach::square_third;
use figcraft_geom::three_point::{ThreePointShape, three_point_box};

use super::{Affine, Gesture, Node, NodeId, NodeKind, Point, PointerEvent, Result, Session, ToolId, frame_at};

/// The base of the 3-point shape being drawn: its first point, its second once set, and the frame
/// or page the shape goes into.
#[derive(Clone, Debug)]
pub(crate) struct ThreePointDraft {
    pub a: Point,
    pub b: Option<Point>,
    pub parent: NodeId,
}

impl Session {
    fn three_point_shape(&self) -> ThreePointShape {
        if self.tool.tool == ToolId::ThreePointEllipse { ThreePointShape::Ellipse } else { ThreePointShape::Rectangle }
    }

    /// `p` as the pointer event gives it: `snap_draw` has already snapped it (objects, pixel grid).
    fn three_point_snap(&self, p: Point) -> Point {
        p
    }

    /// The third point as the keys held say: with Shift or Ctrl a rectangle's reaches as far as its
    /// base is long (a square). (An ellipse's Shift or Ctrl makes a circle in `three_point_box`.)
    fn three_point_squared(&self, a: Point, b: Point, p: Point, ev: &PointerEvent) -> Point {
        if self.tool.tool == ToolId::ThreePointRectangle && (ev.shift || ev.ctrl || ev.cmd) { square_third(a, b, p) } else { p }
    }

    /// A press: the first, the second (when the first was a click) or the third point.
    pub(super) fn three_point_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let p = self.three_point_snap(ev.p());
        match self.tool.three_point.clone() {
            None => {
                let ds = self.ds()?;
                let (doc, page) = (ds.doc.clone(), ds.page);
                let parent = frame_at(&doc, page, p, &[]).unwrap_or(page);
                self.tool.three_point = Some(ThreePointDraft { a: p, b: None, parent });
                self.tool.gesture = Gesture::ThreePoint;
            }
            Some(ThreePointDraft { a, b: None, parent }) => {
                if p.distance(a) * ev.zoom >= 3.0 {
                    self.tool.three_point = Some(ThreePointDraft { a, b: Some(p), parent });
                }
            }
            Some(draft) => {
                let c = draft.b.map_or(p, |b| self.three_point_squared(draft.a, b, p, ev));
                self.three_point_finish(&draft, c, ev.shift || ev.ctrl || ev.cmd)?;
            }
        }
        self.three_point_follow(ev);
        Ok(())
    }

    /// The release that ends a press-and-drag base: the base ends where the button came up. A
    /// release without a drag is a click, and the next press sets the second point.
    pub(super) fn three_point_up(&mut self, ev: &PointerEvent) {
        let p = self.three_point_snap(ev.p());
        if let Some(d) = &mut self.tool.three_point
            && d.b.is_none()
            && p.distance(d.a) * ev.zoom >= 3.0
        {
            d.b = Some(p);
        }
        self.three_point_follow(ev);
    }

    /// Show the outline the draft would make with the pointer as its next point (the base alone
    /// until the base is set).
    pub(super) fn three_point_follow(&mut self, ev: &PointerEvent) {
        let Some(d) = self.tool.three_point.clone() else { return };
        let p = self.three_point_snap(ev.p());
        let (points, closed): (Vec<Point>, bool) = match d.b {
            None => (vec![d.a, p], false),
            Some(b) => {
                match three_point_box(self.three_point_shape(), d.a, b, self.three_point_squared(d.a, b, p, ev), ev.shift || ev.ctrl || ev.cmd) {
                    Some(shape) => (shape.outline(self.three_point_shape()), true),
                    None => (vec![d.a, b], false),
                }
            }
        };
        self.tool.overlay.outline = points.iter().map(|q| [q.x, q.y]).collect();
        self.tool.overlay.outline_closed = closed;
    }

    /// Drop the draft.
    pub(super) fn three_point_cancel(&mut self) {
        self.tool.three_point = None;
        self.tool.gesture = Gesture::None;
        self.tool.overlay.outline.clear();
    }

    /// Make the shape (one undo step) and end the draft. A third point that makes no shape keeps
    /// the draft, so another click can try again.
    fn three_point_finish(&mut self, d: &ThreePointDraft, c: Point, circle: bool) -> Result<()> {
        let shape = self.three_point_shape();
        let Some(b) = d.b else { return Ok(()) };
        let Some(made) = three_point_box(shape, d.a, b, c, circle) else { return Ok(()) };
        let tool = self.tool.tool;
        let defaults = self.default_props.shape.clone();
        self.begin_interaction(tool.label())?;
        self.preview(|doc, sel| {
            let pw = doc.world_transform(d.parent);
            let (kind, name) = match shape {
                ThreePointShape::Rectangle => (NodeKind::Rectangle, "Rectangle"),
                ThreePointShape::Ellipse => (NodeKind::Ellipse { start: 0.0, sweep: std::f64::consts::TAU, inner: 0.0 }, "Ellipse"),
            };
            let nid = doc.alloc_id();
            let mut n = Node::new(nid, kind, name.to_string(), made.width, made.height);
            n.transform = pw.inverse() * Affine::translate(made.origin.to_vec2()) * Affine::rotate(made.angle);
            doc.insert(n, d.parent, None)?;
            if let Some(defaults) = &defaults {
                // Best effort: a default the shape can't take leaves it as drawn.
                let _ = crate::cmd::edit::apply_copied_props("edit.setDefaultProperties", doc, nid, defaults);
            }
            *sel = vec![nid];
            Ok(())
        })?;
        self.commit_interaction()?;
        self.tool.three_point = None;
        self.tool.gesture = Gesture::None;
        self.tool.overlay.outline.clear();
        self.tool.place_at = None;
        if !self.prefs.keep_tool {
            self.set_tool(ToolId::Move);
        }
        Ok(())
    }
}
