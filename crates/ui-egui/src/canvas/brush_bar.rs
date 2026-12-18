//! The brush bar: while one of the brush tools (Smear, Smudge, Smooth, Twirl, Attract / Repel, Roughen) is
//! the tool, its settings float above the toolbar (`tool.brush`). Every brush has its nib Size (the radius
//! in screen pixels; the ring round the pointer shows it). The others have Strength, how much of the pointer's
//! move the outline takes, 5 to 100%. Roughen has instead the Amount (how far the edge is pushed, in page
//! units), the Spacing between its pushed points, and the four edges it can make as chips: Jagged, Thorns,
//! Petals, Crumple. All work before a stroke and keep their value from stroke to stroke.

use egui::{CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use serde_json::json;

use crate::FigApp;
use crate::a11y::{self, Region};
use crate::board_bar::{GAP, bar};
use crate::i18n::tr;
use crate::theme::Tokens;
use crate::widgets::{self, Lead};

const HEIGHT: f32 = 40.0;
/// Each number field's width.
const FIELD_W: f32 = 104.0;
/// Space round and between the fields.
const PAD: f32 = 8.0;
/// Space either side of an edge chip's name.
const CHIP_PAD: f32 = 10.0;

/// The brush bar above the toolbar pill at `pill`.
pub(crate) fn show(app: &mut FigApp, ui: &Ui, pill: Rect) {
    let t = Tokens::get(ui.ctx());
    let rough = app.session.tool.tool.id() == "roughen";
    let size = app.session.tool.brush_size();
    let strength = app.session.tool.brush_strength() * 100.0;
    let (amount, spacing) = (app.session.tool.brush_amount(), app.session.tool.brush_spacing());
    let labels = app.session.tool.brush_edge_labels();
    let current = app.session.tool.brush_edge_index();
    let font = egui::FontId::proportional(13.0);
    let text_w = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font.clone(), t.icon).size().x;
    let chip_w: Vec<f32> = labels.iter().map(|l| text_w(l) + 2.0 * CHIP_PAD).collect();
    let fields = if rough { 3.0 } else { 2.0 };
    let chips_w = if rough { chip_w.iter().sum::<f32>() + GAP * (labels.len() as f32 - 1.0) + PAD } else { 0.0 };
    let width = PAD + fields * (FIELD_W + PAD) + chips_w;
    let at = pos2(pill.center().x - width / 2.0, pill.min.y - 8.0 - HEIGHT);
    egui::Area::new(Id::unique("brush_bar")).fixed_pos(at).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        let rect = bar(ui, vec2(width, HEIGHT), &t);
        a11y::area(&mut app.ui.nav, Region::Toolbar, rect);
        let cy = rect.center().y;
        let mut x = rect.min.x + PAD;
        let mut next_field = || {
            let r = Rect::from_min_size(pos2(x, cy - 12.0), vec2(FIELD_W, 24.0));
            x += FIELD_W + PAD;
            r
        };
        let size_edit = field(ui, next_field(), "brush_size", tr("Size"), size, "", 1.0);
        app.field_run(size_edit, "tool.brush", |v| json!({"size": v}));
        if rough {
            let amount_edit = field(ui, next_field(), "brush_amount", tr("Amount"), amount, "", 0.5);
            app.field_run(amount_edit, "tool.brush", |v| json!({"amount": v}));
            let spacing_edit = field(ui, next_field(), "brush_spacing", tr("Spacing"), spacing, "", 0.5);
            app.field_run(spacing_edit, "tool.brush", |v| json!({"spacing": v}));
            // The edge chips, after the fields.
            let mut cx = rect.min.x + PAD + 3.0 * (FIELD_W + PAD);
            let mut chosen = None;
            for (i, label) in labels.iter().enumerate() {
                let r = Rect::from_min_size(pos2(cx, cy - 14.0), vec2(chip_w[i], 28.0));
                let resp = ui.interact(r, ui.scope_id().with(("brush_edge", i)), Sense::click()).on_hover_text(*label);
                let on = i == current;
                a11y::toggle(&resp, label, on);
                if on {
                    ui.painter().rect_stroke(r.shrink(1.0), CornerRadius::same(6), Stroke::new(2.0, t.accent), StrokeKind::Inside);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
                }
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *label, font.clone(), t.icon);
                if resp.clicked() {
                    chosen = Some(label.to_lowercase());
                }
                cx += chip_w[i] + GAP;
            }
            if let Some(edge) = chosen {
                app.run("tool.brush", json!({"edge": edge}));
            }
        } else {
            let strength_edit = field(ui, next_field(), "brush_strength", tr("Strength"), strength, "%", 5.0);
            app.field_run(strength_edit, "tool.brush", |v| json!({"strength": v / 100.0}));
        }
    });
}

/// One number field of the bar.
fn field(ui: &mut Ui, rect: Rect, salt: &'static str, label: &str, value: f64, suffix: &str, step: f64) -> Option<widgets::FieldEdit> {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        widgets::number_field(ui, Id::unique(salt), Lead::Text(label), Some(value), suffix, FIELD_W, step)
    })
    .inner
}
