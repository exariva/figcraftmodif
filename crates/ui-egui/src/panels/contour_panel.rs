//! The Contour options: shown in the right panel when a Contour group is selected, and in the
//! Contour dialog. Laid out like the other design sections (small labels over fields in two
//! columns, choices as segmented buttons). Options follow TraceDraw's Contour property bar.

use egui::{Id, Ui, vec2};
use figcraft_doc::{Document, NodeId};
use serde_json::json;

use crate::FigApp;
use crate::dialogs::ContourOptions;
use crate::i18n::tr;
use crate::right::row;
use crate::theme::Tokens;
use crate::widgets::{self, FieldEdit, Lead};

/// A number field in a column `width` wide: the new value when it was edited.
fn number(ui: &mut Ui, id: &str, value: f64, suffix: &str, width: f32, step: f64) -> Option<f64> {
    match widgets::number_field(ui, Id::unique(("contour", id)), Lead::None, Some(value), suffix, width, step) {
        Some(FieldEdit::Set(v) | FieldEdit::Scrub(v, _)) => Some(v),
        _ => None,
    }
}

/// All the options as fields. Returns whether anything was edited.
pub(crate) fn controls(ui: &mut Ui, o: &mut ContourOptions) -> bool {
    let before = o.clone();
    let col = widgets::col_width(ui.available_width());
    widgets::sublabels(ui, tr("Steps"), Some(tr("Distance")));
    row(ui, 32.0, |ui| {
        if let Some(v) = number(ui, "steps", o.steps, "", col, 1.0) {
            o.steps = v.round().clamp(1.0, 100.0);
        }
        if let Some(v) = number(ui, "offset", o.offset, "px", col, 1.0) {
            o.offset = v.max(0.1);
        }
    });
    widgets::sublabels(ui, tr("Direction"), None);
    row(ui, 32.0, |ui| {
        if let Some(i) = widgets::segmented_text(ui, &[tr("Outside"), tr("Inside"), tr("Both"), tr("Center")], o.direction) {
            o.direction = i;
        }
    });
    widgets::sublabels(ui, tr("Corners"), None);
    row(ui, 32.0, |ui| {
        if let Some(i) = widgets::segmented_text(ui, &[tr("Miter"), tr("Round"), tr("Bevel")], o.corners) {
            o.corners = i;
        }
    });
    widgets::sublabels(ui, tr("End color"), None);
    row(ui, 32.0, |ui| {
        let t = Tokens::get(ui.ctx());
        // A swatch of the colour the last ring reaches, then its hex code (white while it can't be read).
        let color = figcraft_color::Color::parse_css(o.fill_to.trim()).unwrap_or(figcraft_color::Color::WHITE);
        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
        widgets::paint_swatch(ui.painter(), rect, &figcraft_color::Paint::solid(color));
        ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        let w = (ui.available_width() - 8.0).max(60.0);
        widgets::text_input(ui, Id::unique(("contour", "fill_to")), &mut o.fill_to, w, "#FFFFFF");
    });
    widgets::sublabels(ui, tr("Color blend"), None);
    row(ui, 32.0, |ui| {
        if let Some(i) = widgets::segmented_text(ui, &[tr("RGB"), tr("Hue wheel")], usize::from(o.blend > 0)) {
            o.blend = if i == 0 { 0 } else { o.blend.max(1) };
        }
    });
    if o.blend > 0 {
        row(ui, 32.0, |ui| {
            if let Some(i) = widgets::segmented_text(ui, &[tr("Clockwise"), tr("Counter-clockwise")], o.blend - 1) {
                o.blend = i + 1;
            }
        });
    }
    widgets::sublabels(ui, tr("Spacing"), Some(tr("Color speed")));
    row(ui, 32.0, |ui| {
        if let Some(v) = number(ui, "accel_objects", o.accel_objects, "", col, 0.1) {
            o.accel_objects = v.clamp(-1.0, 1.0);
        }
        if let Some(v) = number(ui, "accel_colors", o.accel_colors, "", col, 0.1) {
            o.accel_colors = v.clamp(-1.0, 1.0);
        }
    });
    *o != before
}

/// The options of a selected Contour group (the settings it saved), changed live; plus Refresh (make
/// the rings again from the shape inside) and Expand (keep the rings, drop the live settings).
/// Returns whether it showed.
pub(crate) fn section(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId]) -> bool {
    let [id] = sel else { return false };
    let Some(text) = doc.node(*id).and_then(|n| n.plugin_data.get(figcraft_engine::cmd::contour::DATA_KEY)) else { return false };
    let mut options = ContourOptions::from_json(text);
    widgets::section_header(ui, tr("Contour"), &[], false);
    if controls(ui, &mut options) {
        let mut params = options.params();
        params["ids"] = json!([id]);
        app.run("vector.contourUpdate", params);
    }
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Refresh"), false, true).clicked() {
            app.run("vector.contourUpdate", json!({"ids": [id]}));
        }
        if widgets::button(ui, tr("Expand"), false, true).clicked() {
            app.run("vector.contourExpand", json!({"ids": [id]}));
        }
    });
    ui.add_space(8.0);
    true
}
