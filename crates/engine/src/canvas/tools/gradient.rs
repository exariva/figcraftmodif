//! Interactive Gradient tool (`ToolId::Gradient`): drag on any layer to create or redefine a
//! gradient, drag `from`/`to`/`width` handles or colour stops, click the line to add a stop, and
//! double-click a stop to open its colour picker.

use figcraft_color::{Color, ColorStop, Gradient, GradientKind, Paint, PaintKind};
use figcraft_doc::{Document, Node, NodeId};
use figcraft_geom::Point;
use figcraft_geom::kurbo::{ParamCurve, ParamCurveNearest};
use serde_json::json;

use super::{Cursor, Gesture, PointerEvent, Result, Session, ToolId, at_angle_step, within_slop};

/// 15° snap step when Shift is held while dragging a gradient endpoint.
const GRADIENT_SNAP_STEP: f64 = std::f64::consts::PI / 12.0;

/// The `which` of a transparency drag that moves the whole mask (a drag on its line).
const MOVE_ALL: usize = usize::MAX;

/// What a pointer position hits on the active gradient's on-canvas handles.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Endpoint(usize),
    Stop(usize),
    Line(f64),
    FreeformAdd(f64, f64),
}

fn target_list(s: &Session, n: &Node, fills: bool) -> Option<Vec<Paint>> {
    if fills && let Some(regions) = crate::vectoredit::selected_region_fills(s, n.id) {
        return regions;
    }
    if fills { crate::cmd::lists::character_fills(n) } else { Some(n.strokes.clone()) }
}

/// A new gradient from the Gradient tool: `base` at the start and an opaque second colour (white,
/// black on a light base) at the end. The plain default ends in `base` at 0% opacity, which hid
/// the end colour and made it look unchangeable.
fn new_colour_gradient(kind: GradientKind, base: Color) -> Gradient {
    let mut g = Gradient::default_for(kind, base);
    let second = if base.luminance() > 0.8 { Color::BLACK } else { Color::WHITE };
    if let Some(last) = g.stops.last_mut() {
        last.color = second;
    }
    g
}

fn resolve_paint_index(list: &[Paint], preferred: usize) -> usize {
    if list.get(preferred).is_some_and(|p| matches!(p.kind, PaintKind::Gradient(_))) {
        return preferred;
    }
    if let Some(i) = list.iter().rposition(|p| p.visible && matches!(p.kind, PaintKind::Gradient(_))) {
        return i;
    }
    if let Some(i) = list.iter().rposition(|p| matches!(p.kind, PaintKind::Gradient(_))) {
        return i;
    }
    list.len().saturating_sub(1)
}

pub(crate) fn unit_to_page(doc: &Document, id: NodeId, u: (f64, f64)) -> Option<Point> {
    let n = doc.node(id)?;
    let side = figcraft_render::paint::paint_side;
    Some(doc.world_transform(id) * Point::new(u.0 * side(n.width), u.1 * side(n.height)))
}

pub(crate) fn page_to_unit(doc: &Document, id: NodeId, p: Point) -> Option<(f64, f64)> {
    let n = doc.node(id)?;
    let l = doc.world_transform(id).inverse() * p;
    let side = figcraft_render::paint::paint_side;
    Some((l.x / side(n.width), l.y / side(n.height)))
}

fn line_param(a: Point, b: Point, p: Point) -> Option<(f64, f64)> {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y;
    if len2 < 1e-9 {
        return None;
    }
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len2).clamp(0.0, 1.0);
    let proj = Point::new(a.x + ab.x * t, a.y + ab.y * t);
    Some((t, (proj - p).hypot()))
}

