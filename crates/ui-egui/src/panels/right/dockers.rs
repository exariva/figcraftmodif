//! Style 3 of the right panel: TraceDraw's dockers. A vertical strip of tabs (an icon on top, the
//! name running downwards) down the edge, the docker in front beside it with a title bar, and a +
//! under the tabs that opens more. (`docs/help/en/reference/dockers.md` in TraceDraw.)
//!
//! This file only lays the parts out and applies what they ask for; each part has its own file:
//!
//! - `registry.rs`: the dockers there are and what they draw. **To add a docker, edit only that file.**
//! - `saved.rs`: which are open and which is in front, kept between runs.
//! - `strip.rs`: the tab strip (slides when there are many tabs, icon turns into a close cross).
//! - `slide.rs`: the arithmetic of that sliding (no egui, tested).
//! - `front.rs`: the docker in front with its title bar and scrolling body.
//! - `plus.rs`: the + menu (add, remove, reset, panel style).
//! - `follow.rs`: a docker that comes to the front by itself when a tool is chosen.
//!
//! `plan/tracedraw-dockers.md` lists every TraceDraw docker and which ones FigCraft has.

mod effect_dockers;
mod follow;
mod front;
mod plus;
mod registry;
mod saved;
mod slide;
mod strip;
mod studio_dockers;
#[cfg(test)]
mod tests;

use egui::{CornerRadius, Rect, Sense, Ui, pos2, vec2};

use crate::FigApp;
use crate::theme::Tokens;
use saved::Saved;

/// Height of a docker's title bar.
const TITLE_H: f32 = 27.0;
/// Side of the + button, and the room it takes at the foot of the strip.
const PLUS_SIZE: f32 = 24.0;
const PLUS_H: f32 = PLUS_SIZE + 6.0;

/// What a part asks for during a frame; applied once at the end, so no part edits the layout while
/// another is reading it.
enum Act {
    /// Bring this (open) docker to the front.
    Front(String),
    /// Close this docker.
    Close(String),
    /// Open this docker and bring it to the front.
    Open(String),
    /// Back to the layout of a new install.
    Reset,
}

/// The strip and the content beside it inside `full` (the strip at the left when the panel is mirrored).
fn split(full: Rect, mirrored: bool) -> (Rect, Rect) {
    let w = strip::STRIP_W;
    if mirrored {
        (Rect::from_min_max(full.min, pos2(full.min.x + w, full.max.y)), Rect::from_min_max(pos2(full.min.x + w, full.min.y), full.max))
    } else {
        (Rect::from_min_max(pos2(full.max.x - w, full.min.y), full.max), Rect::from_min_max(full.min, pos2(full.max.x - w, full.max.y)))
    }
}

/// Draw the panel body (under the people / present / share bar): the docker in front, and the strip.
pub(super) fn body(app: &mut FigApp, ui: &mut Ui, allow_style_switch: bool) {
    let t = Tokens::get(ui.ctx());
    let defs = registry::registry();
    let mut saved = Saved::load(ui.ctx());
    let before = saved.clone();
    // Dockers no longer in FigCraft (an old saved layout) drop out; a tool may bring one forward.
    saved.normalize(&defs);
    follow::apply(app, ui.ctx(), &mut saved);

    let full = ui.available_rect_before_wrap();
    let mirrored = app.ui.mirrored;
    let is_stripe = app.ui.workspace.is_stripe();
    if is_stripe {
        ui.painter().rect_filled(full, CornerRadius::ZERO, t.bg);
    }
    let (strip_rect, mut content) = split(full, mirrored);
    ui.allocate_rect(full, Sense::hover());
    ui.painter().rect_filled(strip_rect, CornerRadius::ZERO, if is_stripe { t.panel } else { t.hover.gamma_multiply(0.4) });
    let line_x = if mirrored { strip_rect.max.x } else { strip_rect.min.x };
    ui.painter().vline(line_x, full.y_range(), egui::Stroke::new(1.0, t.border));

    if is_stripe {
        let card = content.shrink(6.0);
        ui.painter().rect_filled(card, CornerRadius::same(8), t.panel);
        ui.painter().rect_stroke(card, CornerRadius::same(8), egui::Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        content = card.shrink(2.0);
    }

    let mut acts: Vec<Act> = Vec::new();
    if let Some(d) = defs.iter().find(|d| d.id == saved.front) {
        front::show(app, ui, &t, content, d, saved.open.len() > 1, &mut acts);
    }
    // The tabs above, the + pinned at the foot so it stays in reach however many tabs there are.
    let tabs = Rect::from_min_max(pos2(strip_rect.min.x, strip_rect.min.y + 4.0), pos2(strip_rect.max.x, strip_rect.max.y - PLUS_H));
    strip::show(ui, &t, tabs, &defs, &saved, &mut acts);
    let plus_rect = Rect::from_min_size(pos2(strip_rect.min.x + 2.0, strip_rect.max.y - PLUS_H + 3.0), vec2(PLUS_SIZE, PLUS_SIZE));
    plus::show(ui, &t, plus_rect, &defs, &saved, allow_style_switch, &mut acts);

    for act in acts {
        match act {
            Act::Front(id) => saved.front = id,
            Act::Close(id) => saved.close(&id),
            Act::Open(id) => saved.show(&id),
            Act::Reset => saved = Saved::defaults(),
        }
    }
    saved.normalize(&defs);
    if saved != before {
        saved.save(ui.ctx());
    }
}
