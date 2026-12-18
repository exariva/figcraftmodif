//! The Curvature tool (Shift+`): one modeless tool that draws and edits a curve through points,
//! after the Super Curvature Editor reference and the guide's section 3.
//!
//! * Click on empty canvas adds a smooth point (drag while pressed to place it). Alt, or X before
//!   the click, makes it a corner.
//! * Drag a point to move it, the curve recomputes live. Double-click a point (or press C) makes it
//!   a corner, and again a smooth point; Alt-click does too. Delete or Backspace removes the selected point.
//! * Click on the curve adds a point there; drag the curve moves the whole shape.
//! * Click the first point (three or more points) to close: the points stay shown and editable.
//!   Enter, Escape, or a press on empty canvas ends the editing.
//! * Any vector can be edited: click its line with this tool and its points appear (a vector made by
//!   another tool is read back from its vertices and handles and keeps its shape until the first change).
//! * A finished curve can be edited again: click it with this tool (or change the curve with
//!   the shape selected). The points, corners and curve are remembered for the session.
//! * Keys 1 to 5 pick the curve: Hybrid, S9, Cubic G2, Yuksel Hybrid, Hobby (the bar above the
//!   toolbar does too). Changing it never moves a point or loses a corner.
//!
//! The curve comes from `figcraft_curvature::solve` (the solvers live in their own crate); the tool wraps it in the document's normal vector node so
//! undo, save and export work as for the Pen. Everything is one undo step per drawing or editing
//! session.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use figcraft_geom::{Affine, Point, Shape, Vec2};

use super::{Cursor, Gesture, Node, NodeId, NodeKind, PenCursor, PointerEvent, Result, Session, StrokeAlign, VectorNetwork, frame_at};

use figcraft_curvature::{CurveParams, CurvePoint, HybridParams, Kind, Span, nearest_on_curve, solve_with, spans_path};

/// The curve the tool draws with (a `Kind` index), kept between drawings so it can be chosen
/// before the first click. Hybrid is the default.
static KIND: AtomicU8 = AtomicU8::new(0);
/// X: the next point placed is a corner.
static NEXT_CORNER: AtomicBool = AtomicBool::new(false);
/// The Hybrid controls (sharpness, circle snap, inflection ease) as f64 bits. All 0 is the smoothest curve.
static HYBRID: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

fn hybrid_params() -> HybridParams {
    let get = |i: usize| f64::from_bits(HYBRID[i].load(Ordering::Relaxed));
    HybridParams { sharpness: get(0), snap_radius: get(1), ease: get(2) }
}

fn set_hybrid_params(p: HybridParams) {
    HYBRID[0].store(p.sharpness.to_bits(), Ordering::Relaxed);
    HYBRID[1].store(p.snap_radius.to_bits(), Ordering::Relaxed);
    HYBRID[2].store(p.ease.to_bits(), Ordering::Relaxed);
}

fn curve_params() -> CurveParams {
    CurveParams { hybrid: hybrid_params() }
}

fn curve_kind() -> Kind {
    Kind::from_index(KIND.load(Ordering::Relaxed))
}

fn curve_points(points: &[(Point, bool)]) -> Vec<CurvePoint> {
    points.iter().map(|(p, corner)| CurvePoint { p: *p, corner: *corner }).collect()
}

/// What a finished curve remembers so it can be edited again: its points, corners and curve, and
/// the node's size and place when it was written (a node that was resized or turned since is not
/// the curve any more; one that was only moved is found where it is now).
#[derive(Clone)]
struct Recipe {
    doc: u64,
    id: NodeId,
    parent: NodeId,
    points: Vec<(Point, bool)>,
    closed: bool,
    kind: u8,
    size: (f64, f64),
    origin: (f64, f64),
    /// The Hybrid controls the curve was drawn with.
    hybrid: HybridParams,
    /// The parent's world transform (the node's own parent is not looked up again).
    parent_world: Affine,
}

static RECIPES: Mutex<Vec<Recipe>> = Mutex::new(Vec::new());

