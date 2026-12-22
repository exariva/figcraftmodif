//! The Smear and Smudge tools. Select a vector layer (or several) and drag over its outline: the nib, a
//! circle under the pointer, pushes the outline it passes over. Smear pushes it along the pointer's
//! move, most at the nib's centre. Smudge carries it along with the nib and draws the outline out into a
//! tongue. A shape that is not yet a vector (a rectangle, ellipse, polygon, star, line or boolean group)
//! is flattened first, as Flatten does. The whole drag is one undo step.
//!
//! The geometry is `figcraft_geom::brush`; the tools' behaviour is ported from TraceDraw's `brushes.rs`
//! (tracedraw/tracedraw, MIT OR Apache-2.0).

use figcraft_geom::rough_brush::RoughEdge;
use figcraft_geom::{Affine, BezPath, Point, Shape as _};
use serde_json::json;

use super::{NodeId, NodeKind, PointerEvent, Result, Session, ToolId, VectorNetwork};

/// The nib's radius in screen pixels until a setting changes it, so it feels the same at every zoom.
pub(crate) const NIB_RADIUS_PX: f64 = 28.0;
/// The smallest and the largest nib radius the setting takes (screen pixels).
const NIB_RADIUS_RANGE: (f64, f64) = (2.0, 300.0);
/// The weakest and the strongest push the setting takes (a share of the full effect).
const STRENGTH_RANGE: (f64, f64) = (0.05, 1.0);
/// The smallest and the largest bump the Roughen brush takes (page units).
const AMOUNT_RANGE: (f64, f64) = (0.5, 50.0);
/// The closest and the farthest apart the Roughen brush's pushed points may be (page units).
const SPACING_RANGE: (f64, f64) = (1.0, 100.0);

/// What the brush tools are set to (`tool.brush`): the nib's radius in screen pixels, and how much of the
/// move it carries along (Smear: the share of the pointer's move the outline takes; Smudge: its pressure;
/// Twirl, Attract / Repel and Smooth: how strong each step is). Roughen also has the bump height (`amount`)
/// and the distance between bumps (`spacing`), in page units, and the `edge` it makes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BrushSettings {
    pub size: f64,
    pub strength: f64,
    pub amount: f64,
    pub spacing: f64,
    pub edge: RoughEdge,
}

impl Default for BrushSettings {
    fn default() -> Self {
        Self { size: NIB_RADIUS_PX, strength: 1.0, amount: 4.0, spacing: 5.0, edge: RoughEdge::Jagged }
    }
}

/// How closely Smooth keeps to the outline it smooths, in screen pixels.
const SMOOTH_TOLERANCE_PX: f64 = 0.5;
/// How far Twirl turns the outline, and how much of the full dose Attract and Repel give, for a move of
/// one nib's width at full strength.
const TURN_PER_NIB: f64 = 2.0;

impl super::ToolId {
    /// Whether this is one of the brush tools that push the outline of the selected vector layers (Smear,
    /// Smudge, Smooth, Twirl, Attract / Repel, Roughen): they share the stroke, the nib and the bar.
    pub fn is_brush(self) -> bool {
        matches!(
            self,
            ToolId::Smear
                | ToolId::Smudge
                | ToolId::Smooth
                | ToolId::Twirl
                | ToolId::Attract
                | ToolId::Roughen
                | ToolId::Pucker
                | ToolId::Bloat
                | ToolId::Scallop
                | ToolId::Crystallize
                | ToolId::Wrinkle
        )
    }
}

impl super::ToolState {
    /// The nib's radius in screen pixels.
    pub fn brush_size(&self) -> f64 {
        self.brush_settings.size
    }

    /// How much of the move the nib carries, 0.05 to 1.
    pub fn brush_strength(&self) -> f64 {
        self.brush_settings.strength
    }

    /// Roughen: how far the edge is pushed, in page units.
    pub fn brush_amount(&self) -> f64 {
        self.brush_settings.amount
    }

    /// Roughen: how far apart the pushed points are, in page units.
    pub fn brush_spacing(&self) -> f64 {
        self.brush_settings.spacing
    }

    /// Roughen: the names of the edges it can make, in the order of [`Self::brush_edge_index`].
    pub fn brush_edge_labels(&self) -> [&'static str; 4] {
        RoughEdge::ALL.map(RoughEdge::label)
    }

    /// Roughen: which of the edges it makes now.
    pub fn brush_edge_index(&self) -> usize {
        RoughEdge::ALL.iter().position(|e| *e == self.brush_settings.edge).unwrap_or(0)
    }
}
/// A pointer move shorter than this (screen pixels) is ignored.
const MIN_MOVE_PX: f64 = 0.5;

