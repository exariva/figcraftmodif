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
        Docker { id: "blur", label: tr("Blur"), icon: Icon::Blur, draw: blur },
        Docker { id: "text", label: tr("Typography"), icon: Icon::Text, draw: text },
        Docker { id: "export", label: tr("Export"), icon: Icon::Export, draw: export },
        Docker { id: "comments", label: tr("Comments"), icon: Icon::Comment, draw: comments },
        Docker { id: "prototype", label: tr("Prototype"), icon: Icon::Prototype, draw: prototype },
        Docker { id: "inspect", label: tr("Inspect"), icon: Icon::Code, draw: inspect },
        Docker { id: "align", label: tr("Align"), icon: Icon::AlignLeft, draw: super::studio_dockers::align },
        Docker { id: "shaping", label: tr("Shaping"), icon: Icon::Boolean, draw: super::studio_dockers::shaping },
        Docker { id: "swatches", label: tr("Swatches"), icon: Icon::Swatches, draw: super::studio_dockers::swatches },
        Docker { id: "select", label: tr("Select same"), icon: Icon::SelectColor, draw: super::studio_dockers::select_same },
        Docker { id: "repeat", label: tr("Repeat"), icon: Icon::LayoutGrid, draw: super::studio_dockers::repeat },
        Docker { id: "contour", label: tr("Contour"), icon: Icon::CornerRadius, draw: super::studio_dockers::contour },
        Docker { id: "pages", label: tr("Pages"), icon: Icon::Page, draw: super::studio_dockers::pages },
        Docker { id: "vector", label: tr("Vector"), icon: Icon::Vector, draw: super::studio_dockers::vector_ops },
        Docker { id: "guides", label: tr("Guides"), icon: Icon::Grid, draw: super::studio_dockers::guides },
        Docker { id: "hints", label: tr("Hints"), icon: Icon::Help, draw: super::studio_dockers::hints },
        Docker { id: "transform", label: tr("Transform"), icon: Icon::Rotate, draw: super::studio_dockers::transform },
        Docker { id: "cleanup", label: tr("Cleanup"), icon: Icon::Check, draw: super::studio_dockers::cleanup },
        Docker { id: "type_ops", label: tr("Type Ops"), icon: Icon::Text, draw: super::studio_dockers::type_ops },
        Docker { id: "block_shadow", label: tr("Block Shadow"), icon: Icon::BlockShadow, draw: super::studio_dockers::block_shadow },
        Docker { id: "components", label: tr("Components"), icon: Icon::Component, draw: super::studio_dockers::components },
        Docker { id: "find", label: tr("Find & Select"), icon: Icon::Search, draw: super::studio_dockers::find_select },
        Docker { id: "generate", label: tr("Generators"), icon: Icon::Star, draw: super::studio_dockers::generators },
        Docker { id: "image_ops", label: tr("Trace & Image"), icon: Icon::Image, draw: super::studio_dockers::image_ops },
        Docker { id: "styles_vars", label: tr("Styles & Vars"), icon: Icon::Variable, draw: super::studio_dockers::styles_vars },
        Docker { id: "dev_review", label: tr("Dev & Sections"), icon: Icon::Code, draw: super::studio_dockers::dev_review },
        Docker { id: "assets", label: tr("Assets"), icon: Icon::Component, draw: super::studio_dockers::assets },
        Docker { id: "icons", label: tr("Icons"), icon: Icon::Star, draw: super::studio_dockers::icons_docker },
        Docker { id: "presets", label: tr("Frame Presets"), icon: Icon::Frame, draw: super::studio_dockers::frame_presets },
        Docker { id: "versions", label: tr("History"), icon: Icon::Clock, draw: super::studio_dockers::versions },
        Docker { id: "autolayout", label: tr("Auto Layout"), icon: Icon::LayoutGrid, draw: super::studio_dockers::autolayout },
        Docker { id: "motion", label: tr("Motion"), icon: Icon::Play, draw: super::studio_dockers::motion },
        Docker { id: "board_tools", label: tr("Facilitation"), icon: Icon::Timer, draw: super::studio_dockers::board_tools },
        Docker { id: "live", label: tr("Live effects"), icon: Icon::Effects, draw: super::effect_dockers::live_effects },
        Docker { id: "fitpath", label: tr("Fit to path"), icon: Icon::Vector, draw: super::effect_dockers::fit_path },
        Docker { id: "perspective", label: tr("Perspective"), icon: Icon::Perspective, draw: super::effect_dockers::perspective },
    ]
}

/// The dockers that are open the first time.
pub(super) const DEFAULT_OPEN: [&str; 6] = ["properties", "layout", "align", "shaping", "fill", "stroke"];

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
/// The Blur docker (task T30, cl8): the Blur FX of the selection (`panels/blur_fx_panel.rs`).
fn blur(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_blur);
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
