//! The Slide anchor along path tool (VectorCraft's `slideAnchor`; Astute Graphics' Reposition Point).
//! Press a point of any vector on the page, selected or not, and drag: the point runs along the
//! outline it is on, and the two segments beside it are refitted so the outline stays (see
//! `vectoredit/slide_anchor.rs`). One undo step; Escape puts it back. Ends of open paths and points
//! where three or more segments meet do not slide. The points of the selected vectors are shown as
//! dots; a press takes a point of any vector, and the point under the pointer is ringed. A click on a
//! point (any point, ends and junctions too) selects it, Shift-click adds or takes one away, and
//! Shift+Delete or Shift+Backspace takes the selected points out keeping the outline (the segments
//! beside each are joined by one fitted segment).
//!
//! Snap aware: the point's place on the outline snaps to where the outline crosses the lines of the
//! snap targets (the points and segment midpoints of the vectors on the page, the edges and
//! centres of the layers around it, guides, layout grids), with the guides it landed on shown; and
//! to whole pixels when "Snap to pixel grid" is on. The View menu's snap switches govern it and
//! Ctrl/Cmd suppresses the object snapping while held. Tangencies, the places where the outline runs
//! horizontally or vertically, show as red ticks along the tangent while a point is dragged, and the
//! point snaps to one within reach (the longer tick). Shift snaps instead to the places where the
//! outline's tangent is at a multiple of 45 degrees, which show as dots while it is held.

use figcraft_doc::{Document, NodeId, NodeKind, VectorNetwork};
use figcraft_geom::kurbo::CubicBez;
use figcraft_geom::{Point, Vec2};

use super::{Gesture, PointerEvent, Result, SNAP_PX, Session, Targets, ToolId};
use crate::snap::Guide;
use crate::vectoredit::slide_anchor::{
    Grip, MAX_SLIDE, at_neighbour, axis_hits, grip, point_at, remove_keep_shape, slide, stops, t_at, t_at_unclamped,
};

/// How near (screen pixels) the point must come to its neighbouring point to be merged into it.
const MERGE_PX: f64 = 6.0;
/// How near (screen pixels) the pointer must be to a point to take it.
const GRAB_PX: f64 = 8.0;
/// How far (screen pixels) the pointer must travel before a press counts as a drag.
const SLOP_PX: f64 = 3.0;
/// The tangent angles Shift snaps to: every this many degrees.
const STOP_STEP_DEG: f64 = 45.0;
/// The tangencies the point snaps to without Shift: horizontal and vertical, every this many degrees.
const TANGENT_STEP_DEG: f64 = 90.0;
/// Half the length (screen pixels) of the red tick drawn along the tangent at a tangency, and of the
/// longer one at the tangency the point has snapped to.
const TICK_PX: f64 = 7.0;
const TICK_SNAPPED_PX: f64 = 18.0;
/// Most layers visited looking for a point.
const MAX_NODES: usize = 200_000;
/// Most anchor dots drawn at once: more would be a blur (and slow to collect on a big page).
const MAX_DOTS: usize = 4000;

/// A point taken, and what a drag needs to slide it again and again from the same start.
#[derive(Clone, Debug)]
pub(crate) struct SlideGrab {
    id: NodeId,
    grip: Grip,
    /// The network as it was when pressed: every move slides this, never the preview.
    net: VectorNetwork,
    /// The point's two legs in page space.
    legs: [CubicBez; 2],
    /// What the point snaps to (the point itself and its own segments' midpoints left out).
    targets: Option<Targets>,
    /// The other points of the vectors on the page (page space), kept drawn while one slides.
    others: Vec<[f64; 2]>,
    start: Point,
    /// Shift was held at the press: a click adds the point to the selection instead of replacing it.
    add: bool,
    /// The view's zoom at the press, for the size of the rings.
    zoom: f64,
    /// How far it has slid now (see `slide_anchor::slide`).
    t: f64,
    /// The point is on its neighbour: letting go merges the two into one (the slid one goes).
    merge: bool,
    moved: bool,
}