fn write_gradient(s: &mut Session, id: NodeId, fills: bool, index: usize, g: Gradient) -> Result<()> {
    if s.tool.tool == ToolId::Transparency {
        let target = s.tool.gradient.mask_target;
        let doc = s.doc_mut()?;
        let n = doc.get_mut(id)?;
        if index < n.transparency.len() {
            n.transparency[index] = g;
        } else {
            // A new mask fades what the tool is set to fade.
            n.transparency.push(g);
            let last = n.transparency.len() - 1;
            n.set_mask_target(last, target);
        }
        if let Ok(ds) = s.ds_mut() {
            ds.revision += 1;
        }
        return Ok(());
    }
    let Some(n) = s.doc()?.node(id).cloned() else { return Ok(()) };
    let list = target_list(s, &n, fills).unwrap_or_default();
    let mut paint = list.get(index).cloned().unwrap_or_else(|| Paint::solid(if fills { Color::DEFAULT_SHAPE } else { Color::BLACK }));
    paint.kind = PaintKind::Gradient(g);
    let cmd = if fills { "fill.set" } else { "stroke.set" };
    s.execute(cmd, &json!({"ids": [id], "index": index, "paint": paint}))?;
    Ok(())
}

/// Snaps a handle or colour point to the parts of objects near it: the corners, edge middles and
/// centre of the layer being edited (turned with it), the edges and centres of the other layers
/// and the page guides. Ctrl switches it off. The guides that were hit are shown while dragging.
fn snap_handle(s: &mut Session, id: NodeId, p: Point, ev: &PointerEvent) -> Point {
    snap_point_page(s, id, p, ev.zoom, ev.ctrl)
}

/// The places on path outlines near `p`: the nearest anchor point and the nearest point on an
/// edge, each within `reach`.
fn outline_snap(doc: &Document, page: NodeId, p: Point, reach: f64) -> (Option<Point>, Option<Point>) {
    let mut anchor: Option<(f64, Point)> = None;
    let mut edge: Option<(f64, Point)> = None;
    for c in crate::vectoredit::trim_crossings::outline_curves(doc, page) {
        for a in [c.p0, c.p3] {
            let d = a.distance(p);
            if d <= reach && anchor.is_none_or(|b| d < b.0) {
                anchor = Some((d, a));
            }
        }
        let near = c.nearest(p, 1e-3);
        let d = near.distance_sq.sqrt();
        if d <= reach && edge.is_none_or(|b| d < b.0) {
            edge = Some((d, c.eval(near.t)));
        }
    }
    (anchor.map(|a| a.1), edge.map(|e| e.1))
}

/// [`snap_handle`] for a page point, with the zoom and the Ctrl state given. In order of
/// preference it snaps to an anchor point of a path, to the box edges, middles and corners of the
/// layers (and the guides), and to the edge of a path outline.
fn snap_point_page(s: &mut Session, id: NodeId, p: Point, zoom: f64, ctrl: bool) -> Point {
    s.tool.overlay.guides.clear();
    if ctrl {
        return p;
    }
    // The three global snap switches (View menu and the bar's Snap drop-down): path points and edges,
    // objects (boxes and guides) and the pixel grid.
    let (geometry, objects, pixel) = s.ds().map(|d| (d.view.snap_geometry, d.view.snap_objects, d.view.snap_pixel)).unwrap_or((true, true, true));
    let reach = 6.0 / zoom.max(1e-6);
    let (Ok(doc), Ok(page)) = (s.doc(), s.page()) else { return p };
    let (anchor, edge) = if geometry { outline_snap(doc, page, p, reach) } else { (None, None) };
    if let Some(a) = anchor {
        return a;
    }
    let mut targets = crate::snap::Targets::gather(doc, page, &[id]);
    for u in [0.0, 0.5, 1.0] {
        for v in [0.0, 0.5, 1.0] {
            if let Some(q) = unit_to_page(doc, id, (u, v)) {
                targets.add_point(q);
            }
        }
    }
    // `snap_point` returns the correction to add to the point, not the snapped point.
    let (dx, dy, guides) = if objects { targets.snap_point(p.x, p.y, reach) } else { (0.0, 0.0, Vec::new()) };
    if guides.is_empty() {
        if let Some(e) = edge {
            return e;
        }
        return if pixel { Point::new(p.x.round(), p.y.round()) } else { p };
    }
    s.tool.overlay.guides = guides;
    Point::new(p.x + dx, p.y + dy)
}