fn record(r: Recipe) {
    if let Ok(mut all) = RECIPES.lock() {
        all.retain(|x| !(x.doc == r.doc && x.id == r.id));
        all.push(r);
        if all.len() > 400 {
            all.remove(0);
        }
    }
}

fn recipe_for(doc: u64, id: NodeId) -> Option<Recipe> {
    RECIPES.lock().ok()?.iter().find(|r| r.doc == doc && r.id == id).cloned()
}

/// A press or hover over the curve in progress.
enum Pick {
    Point(usize),
    /// On the curve between point `.0` and the next; `.1` is the nearest point on it.
    Curve(usize, Point),
    Empty,
}

fn pick(c: &CurvatureDraft, p: Point, near: f64) -> Pick {
    if let Some(i) = c.points.iter().position(|(q, _)| (*q - p).hypot() < near) {
        return Pick::Point(i);
    }
    if c.points.len() >= 2
        && let Some((from, d, q)) = nearest_on_curve(&c.spans, p)
        && d < near
    {
        return Pick::Curve(from, q);
    }
    Pick::Empty
}

/// A press that may still become a drag.
#[derive(Clone, Debug)]
enum Drag {
    /// On a point: it moves with the pointer once the pointer has gone a few pixels. `placed`: the
    /// press made the point, so releasing it never closes the curve.
    Point { index: usize, press: Point, orig: Point, placed: bool, moved: bool },
    /// On the curve: a drag moves every point, a plain click adds one at `q` after point `at`.
    Body { press: Point, orig: Vec<(Point, bool)>, at: usize, q: Point, moved: bool },
}

/// The curve in progress: the points placed (with whether each is a corner), whether it closes,
/// where it lives, and the vector made for it.
#[derive(Clone, Debug, Default)]
pub(crate) struct CurvatureDraft {
    pub points: Vec<(Point, bool)>,
    pub closed: bool,
    pub parent: Option<NodeId>,
    pub id: Option<NodeId>,
    /// The interaction that rewrites the node is open (something was drawn or changed).
    began: bool,
    /// A finished curve opened again.
    reopened: bool,
    /// The point last pressed or placed: C and Delete act on it.
    sel: Option<usize>,
    drag: Option<Drag>,
    /// The spans of the curve as last solved (for hits and the preview).
    spans: Vec<Span>,
    /// The parent's world transform, when it is known from the node and not from a parent id (a vector
    /// this tool did not make).
    parent_world: Option<Affine>,
}

impl Session {
    // ---- pointer ---------------------------------------------------------------------------

