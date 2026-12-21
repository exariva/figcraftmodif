//! The dockers FigCraft has and what each one draws.
//!
//! ADD A NEW DOCKER HERE: write a `fn(&mut FigApp, &mut Ui)` and add one `Docker` line to
//! [`registry`]. `plan/tracedraw-dockers.md` lists every TraceDraw docker and which ones FigCraft has.

use egui::Ui;

use super::super::styles;
use crate::FigApp;
use crate::i18n::tr;
use crate::icons::Icon;

/// One docker.
pub(super) struct Docker {
    /// Stable name kept in the saved layout; never rename.
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    pub draw: fn(&mut FigApp, &mut Ui),
}

/// Every docker FigCraft has, in the order of the + menu.
pub(super) fn registry() -> Vec<Docker> {
    vec![
        Docker { id: "properties", label: tr("Properties"), icon: Icon::Styles, draw: properties },
        Docker { id: "layout", label: tr("Layout"), icon: Icon::AbsolutePosition, draw: layout },
        Docker { id: "appearance", label: tr("Appearance"), icon: Icon::Opacity, draw: appearance },
        Docker { id: "fill", label: tr("Fill"), icon: Icon::Fill, draw: fill },
        Docker { id: "stroke", label: tr("Stroke"), icon: Icon::StrokeIcon, draw: stroke },
        Docker { id: "effects", label: tr("Effects"), icon: Icon::Effects, draw: effects },
        Docker { id: "text", label: tr("Typography"), icon: Icon::Text, draw: text },
        Docker { id: "export", label: tr("Export"), icon: Icon::Export, draw: export },
        Docker { id: "comments", label: tr("Comments"), icon: Icon::Comment, draw: comments },
        Docker { id: "prototype", label: tr("Prototype"), icon: Icon::Prototype, draw: prototype },
        Docker { id: "inspect", label: tr("Inspect"), icon: Icon::Code, draw: inspect },
    ]
}

/// The dockers that are open the first time.
pub(super) const DEFAULT_OPEN: [&str; 4] = ["properties", "layout", "fill", "stroke"];

fn properties(app: &mut FigApp, ui: &mut Ui) {
    super::super::design(app, ui);
}

/// A panel that edits the selection: a note when there is none.
fn on_selection(app: &mut FigApp, ui: &mut Ui, draw: fn(&mut FigApp, &mut Ui, &mut styles::Cx)) {
    if !styles::with_cx(app, ui, draw) {
        ui.add_space(12.0);
        ui.label(tr("Select a layer"));
    }
}

fn layout(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_layout);
}
fn appearance(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_appearance);
}
fn fill(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_fill);
}
fn stroke(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_stroke);
}
fn effects(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_effects);
}
fn text(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_text);
}
fn export(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_export);
}
fn comments(app: &mut FigApp, ui: &mut Ui) {
    crate::comments::panel(app, ui);
}
fn prototype(app: &mut FigApp, ui: &mut Ui) {
    crate::proto_panel::prototype(app, ui);
}
fn inspect(app: &mut FigApp, ui: &mut Ui) {
    super::super::inspect::inspect(app, ui);
}