fn hit_active(doc: &Document, id: NodeId, g: &Gradient, p: Point, zoom: f64) -> Option<Hit> {
    let tol = 8.0 / zoom.max(1e-6);
    let line_tol = 5.0 / zoom.max(1e-6);
    if g.kind == GradientKind::Freeform {
        for (i, st) in g.stops.iter().enumerate() {
            let pt = g.points.get(i).copied().unwrap_or_else(|| {
                let t = f64::from(st.position);
                (g.from.0 + (g.to.0 - g.from.0) * t, g.from.1 + (g.to.1 - g.from.1) * t)
            });
            if let Some(sp) = unit_to_page(doc, id, pt)
                && (sp - p).hypot() <= tol
            {
                return Some(Hit::Stop(i));
            }
        }
        if let Some(u) = page_to_unit(doc, id, p)
            && (0.0..=1.0).contains(&u.0)
            && (0.0..=1.0).contains(&u.1)
        {
            return Some(Hit::FreeformAdd(u.0, u.1));
        }
        return None;
    }
    let pts = [unit_to_page(doc, id, g.from), unit_to_page(doc, id, g.to), unit_to_page(doc, id, g.width)];
    for (which, pt) in pts.iter().enumerate() {
        if which == 2 && g.kind == GradientKind::Linear {
            continue;
        }
        if let Some(pt) = pt
            && (*pt - p).hypot() <= tol
        {
            return Some(Hit::Endpoint(which));
        }
    }
    let (a, b) = (pts[0]?, pts[1]?);
    if let Some(i) = g.stops.iter().position(|st| {
        let sp = Point::new(a.x + (b.x - a.x) * f64::from(st.position), a.y + (b.y - a.y) * f64::from(st.position));
        (sp - p).hypot() <= tol
    }) {
        return Some(Hit::Stop(i));
    }
    if let Some((t, d)) = line_param(a, b, p)
        && d <= line_tol
    {
        return Some(Hit::Line(t));
    }
    None
}

impl Session {
    /// What the Transparency tool's mask fades: the target of the mask being edited, or the one a new mask
    /// will get when there is none.
    pub fn transparency_target(&self) -> figcraft_doc::MaskTarget {
        if self.tool.tool == ToolId::Transparency
            && let Some((id, _, idx, _)) = self.active_gradient()
            && let Some(n) = self.doc().ok().and_then(|d| d.node(id))
        {
            return n.mask_target(idx);
        }
        self.tool.gradient.mask_target
    }

    /// Choose what the Transparency tool's mask fades: the whole layer, only its fill, or only its stroke. It is
    /// the mask being edited that changes (one undo step) and what new masks fade.
    pub(crate) fn transparency_target_set(&mut self, target: figcraft_doc::MaskTarget) -> Result<()> {
        self.tool.gradient.mask_target = target;
        if self.tool.tool != ToolId::Transparency {
            return Ok(());
        }
        let Some((id, _, idx, _)) = self.active_gradient() else { return Ok(()) };
        self.begin_interaction("Apply transparency to")?;
        self.doc_mut()?.get_mut(id)?.set_mask_target(idx, target);
        if let Ok(ds) = self.ds_mut() {
            ds.revision += 1;
        }
        self.commit_interaction()
    }

    /// The gradient currently targeted by `ToolId::Gradient` or `ToolId::Transparency` (when a
    /// single non-locked layer is selected and has a gradient on the active target list).
    pub fn active_gradient(&self) -> Option<(NodeId, bool, usize, Gradient)> {
        if !matches!(self.tool.tool, ToolId::Gradient | ToolId::Transparency) || self.tool.dev_mode {
            return None;
        }
        let sel = self.selection();
        let [id] = sel.as_slice() else { return None };
        let doc = self.doc().ok()?;
        let n = doc.node(*id)?;
        if n.is_page() || n.locked {
            return None;
        }
        if self.tool.tool == ToolId::Transparency {
            let idx = self.tool.gradient.paint_index.min(n.transparency.len().saturating_sub(1));
            return n.transparency.get(idx).cloned().map(|g| (*id, true, idx, g));
        }
        let fills = self.tool.gradient.fills;
        let list = target_list(self, n, fills)?;
        let index = resolve_paint_index(&list, self.tool.gradient.paint_index);
        match &list.get(index)?.kind {
            PaintKind::Gradient(g) => Some((*id, fills, index, g.clone())),
            _ => None,
        }
    }

