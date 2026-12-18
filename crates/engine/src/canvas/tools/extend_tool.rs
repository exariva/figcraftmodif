//! The Extend path tool (ported from VectorCraft's Extend Path): drag the end of an open path to carry
//! the path on the way it runs there, or back along itself to shorten it. It works on the open ends
//! of every path on the page, selected or not, with no need to enter vector edit mode (the edit-mode
//! version, Shift+L there, stays as it is). The geometry is `vectoredit::extend_path`, shared by both.
//!
//! - Over an open end, a line shows how it would go on (60 px ahead), and the end is marked.
//! - Press on the end and drag: the path is lengthened to where the pointer asks, live. Dragging back
//!   over the end leaves it as it was. One undo step; Escape drops it.
//! - E (or the command `tool.extendMode`) changes how it carries on: straight, the last curve
//!   stretched, or an arc of the circle the end curves along.
//! - Shift steps the length in whole nudge amounts. Otherwise the end snaps to objects, guides and
//!   the pixel grid (not to the layer itself); Ctrl/Cmd turns that off.
//!
//! Only the ends near the pointer are read (box tests first), and the path is read once, at the press.

use figcraft_doc::{Document, NodeId};
use figcraft_geom::kurbo::{self, CubicBez};

use super::{Gesture, PointerEvent, Result, Session};
use crate::vectoredit::extend_path::{self, ExtendMode};
use crate::vectoredit::join_ends::{end_near, resolve_end};
use crate::vectoredit::{edit, ensure_vector, network};

/// How near the pointer (screen pixels) an end counts as under it, and how near the end a drag must
/// stay to ask for no extension.
const PICK_PX: f64 = 6.0;
/// How far ahead (screen pixels) the hover preview shows an end going on.
const PREVIEW_PX: f64 = 60.0;
/// How exactly a remembered end is found again after the layer became a path.
const FIND: f64 = 1e-3;

/// The curves of the path that ends at point `vertex` of layer `layer` (far end first), if it is one
/// plain open end.
fn chain_of(doc: &Document, layer: NodeId, vertex: usize) -> Option<Vec<CubicBez>> {
    extend_path::chain_to(network(doc, layer)?, vertex).map(|c| c.cubics)
}

impl Session {
    /// A press: on an open end, begin extending it.
    pub(super) fn extend_down(&mut self, ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.outline.clear();
        self.tool.overlay.markers.clear();
        let page = self.ds()?.page;
        let Some(end) = end_near(self.doc()?, page, &[], ev.p(), PICK_PX / ev.zoom.max(1e-6)) else { return Ok(()) };
        self.begin_interaction("Extend path")?;
        // A line layer becomes a path first, in the same undo step.
        if let Err(e) = ensure_vector(self.doc_mut()?, end.layer) {
            self.cancel_interaction()?;
            return Err(e);
        }
        let found = resolve_end(self.doc()?, end.layer, end.at, FIND).and_then(|v| chain_of(self.doc().ok()?, end.layer, v).map(|c| (v, c)));
        let Some((vertex, chain)) = found else { return self.cancel_interaction() };
        self.tool.gesture = Gesture::ExtendDrag { layer: end.layer, vertex, chain };
        Ok(())
    }

    /// The drag: show the path as extended to where the pointer asks.
    pub(super) fn extend_drag(&mut self, ev: &PointerEvent) -> Result<()> {
        let Gesture::ExtendDrag { layer, vertex, chain } = std::mem::take(&mut self.tool.gesture) else { return Ok(()) };
        let shown = self.extend_apply(layer, vertex, &chain, ev);
        self.tool.gesture = Gesture::ExtendDrag { layer, vertex, chain };
        shown.map(|_| ())
    }

    /// The release: keep what is shown, or drop it when the drag asked for no length.
    pub(super) fn extend_up(&mut self, layer: NodeId, vertex: usize, chain: Vec<CubicBez>, ev: &PointerEvent) -> Result<()> {
        let length = self.extend_apply(layer, vertex, &chain, ev)?;
        self.tool.overlay.guides.clear();
        self.tool.overlay.outline.clear();
        self.tool.overlay.markers.clear();
        if length == 0.0 { self.cancel_interaction() } else { self.commit_interaction() }
    }