/// One layer a stroke works on: its outline as the stroke has left it, on the page (the nib is a page
/// measure, so a scaled or rotated layer is reshaped within the nib as drawn), and the way back into the
/// layer's own space.
#[derive(Clone, Debug)]
pub(crate) struct BrushLayer {
    pub id: NodeId,
    /// The outline as it was when the stroke began (Roughen works every step out from it).
    pub base: BezPath,
    pub world: BezPath,
    pub to_local: Affine,
}

/// The stroke in progress.
#[derive(Clone, Debug)]
pub(crate) struct BrushStroke {
    pub layers: Vec<BrushLayer>,
    /// Where the pointer was at the last move, where the stroke began, and the farthest it went from
    /// there (Smudge: a move against that way is the way back).
    pub last: Point,
    pub start: Point,
    pub far: Point,
    /// Every place the nib has been, for Roughen (it works the whole stroke out from the start each time).
    pub centers: Vec<Point>,
    /// The pointer has moved: letting go keeps the change, otherwise nothing happened.
    pub moved: bool,
}

impl Session {
    /// Set the nib's radius and strength, and Roughen's bump height, spacing and edge (`tool.brush`). A
    /// value that is not a number, or an edge that is not known, is ignored; the others are kept within what
    /// the tools take.
    pub(crate) fn set_brush(&mut self, size: Option<f64>, strength: Option<f64>, amount: Option<f64>, spacing: Option<f64>, edge: Option<&str>) {
        let b = &mut self.tool.brush_settings;
        if let Some(v) = size.filter(|v| v.is_finite()) {
            b.size = v.clamp(NIB_RADIUS_RANGE.0, NIB_RADIUS_RANGE.1);
        }
        if let Some(v) = strength.filter(|v| v.is_finite()) {
            b.strength = v.clamp(STRENGTH_RANGE.0, STRENGTH_RANGE.1);
        }
        if let Some(v) = amount.filter(|v| v.is_finite()) {
            b.amount = v.clamp(AMOUNT_RANGE.0, AMOUNT_RANGE.1);
        }
        if let Some(v) = spacing.filter(|v| v.is_finite()) {
            b.spacing = v.clamp(SPACING_RANGE.0, SPACING_RANGE.1);
        }
        if let Some(e) = edge.and_then(RoughEdge::from_id) {
            b.edge = e;
        }
    }

    /// Whether a Smear or Smudge stroke is under way.
    pub(super) fn brush_active(&self) -> bool {
        self.tool.brush.is_some()
    }

    /// The layers the stroke works on: the selected vector layers, and the selected shapes that can
    /// become one (flattened first). The selection follows the layers it was flattened into.
    fn brush_targets(&mut self) -> Result<Vec<NodeId>> {
        let selected = self.selection();
        let mut out = Vec::new();
        for id in selected.iter().copied() {
            let needs_flatten = match self.doc()?.node(id).map(|n| &n.kind) {
                Some(NodeKind::Vector { .. }) => false,
                Some(
                    NodeKind::Rectangle
                    | NodeKind::Ellipse { .. }
                    | NodeKind::Polygon { .. }
                    | NodeKind::Star { .. }
                    | NodeKind::Line
                    | NodeKind::BooleanOp { .. },
                ) => true,
                _ => continue,
            };
            if !needs_flatten {
                out.push(id);
                continue;
            }
            let made = self.execute("vector.flatten", &json!({"ids": [id]}))?;
            let Some(new) = made.get("id").and_then(|v| serde_json::from_value::<NodeId>(v.clone()).ok()) else { continue };
            out.push(new);
        }
        if !out.is_empty() && out != selected {
            self.set_selection(out.clone());
        }
        Ok(out)
    }

    /// Each target's outline on the page.
    fn brush_layers(&self, ids: &[NodeId]) -> Result<Vec<BrushLayer>> {
        let doc = self.doc()?;
        let mut layers = Vec::new();
        for id in ids.iter().copied() {
            let Some(n) = doc.node(id) else { continue };
            let NodeKind::Vector { network } = &n.kind else { continue };
            let drawn = figcraft_doc::geometry::drawn_network(network, n.corners.smoothing);
            let to_page = doc.world_transform(id);
            let det = to_page.determinant().abs();
            if !det.is_finite() || det < 1e-12 {
                continue;
            }
            let mut world = drawn.stroke_path();
            world.apply_affine(to_page);
            layers.push(BrushLayer { id, base: world.clone(), world, to_local: to_page.inverse() });
        }
        Ok(layers)
    }

