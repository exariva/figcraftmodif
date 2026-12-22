//! The docker in front: a title bar (its name and a close cross), then its body in a scroll area.

use egui::{CornerRadius, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use super::registry::Docker;
use super::{Act, TITLE_H};
use crate::FigApp;
use crate::a11y::Tip;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::{Tokens, semibold};
use crate::widgets;

/// Draw docker `def` in `content`. `can_close`: false for the last open docker.
pub(super) fn show(app: &mut FigApp, ui: &mut Ui, t: &Tokens, content: Rect, def: &Docker, can_close: bool, acts: &mut Vec<Act>) {
    let title = Rect::from_min_size(content.min, vec2(content.width(), TITLE_H));
    ui.painter().text(pos2(title.min.x + widgets::PAD, title.center().y), egui::Align2::LEFT_CENTER, def.label, semibold(11.0), t.text);
    ui.painter().hline(title.x_range(), title.max.y, egui::Stroke::new(1.0, t.border));
    let x = Rect::from_center_size(pos2(title.max.x - 16.0, title.center().y), vec2(20.0, 20.0));
    let resp = ui.interact(x, ui.scope_id().with("docker_close"), Sense::click()).tip(tr("Hide this panel"));
    if resp.hovered() {
        ui.painter().rect_filled(x, CornerRadius::same(5), t.hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(x.center(), vec2(10.0, 10.0)), Icon::Close, t.icon_secondary);
    if resp.clicked() && can_close {
        acts.push(Act::Close(def.id.to_string()));
    }
    let area = Rect::from_min_max(pos2(content.min.x, title.max.y + 1.0), content.max);
    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
        egui::ScrollArea::vertical().id_salt("dockers_body").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            (def.draw)(app, ui);
            ui.add_space(80.0);
            crate::a11y::scroll_focus(&mut app.ui.nav, ui);
        });
    });
}
