//! The Trim and join tool: Virtual segment delete (see `trim.rs`) and TraceDraw's Join tool in one.
//!
//! Trim: a click removes the stretch of a path under the pointer between its crossings; a drag draws
//! a rectangle and removes every stretch it touches; Ctrl/Cmd-drag draws a freehand line and removes
//! every stretch it crosses. The open ends that leave meet whatever end lies at the same place
//! (within a pixel): such ends are joined, two of one path closing it and ends of two layers making
//! one layer. Holding Shift or Alt (at the press or the release) trims without joining.
//!
//! Join: a press on an open end node joins by hand. A click picks the end (it shows as a dot) and a
//! click on another end joins the two; a drag from an end draws a stroke, and the ends it passes over
//! are joined in pairs, in the order it reaches them. Ends within the pick distance of each other
//! become one point halfway between them; ends further apart get a straight segment. A click away
//! lets go of a picked end; Escape too.
//!
//! Like Virtual segment delete it works on every path and shape on the page, or only on the selected
//! layers when something is selected. Hovering shows the stretch a click would remove in red, or the
//! end node a press would pick. One undo step per gesture.

use figcraft_geom::{Point, Rect};

use super::{Gesture, PointerEvent, Result, Session};
use crate::vectoredit::join_ends::{OpenEnd, end_near, ends_along, join_new_ends, join_pairs, open_ends};
use crate::vectoredit::trim_crossings::{MAX_LINE_POINTS, Pick, preview_cached_in, trim_in_ends};

/// How near the pointer (screen pixels) a path counts as under it.
const REACH_PX: f64 = 4.0;
/// How near the pointer an open end counts as under it, and how near two ends must be to become one
/// point when joined by hand.
const END_PX: f64 = 6.0;
/// How near two ends must be after a trim to count as meeting.
const MEET_PX: f64 = 1.0;

/// What a press of the Trim and join tool is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TjKind {
    /// A click or a rectangle that trims.
    Trim,
    /// A freehand line that trims.
    Freehand,
    /// A press on an end: a click picks it, a drag joins the ends along the stroke.
    JoinStroke,
}

