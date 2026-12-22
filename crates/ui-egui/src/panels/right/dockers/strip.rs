//! The vertical strip of docker tabs (an icon on top, the name running downwards), like TraceDraw's
//! and CorelDRAW's.
//!
//! - More tabs than room: the column slides. Arrows at its ends step one tab, the mouse wheel over it
//!   slides it, and a tab that comes to the front is brought into view.
//! - The icon of a tab turns into a close cross while the pointer is over the tab (the name stays);
//!   the cross has its own hover. Click the cross or middle-click the tab to close it; the last open
//!   docker has no cross.
//! - Tabs are drawn and hit inside the visible part only.
//!
//! The arithmetic is in `slide.rs`. This file only draws and reads the pointer; what happened goes to
//! `acts`.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use egui::{CornerRadius, CursorIcon, Galley, Id, Rect, Sense, Shape, Ui, pos2, vec2};

use super::registry::Docker;
use super::saved::Saved;
use super::{Act, slide};
use crate::a11y::Tip;
use crate::i18n::tr;
use crate::icons;
use crate::theme::{Tokens, semibold};

/// Width of the strip.
pub(super) const STRIP_W: f32 = 28.0;
/// Height of each arrow (shown only when the tabs do not fit).
const ARROW_H: f32 = 16.0;
/// The slot of the icon, which is also the slot of the close cross.
const SLOT: f32 = 16.0;
/// Room above the icon, between the icon and the name, and below the name.
const PAD_TOP: f32 = 8.0;
const ICON_GAP: f32 = 6.0;
const PAD_BOTTOM: f32 = 10.0;
/// How long the slide takes (seconds).
const GLIDE: f32 = 0.12;

/// Draw the tabs of the open dockers in `view` (the strip without its + at the bottom).
pub(super) fn show(ui: &mut Ui, t: &Tokens, view: Rect, defs: &[Docker], saved: &Saved, acts: &mut Vec<Act>) {
    let tabs: Vec<(&Docker, Arc<Galley>)> = saved
        .open
        .iter()
        .filter_map(|id| defs.iter().find(|d| d.id == id))
        .map(|d| (d, ui.painter().layout_no_wrap(d.label.to_string(), semibold(11.0), t.text)))
        .collect();
    let heights: Vec<f32> = tabs.iter().map(|(_, g)| PAD_TOP + SLOT + ICON_GAP + g.size().x + PAD_BOTTOM).collect();
    let (items, content) = slide::layout(&heights);
    let overflow = content > view.height();
    let port = if overflow { Rect::from_min_max(view.min + vec2(0.0, ARROW_H), view.max - vec2(0.0, ARROW_H)) } else { view };
    let room = port.height();

    // Where the column is sliding to: kept between frames.
    let target_id = Id::unique("docker_strip_target");
    let front_id = Id::unique("docker_strip_front");
    let mut target: f32 = ui.ctx().data(|d| d.get_temp::<f32>(target_id)).unwrap_or(0.0);
    let last_front: String = ui.ctx().data(|d| d.get_temp::<String>(front_id)).unwrap_or_default();
    if last_front != saved.front {
        // A docker that came to the front is brought into view.
        if let Some(item) = tabs.iter().position(|(d, _)| d.id == saved.front).and_then(|k| items.get(k)) {
            target = slide::reveal(target, *item, room);
        }
        ui.ctx().data_mut(|d| d.insert_temp(front_id, saved.front.clone()));
    }
    if overflow {
        if ui.rect_contains_pointer(view) {
            target -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        let up = Rect::from_min_max(view.min, pos2(view.max.x, view.min.y + ARROW_H));
        let down = Rect::from_min_max(pos2(view.min.x, view.max.y - ARROW_H), view.max);
        if arrow(ui, t, up, true, target > 0.5) {
            target = slide::step(&items, target, room, false);
        }
        if arrow(ui, t, down, false, target < slide::max_offset(content, room) - 0.5) {
            target = slide::step(&items, target, room, true);
        }
    }
    target = slide::clamp(target, content, room);
    ui.ctx().data_mut(|d| d.insert_temp(target_id, target));
    let shown = ui.ctx().animate_value_with_time(Id::unique("docker_strip_shown"), target, GLIDE);

    let painter = ui.painter_at(port);
    let can_close = saved.open.len() > 1;
    for (k, (d, galley)) in tabs.into_iter().enumerate() {
        let Some(&(top, bottom)) = items.get(k) else { continue };
        let tab = Rect::from_min_size(pos2(view.min.x, port.min.y + top - shown), vec2(STRIP_W, bottom - top));
        let visible = tab.intersect(port);
        if visible.height() <= 1.0 {
            continue;
        }
        let active = d.id == saved.front;
        let resp = ui.interact(visible, ui.scope_id().with(("docker_tab", d.id)), Sense::click());
        let slot = Rect::from_center_size(pos2(tab.center().x, tab.min.y + PAD_TOP + SLOT / 2.0), vec2(SLOT, SLOT));
        let cross = can_close && resp.hovered();
        let over_cross = cross && resp.hover_pos().is_some_and(|p| slot.expand(3.0).contains(p));

        if active {
            painter.rect_filled(tab.shrink2(vec2(2.0, 0.0)), CornerRadius::same(4), t.hover);
        } else if resp.hovered() {
            painter.rect_filled(tab.shrink2(vec2(2.0, 0.0)), CornerRadius::same(4), t.hover.gamma_multiply(0.6));
        }
        // The icon, or the close cross while the pointer is over the tab (with its own hover).
        if cross {
            if over_cross {
                painter.rect_filled(slot.expand(1.0), CornerRadius::same(4), t.border.gamma_multiply(0.6));
            }
            icons::paint(&painter, slot.shrink(3.0), icons::Icon::Close, t.icon);
        } else {
            icons::paint(&painter, slot, d.icon, if active { t.icon } else { t.icon_secondary });
        }
        // The name, running downwards; it stays while the cross shows.
        let at = pos2(tab.center().x + galley.size().y / 2.0, tab.min.y + PAD_TOP + SLOT + ICON_GAP);
        painter.add(egui::epaint::TextShape::new(at, galley, if active { t.text } else { t.text_secondary }).with_angle(FRAC_PI_2));

        let resp = resp.tip(if over_cross { tr("Close") } else { d.label });
        crate::a11y::tab(&resp, d.label, active);
        if over_cross {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            acts.push(if over_cross { Act::Close(d.id.to_string()) } else { Act::Front(d.id.to_string()) });
        } else if can_close && resp.middle_clicked() {
            acts.push(Act::Close(d.id.to_string()));
        }
    }
}

/// An arrow at an end of the sliding column; true when it was clicked (and can still go that way).
fn arrow(ui: &mut Ui, t: &Tokens, rect: Rect, up: bool, enabled: bool) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(("docker_arrow", up)), Sense::click());
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect.shrink2(vec2(2.0, 1.0)), CornerRadius::same(3), t.hover);
    }
    let (c, w, h) = (rect.center(), 4.0, 2.5);
    let points = if up {
        vec![pos2(c.x - w, c.y + h), pos2(c.x + w, c.y + h), pos2(c.x, c.y - h)]
    } else {
        vec![pos2(c.x - w, c.y - h), pos2(c.x + w, c.y - h), pos2(c.x, c.y + h)]
    };
    let color = if enabled { t.icon } else { t.icon_secondary.gamma_multiply(0.4) };
    ui.painter().add(Shape::convex_polygon(points, color, egui::Stroke::NONE));
    enabled && resp.clicked()
}