    pub(super) fn curvature_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let p = ev.p();
        let near = 8.0 / ev.zoom.max(1e-6);
        if self.tool.curvature.is_none()
            && let Some(d) = self.curvature_reopen_at(p, near)?
        {
            self.tool.curvature = Some(d);
        }
        let picked = self.tool.curvature.as_ref().map_or(Pick::Empty, |c| pick(c, p, near));
        // A closed shape is done: a press anywhere else starts a new path.
        if matches!(picked, Pick::Empty) && self.tool.curvature.as_ref().is_some_and(|c| c.closed) {
            self.curvature_finish()?;
        }
        self.tool.gesture = Gesture::None;
        match picked {
            Pick::Point(i) => {
                let alt = ev.alt;
                if let Some(c) = self.tool.curvature.as_mut() {
                    c.sel = Some(i);
                    if alt {
                        if let Some(pt) = c.points.get_mut(i) {
                            pt.1 = !pt.1;
                        }
                    } else if let Some(orig) = c.points.get(i).map(|q| q.0) {
                        c.drag = Some(Drag::Point { index: i, press: p, orig, placed: false, moved: false });
                    }
                }
                if alt { self.curvature_update() } else { Ok(()) }
            }
            Pick::Curve(at, q) => {
                if let Some(c) = self.tool.curvature.as_mut() {
                    c.drag = Some(Drag::Body { press: p, orig: c.points.clone(), at, q, moved: false });
                }
                Ok(())
            }
            Pick::Empty => {
                if self.tool.curvature.is_none() {
                    let page = self.page()?;
                    let parent = frame_at(self.doc()?, page, p, &[]).unwrap_or(page);
                    self.tool.curvature = Some(CurvatureDraft { parent: Some(parent), ..CurvatureDraft::default() });
                }
                let corner = ev.alt || NEXT_CORNER.swap(false, Ordering::Relaxed);
                if let Some(c) = self.tool.curvature.as_mut() {
                    c.points.push((p, corner));
                    let index = c.points.len() - 1;
                    c.sel = Some(index);
                    c.drag = Some(Drag::Point { index, press: p, orig: p, placed: true, moved: false });
                }
                self.curvature_update()
            }
        }
    }

    /// Whether a press on a point or the curve is still held (moves go to the drag).
    pub(super) fn curvature_dragging(&self) -> bool {
        self.tool.curvature.as_ref().is_some_and(|c| c.drag.is_some())
    }

    pub(super) fn curvature_move(&mut self, ev: &PointerEvent) -> Result<()> {
        let p = ev.p();
        let slop = 3.0 / ev.zoom.max(1e-6);
        let Some(c) = self.tool.curvature.as_mut() else { return Ok(()) };
        match c.drag.as_mut() {
            Some(Drag::Point { index, press, orig, moved, .. }) => {
                if !*moved && (p - *press).hypot() <= slop {
                    return Ok(());
                }
                *moved = true;
                let (i, to) = (*index, *orig + (p - *press));
                // Never drop a point onto another: two points on one spot break every solver and make
                // the curve jump. The point stays where it last was until the pointer moves clear.
                if c.points.iter().enumerate().any(|(k, (q, _))| k != i && (*q - to).hypot() < slop) {
                    return Ok(());
                }
                if let Some(pt) = c.points.get_mut(i) {
                    pt.0 = to;
                }
            }
            Some(Drag::Body { press, orig, moved, .. }) => {
                if !*moved && (p - *press).hypot() <= slop {
                    return Ok(());
                }
                *moved = true;
                let d = p - *press;
                let moved_points: Vec<(Point, bool)> = orig.iter().map(|(q, corner)| (*q + d, *corner)).collect();
                c.points = moved_points;
            }
            None => return Ok(()),
        }
        self.curvature_update()
    }

    pub(super) fn curvature_up(&mut self, _ev: &PointerEvent) -> Result<()> {
        let Some(c) = self.tool.curvature.as_mut() else { return Ok(()) };
        let Some(drag) = c.drag.take() else { return Ok(()) };
        match drag {
            // The first point, pressed and released in place with three or more placed, closes.
            Drag::Point { index, placed, moved, .. } => {
                if !moved && !placed && index == 0 && c.points.len() >= 3 && !c.closed {
                    c.closed = true;
                    return self.curvature_update();
                }
            }
            // The curve, pressed and released in place, gets a point there.
            Drag::Body { moved, at, q, .. } => {
                if !moved {
                    let i = (at + 1).min(c.points.len());
                    c.points.insert(i, (q, false));
                    c.sel = Some(i);
                    return self.curvature_update();
                }
            }
        }
        Ok(())
    }

    /// Double-click: the point under the pointer becomes a corner, and a corner a smooth point.
    pub(super) fn curvature_double_click(&mut self, ev: &PointerEvent) -> Result<()> {
        let (p, near) = (ev.p(), 8.0 / ev.zoom.max(1e-6));
        let Some(c) = self.tool.curvature.as_mut() else { return Ok(()) };
        let Some(i) = c.points.iter().position(|(q, _)| (*q - p).hypot() < near) else { return Ok(()) };
        if let Some(pt) = c.points.get_mut(i) {
            pt.1 = !pt.1;
        }
        c.sel = Some(i);
        self.curvature_update()
    }

    /// The pointer moved with no press: the ghost curve from the last point to it.
    pub(super) fn curvature_hover(&mut self, ev: &PointerEvent) {
        let (p, near) = (ev.p(), 8.0 / ev.zoom.max(1e-6));
        self.tool.overlay.ghost.clear();
        let Some(c) = self.tool.curvature.as_ref() else {
            // No curve is being edited: show the points of the vector under the pointer, so it can be
            // seen that it is editable.
            self.tool.overlay.pen = self.curvature_preview_points(p, near);
            return;
        };
        self.tool.overlay.pen = c.points.iter().map(|(q, _)| [q.x, q.y]).collect();
        self.tool.overlay.cursor = Cursor::Pen(PenCursor::New);
        if c.closed || c.points.is_empty() || !matches!(pick(c, p, near), Pick::Empty) {
            return;
        }
        // Only the last few points matter for the last segment: keep the preview quick.
        let from = c.points.len().saturating_sub(5);
        let mut pts = curve_points(&c.points[from..]);
        let last = pts.len() - 1;
        pts.push(CurvePoint { p, corner: ev.alt || NEXT_CORNER.load(Ordering::Relaxed) });
        let mut line: Vec<[f64; 2]> = Vec::new();
        for s in solve_with(&pts, false, curve_kind(), &curve_params()).iter().filter(|s| s.from == last) {
            for k in 0..=20 {
                let q = sample(&s.c, k as f64 / 20.0);
                line.push([q.x, q.y]);
            }
        }
        self.tool.overlay.ghost = line;
    }

    // ---- the curve and its node --------------------------------------------------------------

    /// Rebuild the curve's vector node from the points as they are now.
    pub(super) fn curvature_update(&mut self) -> Result<()> {
        let Some(draft) = self.tool.curvature.clone() else { return Ok(()) };
        self.tool.overlay.pen = draft.points.iter().map(|(p, _)| [p.x, p.y]).collect();
        if draft.points.len() < 2 {
            if let Ok(ds) = self.ds_mut() {
                ds.revision += 1;
            }
            return Ok(());
        }
        let kind = curve_kind();
        let spans = solve_with(&curve_points(&draft.points), draft.closed, kind, &curve_params());
        let closed = draft.closed && draft.points.len() >= 3;
        let mut path = spans_path(&spans, closed);
        if path.elements().is_empty() {
            return Ok(());
        }
        let page = self.page()?;
        let parent = draft.parent.unwrap_or(page);
        if !draft.began {
            self.begin_interaction("Curvature")?;
        }
        let ds = self.ds_mut()?;
        let uid = ds.uid;
        let doc = ds.doc_mut();
        // Into the parent's space, then to the path's own corner.
        let pw = draft.parent_world.unwrap_or_else(|| doc.world_transform(parent));
        path.apply_affine(pw.inverse());
        let bb = path.bounding_box();
        path.apply_affine(Affine::translate((-bb.x0, -bb.y0)));
        let mut net = VectorNetwork::from_path(&path);
        if !closed {
            net.regions.clear();
        }
        let id = match draft.id {
            Some(id) if doc.contains(id) => id,
            _ => {
                let id = doc.alloc_id();
                let mut n = Node::new(id, NodeKind::Vector { network: VectorNetwork::default().into() }, "Vector", 0.0, 0.0);
                n.fills.clear();
                n.strokes = vec![figcraft_color::Paint::solid(figcraft_color::Color::BLACK)];
                n.stroke.align = StrokeAlign::Center;
                doc.insert(n, parent, None)?;
                id
            }
        };
        let n = doc.get_mut(id)?;
        n.kind = NodeKind::Vector { network: net.into() };
        n.width = bb.width();
        n.height = bb.height();
        n.transform = Affine::translate((bb.x0, bb.y0));
        if closed && n.fills.is_empty() && !draft.reopened {
            n.fills = vec![figcraft_color::Paint::solid(figcraft_color::Color::DEFAULT_SHAPE)];
        }
        ds.selection = vec![id];
        ds.revision += 1;
        record(Recipe {
            doc: uid,
            id,
            parent,
            points: draft.points.clone(),
            closed: draft.closed,
            kind: kind.index(),
            size: (bb.width(), bb.height()),
            origin: (bb.x0, bb.y0),
            hybrid: hybrid_params(),
            parent_world: pw,
        });
        if let Some(c) = self.tool.curvature.as_mut() {
            c.id = Some(id);
            c.began = true;
            c.spans = spans;
        }
        Ok(())
    }

    /// End the curve (keeping what was drawn): a double-click on the last point, Enter, Escape, a
    /// tool switch, closing.
    pub(crate) fn curvature_finish(&mut self) -> Result<()> {
        let draft = self.tool.curvature.take();
        if let Some(c) = &draft {
            dump(&c.points, c.closed, curve_kind(), &c.spans);
        }
        let made = draft.is_some_and(|c| c.began);
        self.tool.overlay.pen.clear();
        self.tool.overlay.ghost.clear();
        self.tool.gesture = Gesture::None;
        if made {
            self.commit_interaction()?;
        }
        Ok(())
    }

    // ---- editing again -----------------------------------------------------------------------

    /// The draft of the finished curve `id`, from what it remembered, if it is still that curve:
    /// the same size and not turned. It may have been moved: the points go with it.
    fn draft_from_recipe(&self, id: NodeId) -> Result<Option<(CurvatureDraft, u8)>> {
        let uid = self.ds()?.uid;
        let Some(r) = recipe_for(uid, id) else { return Ok(None) };
        let doc = self.doc()?;
        let Some(n) = doc.node(id) else { return Ok(None) };
        if !matches!(n.kind, NodeKind::Vector { .. }) {
            return Ok(None);
        }
        let co = n.transform.as_coeffs();
        let upright = (co[0] - 1.0).abs() < 1e-9 && co[1].abs() < 1e-9 && co[2].abs() < 1e-9 && (co[3] - 1.0).abs() < 1e-9;
        if !upright || (n.width - r.size.0).abs() > 1e-6 || (n.height - r.size.1).abs() > 1e-6 {
            return Ok(None);
        }
        // The move since it was written, in the parent's space, as a vector in the page's.
        let w = r.parent_world;
        let zero = Point::new(0.0, 0.0);
        let shift: Vec2 = w * Point::new(co[4] - r.origin.0, co[5] - r.origin.1) - w * zero;
        let points = r.points.iter().map(|(q, corner)| (*q + shift, *corner)).collect();
        let draft = CurvatureDraft {
            points,
            closed: r.closed,
            parent: Some(r.parent),
            id: Some(id),
            reopened: true,
            parent_world: Some(r.parent_world),
            ..CurvatureDraft::default()
        };
        Ok(Some((draft, r.kind)))
    }

    /// A vector this tool did not make, as an editable curve. Its vertices become the points (on the
    /// page); a point is a corner where its two handles do not line up or one is missing. The curve
    /// keeps its own shape until the first change; then the chosen curve is solved through the points.
    /// Only one chain (open or closed) can be read this way: a vertex with three or more segments, or a
    /// second separate chain, is not a curve this tool can edit.
    fn draft_from_network(&self, id: NodeId) -> Result<Option<CurvatureDraft>> {
        let doc = self.doc()?;
        let Some(n) = doc.node(id) else { return Ok(None) };
        let NodeKind::Vector { network } = &n.kind else { return Ok(None) };
        let (vs, ss) = (&network.vertices, &network.segments);
        if vs.len() < 2 || ss.is_empty() {
            return Ok(None);
        }
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); vs.len()];
        for (k, s) in ss.iter().enumerate() {
            if s.a >= vs.len() || s.b >= vs.len() || s.a == s.b {
                return Ok(None);
            }
            adj[s.a].push(k);
            adj[s.b].push(k);
        }
        if adj.iter().any(|l| l.len() > 2) {
            return Ok(None);
        }
        let Some(start) = (0..vs.len()).find(|&v| adj[v].len() == 1).or_else(|| (0..vs.len()).find(|&v| !adj[v].is_empty())) else {
            return Ok(None);
        };
        let (mut chain_vs, mut chain_segs) = (vec![start], Vec::<usize>::new());
        let (mut prev, mut v, mut closed) = (None::<usize>, start, false);
        for _ in 0..=vs.len() {
            let Some(&k) = adj[v].iter().find(|&&k| Some(k) != prev) else { break };
            let s = &ss[k];
            let nv = if s.a == v { s.b } else { s.a };
            chain_segs.push(k);
            prev = Some(k);
            if nv == start {
                closed = true;
                break;
            }
            if chain_vs.contains(&nv) {
                return Ok(None);
            }
            chain_vs.push(nv);
            v = nv;
        }
        let (m, ns) = (chain_vs.len(), chain_segs.len());
        if ns != ss.len() || ns != if closed { m } else { m - 1 } || (closed && m < 3) {
            return Ok(None);
        }
        let w = doc.world_transform(id);
        let pw = w * n.transform.inverse();
        let pos = |v: usize| w * Point::new(vs[v].x, vs[v].y);
        // The handle of segment `k` leaving vertex `u`, and the one arriving at vertex `x`.
        let out_h = |k: usize, u: usize| if ss[k].a == u { ss[k].ta } else { ss[k].tb };
        let in_h = |k: usize, x: usize| if ss[k].b == x { ss[k].tb } else { ss[k].ta };
        let mut points: Vec<(Point, bool)> = Vec::with_capacity(m);
        let mut spans: Vec<Span> = Vec::with_capacity(ns);
        for i in 0..m {
            let u = chain_vs[i];
            let outgoing = (i < ns).then(|| out_h(chain_segs[i], u));
            let incoming = if i > 0 {
                Some(in_h(chain_segs[i - 1], u))
            } else if closed {
                Some(in_h(chain_segs[ns - 1], u))
            } else {
                None
            };
            let corner = match (incoming, outgoing) {
                (Some(a), Some(b)) => {
                    let (la, lb) = (a.0.hypot(a.1), b.0.hypot(b.1));
                    la < 1e-9 || lb < 1e-9 || -(a.0 * b.0 + a.1 * b.1) / (la * lb) < 0.9994
                }
                _ => false,
            };
            points.push((pos(u), corner));
        }
        for i in 0..ns {
            let (k, u) = (chain_segs[i], chain_vs[i]);
            let x = if i + 1 < m { chain_vs[i + 1] } else { chain_vs[0] };
            let (o, a) = (out_h(k, u), in_h(k, x));
            let c1 = w * (Point::new(vs[u].x, vs[u].y) + Vec2::new(o.0, o.1));
            let c2 = w * (Point::new(vs[x].x, vs[x].y) + Vec2::new(a.0, a.1));
            spans.push(Span { from: i, c: [pos(u), c1, c2, pos(x)] });
        }
        Ok(Some(CurvatureDraft { points, closed, id: Some(id), reopened: true, parent_world: Some(pw), spans, ..CurvatureDraft::default() }))
    }

    /// The points of the vector under the pointer, to show that it can be edited (empty if none).
    fn curvature_preview_points(&self, p: Point, near: f64) -> Vec<[f64; 2]> {
        let (Ok(doc), Ok(page)) = (self.doc(), self.page()) else { return Vec::new() };
        let Some(id) = self.hit(doc, page, p, near) else { return Vec::new() };
        let draft = match self.draft_from_recipe(id) {
            Ok(Some((d, _))) => d,
            _ => match self.draft_from_network(id) {
                Ok(Some(d)) => d,
                _ => return Vec::new(),
            },
        };
        draft.points.iter().map(|(q, _)| [q.x, q.y]).collect()
    }

    /// The curve under `p`, if this tool made it and `p` is on it: opened for editing.
    fn curvature_reopen_at(&mut self, p: Point, near: f64) -> Result<Option<CurvatureDraft>> {
        let (doc, page) = (self.doc()?, self.page()?);
        // The selected vectors first (their points are on show), then whatever is under the pointer.
        let mut ids = self.selection();
        if let Some(under) = self.hit(doc, page, p, near)
            && !ids.contains(&under)
        {
            ids.push(under);
        }
        for id in ids {
            let (mut d, kind) = match self.draft_from_recipe(id)? {
                Some((mut d, kind)) => {
                    d.spans = solve_with(&curve_points(&d.points), d.closed, Kind::from_index(kind), &curve_params());
                    (d, Some(kind))
                }
                // Any other vector: its own points and handles, drawn as they are until a change.
                None => match self.draft_from_network(id)? {
                    Some(d) => (d, None),
                    None => continue,
                },
            };
            if matches!(pick(&d, p, near * 1.5), Pick::Empty) {
                continue;
            }
            if let Some(kind) = kind {
                KIND.store(kind, Ordering::Relaxed);
                // Edited with the Hybrid controls the curve was drawn with.
                if let Some(r) = recipe_for(self.ds()?.uid, id) {
                    set_hybrid_params(r.hybrid);
                }
            }
            d.sel = None;
            return Ok(Some(d));
        }
        Ok(None)
    }

    // ---- keys and the mode bar ---------------------------------------------------------------

    /// Pick the curve (0 Hybrid, 1 S9, 2 Cubic G2, 3 Yuksel Hybrid, 4 Hobby). The points and corners
    /// stay; a curve being drawn, or a finished one of this tool that is selected, is redrawn in place.
    pub(crate) fn curvature_set_kind(&mut self, index: u8) -> Result<()> {
        KIND.store(index.min(Kind::COUNT - 1), Ordering::Relaxed);
        if self.tool.curvature.is_none() {
            let sel = self.selection();
            if let [id] = sel.as_slice()
                && let Some((d, _)) = self.draft_from_recipe(*id)?
            {
                self.tool.curvature = Some(d);
            }
        }
        self.curvature_update()
    }

    /// The bar's choice of curve; errors are logged.
    pub fn curvature_pick_kind(&mut self, index: u8) {
        if let Err(e) = self.curvature_set_kind(index) {
            log::warn!("changing the Curvature curve: {e}");
        }
    }

    /// The curve in use (index into the five).
    pub fn curvature_kind(&self) -> u8 {
        KIND.load(Ordering::Relaxed)
    }

    /// The name of curve `index`.
    pub fn curvature_kind_label(&self, index: u8) -> &'static str {
        Kind::from_index(index).label()
    }

    /// S9 could not draw the last path and Hybrid was drawn instead.
    pub fn curvature_fell_back(&self) -> bool {
        figcraft_curvature::fell_back()
    }

    /// The Hybrid controls: sharpness, circle snap and inflection ease (all 0 is the smoothest curve).
    pub fn curvature_hybrid(&self) -> [f64; 3] {
        let p = hybrid_params();
        [p.sharpness, p.snap_radius, p.ease]
    }

    /// Set the Hybrid controls (each 0 to 1). A curve being edited, or a selected one this tool made, is
    /// drawn again with them.
    pub fn curvature_set_hybrid(&mut self, sharpness: f64, snap_radius: f64, ease: f64) {
        set_hybrid_params(HybridParams {
            sharpness: sharpness.clamp(0.0, 1.0),
            snap_radius: snap_radius.clamp(0.0, 1.0),
            ease: ease.clamp(0.0, 1.0),
        });
        let kind = self.curvature_kind();
        if let Err(e) = self.curvature_set_kind(kind) {
            log::warn!("changing the Hybrid controls: {e}");
        }
    }

    /// The points of the selected vectors (with whether each is a corner), for the canvas to show while this
    /// tool is active and no curve is being edited (a curve being edited shows its own). Empty for any other tool.
    pub fn curvature_selected_points(&self) -> Vec<([f64; 2], bool)> {
        if self.tool.tool != super::ToolId::Curvature || self.tool.curvature.is_some() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for id in self.selection() {
            let draft = match self.draft_from_recipe(id) {
                Ok(Some((d, _))) => d,
                _ => match self.draft_from_network(id) {
                    Ok(Some(d)) => d,
                    _ => continue,
                },
            };
            out.extend(draft.points.iter().map(|(q, corner)| ([q.x, q.y], *corner)));
            if out.len() > 2000 {
                break;
            }
        }
        out
    }

    /// X: the next point placed is a corner (X again takes it back).
    pub(crate) fn curvature_toggle_next_corner(&mut self) {
        NEXT_CORNER.fetch_xor(true, Ordering::Relaxed);
    }

    /// Whether the next point will be a corner.
    pub fn curvature_next_corner(&self) -> bool {
        NEXT_CORNER.load(Ordering::Relaxed)
    }

    /// C: flip the selected point between smooth and corner. False when there is none.
    pub(crate) fn curvature_toggle_selected(&mut self) -> Result<bool> {
        let Some(c) = self.tool.curvature.as_mut() else { return Ok(false) };
        let Some(i) = c.sel.filter(|&i| i < c.points.len()) else { return Ok(false) };
        if let Some(pt) = c.points.get_mut(i) {
            pt.1 = !pt.1;
        }
        self.curvature_update()?;
        Ok(true)
    }

    /// Delete or Backspace: remove the selected point (the last one if none). Returns whether a
    /// curve was being drawn or edited, so the key was used.
    pub(crate) fn curvature_delete_selected(&mut self) -> Result<bool> {
        let Some(c) = self.tool.curvature.as_mut() else { return Ok(false) };
        if c.points.is_empty() {
            return Ok(false);
        }
        // A finished curve keeps at least its two points.
        if c.reopened && c.points.len() <= 2 {
            return Ok(true);
        }
        let i = c.sel.filter(|&i| i < c.points.len()).unwrap_or(c.points.len() - 1);
        c.points.remove(i);
        c.sel = if c.points.is_empty() { None } else { Some(i.saturating_sub(1).min(c.points.len() - 1)) };
        if c.points.len() < 3 {
            c.closed = false;
        }
        // With fewer than two points left there is no curve: the layer the interaction made goes.
        let drop_node = c.points.len() < 2 && c.began;
        let empty = c.points.is_empty();
        if drop_node {
            c.began = false;
            c.id = None;
            self.cancel_interaction()?;
        }
        if empty {
            self.curvature_finish()?;
            return Ok(true);
        }
        self.curvature_update()?;
        Ok(true)
    }

    /// Escape with the Curvature tool: the curve drawn so far is kept and ended.
    #[allow(dead_code)]
    pub(crate) fn curvature_escape(&mut self) -> Result<()> {
        self.curvature_finish()
    }

    /// Enter with the Curvature tool: the curve is ended.
    #[allow(dead_code)]
    pub(crate) fn curvature_enter(&mut self) -> Result<()> {
        self.curvature_finish()
    }
}

