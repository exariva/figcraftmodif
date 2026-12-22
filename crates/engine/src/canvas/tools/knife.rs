//! **Knife** and **Vector Crop** tools (Batch B2).
//!
//! - **Knife** (`ToolId::Knife`): drag a straight cut line across any vector/shape on the page.
//!   Converts shapes to vectors when needed and removes segments crossed by the cut line
//!   (reusing `vectoredit::trim_crossings::trim_in` with `Pick::Line`, one undo step).
//! - **Vector Crop** (`ToolId::VectorCrop`): drag a rectangle around selected objects (or on the
//!   page) to wrap them in a clipping frame matching the drawn bounds, preserving world positions
//!   in a single undo step.

use figcraft_doc::{Node, NodeId, NodeKind};
use figcraft_geom::{Affine, Point, Rect};

use super::{Gesture, PointerEvent, Result, Session, frame_at};
use crate::vectoredit::trim_crossings::{Pick, preview_cached_in, trim_in};

impl Session {
    pub(super) fn knife_down(&mut self, ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.trim.clear();
        self.tool.overlay.rubber = None;
        self.tool.gesture = Gesture::Knife { start: ev.p(), moved: false };
        Ok(())
    }

    pub(super) fn knife_drag(&mut self, ev: &PointerEvent) -> Result<()> {
        let Gesture::Knife { start, mut moved } = std::mem::take(&mut self.tool.gesture) else {
            return Ok(());
        };
        let end = if ev.shift {
            super::at_angle_step(start, ev.p(), std::f64::consts::FRAC_PI_4)
        } else {
            ev.p()
        };
        moved |= (end - start).hypot() * ev.zoom.max(1e-6) >= 3.0;
        if moved {
            self.tool.overlay.rubber = Some([start.x, start.y, end.x, end.y]);
            let pick = Pick::Line(vec![start, end]);
            let (page, revision, scope) = {
                let ds = self.ds()?;
                (ds.page, ds.revision, ds.selection.clone())
            };
            self.tool.overlay.trim = preview_cached_in(self.doc()?, page, &pick, revision, &scope);
        }
        self.tool.gesture = Gesture::Knife { start, moved };
        Ok(())
    }

    pub(super) fn knife_up(&mut self, start: Point, moved: bool, ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.trim.clear();
        self.tool.overlay.rubber = None;
        if !moved {
            return Ok(());
        }
        let end = if ev.shift {
            super::at_angle_step(start, ev.p(), std::f64::consts::FRAC_PI_4)
        } else {
            ev.p()
        };
        let pick = Pick::Line(vec![start, end]);
        let (page, scope) = {
            let ds = self.ds()?;
            (ds.page, ds.selection.clone())
        };
        self.begin_interaction("Knife cut")?;
        match trim_in(self.doc_mut()?, page, &pick, &scope) {
            Ok(n) if n > 0 => self.commit_interaction(),
            Ok(_) => self.cancel_interaction(),
            Err(e) => {
                self.cancel_interaction()?;
                Err(e)
            }
        }
    }

    pub(super) fn crop_down(&mut self, ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.marquee = None;
        self.tool.gesture = Gesture::VectorCrop { start: ev.p(), moved: false };
        Ok(())
    }

    pub(super) fn crop_drag(&mut self, ev: &PointerEvent) -> Result<()> {
        let Gesture::VectorCrop { start, mut moved } = std::mem::take(&mut self.tool.gesture) else {
            return Ok(());
        };
        let end = crop_end(start, ev);
        moved |= (end - start).hypot() * ev.zoom.max(1e-6) >= 3.0;
        if moved {
            let r = crop_rect(start, end, ev.alt);
            self.tool.overlay.marquee = Some([r.x0, r.y0, r.x1, r.y1]);
        }
        self.tool.gesture = Gesture::VectorCrop { start, moved };
        Ok(())
    }

    pub(super) fn crop_up(&mut self, start: Point, moved: bool, ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.marquee = None;
        if !moved {
            return Ok(());
        }
        let end = crop_end(start, ev);
        let r = crop_rect(start, end, ev.alt);
        if r.width() < 1.0 || r.height() < 1.0 {
            return Ok(());
        }
        let (page, sel) = {
            let ds = self.ds()?;
            (ds.page, ds.selection.clone())
        };
        let targets: Vec<NodeId> = if !sel.is_empty() {
            sel
        } else {
            // When nothing is selected, crop all top-level page layers intersecting the rect.
            let doc = self.doc()?;
            let Some(pg) = doc.node(page) else { return Ok(()) };
            pg.children
                .iter()
                .copied()
                .filter(|id| doc.bounds_of(&[*id]).is_some_and(|b| b.x1 > r.x0 && b.x0 < r.x1 && b.y1 > r.y0 && b.y0 < r.y1))
                .collect()
        };
        if targets.is_empty() {
            return Ok(());
        }
        self.begin_interaction("Vector crop")?;
        let res = (|| -> Result<()> {
            let doc = self.doc_mut()?;
            let parent = frame_at(doc, page, r.center(), &targets).unwrap_or(page);
            let pw = doc.world_transform(parent);
            let frame_id = doc.alloc_id();
            let name = doc.next_name("Crop");
            let mut frame = Node::new(frame_id, NodeKind::Frame, name, r.width(), r.height());
            frame.clip = true;
            frame.fills.clear();
            frame.transform = pw.inverse() * Affine::translate((r.x0, r.y0));
            doc.insert(frame, parent, None)?;
            let fw = doc.world_transform(frame_id);
            let fw_inv = fw.inverse();
            for tid in &targets {
                let tw = doc.world_transform(*tid);
                doc.reparent(*tid, frame_id, None)?;
                if let Ok(n) = doc.get_mut(*tid) {
                    n.transform = fw_inv * tw;
                }
            }
            if let Ok(ds) = self.ds_mut() {
                ds.selection = vec![frame_id];
                ds.revision += 1;
            }
            Ok(())
        })();
        match res {
            Ok(()) => self.commit_interaction(),
            Err(e) => {
                self.cancel_interaction()?;
                Err(e)
            }
        }
    }
}

fn crop_end(start: Point, ev: &PointerEvent) -> Point {
    let mut d = ev.p() - start;
    if ev.shift {
        let m = d.x.abs().max(d.y.abs());
        d.x = m * d.x.signum();
        d.y = m * d.y.signum();
    }
    start + d
}

fn crop_rect(start: Point, end: Point, from_center: bool) -> Rect {
    if from_center {
        let d = end - start;
        Rect::from_points(start - d, start + d)
    } else {
        Rect::from_points(start, end)
    }
}
