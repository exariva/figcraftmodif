//! Dockers for the live-effect work of cl2 (Studio workspace and the Dockers panel style): Live effects,
//! Fit to path, Perspective. To use one: it is registered in `registry.rs` (one line each).
//!
//! The panels themselves live in `panels/fit_path_panel.rs` and `panels/perspective_panel.rs` and are
//! the same ones the other panel styles show, so a change is made in one place.

use egui::Ui;
use figcraft_doc::{Document, NodeId};
use serde_json::json;

use crate::FigApp;
use crate::i18n::tr;
use crate::right::row;
use crate::theme::Tokens;
use crate::widgets;

/// A live effect a layer has: its name, the command that takes it away (None: there is none) and the
/// command that keeps what it made as plain curves.
struct Effect {
    name: &'static str,
    reset: Option<&'static str>,
    release: &'static str,
}

/// The live effects on `id`: layers that still remember what they were before the effect.
fn effects_of(doc: &Document, id: NodeId) -> Vec<Effect> {
    let mut out = Vec::new();
    if figcraft_engine::cmd::perspective::is_live(doc, id) {
        out.push(Effect { name: tr("Perspective"), reset: Some("vector.perspectiveReset"), release: "vector.perspectiveRelease" });
    }
    if doc.node(id).is_some_and(|n| n.plugin_data.contains_key(figcraft_engine::cmd::block_shadow::DATA_KEY)) {
        out.push(Effect { name: tr("Block shadow"), reset: Some("vector.blockShadowClear"), release: "vector.blockShadowBreak" });
    }
    out
}

/// Live effects: every live effect on the selection in one list, each with Reset (take it away) and
/// Convert to curves (keep the look, forget how it was made), and one button to convert them all.
pub(super) fn live_effects(app: &mut FigApp, ui: &mut Ui) {
    let sel = app.session.selection();
    let Some(doc) = app.preview_document() else { return };
    let t = Tokens::get(ui.ctx());
    let found: Vec<(NodeId, Vec<Effect>)> = sel.iter().map(|id| (*id, effects_of(&doc, *id))).filter(|(_, e)| !e.is_empty()).collect();
    if found.is_empty() {
        ui.add_space(12.0);
        widgets::label(ui, if sel.is_empty() { tr("Select a layer") } else { tr("No live effect on the selection.") }, t.text_secondary);
        ui.add_space(4.0);
        widgets::label(ui, tr("Perspective and Block shadow stay editable until you convert them to curves."), t.text_secondary);
        return;
    }
    for (id, effects) in &found {
        let name = doc.node(*id).map(|n| n.name.clone()).unwrap_or_default();
        widgets::sublabels(ui, &name, None);
        for e in effects {
            widgets::label(ui, e.name, t.text);
            row(ui, 32.0, |ui| {
                if let Some(reset) = e.reset
                    && widgets::button(ui, tr("Reset"), false, true).clicked()
                {
                    app.run(reset, json!({"ids": [id]}));
                }
                if widgets::button(ui, tr("Convert to curves"), false, true).clicked() {
                    app.run(e.release, json!({"ids": [id]}));
                }
            });
        }
        widgets::separator(ui);
    }
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Convert all to curves"), true, true).clicked() {
            for (id, effects) in &found {
                for e in effects {
                    app.run(e.release, json!({"ids": [id]}));
                }
            }
        }
    });
}

/// The Fit objects to path panel as a docker (select the objects, then the path last).
pub(super) fn fit_path(app: &mut FigApp, ui: &mut Ui) {
    crate::panels::fit_path_panel::docker(app, ui);
}

/// The Perspective panel as a docker: Edge, Amount, Slide, the four corners, Reset and Release.
pub(super) fn perspective(app: &mut FigApp, ui: &mut Ui) {
    crate::panels::perspective_panel::docker(app, ui);
}
