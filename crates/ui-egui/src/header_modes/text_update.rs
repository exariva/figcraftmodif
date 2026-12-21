//! Linked text files in the UI (T28): the "Update" button in the header that appears when a linked
//! text file changed on disk, and File ▸ Place text file…. The work is the engine's
//! (`figcraft_engine::cmd::textlink`: `text.importFile`, `text.updateFromFile`); this file only draws
//! the button and opens the picker. The button sits in the header strip beside the mode switcher
//! (`header_modes.rs`), which gives it room only while there is something to update.

use egui::{CornerRadius, Rect, Sense, Ui, pos2, vec2};
use figcraft_doc::NodeId;
use figcraft_engine::cmd::textlink;
use serde_json::json;

use crate::i18n::tr;
use crate::theme::{self, Tokens};
use crate::FigApp;

/// The button's width: "Update" and a count, in the strip's 12 pt type.
pub(super) const CHIP_W: f32 = 84.0;
const CHIP_H: f32 = 28.0;

/// The linked layers of the document in front whose file changed on disk (none: nothing is drawn).
pub(super) fn changed(app: &FigApp) -> Vec<NodeId> {
    app.session.ds().map(textlink::changed).unwrap_or_default()
}

/// Draws the button ending at `right` (vertically centred in `bar`) and runs a click: every changed
/// layer takes its file again, in one undo step. Returns the button's left edge.
pub(super) fn chip(app: &mut FigApp, ui: &mut Ui, t: &Tokens, bar: Rect, right: f32, ids: &[NodeId]) -> f32 {
    let r = Rect::from_min_size(pos2(right - CHIP_W, bar.center().y - CHIP_H / 2.0), vec2(CHIP_W, CHIP_H));
    let label = format!("{} {}", tr("Update"), ids.len());
    let resp = ui
        .interact(r, ui.scope_id().with("text_update_chip"), Sense::click())
        .on_hover_text(tr("Linked text files changed on disk: click to update them"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label.clone()));
    let fill = if resp.hovered() { t.hover } else { t.field };
    ui.painter().rect_filled(r, CornerRadius::same(5), fill);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, &label, theme::semibold(12.0), t.accent_text);
    if resp.clicked() && app.run_user("text.updateFromFile", json!({"ids": ids})).is_some() {
        app.toast(tr("Updated linked text"));
    }
    r.min.x
}

impl FigApp {
    /// File ▸ Place text file…: pick a `.txt` or `.md` and place it as a text layer linked to the
    /// file (where the platform gives a path; in a browser the text is placed without a link).
    pub(crate) fn place_text_dialog(&mut self) {
        self.pick_file(tr("Place text file"), &["txt", "md", "markdown"], true, |app, file| {
            if let Some(result) = app.run_user("text.importFile", file)
                && result["lossy"].as_bool().unwrap_or(false)
            {
                app.toast(tr("Some characters could not be read"));
            }
        });
    }
}
