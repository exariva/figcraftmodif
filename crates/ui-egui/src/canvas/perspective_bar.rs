//! The Perspective bar: while `ToolId::Perspective` is active, floats above the bottom toolbar with
//! the plane's Edge (Top, Bottom, Left, Right), Amount and Slide, and Reset and Release. The values
//! act on the selection, worked out from its original geometry, so changing one again never stacks on
//! the last change; dragging a corner on the canvas gives the same effect by hand. Reset puts the
//! original back; Release keeps the result and forgets the original.

use egui::{CornerRadius, Id, Rect, Sense, Ui, pos2, vec2};
use figcraft_engine::ToolId;
use serde_json::json;

use crate::FigApp;
use crate::a11y::{self, Region};
use crate::board_bar::{GAP, bar, divider, place};
use crate::i18n::tr;
use crate::theme::Tokens;
use crate::widgets;

const HEIGHT: f32 = 40.0;
const CELL: f32 = 28.0;
const CHIP_W: f32 = 52.0;

pub(crate) fn show(app: &mut FigApp, ui: &Ui, pill: Rect) {
    if app.session.tool.tool != ToolId::Perspective || app.ui.tool_flyout.is_some() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let key = Id::unique("perspective_bar_values");
    // Edge (0 top .. 3 right), Amount and Slide in percent: kept between frames.
    let (mut edge, mut amount, mut slide) = ui.ctx().data(|d| d.get_temp::<(usize, f64, f64)>(key)).unwrap_or((0, 25.0, 0.0));
    let has_selection = !app.session.selection().is_empty();

    // Layout: [Top Bottom Left Right] | Amount [..] Slide [..] | Reset Release
    let width = 16.0 + 4.0 * (CHIP_W + GAP) + 12.0 + (48.0 + 56.0 + GAP) + (40.0 + 56.0 + GAP) + 12.0 + (52.0 + GAP) + (64.0 + GAP);
    let size = vec2(width, HEIGHT);
    let at = pos2(place(pill, size, app.canvas.rect).x, pill.min.y - 8.0 - size.y);

    egui::Area::new(Id::unique("perspective_bar")).fixed_pos(at).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        let rect = bar(ui, size, &t);
        a11y::area(&mut app.ui.nav, Region::Toolbar, rect);
        let cy = rect.center().y;
        let mut x = rect.min.x + 8.0;
        // Set when a value changed: Some(true) when the change is final (a click or a typed value).
        let mut changed: Option<bool> = None;

        for (i, label) in [tr("Top"), tr("Bottom"), tr("Left"), tr("Right")].into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(CHIP_W, CELL));
            let resp = ui.interact(r, ui.scope_id().with(("persp_edge", i)), Sense::click()).on_hover_text(label);
            let on = edge == i;
            a11y::toggle(&resp, label, on);
            if on {
                ui.painter().rect_filled(r, CornerRadius::same(6), t.accent);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
            }
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, crate::theme::regular(11.5), if on { t.accent_on } else { t.text });
            if resp.clicked() {
                edge = i;
                changed = Some(true);
            }
            x += CHIP_W + GAP;
        }

        x = divider(ui, &t, x - GAP, cy);
        for (label, value, range, field, label_w) in
            [(tr("Amount"), &mut amount, (0.0, 95.0), "persp_amount", 48.0), (tr("Slide"), &mut slide, (-100.0, 100.0), "persp_slide", 40.0)]
        {
            ui.painter().text(pos2(x, cy), egui::Align2::LEFT_CENTER, label, crate::theme::regular(11.0), t.text);
            let fr = Rect::from_min_size(pos2(x + label_w, cy - 12.0), vec2(56.0, 24.0));
            let resp = ui
                .scope_builder(egui::UiBuilder::new().max_rect(fr), |ui| {
                    widgets::number_field(ui, Id::unique(field), widgets::Lead::None, Some(*value), "%", 56.0, 1.0)
                })
                .inner;
            if let Some(edit) = resp {
                let (v, done) = match edit {
                    widgets::FieldEdit::Set(v) => (v, true),
                    widgets::FieldEdit::Scrub(v, done) => (v, done),
                };
                *value = v.clamp(range.0, range.1);
                changed = Some(done);
            }
            x += label_w + 56.0 + GAP;
        }

        x = divider(ui, &t, x - GAP, cy);
        let mut action_btn = |w: f32, label: &str| {
            let r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(w, CELL));
            let resp = ui.interact(r, ui.scope_id().with(("persp_act", label)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
            }
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, crate::theme::regular(11.5), t.text);
            x += w + GAP;
            resp.clicked()
        };
        let (reset, release) = (action_btn(52.0, tr("Reset")), action_btn(64.0, tr("Release")));

        if let Some(done) = changed
            && has_selection
        {
            let _ = app.session.perspective_params(edge, amount, slide, done);
        }
        if reset {
            app.run("vector.perspectiveReset", json!({}));
        }
        if release {
            app.run("vector.perspectiveRelease", json!({}));
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(key, (edge, amount, slide)));
}