/// The point of a visible, unlocked vector on `page` nearest `p` within `reach`: its layer, which
/// point of it, where it is on the page and, when it can slide, its grip.
fn vertex_at(doc: &Document, page: NodeId, p: Point, reach: f64) -> Option<(NodeId, usize, Point, Option<Grip>)> {
    let mut best: Option<(f64, NodeId, usize, Point, Option<Grip>)> = None;
    let mut stack: Vec<NodeId> = doc.node(page).map(|n| n.children.clone()).unwrap_or_default();
    let mut visited = 0;
    while let Some(id) = stack.pop() {
        visited += 1;
        if visited > MAX_NODES {
            break;
        }
        let Some(n) = doc.node(id).filter(|n| n.visible && !n.locked) else { continue };
        stack.extend(n.children.iter().copied());
        if !matches!(n.kind, NodeKind::Vector { .. }) || !doc.world_bounds(id).is_some_and(|b| b.inflate(reach, reach).contains(p)) {
            continue;
        }
        let Some(net) = crate::vectoredit::network(doc, id) else { continue };
        let world = doc.world_transform(id);
        for (v, vertex) in net.vertices.iter().enumerate() {
            let at = world * vertex.point();
            let d = at.distance(p);
            if d <= reach && best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, id, v, at, grip(net, v)));
            }
        }
    }
    best.map(|(_, id, v, at, g)| (id, v, at, g))
}

/// Every point of the visible, unlocked vectors among the `selection` (and inside selected groups),
/// on the page, except `skip` (a layer and one of its points): the dots shown while the tool is
/// chosen, so the points of what is selected can be seen.
fn anchor_dots(doc: &Document, selection: &[NodeId], skip: Option<(NodeId, usize)>) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut stack: Vec<NodeId> = selection.to_vec();
    while let Some(id) = stack.pop() {
        let Some(n) = doc.node(id).filter(|n| n.visible && !n.locked) else { continue };
        stack.extend(n.children.iter().copied());
        if !matches!(n.kind, NodeKind::Vector { .. }) {
            continue;
        }
        let Some(net) = crate::vectoredit::network(doc, id) else { continue };
        let world = doc.world_transform(id);
        for (v, vertex) in net.vertices.iter().enumerate() {
            if skip == Some((id, v)) {
                continue;
            }
            let p = world * vertex.point();
            out.push([p.x, p.y]);
            if out.len() >= MAX_DOTS {
                return out;
            }
        }
    }
    out
}

/// A small square round `p` (page space), drawn red: the point under the pointer or being slid.
fn ring(p: Point, zoom: f64) -> Vec<[f64; 2]> {
    ring_px(p, zoom, 8.0)
}

/// A square round `p` (page space), `px` screen pixels from it to each side.
fn ring_px(p: Point, zoom: f64, px: f64) -> Vec<[f64; 2]> {
    let r = px / zoom.max(1e-6);
    vec![[p.x - r, p.y - r], [p.x + r, p.y - r], [p.x + r, p.y + r], [p.x - r, p.y + r], [p.x - r, p.y - r]]
}

/// A small ring round each selected point (a layer and a point of it) except `skip`.
fn selected_rings(doc: &Document, selected: &[(NodeId, usize)], skip: Option<(NodeId, usize)>, zoom: f64) -> Vec<Vec<[f64; 2]>> {
    selected
        .iter()
        .filter(|k| Some(**k) != skip)
        .filter_map(|(id, v)| {
            let net = crate::vectoredit::network(doc, *id)?;
            let p = doc.world_transform(*id) * net.vertices.get(*v)?.point();
            Some(ring_px(p, zoom, 5.0))
        })
        .collect()
}

/// A short line along the outline's tangent at slide `t` (page space), `half_px` screen pixels each way.
fn tick(legs: &[CubicBez; 2], t: f64, half_px: f64, zoom: f64) -> Vec<[f64; 2]> {
    let (a, b) = (point_at(legs, (t - 1e-3).max(-MAX_SLIDE)), point_at(legs, (t + 1e-3).min(MAX_SLIDE)));
    let d = b - a;
    let n = d.hypot();
    let u = if n > 1e-12 { d / n } else { Vec2::new(1.0, 0.0) };
    let (p, h) = (point_at(legs, t), half_px / zoom.max(1e-6));
    vec![[p.x - u.x * h, p.y - u.y * h], [p.x + u.x * h, p.y + u.y * h]]
}

