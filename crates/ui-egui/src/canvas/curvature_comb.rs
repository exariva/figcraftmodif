//! The curvature comb: on each selected shape, short lines ("teeth") standing on the outline, each
//! as long as the outline bends there, pointing away from the bend, with a line through their tips.
//! Where the outline is flat the teeth vanish; where it turns tightly they grow. The maths is
//! `figcraft_geom::curvature`; this file only draws it.

use figcraft_geom::curvature::{CurveRun, curvature_comb};

use super::{Color32, Document, FigApp, NodeId, NodeKind, Pos2, Shape, Stroke};

/// Tooth length on screen is this many square points divided by the outline's radius on screen, so
/// a bend of radius 100 points draws a 15-point tooth at any zoom.
const TOOTH_POINTS_SQUARED: f64 = 1500.0;
/// Teeth on each curved segment.
const TEETH_PER_SEGMENT: usize = 12;
/// The most teeth drawn for one shape (a heavy path keeps a lighter comb).
const MAX_TEETH: usize = 4000;

/// Draw the comb of every selected shape that has an outline.
pub(super) fn draw(app: &FigApp, painter: &egui::Painter, doc: &Document, selection: &[NodeId], zoom: f64, colour: Color32) {
    let scale = TOOTH_POINTS_SQUARED / (zoom.max(1e-6) * zoom.max(1e-6));
    let tooth = Stroke::new(1.0, colour.gamma_multiply(0.6));
    let tips = Stroke::new(1.5, colour);
    for &id in selection {
        let Some(n) = doc.node(id).filter(|n| n.visible) else { continue };
        let shaped = matches!(
            n.kind,
            NodeKind::Vector { .. }
                | NodeKind::Ellipse { .. }
                | NodeKind::Polygon { .. }
                | NodeKind::Star { .. }
                | NodeKind::BooleanOp { .. }
                | NodeKind::Rectangle
        );
        if !shaped {
            continue;
        }
        let Some((mut path, _)) = figcraft_render::node_outline(doc, n) else { continue };
        path.apply_affine(doc.world_transform(id));
        for run in CurveRun::from_bez_path(&path) {
            let mut line: Vec<Pos2> = Vec::new();
            let flush = |line: &mut Vec<Pos2>| {
                if line.len() > 1 {
                    painter.add(Shape::line(std::mem::take(line), tips));
                }
                line.clear();
            };
            for t in curvature_comb(&run, TEETH_PER_SEGMENT, scale, MAX_TEETH) {
                if t.start {
                    flush(&mut line);
                }
                let (a, b) = (app.to_screen(t.at.x, t.at.y), app.to_screen(t.tip.x, t.tip.y));
                painter.line_segment([a, b], tooth);
                line.push(b);
            }
            flush(&mut line);
        }
    }
}