impl Session {
    pub(super) fn trim_join_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let p = ev.p();
        let zoom = ev.zoom.max(1e-6);
        self.tool.overlay.trim.clear();
        let (page, scope) = {
            let ds = self.ds()?;
            (ds.page, ds.selection.clone())
        };
        let end = end_near(self.doc()?, page, &scope, p, END_PX / zoom);
        let no_join = ev.shift || ev.alt;
        let Some(end) = end else {
            // A press away from every end lets go of a picked one, and does nothing else.
            if self.tool.join_first.take().is_some() {
                self.tool.overlay.outline.clear();
                self.tool.overlay.markers.clear();
                return Ok(());
            }
            let kind = if ev.ctrl || ev.cmd { TjKind::Freehand } else { TjKind::Trim };
            self.tool.gesture = Gesture::TrimJoin { start: p, kind, line: vec![p], moved: false, no_join };
            return Ok(());
        };
        if let Some(first) = self.tool.join_first.take() {
            // The second click of a join.
            self.tool.overlay.outline.clear();
            self.tool.overlay.markers.clear();
            return self.trim_join_pairs(&[(first, end)], END_PX / zoom);
        }
        // A press on an end: a click picks it, a drag joins the ends the stroke reaches. The ends
        // are read once, here.
        self.tool.tj_ends = open_ends(self.doc()?, page, &scope, None);
        self.tool.gesture = Gesture::TrimJoin { start: p, kind: TjKind::JoinStroke, line: vec![p], moved: false, no_join };
        Ok(())
    }

    /// The drag: the rectangle or the line so far, and what it would remove or which ends it reaches.
    pub(super) fn trim_join_drag(&mut self, ev: &PointerEvent) -> Result<()> {
        let Gesture::TrimJoin { start, kind, mut line, mut moved, no_join } = std::mem::take(&mut self.tool.gesture) else { return Ok(()) };
        let zoom = ev.zoom.max(1e-6);
        moved |= (ev.p() - start).hypot() * zoom >= 3.0;
        if moved {
            if kind == TjKind::Trim {
                self.tool.overlay.marquee = Some([start.x.min(ev.x), start.y.min(ev.y), start.x.max(ev.x), start.y.max(ev.y)]);
                self.tool.overlay.lasso.clear();
            } else {
                if line.last().is_none_or(|l| (*l - ev.p()).hypot() * zoom >= 1.0) && line.len() < MAX_LINE_POINTS {
                    line.push(ev.p());
                }
                self.tool.overlay.lasso = line.iter().map(|p| [p.x, p.y]).collect();
                self.tool.overlay.marquee = None;
            }
            match kind {
                TjKind::JoinStroke => {
                    let reached = ends_along(&self.tool.tj_ends, &line, END_PX / zoom);
                    self.tool.overlay.markers = reached.iter().map(|e| [e.at.x, e.at.y]).collect();
                }
                TjKind::Trim | TjKind::Freehand => {
                    let pick = if kind == TjKind::Freehand { Pick::Line(line.clone()) } else { Pick::Rect(Rect::from_points(start, ev.p())) };
                    let (page, revision, scope) = {
                        let ds = self.ds()?;
                        (ds.page, ds.revision, ds.selection.clone())
                    };
                    self.tool.overlay.trim = preview_cached_in(self.doc()?, page, &pick, revision, &scope);
                }
            }
        }
        self.tool.gesture = Gesture::TrimJoin { start, kind, line, moved, no_join };
        Ok(())
    }

    pub(super) fn trim_join_up(
        &mut self,
        start: Point,
        kind: TjKind,
        mut line: Vec<Point>,
        moved: bool,
        no_join: bool,
        ev: &PointerEvent,
    ) -> Result<()> {
        self.tool.overlay.trim.clear();
        self.tool.overlay.lasso.clear();
        self.tool.overlay.marquee = None;
        self.tool.overlay.markers.clear();
        let zoom = ev.zoom.max(1e-6);
        let (page, scope) = {
            let ds = self.ds()?;
            (ds.page, ds.selection.clone())
        };
        if kind == TjKind::JoinStroke {
            let ends = std::mem::take(&mut self.tool.tj_ends);
            if !moved {
                // A click: the end under it is picked.
                if let Some(end) = end_near(self.doc()?, page, &scope, start, END_PX / zoom) {
                    self.tool.overlay.markers = vec![[end.at.x, end.at.y]];
                    self.tool.join_first = Some(end);
                }
                return Ok(());
            }
            line.push(ev.p());
            let reached = ends_along(&ends, &line, END_PX / zoom);
            let pairs: Vec<(OpenEnd, OpenEnd)> = reached.chunks_exact(2).map(|c| (c[0], c[1])).collect();
            return self.trim_join_pairs(&pairs, END_PX / zoom);
        }
        let pick = if !moved {
            Pick::Click { at: start, tol: REACH_PX / zoom }
        } else if kind == TjKind::Freehand {
            line.push(ev.p());
            Pick::Line(line)
        } else {
            Pick::Rect(Rect::from_points(start, ev.p()))
        };
        // Shift or Alt, held at the press or now, trims without joining.
        let join = !(no_join || ev.shift || ev.alt);
        self.begin_interaction("Trim and join")?;
        let trimmed = match trim_in_ends(self.doc_mut()?, page, &pick, &scope) {
            Ok(t) => t,
            Err(e) => {
                self.cancel_interaction()?;
                return Err(e);
            }
        };
        if trimmed.stretches == 0 {
            return self.cancel_interaction();
        }
        if join && !trimmed.ends.is_empty() {
            if let Err(e) = join_new_ends(self.doc_mut()?, page, &scope, &trimmed.ends, MEET_PX / zoom) {
                self.cancel_interaction()?;
                return Err(e);
            }
        }
        self.commit_interaction()
    }

    /// Join each pair of ends (one undo step).
    fn trim_join_pairs(&mut self, pairs: &[(OpenEnd, OpenEnd)], merge_within: f64) -> Result<()> {
        if pairs.is_empty() {
            return Ok(());
        }
        self.begin_interaction("Join")?;
        match join_pairs(self.doc_mut()?, pairs, merge_within) {
            Ok(n) if n > 0 => self.commit_interaction(),
            Ok(_) => self.cancel_interaction(),
            Err(e) => {
                self.cancel_interaction()?;
                Err(e)
            }
        }
    }

    /// Hovering: the end a press would pick (a dot), with a line from a picked end to the pointer; or
    /// else the stretch a click would remove, in red.
    pub(super) fn trim_join_hover(&mut self, ev: &PointerEvent) {
        if self.tool.busy() {
            return;
        }
        let zoom = ev.zoom.max(1e-6);
        let p = ev.p();
        let (end, shown) = {
            let Ok(ds) = self.ds() else { return };
            let end = end_near(&ds.doc, ds.page, &ds.selection, p, END_PX / zoom);
            let shown = if end.is_some() || self.tool.join_first.is_some() {
                Vec::new()
            } else {
                preview_cached_in(&ds.doc, ds.page, &Pick::Click { at: p, tol: REACH_PX / zoom }, ds.revision, &ds.selection)
            };
            (end, shown)
        };
        self.tool.overlay.trim = shown;
        let mut markers = Vec::new();
        if let Some(first) = self.tool.join_first {
            markers.push([first.at.x, first.at.y]);
            self.tool.overlay.outline = vec![[first.at.x, first.at.y], [p.x, p.y]];
            self.tool.overlay.outline_closed = false;
        } else {
            self.tool.overlay.outline.clear();
        }
        if let Some(e) = end {
            markers.push([e.at.x, e.at.y]);
        }
        self.tool.overlay.markers = markers;
    }

    /// Escape: let go of a picked end and of a press.
    pub(super) fn trim_join_cancel(&mut self) {
        self.tool.join_first = None;
        self.tool.tj_ends.clear();
        self.tool.gesture = Gesture::None;
        self.tool.overlay.trim.clear();
        self.tool.overlay.lasso.clear();
        self.tool.overlay.marquee = None;
        self.tool.overlay.outline.clear();
        self.tool.overlay.markers.clear();
    }
}