    /// Show the end dragged to the pointer: the path as extended by the length the pointer asks for.
    /// Returns that length.
    fn extend_apply(&mut self, layer: NodeId, vertex: usize, chain: &[CubicBez], ev: &PointerEvent) -> Result<f64> {
        let mode = self.tool.extend_mode;
        let tol = PICK_PX / ev.zoom.max(1e-6);
        let to_local = self.doc()?.world_transform(layer).inverse();
        let end = chain.last().map_or(to_local * ev.p(), |c| c.p3);
        let length = if (to_local * ev.p() - end).hypot() <= tol {
            self.tool.overlay.guides.clear();
            0.0
        } else {
            // With Shift the length goes in whole steps; otherwise the pointer snaps (the layer itself
            // is not something it snaps to).
            let (at, guides) = if ev.shift { (ev.p(), Vec::new()) } else { self.snap_pen(ev, Some(layer), &[]).unwrap_or((ev.p(), Vec::new())) };
            self.tool.overlay.guides = guides;
            let len = extend_path::length_to(chain, to_local * at, mode).unwrap_or(0.0);
            let step = self.prefs.nudge_small;
            if ev.shift && step > 0.0 && step.is_finite() { (len / step).round() * step } else { len }
        };
        // Every preview starts again from the document as it was when the press began, so a Line layer
        // (not yet a path there) is made a path inside it too.
        self.preview(|doc, _| {
            ensure_vector(doc, layer)?;
            edit(doc, layer, |net| extend_path::extend_by(net, vertex, length, mode))?;
            Ok(())
        })?;
        Ok(length)
    }

    /// Hovering: the open end under the pointer is marked, with a line showing how it would go on.
    pub(super) fn extend_path_hover(&mut self, ev: &PointerEvent) {
        if self.tool.busy() {
            return;
        }
        let zoom = ev.zoom.max(1e-6);
        let mode = self.tool.extend_mode;
        let shown = {
            let Ok(ds) = self.ds() else { return };
            let doc: &Document = &ds.doc;
            end_near(doc, ds.page, &[], ev.p(), PICK_PX / zoom).map(|end| {
                let world = doc.world_transform(end.layer);
                let mut line: Vec<[f64; 2]> = Vec::new();
                let chain = resolve_end(doc, end.layer, end.at, FIND).and_then(|v| chain_of(doc, end.layer, v));
                if let Some(chain) = chain
                    && let Some(ext) = extend_path::extended(&chain, PREVIEW_PX / zoom, mode)
                {
                    // From the last original curve on (the stretch mode changes that one too).
                    let from = chain.len().saturating_sub(1).min(ext.len().saturating_sub(1));
                    for c in ext.iter().skip(from) {
                        let mut path = figcraft_geom::BezPath::new();
                        path.move_to(c.p0);
                        path.curve_to(c.p1, c.p2, c.p3);
                        kurbo::flatten(path.iter(), 0.4, |el| {
                            if let kurbo::PathEl::MoveTo(p) | kurbo::PathEl::LineTo(p) = el {
                                let q = world * p;
                                line.push([q.x, q.y]);
                            }
                        });
                    }
                }
                (end.at, line)
            })
        };
        match shown {
            Some((at, line)) => {
                self.tool.overlay.markers = vec![[at.x, at.y]];
                self.tool.overlay.outline = line;
                self.tool.overlay.outline_closed = false;
            }
            None => {
                self.tool.overlay.markers.clear();
                self.tool.overlay.outline.clear();
            }
        }
    }

    /// Choose how the Extend tools carry an end on: `mode`, or the next one when none is given.
    pub(crate) fn extend_mode_set(&mut self, mode: Option<ExtendMode>) {
        self.tool.extend_mode = mode.unwrap_or_else(|| self.tool.extend_mode.next());
    }

    /// The way Extend carries an end on now: "straight", "bezier" (the last curve stretched) or "arc".
    pub fn extend_mode_id(&self) -> &'static str {
        self.tool.extend_mode.id()
    }
}