/// Where a drag with the pointer at `ev` puts the point: the slide, the guides to show, the dots to
/// show and the tangent ticks to show. `(objects, pixel)`: which snapping is on (`point_snap::modes`).
fn snapped_slide(grab: &SlideGrab, ev: &PointerEvent, (objects, pixel): (bool, bool)) -> (f64, Vec<Guide>, Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>) {
    let legs = &grab.legs;
    let t = t_at(legs, ev.p());
    let reach = SNAP_PX / ev.zoom.max(1e-6);
    // Shift: the nearest place where the outline's tangent is at a multiple of 45 degrees.
    if ev.shift {
        let found = stops(legs, 0.0, STOP_STEP_DEG);
        let dots = found
            .iter()
            .map(|s| {
                let p = point_at(legs, *s);
                [p.x, p.y]
            })
            .collect();
        let nearest = found.iter().copied().min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())).unwrap_or(t);
        return (nearest, Vec::new(), dots, Vec::new());
    }
    let p = point_at(legs, t);
    // Tangencies: where the outline runs horizontally or vertically. They show as red ticks along the
    // tangent, and the point snaps to the one within reach ("Snap to objects" off or Ctrl/Cmd held: neither).
    let mut ticks: Vec<Vec<[f64; 2]>> = Vec::new();
    if objects {
        let found = stops(legs, 0.0, TANGENT_STEP_DEG);
        let near = found
            .iter()
            .copied()
            .map(|s| ((point_at(legs, s) - p).hypot(), s))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, s)| s);
        ticks.extend(found.iter().filter(|s| Some(**s) != near).map(|s| tick(legs, *s, TICK_PX, ev.zoom)));
        if let Some(s) = near {
            ticks.push(tick(legs, s, TICK_SNAPPED_PX, ev.zoom));
            return (s, Vec::new(), Vec::new(), ticks);
        }
    }
    // Objects: where the outline crosses the line a snap target gives, nearest the pointer's place.
    if objects && let Some(targets) = &grab.targets {
        let (dx, dy, _) = targets.snap_points(&[p], reach);
        let mut hits: Vec<f64> = Vec::new();
        if let Some(dx) = dx {
            hits.extend(axis_hits(legs, true, p.x + dx));
        }
        if let Some(dy) = dy {
            hits.extend(axis_hits(legs, false, p.y + dy));
        }
        // An outline running nearly along the line would jump a long way: only crossings in reach.
        let nearest =
            hits.into_iter().map(|h| ((point_at(legs, h) - p).hypot(), h)).filter(|(d, _)| *d <= 2.0 * reach).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, h)) = nearest {
            let guides = targets.snap_points(&[point_at(legs, h)], 1e-4).2;
            return (h, guides, Vec::new(), ticks);
        }
    }
    // The pixel grid: the whole-pixel line across the axis the outline moves most along.
    if pixel {
        let (a, b) = (point_at(legs, (t - 1e-3).max(-MAX_SLIDE)), point_at(legs, (t + 1e-3).min(MAX_SLIDE)));
        let x_axis = (b.x - a.x).abs() >= (b.y - a.y).abs();
        let target = if x_axis { p.x.round() } else { p.y.round() };
        let nearest = axis_hits(legs, x_axis, target)
            .into_iter()
            .map(|h| ((point_at(legs, h) - p).hypot(), h))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, h)) = nearest {
            return (h, Vec::new(), Vec::new(), ticks);
        }
    }
    (t, Vec::new(), Vec::new(), ticks)
}