    /// Writes `g` where the active tool keeps its gradient: the fill or stroke paint at `index`
    /// (Gradient tool) or the layer's transparency handle `index` (Transparency tool).
    pub fn write_active_gradient(&mut self, id: NodeId, fills: bool, index: usize, g: Gradient) -> Result<()> {
        write_gradient(self, id, fills, index, g)
    }

    /// Snaps a gradient point given as a fraction of the layer's box to the parts of objects near
    /// it, for the handles the colour picker lets the canvas drag. Ctrl leaves it where it is.
    pub fn snap_gradient_unit(&mut self, id: NodeId, u: (f64, f64), zoom: f64, ctrl: bool) -> (f64, f64) {
        let Ok(doc) = self.doc() else { return u };
        let Some(p) = unit_to_page(doc, id, u) else { return u };
        let q = snap_point_page(self, id, p, zoom, ctrl);
        let Ok(doc) = self.doc() else { return u };
        page_to_unit(doc, id, q).unwrap_or(u)
    }

    /// Forget the snap guides a gradient drag showed.
    pub fn clear_gradient_guides(&mut self) {
        self.tool.overlay.guides.clear();
    }

    pub(super) fn gradient_hover(&mut self, ev: &PointerEvent) -> Result<()> {
        let cursor = if let Some((id, _, _, g)) = self.active_gradient()
            && let Some(hit) = hit_active(self.doc()?, id, &g, ev.p(), ev.zoom)
        {
            match hit {
                Hit::Endpoint(_) | Hit::Stop(_) => Cursor::Grab,
                Hit::Line(_) if self.tool.tool == ToolId::Transparency => Cursor::Grab,
                Hit::Line(_) | Hit::FreeformAdd(_, _) => Cursor::Copy,
            }
        } else {
            Cursor::Crosshair
        };
        self.tool.overlay.cursor = cursor;
        Ok(())
    }

    /// The transparency mask of the selected layer, other than the current one, that has a handle
    /// or a colour point under the pointer. The current mask's own handles win.
    fn other_mask_at(&self, ev: &PointerEvent) -> Option<usize> {
        let sel = self.selection();
        let [id] = sel.as_slice() else { return None };
        let doc = self.doc().ok()?;
        let n = doc.node(*id)?;
        let cur = self.tool.gradient.paint_index.min(n.transparency.len().saturating_sub(1));
        let on_handle = |g: &Gradient| matches!(hit_active(doc, *id, g, ev.p(), ev.zoom), Some(Hit::Endpoint(_) | Hit::Stop(_)));
        if n.transparency.get(cur).is_some_and(on_handle) {
            return None;
        }
        n.transparency.iter().enumerate().find(|(i, g)| *i != cur && on_handle(g)).map(|(i, _)| i)
    }

    pub(super) fn gradient_down(&mut self, ev: &PointerEvent) -> Result<()> {
        if self.tool.tool == ToolId::Transparency
            && let Some(i) = self.other_mask_at(ev)
        {
            self.tool.gradient.paint_index = i;
            self.tool.gradient.selected_stop = 0;
        }
        if let Some((id, fills, index, mut g)) = self.active_gradient()
            && let Some(hit) = hit_active(self.doc()?, id, &g, ev.p(), ev.zoom)
        {
            match hit {
                Hit::Endpoint(which) => {
                    if which < 2 {
                        self.tool.gradient.selected_stop = g.end_stop_index(which == 1).unwrap_or(0);
                    }
                    self.begin_interaction("Edit gradient")?;
                    self.tool.gesture = Gesture::GradientHandle { id, fills, index, which, start: ev.p(), moved: false };
                }
                Hit::Stop(i) => {
                    self.tool.gradient.selected_stop = i;
                    self.begin_interaction("Edit gradient")?;
                    self.tool.gesture = Gesture::GradientHandle { id, fills, index, which: 3 + i, start: ev.p(), moved: false };
                }
                Hit::Line(_) if self.tool.tool == ToolId::Transparency => {
                    // As in TraceDraw: a drag on the line moves the whole mask (a double click adds a point).
                    self.begin_interaction("Move transparency")?;
                    self.tool.gesture = Gesture::GradientHandle { id, fills, index, which: MOVE_ALL, start: ev.p(), moved: false };
                }
                Hit::Line(t) => {
                    let pos01 = t as f32;
                    let new_idx = g.stops.len();
                    g.stops.push(ColorStop { position: pos01, color: g.sample(pos01) });
                    self.tool.gradient.selected_stop = new_idx;
                    self.begin_interaction("Add gradient stop")?;
                    write_gradient(self, id, fills, index, g)?;
                    self.tool.gesture = Gesture::GradientHandle { id, fills, index, which: 3 + new_idx, start: ev.p(), moved: true };
                }
                Hit::FreeformAdd(u, v) => {
                    let new_idx = g.stops.len();
                    g.ensure_freeform_points();
                    g.points.push((u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)));
                    let pos01 = (new_idx as f32 / (new_idx as f32 + 1.0)).clamp(0.0, 1.0);
                    g.stops.push(ColorStop { position: pos01, color: g.sample(pos01) });
                    self.tool.gradient.selected_stop = new_idx;
                    self.begin_interaction("Add freeform gradient point")?;
                    write_gradient(self, id, fills, index, g)?;
                    self.tool.gesture = Gesture::GradientHandle { id, fills, index, which: 3 + new_idx, start: ev.p(), moved: true };
                }
            }
            self.tool.overlay.cursor = Cursor::Grabbing;
            return Ok(());
        }