    pub(super) fn brush_down(&mut self, ev: &PointerEvent) -> Result<()> {
        let ids = self.brush_targets()?;
        let layers = self.brush_layers(&ids)?;
        if layers.is_empty() {
            return Ok(());
        }
        let label = match self.tool.tool {
            ToolId::Smudge => "Smudge",
            ToolId::Smooth => "Smooth",
            ToolId::Twirl => "Twirl",
            ToolId::Attract => "Attract",
            ToolId::Roughen => "Roughen",
            ToolId::Pucker => "Pucker",
            ToolId::Bloat => "Bloat",
            ToolId::Scallop => "Scallop",
            ToolId::Crystallize => "Crystallize",
            ToolId::Wrinkle => "Wrinkle",
            _ => "Smear",
        };
        self.begin_interaction(label)?;
        let p = ev.p();
        self.tool.brush = Some(BrushStroke { layers, last: p, start: p, far: p, centers: vec![p], moved: false });
        Ok(())
    }

    pub(super) fn brush_move(&mut self, ev: &PointerEvent) -> Result<()> {
        let Some(mut stroke) = self.tool.brush.take() else { return Ok(()) };
        let to = ev.p();
        let delta = to - stroke.last;
        if delta.hypot() * ev.zoom < MIN_MOVE_PX {
            self.tool.brush = Some(stroke);
            return Ok(());
        }
        let settings = self.tool.brush_settings;
        // Roughen puts its teeth in once per spacing along the way, not at every move over the same stretch,
        // which piled up nodes in a tangle.
        if matches!(self.tool.tool, ToolId::Roughen | ToolId::Crystallize | ToolId::Wrinkle) && delta.hypot() < settings.spacing * 0.5 {
            self.tool.brush = Some(stroke);
            return Ok(());
        }
        let radius = settings.size / ev.zoom.max(1e-6);
        let smudge = self.tool.tool == ToolId::Smudge;
        // Smudge: whether this move goes back against the way the stroke went out, so the outline it
        // drew out comes back with the nib.
        let back = smudge && {
            let out = stroke.far - stroke.start;
            let back = out.hypot() > radius * 0.25 && delta.dot(out) < 0.0;
            if (to - stroke.start).hypot() > out.hypot() {
                stroke.far = to;
            }
            back
        };
        let last = stroke.last;
        // Alt or Shift turns Twirl the other way and swaps Attract for Repel.
        let turn = if ev.alt || ev.shift { -1.0 } else { 1.0 };
        let step = delta.hypot();
        let tool = self.tool.tool;
        if matches!(tool, ToolId::Roughen | ToolId::Crystallize | ToolId::Wrinkle) {
            stroke.centers.push(to);
        }
        for layer in &mut stroke.layers {
            layer.world = match tool {
                ToolId::Roughen => tidy_rough(figcraft_geom::rough_brush::roughen_pieces(
                    &layer.base,
                    &stroke.centers,
                    radius,
                    settings.amount,
                    settings.spacing,
                    settings.edge,
                )),
                ToolId::Crystallize => tidy_rough(figcraft_geom::rough_brush::roughen_pieces(
                    &layer.base,
                    &stroke.centers,
                    radius,
                    settings.amount * 1.8,
                    (settings.spacing * 1.4).max(4.0),
                    RoughEdge::Thorns,
                )),
                ToolId::Wrinkle => tidy_rough(figcraft_geom::rough_brush::roughen_pieces(
                    &layer.base,
                    &stroke.centers,
                    radius,
                    settings.amount * 0.6,
                    (settings.spacing * 0.55).max(1.5),
                    RoughEdge::Crumple,
                )),
                ToolId::Smear => figcraft_geom::brush::smear(&layer.world, to, delta * settings.strength, radius),
                ToolId::Smudge if back => figcraft_geom::brush::smudge_back(&layer.world, last, to, radius, settings.strength),
                ToolId::Smudge => figcraft_geom::brush::smudge(&layer.world, last, to, radius, settings.strength),
                ToolId::Twirl => {
                    let angle = turn * settings.strength * TURN_PER_NIB * step / radius;
                    figcraft_geom::brush::twirl(&layer.world, to, angle, radius)
                }
                ToolId::Smooth => figcraft_geom::brush::smooth(&layer.world, to, radius, SMOOTH_TOLERANCE_PX / ev.zoom.max(1e-6), settings.strength),
                ToolId::Attract => {
                    let dose = (settings.strength * TURN_PER_NIB * step / radius).min(1.0);
                    figcraft_geom::brush::attract(&layer.world, to, radius, turn * dose)
                }
                ToolId::Pucker => {
                    let dose = (settings.strength * TURN_PER_NIB * step / radius).min(1.0);
                    figcraft_geom::brush::attract(&layer.world, to, radius, turn * dose)
                }
                ToolId::Bloat => {
                    let dose = (settings.strength * TURN_PER_NIB * step / radius).min(1.0);
                    figcraft_geom::brush::attract(&layer.world, to, radius, -turn * dose)
                }
                ToolId::Scallop => {
                    // Alternating inward/outward radial ripples around the nib center.
                    let dose = (settings.strength * TURN_PER_NIB * step / radius).min(0.65);
                    figcraft_geom::brush::attract(&layer.world, to, radius, (step * 0.25).sin() * turn * dose)
                }
                _ => continue,
            };
        }
        stroke.last = to;
        stroke.moved = true;
        let outlines: Vec<(NodeId, BezPath)> = stroke
            .layers
            .iter()
            .map(|l| {
                let mut local = l.world.clone();
                local.apply_affine(l.to_local);
                (l.id, local)
            })
            .collect();
        self.tool.brush = Some(stroke);
        // Each preview starts from the document as it was when the stroke began, so the layers are
        // written from the outlines the stroke carries.
        self.preview(move |doc, _| {
            for (id, local) in outlines {
                let n = doc.get_mut(id)?;
                let NodeKind::Vector { network } = &mut n.kind else { continue };
                let source = network.clone();
                let mut net = VectorNetwork::from_path(&local);
                if source.regions.is_empty() {
                    // An open line stays a line: no fill appears where there was none.
                    net.regions.clear();
                } else if let Some(w) = source.regions.first().map(|r| r.winding) {
                    for region in &mut net.regions {
                        region.winding = w;
                    }
                }
                *network = net.into();
            }
            Ok(())
        })
    }

