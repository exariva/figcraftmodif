//! The Extend bar: while `ToolId::ExtendPath` is active, floats above the bottom toolbar with the three
//! ways the tool carries an open end on (Straight, Stretch curve, Arc; E steps through them) and a line
//! that says what to do next: point at an open end, or drag it. A click on a mode runs
//! `tool.extendMode`, which the Extend in vector edit mode shares.

use egui::{CornerRadius, Id, Rect, Sense, Ui, pos2, vec2};
use figcraft_engine::ToolId;
use serde_json::json;

use crate::FigApp;
use crate::a11y::{self, Region};
use crate::board_bar::{GAP, bar, divider, place};
use crate::i18n::{tr, tr_noop};
use crate::theme::Tokens;

const HEIGHT: f32 = 40.0;
const CELL: f32 = 28.0;
const HINT_W: f32 = 250.0;

/// The modes in turn: the id `tool.extendMode` takes, the label, and the width of its chip.
const MODES: [(&str, &str, f32); 3] =
    [("straight", tr_noop("Straight"), 68.0), ("bezier", tr_noop("Stretch curve"), 100.0), ("arc", tr_noop("Arc"), 48.0)];

pub(crate) fn show(app: &mut FigApp, ui: &Ui, pill: Rect) {
    if app.session.tool.tool != ToolId::ExtendPath || app.ui.tool_flyout.is_some() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let current = app.session.extend_mode_id();
    // The tool marks the open end under the pointer: with one marked, a press picks it up.
    let over_end = !app.session.tool.overlay.markers.is_empty();

    // Layout: [Straight Stretch curve Arc] | hint
    let chips: f32 = MODES.iter().map(|m| m.2 + GAP).sum();
    let size = vec2(16.0 + chips + 12.0 + HINT_W, HEIGHT);
    let at = pos2(place(pill, size, app.canvas.rect).x, pill.min.y - 8.0 - size.y);

    let mut chosen: Option<&str> = None;
    egui::Area::new(Id::unique("extend_bar")).fixed_pos(at).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        let rect = bar(ui, size, &t);
        a11y::area(&mut app.ui.nav, Region::Toolbar, rect);
        let cy = rect.center().y;
        let mut x = rect.min.x + 8.0;
        for (i, (id, label, w)) in MODES.iter().enumerate() {
            let label = tr(label);
            let r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(*w, CELL));
            let resp = ui.interact(r, ui.scope_id().with(("extend_mode", i)), Sense::click()).on_hover_text(format!("{label} (E)"));
            let on = current == *id;
            a11y::toggle(&resp, label, on);
            if on {
                ui.painter().rect_filled(r, CornerRadius::same(6), t.accent);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
            }
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, crate::theme::regular(11.5), if on { t.accent_on } else { t.text });
            if resp.clicked() {
                chosen = Some(*id);
            }
            x += w + GAP;
        }
        x = divider(ui, &t, x - GAP, cy);
        let hint = if over_end { tr("Drag the open end to extend it") } else { tr("Point at the open end of a path") };
        ui.painter().text(pos2(x, cy), egui::Align2::LEFT_CENTER, hint, crate::theme::regular(11.0), t.text);
    });
    if let Some(mode) = chosen {
        app.run("tool.extendMode", json!({"mode": mode}));
    }
}
