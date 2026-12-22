//! Which panel belongs to which tool: ONE table, read by every right-panel style (Classic, Tabs and
//! Dockers), so a tool's panel shows the same everywhere and nobody wires it into three places by
//! hand (the Scale hook used to exist twice, the Variable width section once, and the Tabs style missed it).
//!
//! ADD A TOOL'S PANEL: write its draw function here (a thin adapter over the panel's own module)
//! and add one line to [`PANELS`].
//!
//! - `Kind::Whole`: the panel replaces the whole Design panel while the tool is chosen (the Comment
//!   and Frame tools).
//! - `Kind::Section`: a section drawn above the layer's position fields, with a separator under it
//!   (Scale, Variable width); `empty` is a note shown when nothing is selected.
//! - `docker`: the docker (id in `dockers/registry.rs`) that comes to the front when the tool is chosen.

use egui::Ui;
use figcraft_doc::{Document, NodeId};
use figcraft_engine::ToolId;
use figcraft_engine::vectoredit::VTool;
use std::sync::Arc;

use super::width_panel;
use crate::FigApp;

/// What a section is drawn for: the document the panel shows and the selection.
pub(super) struct Cx<'a> {
    pub shown: &'a Arc<Document>,
    pub sel: &'a [NodeId],
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    /// Replaces the whole Design panel (on every tab when `any_tab`, else on the Design tab only).
    Whole { draw: fn(&mut FigApp, &mut Ui), any_tab: bool },
    /// A section above the layer's position fields; `empty` is shown instead when nothing is selected.
    Section { draw: fn(&mut FigApp, &mut Ui, &Cx<'_>), empty: Option<fn(&Ui)> },
    /// No section in the Design panel: the tool has a docker of its own (the Blur tool), which the
    /// Dockers style brings forward when the tool is chosen (the `docker` field).
    DockerOnly,
}

/// One tool's panel.
pub(super) struct ToolPanel {
    /// Stable name (for tests and logs).
    pub id: &'static str,
    /// Whether the tool this panel belongs to is the one chosen now.
    pub when: fn(&FigApp) -> bool,
    pub kind: Kind,
    /// The docker that comes to the front when the tool is chosen, if any.
    pub docker: Option<&'static str>,
}

/// The table. The first panel whose `when` holds decides the docker.
pub(super) static PANELS: [ToolPanel; 5] = [
    ToolPanel { id: "comment", when: is_comment, kind: Kind::Whole { draw: comments, any_tab: true }, docker: Some("comments") },
    ToolPanel { id: "frame", when: is_frame, kind: Kind::Whole { draw: frame, any_tab: false }, docker: None },
    ToolPanel {
        id: "scale",
        when: is_scale,
        kind: Kind::Section { draw: scale, empty: Some(crate::scale_panel::note_no_selection) },
        docker: Some("properties"),
    },
    ToolPanel { id: "width", when: is_width, kind: Kind::Section { draw: width, empty: None }, docker: Some("properties") },
    ToolPanel { id: "blur", when: is_blur, kind: Kind::DockerOnly, docker: Some("blur") },
];

fn is_comment(app: &FigApp) -> bool {
    app.session.tool.tool == ToolId::Comment
}

fn is_frame(app: &FigApp) -> bool {
    app.session.tool.tool == ToolId::Frame
}

/// The Scale tool, except while a vector's points are being edited.
fn is_scale(app: &FigApp) -> bool {
    app.session.tool.tool == ToolId::Scale && app.session.ds().is_ok_and(|ds| ds.vector_edit.is_none())
}

/// The Blur tool (task T30). Compared by its id so this file builds before the tool is hooked in.
fn is_blur(app: &FigApp) -> bool {
    app.session.tool.tool.id() == "blur"
}

/// The Variable width tool: a tool of vector edit mode, not a toolbar tool.
fn is_width(app: &FigApp) -> bool {
    app.session.ds().is_ok_and(|ds| ds.vector_edit.as_ref().is_some_and(|ve| ve.tool == VTool::Width))
}

fn comments(app: &mut FigApp, ui: &mut Ui) {
    crate::comments::panel(app, ui);
}

fn frame(app: &mut FigApp, ui: &mut Ui) {
    crate::frame_presets::panel(app, ui);
}

fn scale(app: &mut FigApp, ui: &mut Ui, cx: &Cx<'_>) {
    crate::scale_panel::section(app, ui, cx.shown, cx.sel);
}

fn width(app: &mut FigApp, ui: &mut Ui, cx: &Cx<'_>) {
    let Some(ve) = app.session.ds().ok().and_then(|ds| ds.vector_edit.clone()) else { return };
    width_panel::section(app, ui, cx.shown, &ve);
}

/// The panel that replaces the whole Design panel for the tool chosen, if any. `design_tab`: the
/// Design tab is the one showing (a panel with `any_tab` replaces every tab).
pub(super) fn whole(app: &FigApp, design_tab: bool) -> Option<fn(&mut FigApp, &mut Ui)> {
    PANELS.iter().find_map(|p| match p.kind {
        Kind::Whole { draw, any_tab } if (any_tab || design_tab) && (p.when)(app) => Some(draw),
        _ => None,
    })
}

/// Draw the sections of the tool chosen; true when one was drawn (the caller adds the separator).
pub(super) fn sections(app: &mut FigApp, ui: &mut Ui, cx: &Cx<'_>) -> bool {
    let mut drew = false;
    for p in &PANELS {
        if let Kind::Section { draw, .. } = p.kind
            && (p.when)(app)
        {
            draw(app, ui, cx);
            drew = true;
        }
    }
    drew
}

/// Notes for the tool chosen when nothing is selected.
pub(super) fn no_selection(app: &FigApp, ui: &mut Ui) {
    for p in &PANELS {
        if let Kind::Section { empty: Some(note), .. } = p.kind
            && (p.when)(app)
        {
            note(ui);
        }
    }
}

/// The docker the tool chosen wants in front, if any.
pub(super) fn docker_wanted(app: &FigApp) -> Option<&'static str> {
    PANELS.iter().find(|p| (p.when)(app)).and_then(|p| p.docker)
}
