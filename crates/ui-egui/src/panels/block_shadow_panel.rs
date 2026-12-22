//! The Block shadow options: shown when a Block shadow group is selected. Fields follow TraceDraw's
//! property bar (depth, direction, colour, gap). Reset takes the shadow away (the shape stays);
//! Expand turns it into plain shapes (the shadow stays, the live settings go).

use egui::{Id, Ui, vec2};
use figcraft_doc::{Document, NodeId};
use serde_json::{Value, json};

use crate::FigApp;
use crate::i18n::tr;
use crate::right::row;
use crate::theme::Tokens;
use crate::widgets::{self, FieldEdit, Lead};

/// A number field: the edit (a typed value, or a scrub and whether it ended).
fn number(ui: &mut Ui, id: &str, value: f64, suffix: &str, width: f32, step: f64) -> Option<FieldEdit> {
    widgets::number_field(ui, Id::unique(("block_shadow", id)), Lead::None, Some(value), suffix, width, step)
}

/// Change one setting of group `id`. A scrub is a live preview that commits as one undo step.
fn update(app: &mut FigApp, id: NodeId, key: &str, value: Value, scrub: Option<bool>) {
    let params = json!({"id": id, key: value});
    match scrub {
        None => {
            app.run("vector.blockShadowUpdate", params);
        }
        Some(done) => {
            let _ = app.session.begin_interaction("Block shadow");
            let _ = app.session.execute("vector.blockShadowUpdate", &params);
            if done {
                let _ = app.session.commit_interaction();
            }
        }
    }
}

/// The options of a selected Block shadow group. Returns whether it showed.
pub(crate) fn section(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId]) -> bool {
    let [id] = sel else { return false };
    let Some((depth, angle, color, gap)) = figcraft_engine::cmd::block_shadow::settings_of(doc, *id) else { return false };
    widgets::section_header(ui, tr("Block shadow"), &[], false);
    let col = widgets::col_width(ui.available_width());
    widgets::sublabels(ui, tr("Depth"), Some(tr("Direction")));
    row(ui, 32.0, |ui| {
        let d = number(ui, "depth", depth, "px", col, 1.0);
        let a = number(ui, "angle", angle, "°", col, 1.0);
        for (edit, key) in [(d, "depth"), (a, "angle")] {
            match edit {
                Some(FieldEdit::Set(v)) => update(app, *id, key, json!(v), None),
                Some(FieldEdit::Scrub(v, done)) => update(app, *id, key, json!(v), Some(done)),
                None => {}
            }
        }
    });
    widgets::sublabels(ui, tr("Gap"), None);
    row(ui, 32.0, |ui| match number(ui, "gap", gap, "px", col, 1.0) {
        Some(FieldEdit::Set(v)) => update(app, *id, "gap", json!(v), None),
        Some(FieldEdit::Scrub(v, done)) => update(app, *id, "gap", json!(v), Some(done)),
        None => {}
    });
    widgets::sublabels(ui, tr("Color"), None);
    row(ui, 32.0, |ui| {
        let t = Tokens::get(ui.ctx());
        // A swatch, then the hex code; a typed colour that can't be read is ignored.
        let shown = figcraft_color::Color::parse_css(&color).unwrap_or(figcraft_color::Color::BLACK);
        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
        widgets::paint_swatch(ui.painter(), rect, &figcraft_color::Paint::solid(shown));
        ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        let w = (ui.available_width() - 8.0).max(60.0);
        if let Some(h) = widgets::text_field_inline(
            ui,
            Id::unique(("block_shadow", "color")),
            &color,
            egui::Rect::from_min_size(ui.cursor().min, vec2(w, 24.0)),
            crate::theme::regular(11.0),
        ) {
            if figcraft_color::Color::parse_css(h.trim()).is_some() {
                update(app, *id, "color", json!(h.trim()), None);
            }
        }
    });
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Reset"), false, true).clicked() {
            app.run("vector.blockShadowClear", json!({"ids": [id]}));
        }
        if widgets::button(ui, tr("Expand"), false, true).clicked() {
            app.run("vector.blockShadowBreak", json!({"ids": [id]}));
        }
    });
    ui.add_space(8.0);
    true
}