        let (doc, page) = (self.doc()?.clone(), self.page()?);
        let hit = self.hit_pick(&doc, page, ev.p(), ev.tol() * 2.0, ev.cmd).filter(|i| doc.node(*i).is_some_and(|n| !n.is_page() && !n.locked));
        let sel = self.selection();
        let target = hit.or_else(|| {
            let [only] = sel.as_slice() else { return None };
            doc.node(*only).is_some_and(|n| !n.is_page() && !n.locked).then_some(*only)
        });
        let fills = self.tool.gradient.fills;
        // The Transparency tool counts its own handles, not the fills (counting fills made it add
        // a new handle on every mouse move when the layer had two or more fills).
        let index = if self.tool.tool == ToolId::Transparency {
            target.and_then(|id| doc.node(id)).map_or(0, |n| self.tool.gradient.paint_index.min(n.transparency.len().saturating_sub(1)))
        } else {
            target
                .and_then(|id| doc.node(id).and_then(|n| target_list(self, n, fills)))
                .map_or(0, |list| resolve_paint_index(&list, self.tool.gradient.paint_index))
        };
        self.tool.gesture = Gesture::GradientDraw { target, click_select: hit, start: ev.p(), started: false, fills, index };
        Ok(())
    }

    pub(super) fn gradient_move(&mut self, ev: &PointerEvent) -> Result<()> {
        match self.tool.gesture.clone() {
            Gesture::GradientHandle { id, fills, index, which, start, moved } => {
                if !moved && within_slop(ev, start) {
                    return Ok(());
                }
                if !moved {
                    self.tool.gesture = Gesture::GradientHandle { id, fills, index, which, start, moved: true };
                }
                let doc = self.doc()?.clone();
                let Some(n) = doc.node(id).cloned() else { return Ok(()) };
                let mut g = if self.tool.tool == ToolId::Transparency {
                    let Some(tg) = n.transparency.get(index).cloned() else { return Ok(()) };
                    tg
                } else {
                    let list = target_list(self, &n, fills).unwrap_or_default();
                    let Some(Paint { kind: PaintKind::Gradient(g), .. }) = list.get(index).cloned() else { return Ok(()) };
                    g
                };
                let mut p = ev.p();
                if ev.shift && which < 2 {
                    let other_u = if which == 0 { g.to } else { g.from };
                    if let Some(other) = unit_to_page(&doc, id, other_u) {
                        p = at_angle_step(other, p, GRADIENT_SNAP_STEP);
                    }
                } else if which < 3 {
                    p = snap_handle(self, id, p, ev);
                }
                match which {
                    0 => {
                        if let Some(u) = page_to_unit(&doc, id, p) {
                            g.from = u;
                        }
                    }
                    1 => {
                        if let Some(u) = page_to_unit(&doc, id, p) {
                            g.to = u;
                        }
                    }
                    2 => {
                        if self.tool.gradient.lock_aspect {
                            // Aspect locked: the side handle sizes the whole shape, so a circle stays a circle.
                            if let (Some(c), Some(a)) = (unit_to_page(&doc, id, g.from), unit_to_page(&doc, id, g.to)) {
                                let axis = a - c;
                                let scale = (p - c).hypot() / axis.hypot().max(1e-9);
                                if let Some(u) = page_to_unit(&doc, id, c + axis * scale) {
                                    g.to = u;
                                }
                            }
                        } else if let Some(u) = page_to_unit(&doc, id, p) {
                            g.width = u;
                        }
                    }
                    MOVE_ALL => {
                        if let (Some(a), Some(b)) = (page_to_unit(&doc, id, start), page_to_unit(&doc, id, p)) {
                            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                            g.from = (g.from.0 + dx, g.from.1 + dy);
                            g.to = (g.to.0 + dx, g.to.1 + dy);
                            g.width = (g.width.0 + dx, g.width.1 + dy);
                            for pt in &mut g.points {
                                *pt = (pt.0 + dx, pt.1 + dy);
                            }
                        }
                        self.tool.gesture = Gesture::GradientHandle { id, fills, index, which, start: ev.p(), moved: true };
                    }
                    stop => {
                        if g.kind == GradientKind::Freeform {
                            let idx = stop - 3;
                            g.ensure_freeform_points();
                            if let Some(u) = page_to_unit(&doc, id, p)
                                && let Some(pt) = g.points.get_mut(idx)
                            {
                                *pt = (u.0.clamp(0.0, 1.0), u.1.clamp(0.0, 1.0));
                            }
                        } else if let (Some(a), Some(b)) = (unit_to_page(&doc, id, g.from), unit_to_page(&doc, id, g.to)) {
                            // A colour point jumps to an object part only when that part lies on the line.
                            let near = snap_handle(self, id, p, ev);
                            if line_param(a, b, near).is_some_and(|(_, d)| d <= 6.0 / ev.zoom.max(1e-6)) {
                                p = near;
                            } else {
                                self.tool.overlay.guides.clear();
                            }
                            if let (Some((t, _)), Some(st)) = (line_param(a, b, p), g.stops.get_mut(stop - 3)) {
                                st.position = t as f32;
                            }
                        }
                    }
                }
                if (which < 2 && g.kind == GradientKind::Linear) || (which <= 2 && self.tool.gradient.lock_aspect) {
                    g.square_linear_width(n.width, n.height);
                }
                write_gradient(self, id, fills, index, g)?;
                self.tool.overlay.cursor = Cursor::Grabbing;
            }
            Gesture::GradientDraw { target, click_select, start, mut started, fills, index } => {
                let Some(id) = target else { return Ok(()) };
                let was_started = started;
                if !started {
                    if within_slop(ev, start) {
                        return Ok(());
                    }
                    started = true;
                    if self.selection() != [id] {
                        self.set_selection(vec![id]);
                    }
                    self.tool.gradient.paint_index = index;
                    self.begin_interaction("Draw gradient")?;
                    self.tool.gesture = Gesture::GradientDraw { target, click_select, start, started, fills, index };
                }
                let doc = self.doc()?.clone();
                let Some(n) = doc.node(id).cloned() else { return Ok(()) };
                let mut g = if self.tool.tool == ToolId::Transparency {
                    n.transparency.get(index).cloned().unwrap_or_else(|| {
                        let mut mask = Gradient::default_for(self.tool.gradient.kind, Color::WHITE);
                        mask.orient_plain_mask();
                        mask
                    })
                } else {
                    let list = target_list(self, &n, fills).unwrap_or_default();
                    match list.get(index).map(|p| &p.kind) {
                        Some(PaintKind::Gradient(existing)) => existing.clone(),
                        Some(PaintKind::Solid { color }) => new_colour_gradient(self.tool.gradient.kind, *color),
                        _ => new_colour_gradient(self.tool.gradient.kind, Color::BLACK),
                    }
                };
                // The first point is placed once, on the first move of the drag (snapped unless Ctrl is
                // held then) and then stays. It used to be snapped again on every move, so pressing or
                // releasing Ctrl or Shift made it jump between its snapped and its raw place.
                let first =
                    if was_started { Some(g.from) } else { page_to_unit(&doc, id, if ev.shift { start } else { snap_handle(self, id, start, ev) }) };
                let from_p = first.and_then(|u| unit_to_page(&doc, id, u)).unwrap_or(start);
                let end = if ev.shift { at_angle_step(from_p, ev.p(), GRADIENT_SNAP_STEP) } else { snap_handle(self, id, ev.p(), ev) };
                if let (Some(from_u), Some(to_u)) = (first, page_to_unit(&doc, id, end)) {
                    g.from = from_u;
                    g.to = to_u;
                    g.square_linear_width(n.width, n.height);
                }
                write_gradient(self, id, fills, index, g)?;
                self.tool.overlay.cursor = Cursor::Crosshair;
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn gradient_up(&mut self, _ev: &PointerEvent) -> Result<()> {
        self.tool.overlay.guides.clear();
        match std::mem::take(&mut self.tool.gesture) {
            Gesture::GradientHandle { id, fills, index, which, moved, .. } => {
                self.commit_interaction()?;
                if !moved && self.tool.tool == ToolId::Gradient {
                    let stop = match which {
                        0 | 1 => self.active_gradient().and_then(|(_, _, _, g)| g.end_stop_index(which == 1)),
                        w if w >= 3 => Some(w - 3),
                        _ => None,
                    };
                    if let Some(stop) = stop {
                        self.tool.gradient.selected_stop = stop;
                        self.request_ui("gradient.editStop", json!({"id": id, "fills": fills, "index": index, "stop": stop}));
                    }
                }
            }
            Gesture::GradientDraw { click_select, started, .. } => {
                if started {
                    self.commit_interaction()?;
                } else if let Some(id) = click_select {
                    self.set_selection(vec![id]);
                } else {
                    self.set_selection(vec![]);
                }
            }
            _ => {}
        }
        self.tool.overlay.cursor = Cursor::Crosshair;
        Ok(())
    }

    pub(super) fn gradient_double_click(&mut self, ev: &PointerEvent) -> Result<()> {
        let Some((id, fills, index, mut g)) = self.active_gradient() else { return Ok(()) };
        let Some(hit) = hit_active(self.doc()?, id, &g, ev.p(), ev.zoom) else { return Ok(()) };
        if let Hit::Line(t) = hit
            && self.tool.tool == ToolId::Transparency
        {
            let pos01 = t as f32;
            g.stops.push(ColorStop { position: pos01, color: g.sample(pos01) });
            self.tool.gradient.selected_stop = g.stops.len() - 1;
            self.begin_interaction("Add transparency point")?;
            write_gradient(self, id, fills, index, g)?;
            self.commit_interaction()?;
            return Ok(());
        }
        if let Hit::Stop(i) = hit
            && g.stops.len() > 2
        {
            g.stops.remove(i);
            if i < g.points.len() {
                g.points.remove(i);
            }
            self.tool.gradient.selected_stop = i.saturating_sub(1);
            self.begin_interaction("Remove gradient stop")?;
            write_gradient(self, id, fills, index, g)?;
            self.commit_interaction()?;
        }
        Ok(())
    }

    /// Delete/Backspace while `ToolId::Gradient` or `ToolId::Transparency` is active: remove the
    /// selected stop (minimum 2).
    pub(super) fn gradient_key(&mut self, name: &str) -> Result<bool> {
        if !matches!(self.tool.tool, ToolId::Gradient | ToolId::Transparency) {
            return Ok(false);
        }
        let norm = crate::keymap::normalize(name).map_or(name, |(k, _)| k);
        if norm != "Delete" {
            return Ok(false);
        }
        let Some((id, fills, index, mut g)) = self.active_gradient() else { return Ok(false) };
        if g.stops.len() <= 2 {
            return Ok(true);
        }
        let sel = self.tool.gradient.selected_stop.min(g.stops.len() - 1);
        g.stops.remove(sel);
        if sel < g.points.len() {
            g.points.remove(sel);
        }
        self.tool.gradient.selected_stop = sel.saturating_sub(1);
        self.begin_interaction("Remove gradient stop")?;
        write_gradient(self, id, fills, index, g)?;
        self.commit_interaction()?;
        Ok(true)
    }
}
