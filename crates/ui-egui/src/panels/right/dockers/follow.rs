//! Dockers that come to the front by themselves when a tool is chosen, so the panel that belongs to a
//! tool is there without a hunt through the tabs. It happens once, when the tool is chosen (not on
//! every frame), so the user can still switch to another docker.
//!
//! Which docker a tool wants is in the one table of tool panels, `right/tool_panels.rs` (its `docker`
//! field); add a tool there.

use egui::{Context, Id};

use super::super::tool_panels;
use super::saved::Saved;
use crate::FigApp;

/// The docker the current tool wants in front, if any.
pub(super) fn wanted(app: &FigApp) -> Option<&'static str> {
    tool_panels::docker_wanted(app)
}

/// Bring the docker a newly chosen tool wants to the front (opening it if it is closed).
pub(super) fn apply(app: &FigApp, ctx: &Context, saved: &mut Saved) {
    let id = Id::unique("docker_tool_follow");
    let now = wanted(app).unwrap_or("").to_string();
    let was: String = ctx.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
    if now != was {
        if !now.is_empty() {
            saved.show(&now);
        }
        ctx.data_mut(|d| d.insert_temp(id, now));
    }
}