/// Debug aid: with the environment variable `FIGCRAFT_CURVATURE_DUMP` set, every finished curve is
/// appended as one line of JSON to `curvature-dump.jsonl` in the working directory: its points
/// (x, y, corner), whether it is closed, the curve, and the cubics the solver made. A curve that
/// looks wrong can then be replayed through the simulator's own code and compared.
fn dump(points: &[(Point, bool)], closed: bool, kind: Kind, spans: &[Span]) {
    use std::fmt::Write as _;
    use std::io::Write as _;
    if std::env::var_os("FIGCRAFT_CURVATURE_DUMP").is_none() || points.is_empty() {
        return;
    }
    let mut s = String::new();
    let _ = write!(s, "{{\"kind\":\"{}\",\"closed\":{},\"points\":[", kind.label(), closed);
    for (i, (p, corner)) in points.iter().enumerate() {
        let _ = write!(s, "{}[{},{},{}]", if i > 0 { "," } else { "" }, p.x, p.y, u8::from(*corner));
    }
    s.push_str("],\"spans\":[");
    for (i, sp) in spans.iter().enumerate() {
        let c = &sp.c;
        let _ =
            write!(s, "{}[{},{},{},{},{},{},{},{}]", if i > 0 { "," } else { "" }, c[0].x, c[0].y, c[1].x, c[1].y, c[2].x, c[2].y, c[3].x, c[3].y);
    }
    s.push_str("]}\n");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("curvature-dump.jsonl") {
        let _ = f.write_all(s.as_bytes());
    }
}

fn sample(c: &[Point; 4], t: f64) -> Point {
    let u = 1.0 - t;
    let (a, b, d, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point::new(a * c[0].x + b * c[1].x + d * c[2].x + e * c[3].x, a * c[0].y + b * c[1].y + d * c[2].y + e * c[3].y)
}
