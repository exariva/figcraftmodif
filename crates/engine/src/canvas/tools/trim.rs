//! The Virtual Segment Delete tool (CorelDRAW; VectorCraft's "Trim at Crossings"). A click removes
//! the stretch of a path under the pointer between its crossings; a drag draws a rectangle and
//! removes every stretch it touches; an Alt-drag draws a freehand line and removes every stretch it
//! crosses. It works on every path and shape on the page, selected or not. Hovering shows in red the
//! stretch a click would remove. Escape during a drag removes nothing. One undo step.

use figcraft_geom::{Point, Rect};

use super::{Gesture, PointerEvent, Result, Session};
use crate::vectoredit::trim_crossings::{MAX_LINE_POINTS, Pick, preview_cached_in, trim_in};

/// How near the pointer (screen pixels) a path counts as under it.
const REACH_PX: f64 = 4.0;

impl Session {
    pub(super) fn trim_down(&mut self, ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.trim.clear();
        self.tool.gesture = Gesture::Trim { start: ev.p(), freehand: ev.alt, line: vec![ev.p()], moved: false };
        Ok(())
    }

    /// The drag: the rectangle or the freehand line so far, and what it would remove.
    pub(super) fn trim_drag(&mut self, ev: &PointerEvent) -> Result<()> {
        let Gesture::Trim { start, freehand, mut line, mut moved } = std::mem::take(&mut self.tool.gesture) else { return Ok(()) };
        moved |= (ev.p() - start).hypot() * ev.zoom.max(1e-6) >= 3.0;
        if moved {
            if freehand {
                if line.last().is_none_or(|l| (*l - ev.p()).hypot() * ev.zoom.max(1e-6) >= 1.0) && line.len() < MAX_LINE_POINTS {
                    line.push(ev.p());
                }
                self.tool.overlay.lasso = line.iter().map(|p| [p.x, p.y]).collect();
                self.tool.overlay.marquee = None;
            } else {
                self.tool.overlay.marquee = Some([start.x.min(ev.x), start.y.min(ev.y), start.x.max(ev.x), start.y.max(ev.y)]);
            }
            let pick = if freehand { Pick::Line(line.clone()) } else { Pick::Rect(Rect::from_points(start, ev.p())) };
            let (page, revision, scope) = {
                let ds = self.ds()?;
                (ds.page, ds.revision, ds.selection.clone())
            };
            self.tool.overlay.trim = preview_cached_in(self.doc()?, page, &pick, revision, &scope);
        }
        self.tool.gesture = Gesture::Trim { start, freehand, line, moved };
        Ok(())
    }

    pub(super) fn trim_up(&mut self, start: Point, freehand: bool, mut line: Vec<Point>, moved: bool, ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.trim.clear();
        self.tool.overlay.lasso.clear();
        self.tool.overlay.marquee = None;
        let pick = if !moved {
            Pick::Click { at: start, tol: REACH_PX / ev.zoom.max(1e-6) }
        } else if freehand {
            line.push(ev.p());
            Pick::Line(line)
        } else {
            Pick::Rect(Rect::from_points(start, ev.p()))
        };
        let (page, scope) = {
            let ds = self.ds()?;
            (ds.page, ds.selection.clone())
        };
        self.begin_interaction("Virtual segment delete")?;
        match trim_in(self.doc_mut()?, page, &pick, &scope) {
            Ok(n) if n > 0 => self.commit_interaction(),
            Ok(_) => self.cancel_interaction(),
            Err(e) => {
                self.cancel_interaction()?;
                Err(e)
            }
        }
    }

    /// Hovering: the stretch a click would remove, in red.
    pub(super) fn trim_hover(&mut self, ev: &PointerEvent) {
        let pick = Pick::Click { at: ev.p(), tol: REACH_PX / ev.zoom.max(1e-6) };
        let (Ok(ds), true) = (self.ds(), !self.tool.busy()) else { return };
        let page = ds.page;
        let shown = preview_cached_in(&ds.doc, page, &pick, ds.revision, &ds.selection);
        self.tool.overlay.trim = shown;
    }
}