    pub(super) fn brush_up(&mut self) -> Result<()> {
        let Some(stroke) = self.tool.brush.take() else { return Ok(()) };
        if stroke.moved { self.commit_interaction() } else { self.cancel_interaction() }
    }
}

/// The pieces Roughen made, put back together as one path. The spikes can cross the outline over itself on a
/// tight bend, which an even-odd fill shows as holes: each subpath that crosses itself is replaced by
/// everything inside its outer edge, and the subpaths the roughening touched are put together by the even-odd
/// rule, so every spike stays filled and the holes made of other subpaths stay holes.
fn tidy_rough(pieces: Vec<(BezPath, bool)>) -> BezPath {
    use figcraft_geom::kurbo::PathEl;
    use figcraft_geom::rough_brush::crosses_itself;
    let join = |paths: Vec<BezPath>| BezPath::from_vec(paths.iter().flat_map(|p| p.elements().to_vec()).collect());
    let Some(rough_box) = pieces.iter().filter(|(_, jagged)| *jagged).map(|(p, _)| p.bounding_box()).reduce(|a, b| a.union(b)) else {
        return join(pieces.into_iter().map(|(p, _)| p).collect());
    };
    // The jagged subpaths, and the closed ones they may run into (their boxes meet).
    let in_group = |p: &BezPath, jagged: bool| -> bool {
        if jagged {
            return true;
        }
        let closed = p.elements().last() == Some(&PathEl::ClosePath);
        let b = p.bounding_box();
        closed && b.x0 <= rough_box.x1 && rough_box.x0 <= b.x1 && b.y0 <= rough_box.y1 && rough_box.y0 <= b.y1
    };
    let group: Vec<usize> = (0..pieces.len()).filter(|&i| in_group(&pieces[i].0, pieces[i].1)).collect();
    if !crosses_itself(&join(group.iter().map(|&i| pieces[i].0.clone()).collect())) {
        return join(pieces.into_iter().map(|(p, _)| p).collect());
    }
    let areas = join(
        group
            .iter()
            .map(|&i| {
                let piece = &pieces[i].0;
                if crosses_itself(piece) {
                    figcraft_pathops::simplify_with_rule(piece, false).unwrap_or_else(|_| piece.clone())
                } else {
                    piece.clone()
                }
            })
            .collect(),
    );
    let joined = figcraft_pathops::simplify_with_rule(&areas, true).unwrap_or_else(|_| areas.clone());
    // The joined area goes in the place of the first of the group.
    let mut out = Vec::new();
    for (i, (p, _)) in pieces.into_iter().enumerate() {
        if Some(&i) == group.first() {
            out.push(joined.clone());
        } else if !group.contains(&i) {
            out.push(p);
        }
    }
    join(out)
}
