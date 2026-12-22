//! The + under the tab strip: a menu with every docker (a tick while it is open), the reset of the
//! layout and the panel style.

use egui::{CornerRadius, Rect, Sense, Ui};

use super::super::{menu_check, menu_item, menu_popup, styles};
use super::registry::Docker;
use super::saved::Saved;
use super::{Act, PLUS_SIZE};
use crate::a11y::Tip;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::Tokens;
use crate::widgets;

/// Draw the + in `rect` (`PLUS_SIZE` square) and its menu; what is picked goes to `acts`.
pub(super) fn show(ui: &mut Ui, t: &Tokens, rect: Rect, defs: &[Docker], saved: &Saved, allow_style_switch: bool, acts: &mut Vec<Act>) {
    debug_assert!((rect.width() - PLUS_SIZE).abs() < 0.5);
    let resp = ui.interact(rect, ui.scope_id().with("docker_plus"), Sense::click()).tip(tr("Add or remove panels"));
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(5), t.hover);
    }
    icons::paint(ui.painter(), widgets::icon_glyph_rect(rect), Icon::Plus, t.icon);
    menu_popup(&resp).width(220.0).show(|ui| {
        for d in defs {
            let on = saved.is_open(d.id);
            if on && saved.open.len() <= 1 {
                continue; // the last one stays
            }
            if menu_check(ui, on, d.label, "") {
                acts.push(if on { Act::Close(d.id.to_string()) } else { Act::Open(d.id.to_string()) });
            }
        }
        ui.separator();
        if menu_item(ui, tr("Reset panel layout"), "") {
            acts.push(Act::Reset);
            ui.close();
        }
        if allow_style_switch {
            ui.separator();
            styles::menu_items(ui);
        }
    });
}
