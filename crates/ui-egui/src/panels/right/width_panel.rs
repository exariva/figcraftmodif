//! The Variable width panel: a section of the Design panel (so also of the Properties docker) that
//! shows by itself while the Variable width tool is chosen in vector edit mode. It lists the width
//! points of the stroke being edited, one block each, with exact numbers: position along the path,
//! width, each side's width, the turn of the cross-section (angle), how the width goes to the next
//! point (join) and whether the point is a cusp. Add, the presets, Flip and Clear work on all of them.
//!
//! Every change is a `vector.edit.widthPoint` (or `widthClear`) command, so it is one undo step, and
//! the point picked here is the point selected on the canvas.

use egui::{Id, Ui};
use figcraft_doc::{Document, NodeId, WidthJoin, WidthPoint};
use figcraft_engine::vectoredit::VectorEdit;
use serde_json::{Value, json};

use super::stroke::width_profile_row;
use crate::FigApp;
use crate::i18n::tr;
use crate::theme::{Tokens, semibold};
use crate::widgets::{self, Lead};

const CMD: &str = "vector.edit.widthPoint";
const FIELD_W: f32 = 78.0;

/// The middle of the widest gap between width points (and the ends): where Add puts a point.
fn gap_middle(points: &[WidthPoint]) -> f64 {
    let mut ts: Vec<f64> = vec![0.0];
    ts.extend(points.iter().map(|p| p.t.clamp(0.0, 1.0)));
    ts.push(1.0);
    ts.sort_by(|a, b| a.total_cmp(b));
    ts.windows(2).max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0]))).map_or(0.5, |w| (w[0] + w[1]) / 2.0)
}

/// The Variable width section for the vector being edited.
pub(super) fn section(app: &mut FigApp, ui: &mut Ui, doc: &Document, ve: &VectorEdit) {
    let t = Tokens::get(ui.ctx());
    let Some(node) = doc.node(ve.id) else { return };
    let weight = node.stroke.weight;
    let profile = node.stroke.profile().cloned();
    let points: Vec<WidthPoint> = profile.as_ref().map(|p| p.points.clone()).unwrap_or_default();
    let ids = [ve.id];

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(widgets::PAD);
        ui.label(egui::RichText::new(tr("Variable width")).font(semibold(11.0)).color(t.text));
    });
    ui.add_space(4.0);
    width_profile_row(app, ui, &ids, Some(profile));

    ui.horizontal(|ui| {
        ui.add_space(widgets::PAD);
        if ui.button(tr("Add point")).clicked() {
            app.run(CMD, json!({"action": "add", "t": gap_middle(&points)}));
        }
        if ui.add_enabled(!points.is_empty(), egui::Button::new(tr("Clear"))).clicked() {
            app.run("vector.edit.widthClear", json!({}));
        }
    });
    ui.add_space(6.0);

    if points.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(widgets::PAD);
            ui.label(tr("No width points yet. Drag along the path to add one, or choose a preset."));
        });
        return;
    }
    for (i, p) in points.iter().enumerate() {
        // Each point has its own id scope: controls derive their ids from their labels, and every point
        // has the same ones.
        ui.push_id(("width_point", ve.id.0, i), |ui| point_block(app, ui, ve.id, i, p, weight, ve.width_point == Some(i)));
        ui.add_space(6.0);
    }
}

/// One width point: its title (click to select it), delete, and its numbers.
fn point_block(app: &mut FigApp, ui: &mut Ui, id: NodeId, i: usize, p: &WidthPoint, weight: f64, selected: bool) {
    let (l, r) = p.sides();
    let (total, left, right) = (weight * (l + r) / 2.0, 0.5 * weight * l, 0.5 * weight * r);
    ui.horizontal(|ui| {
        ui.add_space(widgets::PAD);
        if ui.selectable_label(selected, format!("{} {}", tr("Point"), i + 1)).clicked() {
            app.run(CMD, json!({"action": "set", "index": i}));
        }
        if ui.small_button("\u{2715}").on_hover_text(tr("Delete point")).clicked() {
            app.run(CMD, json!({"action": "remove", "index": i}));
        }
    });
    let field = |app: &mut FigApp, ui: &mut Ui, key: &str, lead: &str, v: f64, suffix: &str, step: f64, make: &dyn Fn(f64) -> Value| {
        let e = widgets::number_field(ui, Id::unique(("widthpt", id.0, i, key)), Lead::Text(lead), Some(v), suffix, FIELD_W, step);
        app.field_run_named(e, "Width point", CMD, make);
    };
    ui.horizontal(|ui| {
        ui.add_space(widgets::PAD);
        field(app, ui, "pos", tr("Position"), p.t * 100.0, "%", 1.0, &|x| json!({"action": "set", "index": i, "t": x / 100.0}));
        field(app, ui, "width", tr("Width"), total, "px", 1.0, &|x| json!({"action": "set", "index": i, "width": x}));
    });
    ui.horizontal(|ui| {
        ui.add_space(widgets::PAD);
        field(app, ui, "left", tr("Left"), left, "px", 1.0, &|x| json!({"action": "set", "index": i, "side": "left", "width": x}));
        field(app, ui, "right", tr("Right"), right, "px", 1.0, &|x| json!({"action": "set", "index": i, "side": "right", "width": x}));
    });
    ui.horizontal(|ui| {
        ui.add_space(widgets::PAD);
        field(app, ui, "angle", tr("Angle"), p.angle, "\u{b0}", 1.0, &|x| json!({"action": "set", "index": i, "angle": x}));
    });
    // How the width goes on to the next point.
    ui.push_id("join", |ui| ui.horizontal(|ui| {
        ui.add_space(widgets::PAD);
        ui.label(tr("Next"));
        let labels = [tr(WidthJoin::Smooth.label()), tr(WidthJoin::Straight.label()), tr(WidthJoin::Ease.label()), tr(WidthJoin::Step.label())];
        let active = WidthJoin::ALL.iter().position(|j| *j == p.join).unwrap_or(0);
        if let Some(k) = widgets::segmented_text(ui, &labels, active)
            && let Some(j) = WidthJoin::ALL.get(k)
        {
            app.run(CMD, json!({"action": "set", "index": i, "join": j.id()}));
        }
    }));
    // A smooth point keeps one slope through it; a cusp is a corner of the width curve.
    ui.push_id("cusp", |ui| ui.horizontal(|ui| {
        ui.add_space(widgets::PAD);
        ui.label(tr("Point"));
        if let Some(k) = widgets::segmented_text(ui, &[tr("Smooth"), tr("Cusp")], usize::from(p.cusp)) {
            app.run(CMD, json!({"action": "set", "index": i, "cusp": k == 1}));
        }
    }));
}
