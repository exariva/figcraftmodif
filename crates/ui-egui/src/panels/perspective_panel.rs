//! The Perspective panel: a section of the Design tab (shown while the Perspective tool is active with
//! something selected, or when a selected layer has a live perspective) and a docker. It has the same
//! Edge, Amount and Slide as the tool's bar, the four corners of the plane as numbers (page pixels),
//! and Reset and Release. Everything is worked out from the layer's original geometry, so any value can
//! be changed again until Release makes the result permanent.

use egui::{Id, Ui};
use figcraft_doc::{Document, NodeId};
use figcraft_engine::ToolId;
use figcraft_geom::Point;
use serde_json::json;

use crate::FigApp;
use crate::i18n::tr;
use crate::right::row;
use crate::theme::Tokens;
use crate::widgets::{self, FieldEdit, Lead};

/// A number field `width` wide: the new value and whether it is final (typed or let go).
fn number(ui: &mut Ui, id: (&str, usize), value: f64, suffix: &str, width: f32, step: f64) -> Option<(f64, bool)> {
    match widgets::number_field(ui, Id::unique(("perspective", id)), Lead::None, Some(value), suffix, width, step) {
        Some(FieldEdit::Set(v)) => Some((v, true)),
        Some(FieldEdit::Scrub(v, done)) => Some((v, done)),
        None => None,
    }
}

/// The section of the Design tab. Returns whether it showed.
pub(crate) fn section(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId]) -> bool {
    if sel.is_empty() {
        return false;
    }
    let live = sel.iter().any(|id| figcraft_engine::cmd::perspective::is_live(doc, *id));
    if !live && app.session.tool.tool != ToolId::Perspective {
        return false;
    }
    body(app, ui, doc, sel, false)
}

/// The panel as a docker: always shown, with what to do when nothing fits.
pub(crate) fn docker(app: &mut FigApp, ui: &mut Ui) {
    let sel = app.session.selection();
    let Some(doc) = app.preview_document() else { return };
    let t = Tokens::get(ui.ctx());
    if sel.is_empty() {
        ui.add_space(12.0);
        widgets::label(ui, tr("Select a layer"), t.text_secondary);
        return;
    }
    if !body(app, ui, &doc, &sel, true) {
        ui.add_space(12.0);
        widgets::label(ui, tr("Select a shape or a path."), t.text_secondary);
    }
}

/// The controls. `docked`: the docker has its own title, so no header here.
fn body(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId], docked: bool) -> bool {
    let live = sel.iter().any(|id| figcraft_engine::cmd::perspective::is_live(doc, *id));
    let Some((_, quad)) = figcraft_engine::cmd::perspective::plane_of(doc, sel) else { return false };
    if !docked {
        widgets::section_header(ui, tr("Perspective"), &[], false);
    }

    // Edge, Amount and Slide: the same values as the tool's bar, kept between frames.
    let key = Id::unique("perspective_bar_values");
    let (mut edge, mut amount, mut slide) = ui.ctx().data(|d| d.get_temp::<(usize, f64, f64)>(key)).unwrap_or((0, 25.0, 0.0));
    let col = widgets::col_width(ui.available_width());
    let mut changed: Option<bool> = None;
    widgets::sublabels(ui, tr("Edge"), None);
    row(ui, 32.0, |ui| {
        if let Some(i) = widgets::segmented_text(ui, &[tr("Top"), tr("Bottom"), tr("Left"), tr("Right")], edge) {
            edge = i;
            changed = Some(true);
        }
    });
    widgets::sublabels(ui, tr("Amount"), Some(tr("Slide")));
    row(ui, 32.0, |ui| {
        if let Some((v, done)) = number(ui, ("amount", 0), amount, "%", col, 1.0) {
            amount = v.clamp(0.0, 95.0);
            changed = Some(done);
        }
        if let Some((v, done)) = number(ui, ("slide", 0), slide, "%", col, 1.0) {
            slide = v.clamp(-100.0, 100.0);
            changed = Some(done);
        }
    });
    if let Some(done) = changed {
        let _ = app.session.perspective_params(edge, amount, slide, done);
    }
    ui.ctx().data_mut(|d| d.insert_temp(key, (edge, amount, slide)));

    // The four corners as numbers.
    widgets::sublabels(ui, tr("Corners"), None);
    let names = [tr("Top left"), tr("Top right"), tr("Bottom right"), tr("Bottom left")];
    let mut moved: Option<([Point; 4], bool)> = None;
    for (i, name) in names.into_iter().enumerate() {
        widgets::sublabels(ui, name, None);
        row(ui, 32.0, |ui| {
            let p = quad[i];
            if let Some((v, done)) = number(ui, ("x", i), p.x, "px", col, 1.0) {
                let mut q = quad;
                q[i] = Point::new(v, p.y);
                moved = Some((q, done));
            }
            if let Some((v, done)) = number(ui, ("y", i), p.y, "px", col, 1.0) {
                let mut q = quad;
                q[i] = Point::new(p.x, v);
                moved = Some((q, done));
            }
        });
    }
    if let Some((q, done)) = moved {
        let _ = app.session.perspective_corners(q, done);
    }

    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Reset"), false, live).clicked() {
            app.run("vector.perspectiveReset", json!({"ids": sel}));
        }
        if widgets::button(ui, tr("Release"), false, live).clicked() {
            app.run("vector.perspectiveRelease", json!({"ids": sel}));
        }
    });
    ui.add_space(8.0);
    true
}