impl Session {
    /// A press on a point takes it (nothing happens elsewhere: this tool only slides).
    pub(super) fn slide_anchor_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let (doc, page) = {
            let ds = self.ds()?;
            (ds.doc.clone(), ds.page)
        };
        let zoom = ev.zoom;
        let Some((id, v, at, g)) = vertex_at(&doc, page, ev.p(), GRAB_PX / zoom.max(1e-6)) else {
            // Empty canvas: the selected points are let go (Shift keeps them).
            if !ev.shift {
                self.tool.slide_selected.clear();
            }
            self.tool.overlay.trim = self.slide_anchor_trim(Vec::new(), None, zoom);
            return Ok(());
        };
        let Some(g) = g else {
            // An end or a junction cannot slide, but it can be selected.
            self.slide_anchor_pick(id, v, ev.shift);
            self.tool.overlay.trim = self.slide_anchor_trim(vec![ring(at, zoom)], None, zoom);
            return Ok(());
        };
        let Some(net) = crate::vectoredit::network(&doc, id).cloned() else { return Ok(()) };
        let Some(legs) = g.legs(&net, doc.world_transform(id)) else { return Ok(()) };
        let targets = crate::vectoredit::point_snap::targets(&doc, page, Some(id), &[g.vertex], &[]);
        // The selected vectors' points, and the other points of the layer taken, stay drawn.
        let mut sel = self.selection().to_vec();
        if !sel.contains(&id) {
            sel.push(id);
        }
        let others = anchor_dots(&doc, &sel, Some((id, g.vertex)));
        let mut shown = others.clone();
        shown.push([at.x, at.y]);
        self.tool.overlay.markers = shown;
        self.tool.overlay.trim = self.slide_anchor_trim(vec![ring(at, zoom)], Some((id, g.vertex)), zoom);
        self.begin_interaction("Slide anchor along path")?;
        self.tool.gesture = Gesture::SlideAnchor(Box::new(SlideGrab {
            id,
            grip: g,
            net,
            legs,
            targets: Some(targets),
            others,
            start: ev.p(),
            add: ev.shift,
            zoom,
            t: 0.0,
            merge: false,
            moved: false,
        }));
        Ok(())
    }

    /// The drag: the point slid from where it started to where the pointer (snapped) puts it.
    pub(super) fn slide_anchor_drag(&mut self, ev: &PointerEvent) -> Result<()> {
        let Gesture::SlideAnchor(mut grab) = std::mem::take(&mut self.tool.gesture) else { return Ok(()) };
        grab.moved |= (ev.p() - grab.start).hypot() * ev.zoom.max(1e-6) >= SLOP_PX;
        if grab.moved {
            // On the neighbouring point (Shift and Alt: never): the two become one, the slid point going
            // and the outline kept. The preview already shows that result.
            let raw = t_at_unclamped(&grab.legs, ev.p());
            let merged = if !ev.shift && !ev.alt && at_neighbour(&grab.legs, raw, MERGE_PX / ev.zoom.max(1e-6)) {
                remove_keep_shape(&grab.net, &[grab.grip.vertex]).map(|(net, _, _)| net)
            } else {
                None
            };
            grab.merge = merged.is_some();
            if let Some(net) = merged {
                grab.t = raw.clamp(-1.0, 1.0);
                let end = if raw >= 0.0 { grab.legs[0].p3 } else { grab.legs[1].p3 };
                self.tool.overlay.guides.clear();
                self.tool.overlay.markers = grab.others.clone();
                let lines = vec![ring(end, ev.zoom)];
                self.tool.overlay.trim = self.slide_anchor_trim(lines, Some((grab.id, grab.grip.vertex)), ev.zoom);
                let id = grab.id;
                let shown = self.preview(|doc, _| crate::vectoredit::edit(doc, id, |n| *n = net.clone()));
                self.tool.gesture = Gesture::SlideAnchor(grab);
                return shown.map(|_| ());
            }
            let modes = crate::vectoredit::point_snap::modes(self, ev);
            let (t, guides, dots, ticks) = snapped_slide(&grab, ev, modes);
            grab.t = t;
            self.tool.overlay.guides = guides;
            // The other points stay drawn; the one sliding is ringed where it is now.
            let at = point_at(&grab.legs, t);
            let mut shown = grab.others.clone();
            shown.push([at.x, at.y]);
            shown.extend(dots);
            self.tool.overlay.markers = shown;
            let mut lines = vec![ring(at, ev.zoom)];
            lines.extend(ticks);
            self.tool.overlay.trim = self.slide_anchor_trim(lines, Some((grab.id, grab.grip.vertex)), ev.zoom);
            if let Some((slid, _)) = slide(&grab.net, &grab.grip, t) {
                let id = grab.id;
                let shown = self.preview(|doc, _| crate::vectoredit::edit(doc, id, |n| *n = slid.clone()));
                if let Err(e) = shown {
                    self.tool.gesture = Gesture::SlideAnchor(grab);
                    return Err(e);
                }
            }
        }
        self.tool.gesture = Gesture::SlideAnchor(grab);
        Ok(())
    }

    /// Let go: one undo step, or none when the point was only clicked (then it is selected) or is back
    /// where it started.
    pub(super) fn slide_anchor_up(&mut self, grab: &SlideGrab) -> Result<()> {
        let done = if grab.moved && (grab.merge || grab.t.abs() > 1e-6) { self.commit_interaction() } else { self.cancel_interaction() };
        if grab.merge {
            // Points were renumbered: the selection no longer means the same points.
            self.tool.slide_selected.clear();
        }
        if !grab.moved {
            self.slide_anchor_pick(grab.id, grab.grip.vertex, grab.add);
        }
        self.slide_anchor_dots_now();
        self.tool.overlay.trim = self.slide_anchor_trim(Vec::new(), None, grab.zoom);
        done
    }

    /// Select point `v` of layer `id` for Shift+Delete: alone, or (`add`) added to the selection or, if
    /// it is already in it, taken out.
    fn slide_anchor_pick(&mut self, id: NodeId, v: usize, add: bool) {
        let key = (id, v);
        let sel = &mut self.tool.slide_selected;
        if !add {
            sel.clear();
            sel.push(key);
        } else if let Some(i) = sel.iter().position(|k| *k == key) {
            sel.remove(i);
        } else {
            sel.push(key);
        }
    }

    /// The red lines to draw: `extra`, and a small ring on each selected point except `skip`.
    fn slide_anchor_trim(&self, extra: Vec<Vec<[f64; 2]>>, skip: Option<(NodeId, usize)>, zoom: f64) -> Vec<Vec<[f64; 2]>> {
        let mut lines = extra;
        if let Ok(ds) = self.ds() {
            lines.extend(selected_rings(&ds.doc, &self.tool.slide_selected, skip, zoom));
        }
        lines
    }

    /// The dots of the selected layers' points, drawn again from the document as it is now.
    fn slide_anchor_dots_now(&mut self) {
        let sel = self.selection().to_vec();
        let dots = self.ds().ok().map(|ds| anchor_dots(&ds.doc, &sel, None)).unwrap_or_default();
        self.tool.overlay.markers = dots;
    }

    /// Shift+Delete / Shift+Backspace: the selected points go and the outline stays (see
    /// `slide_anchor::remove_keep_shape`), in one undo step. Ends, junctions and points that cannot be
    /// joined stay. Returns whether the key was used: with this tool chosen and points selected it
    /// always is, so the layer itself is never deleted by it.
    pub(super) fn slide_anchor_delete(&mut self) -> Result<bool> {
        if self.tool.tool != ToolId::SlideAnchor || self.tool.slide_selected.is_empty() {
            return Ok(false);
        }
        let doc = self.ds()?.doc.clone();
        let selected = std::mem::take(&mut self.tool.slide_selected);
        let mut ids: Vec<NodeId> = Vec::new();
        for (id, _) in &selected {
            if !ids.contains(id) {
                ids.push(*id);
            }
        }
        let mut edits: Vec<(NodeId, VectorNetwork)> = Vec::new();
        for id in ids {
            let Some(net) = crate::vectoredit::network(&doc, id) else { continue };
            let vs: Vec<usize> = selected.iter().filter(|(i, _)| *i == id).map(|(_, v)| *v).collect();
            if let Some((out, _, _)) = remove_keep_shape(net, &vs) {
                edits.push((id, out));
            }
        }
        self.tool.overlay.trim.clear();
        if !edits.is_empty() {
            self.begin_interaction("Delete anchors keeping the shape")?;
            let shown = self.preview(|doc, _| {
                for (id, net) in &edits {
                    crate::vectoredit::edit(doc, *id, |n| *n = net.clone())?;
                }
                Ok(())
            });
            if let Err(e) = shown {
                self.cancel_interaction()?;
                return Err(e);
            }
            self.commit_interaction()?;
        }
        self.slide_anchor_dots_now();
        Ok(true)
    }

    /// Hovering: the points of the selected vectors shown as dots, and the point a press would take
    /// (of any vector, selected or not) ringed.
    pub(super) fn slide_anchor_hover(&mut self, ev: &PointerEvent) {
        if self.tool.busy() {
            return;
        }
        let sel = self.selection().to_vec();
        let Ok(ds) = self.ds() else { return };
        let hit = vertex_at(&ds.doc, ds.page, ev.p(), GRAB_PX / ev.zoom.max(1e-6)).map(|(_, _, p, _)| p);
        let dots = anchor_dots(&ds.doc, &sel, None);
        self.tool.overlay.markers = dots;
        let ring_at_hit = hit.map(|p| vec![ring(p, ev.zoom)]).unwrap_or_default();
        self.tool.overlay.trim = self.slide_anchor_trim(ring_at_hit, None, ev.zoom);
    }
}
