//! The gradient bar: while `ToolId::Gradient` is active, floats above the bottom toolbar with
//! Fill/Stroke target, Linear/Radial/Angular/Diamond type, selected stop colour, Flip, Rotate 90°
//! and Remove stop.

use egui::{CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use figcraft_color::{Gradient, GradientEasing, GradientKind, Paint, SpreadMode};
use figcraft_doc::{MaskPart, MaskTarget};
use figcraft_engine::ToolId;

use crate::FigApp;
use crate::a11y::{self, Region};
use crate::board_bar::{GAP, bar, divider, place};
use crate::colorpicker::PickerTarget;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::Tokens;
use crate::toolbar::tool_cell;
use crate::widgets;
use serde_json::json;

const HEIGHT: f32 = 40.0;
const CELL: f32 = 28.0;

pub(crate) fn show(app: &mut FigApp, ui: &Ui, pill: Rect) {
    let tool = app.session.tool.tool;
    if !matches!(tool, ToolId::Gradient | ToolId::Transparency) || app.ui.tool_flyout.is_some() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let active = app.session.active_gradient();
    let active_kind = active.as_ref().map(|(_, _, _, g)| g.kind).unwrap_or(app.session.tool.gradient.kind);
    let fills_target = app.session.tool.gradient.fills;

    // Layout: [Fill/Stroke or + / -] | [Linear Radial Angular Diamond Freeform] | [Aspect] | [Spread] | [Easing] | [Stop controls]
    let target_w = if tool == ToolId::Transparency { 4.0 * CELL + 3.0 * GAP + 28.0 } else { 2.0 * 44.0 + GAP };
    let kinds_w = 5.0 * CELL + 4.0 * GAP + 12.0 + CELL;
    let spread_w = if tool == ToolId::Gradient && active.is_some() { 12.0 + 96.0 + GAP } else { 0.0 };
    let ease_w = if tool == ToolId::Gradient && active.is_some() { 12.0 + 96.0 + GAP } else { 0.0 };
    let opacity_w = if tool == ToolId::Transparency { 48.0 + 56.0 + GAP + 110.0 + GAP } else { 0.0 };
    // Apply to: a divider, the caption and the three chips (All, Fill, Stroke).
    let apply_w = if tool == ToolId::Transparency { 12.0 + 52.0 + 32.0 + 34.0 + 50.0 + 56.0 + 4.0 * GAP } else { 0.0 };
    let stop_w = if let Some((_, _, _, g)) = &active {
        let rem = if g.stops.len() > 2 { 56.0 + GAP } else { 0.0 };
        let extra = if tool == ToolId::Transparency { 56.0 + GAP + 44.0 + GAP } else { CELL + GAP };
        let shape_w = (if g.kind == GradientKind::Freeform { 0.0 } else { 36.0 + 56.0 + GAP + 52.0 + GAP })
            + (if matches!(g.kind, GradientKind::Radial | GradientKind::Diamond | GradientKind::Angular) { 52.0 + GAP } else { 0.0 });
        extra + shape_w + 40.0 + GAP + 68.0 + rem + 12.0
    } else {
        0.0
    };
    let width = 16.0 + target_w + apply_w + opacity_w + 12.0 + kinds_w + spread_w + ease_w + stop_w;
    let size = vec2(width, HEIGHT);
    let at = pos2(place(pill, size, app.canvas.rect).x, pill.min.y - 8.0 - size.y);

    egui::Area::new(Id::unique("gradient_bar")).fixed_pos(at).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        let rect = bar(ui, size, &t);
        a11y::area(&mut app.ui.nav, Region::Toolbar, rect);
        let cy = rect.center().y;
        let mut x = rect.min.x + 8.0;

        if tool == ToolId::Transparency {
            // Multiple non-destructive transparency handles: + Add, - Remove, and index.
            let (count, cur_idx, sel_id) = app
                .session
                .selection()
                .first()
                .and_then(|id| {
                    app.session.doc().ok().and_then(|d| d.node(*id)).map(|n| (n.transparency.len(), app.session.tool.gradient.paint_index, Some(*id)))
                })
                .unwrap_or((0, 0, None));
            let add_r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(CELL, CELL));
            if ui.interact(add_r, ui.scope_id().with("trans_add"), Sense::click()).on_hover_text(tr("Add transparency handle")).clicked()
                && let Some(id) = sel_id
            {
                let _ = app.session.begin_interaction("Add transparency handle");
                let kind = app.session.tool.gradient.kind;
                let target = app.session.tool.gradient.mask_target;
                let mut new_idx = None;
                if let Ok(doc) = app.session.doc_mut()
                    && let Ok(n) = doc.get_mut(id)
                {
                    n.transparency.push(Gradient::default_for(kind, figcraft_color::Color::WHITE));
                    new_idx = Some(n.transparency.len() - 1);
                    n.set_mask_target(n.transparency.len() - 1, target);
                }
                if let Some(i) = new_idx {
                    app.session.tool.gradient.paint_index = i;
                }
                if let Ok(ds) = app.session.ds_mut() {
                    ds.revision += 1;
                }
                let _ = app.session.commit_interaction();
            }
            ui.painter().text(add_r.center(), egui::Align2::CENTER_CENTER, "+", crate::theme::regular(14.0), t.text);
            x += CELL + GAP;

            let rem_r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(CELL, CELL));
            if count > 0
                && ui.interact(rem_r, ui.scope_id().with("trans_rem"), Sense::click()).on_hover_text(tr("Remove transparency handle")).clicked()
                && let Some(id) = sel_id
            {
                let _ = app.session.begin_interaction("Remove transparency handle");
                if let Ok(doc) = app.session.doc_mut()
                    && let Ok(n) = doc.get_mut(id)
                    && cur_idx < n.transparency.len()
                {
                    n.remove_mask(cur_idx);
                    app.session.tool.gradient.paint_index = cur_idx.saturating_sub(1);
                }
                if let Ok(ds) = app.session.ds_mut() {
                    ds.revision += 1;
                }
                let _ = app.session.commit_interaction();
            }
            ui.painter().text(
                rem_r.center(),
                egui::Align2::CENTER_CENTER,
                "-",
                crate::theme::regular(14.0),
                if count > 0 { t.text } else { t.text_secondary },
            );
            x += CELL + GAP;

            // Step through the layer's transparency handles one by one: previous, index, next.
            let prev_r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(CELL, CELL));
            if count > 1
                && ui.interact(prev_r, ui.scope_id().with("trans_prev"), Sense::click()).on_hover_text(tr("Previous transparency handle")).clicked()
            {
                app.session.tool.gradient.paint_index = cur_idx.min(count - 1).saturating_sub(1);
                app.session.tool.gradient.selected_stop = 0;
            }
            ui.painter().text(
                prev_r.center(),
                egui::Align2::CENTER_CENTER,
                "‹",
                crate::theme::regular(14.0),
                if count > 1 { t.text } else { t.text_secondary },
            );
            x += CELL + GAP;

            let idx_r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(28.0, CELL));
            let label = if count > 0 { format!("{}/{}", cur_idx.min(count - 1) + 1, count) } else { "0/0".into() };
            ui.painter().text(idx_r.center(), egui::Align2::CENTER_CENTER, label, crate::theme::regular(11.0), t.text_secondary);
            x += 28.0 + GAP;

            let next_r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(CELL, CELL));
            if count > 1
                && ui.interact(next_r, ui.scope_id().with("trans_next"), Sense::click()).on_hover_text(tr("Next transparency handle")).clicked()
            {
                app.session.tool.gradient.paint_index = (cur_idx.min(count - 1) + 1).min(count - 1);
                app.session.tool.gradient.selected_stop = 0;
            }
            ui.painter().text(
                next_r.center(),
                egui::Align2::CENTER_CENTER,
                "›",
                crate::theme::regular(14.0),
                if count > 1 { t.text } else { t.text_secondary },
            );
            x += CELL + GAP;

            // Apply to: what the mask being edited fades (new masks fade the same). All is the whole layer; Fill,
            // Stroke and Effects (the shadows it casts) are parts, each switched on or off, so any mix works.
            x = divider(ui, &t, x - GAP, cy);
            ui.painter().text(pos2(x, cy), egui::Align2::LEFT_CENTER, tr("Apply to"), crate::theme::regular(11.0), t.text);
            x += 52.0;
            let applies = app.session.transparency_target();
            let chips = [
                (None, tr("All"), 32.0),
                (Some(MaskPart::Fill), tr("Fill"), 34.0),
                (Some(MaskPart::Stroke), tr("Stroke"), 50.0),
                (Some(MaskPart::Effects), tr("Effects"), 56.0),
            ];
            for (part, label, w) in chips {
                let r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(w, CELL));
                let on = part.map_or(applies.is_all(), |p| applies.is_part(p));
                let resp = ui.interact(r, ui.scope_id().with(("trans_apply", label)), Sense::click()).on_hover_text(tr("Apply transparency to"));
                a11y::toggle(&resp, label, on);
                if on {
                    ui.painter().rect_filled(r, CornerRadius::same(6), t.accent);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
                }
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, crate::theme::regular(11.5), if on { t.accent_on } else { t.text });
                if resp.clicked() {
                    let next = part.map_or(MaskTarget::All, |p| applies.toggled(p));
                    app.run("tool.transparencyTarget", json!({"target": next.id()}));
                }
                x += w + GAP;
            }

            // The layer's own opacity, as TraceDraw's Uniform transparency: it works with or without a mask.
            if let Some(id) = sel_id
                && let Some(op) = app.session.doc().ok().and_then(|d| d.node(id)).map(|n| (f64::from(n.opacity) * 100.0).round())
            {
                ui.painter().text(pos2(x, cy), egui::Align2::LEFT_CENTER, tr("Opacity"), crate::theme::regular(11.0), t.text);
                let fr = Rect::from_min_size(pos2(x + 48.0, cy - 12.0), vec2(56.0, 24.0));
                let resp = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(fr), |ui| {
                        widgets::number_field(ui, Id::unique("trans_opacity"), widgets::Lead::None, Some(op), "%", 56.0, 1.0)
                    })
                    .inner;
                if let Some(edit) = resp {
                    let (v, done) = match edit {
                        widgets::FieldEdit::Set(v) => (v, true),
                        widgets::FieldEdit::Scrub(v, done) => (v, done),
                    };
                    let _ = app.session.begin_interaction("Edit opacity");
                    if let Ok(doc) = app.session.doc_mut()
                        && let Ok(n) = doc.get_mut(id)
                    {
                        n.opacity = (v.clamp(0.0, 100.0) / 100.0) as _;
                    }
                    if let Ok(ds) = app.session.ds_mut() {
                        ds.revision += 1;
                    }
                    if done {
                        let _ = app.session.commit_interaction();
                    }
                }
                x += 48.0 + 56.0 + GAP;
            }

            // Merge mode (TraceDraw's "Merge"): how the layer blends with what is behind it.
            if let Some(id) = sel_id
                && let Some(blend) = app.session.doc().ok().and_then(|d| d.node(id)).map(|n| n.blend)
            {
                let fr = Rect::from_min_size(pos2(x, cy - 12.0), vec2(110.0, 24.0));
                let resp = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(fr), |ui| widgets::dropdown(ui, tr(blend.label()), 110.0, Some(Icon::Blend)))
                    .inner
                    .on_hover_text(tr("Blend mode"));
                crate::right::menu_popup(&resp).width(200.0).show(|ui| {
                    if let Some(b) = crate::right::blend_menu(ui, true, |_| {}) {
                        let _ = app.session.execute("node.set", &json!({"ids": [id], "props": {"blend": b.label()}}));
                    }
                });
                x += 110.0 + GAP;
            }
        } else {
            // Fill / Stroke target buttons.
            for (is_fill, label) in [(true, tr("Fill")), (false, tr("Stroke"))] {
                let r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(44.0, CELL));
                let on = fills_target == is_fill;
                let resp = ui.interact(r, ui.scope_id().with(("grad_target", is_fill)), Sense::click()).on_hover_text(label);
                a11y::toggle(&resp, label, on);
                if on {
                    ui.painter().rect_filled(r, CornerRadius::same(6), t.accent);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
                }
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, crate::theme::regular(11.5), if on { t.accent_on } else { t.text });
                if resp.clicked() {
                    app.session.tool.gradient.fills = is_fill;
                }
                x += 44.0 + GAP;
            }
        }

        x = divider(ui, &t, x - GAP, cy);

        // Gradient kind buttons.
        let kinds = [
            (GradientKind::Linear, Icon::GradientLinear, tr("Linear")),
            (GradientKind::Radial, Icon::GradientRadial, tr("Radial")),
            (GradientKind::Angular, Icon::GradientAngular, tr("Angular")),
            (GradientKind::Diamond, Icon::GradientDiamond, tr("Diamond")),
            (GradientKind::Freeform, Icon::Dots, tr("Freeform")),
        ];
        for (kind, icon, label) in kinds {
            let r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(CELL, CELL));
            let on = active_kind == kind;
            let resp = tool_cell(ui, &t, r, ("grad_kind", label), icon, on, label);
            if resp.clicked() {
                app.session.tool.gradient.kind = kind;
                if let Some((id, fills, index, mut g)) = active.clone() {
                    g.kind = kind;
                    if tool == ToolId::Transparency {
                        g.orient_plain_mask();
                    }
                    if kind == GradientKind::Freeform {
                        g.ensure_freeform_points();
                    }
                    if kind != GradientKind::Freeform
                        && (kind == GradientKind::Linear || app.session.tool.gradient.lock_aspect)
                        && let Some(n) = app.session.doc().ok().and_then(|d| d.node(id))
                    {
                        g.square_linear_width(n.width, n.height);
                    }
                    let _ = app.session.begin_interaction("Change gradient type");
                    write_gradient(app, id, fills, index, g);
                    let _ = app.session.commit_interaction();
                }
            }
            x += CELL + GAP;
        }

        x = divider(ui, &t, x - GAP, cy);
        let aspect_on = app.session.tool.gradient.lock_aspect;
        let aspect_r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(CELL, CELL));
        let aspect_icon = if aspect_on { Icon::LinkOn } else { Icon::LinkOff };
        if tool_cell(ui, &t, aspect_r, "grad_aspect", aspect_icon, aspect_on, tr("Maintain aspect ratio")).clicked() {
            app.session.tool.gradient.lock_aspect = !aspect_on;
        }
        x += CELL + GAP;

        if tool == ToolId::Gradient
            && let Some((id, fills, index, mut g)) = active.clone()
        {
            x = divider(ui, &t, x - GAP, cy);
            let supported = matches!(g.kind, GradientKind::Linear | GradientKind::Radial);
            let spreads = [(SpreadMode::Pad, tr("Normal")), (SpreadMode::Repeat, tr("Repeat")), (SpreadMode::Reflect, tr("Reflect"))];
            let spread_name = spreads.iter().find(|(m, _)| *m == g.spread).map_or(tr("Normal"), |(_, l)| *l);
            let fr = Rect::from_min_size(pos2(x, cy - 12.0), vec2(96.0, 24.0));
            let resp = ui
                .scope_builder(egui::UiBuilder::new().max_rect(fr), |ui| widgets::dropdown(ui, spread_name, 96.0, None))
                .inner
                .on_hover_text(if supported { tr("Spread") } else { tr("Spread is only supported for Linear and Radial gradients") });
            crate::right::menu_popup(&resp).show(|ui| {
                for (mode, label) in spreads {
                    if crate::right::menu_check(ui, g.spread == mode, label, "") && supported {
                        g.spread = mode;
                        let _ = app.session.begin_interaction("Change gradient spread");
                        write_gradient(app, id, fills, index, g.clone());
                        let _ = app.session.commit_interaction();
                        ui.close();
                    }
                }
            });
            x += 96.0 + GAP;

            x = divider(ui, &t, x - GAP, cy);
            let eases = [
                (GradientEasing::Linear, tr("Linear")),
                (GradientEasing::Smoothstep, tr("Smooth")),
                (GradientEasing::Smootherstep, tr("Smoother")),
                (GradientEasing::EaseInOut, tr("Ease")),
            ];
            let ease_name = eases.iter().find(|(e, _)| *e == g.easing).map_or(tr("Linear"), |(_, l)| *l);
            let fr = Rect::from_min_size(pos2(x, cy - 12.0), vec2(96.0, 24.0));
            let resp = ui
                .scope_builder(egui::UiBuilder::new().max_rect(fr), |ui| widgets::dropdown(ui, ease_name, 96.0, None))
                .inner
                .on_hover_text(tr("Easing"));
            crate::right::menu_popup(&resp).show(|ui| {
                for (easing, label) in eases {
                    if crate::right::menu_check(ui, g.easing == easing, label, "") {
                        g.easing = easing;
                        let _ = app.session.begin_interaction("Change gradient easing");
                        write_gradient(app, id, fills, index, g.clone());
                        let _ = app.session.commit_interaction();
                        ui.close();
                    }
                }
            });
            x += 96.0 + GAP;
        }

        if let Some((id, fills, index, mut g)) = active {
            x = divider(ui, &t, x - GAP, cy);
            let sel = app.session.tool.gradient.selected_stop.min(g.stops.len().saturating_sub(1));
            if tool == ToolId::Gradient
                && let Some(st) = g.stops.get(sel)
            {
                let r = Rect::from_center_size(pos2(x + CELL / 2.0, cy), vec2(20.0, 20.0));
                let resp = ui.interact(r, ui.scope_id().with("grad_stop_swatch"), Sense::click()).on_hover_text(tr("Edit colour"));
                widgets::paint_swatch(ui.painter(), r, &Paint::solid(st.color));
                ui.painter().rect_stroke(r, CornerRadius::same(4), Stroke::new(1.0, t.border), StrokeKind::Inside);
                if resp.clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(crate::colorpicker::stop_id(), sel));
                    app.toggle_picker(PickerTarget::Paint { fills, index, ids: vec![id] }, Some(r));
                }
                x += CELL + GAP;
            }
            if tool == ToolId::Transparency
                && let Some(st) = g.stops.get(sel).copied()
            {
                let pct = (f64::from(st.color.a) * 100.0).round();
                let fr = Rect::from_min_size(pos2(x, cy - 12.0), vec2(56.0, 24.0));
                let resp = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(fr), |ui| {
                        widgets::number_field(ui, Id::unique("grad_stop_alpha"), widgets::Lead::None, Some(pct), "%", 56.0, 1.0)
                    })
                    .inner;
                if let Some(edit) = resp
                    && let Some(s) = g.stops.get_mut(sel)
                {
                    let (v, done) = match edit {
                        widgets::FieldEdit::Set(v) => (v, true),
                        widgets::FieldEdit::Scrub(v, done) => (v, done),
                    };
                    s.color.a = (v.clamp(0.0, 100.0) / 100.0) as f32;
                    let _ = app.session.begin_interaction("Edit stop opacity");
                    write_gradient(app, id, fills, index, g.clone());
                    if done {
                        let _ = app.session.commit_interaction();
                    }
                }
                x += 56.0 + GAP;
            }

            if g.kind != GradientKind::Freeform {
                // The direction of the line in the layer, in degrees (0 = right, 90 = down).
                let (w, h) = app.session.doc().ok().and_then(|d| d.node(id)).map_or((1.0, 1.0), |n| (n.width, n.height));
                let (dx, dy) = ((g.to.0 - g.from.0) * w, (g.to.1 - g.from.1) * h);
                ui.painter().text(pos2(x, cy), egui::Align2::LEFT_CENTER, tr("Angle"), crate::theme::regular(11.0), t.text);
                let fr = Rect::from_min_size(pos2(x + 36.0, cy - 12.0), vec2(56.0, 24.0));
                let resp = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(fr), |ui| {
                        widgets::number_field(
                            ui,
                            Id::unique("grad_angle"),
                            widgets::Lead::None,
                            Some(dy.atan2(dx).to_degrees().round()),
                            "°",
                            56.0,
                            1.0,
                        )
                    })
                    .inner;
                if let Some(edit) = resp {
                    let (v, done) = match edit {
                        widgets::FieldEdit::Set(v) => (v, true),
                        widgets::FieldEdit::Scrub(v, done) => (v, done),
                    };
                    let (len, a) = (dx.hypot(dy), v.to_radians());
                    g.to = (g.from.0 + a.cos() * len / w.max(1e-9), g.from.1 + a.sin() * len / h.max(1e-9));
                    if g.kind == GradientKind::Linear || app.session.tool.gradient.lock_aspect {
                        g.square_linear_width(w, h);
                    }
                    let _ = app.session.begin_interaction("Edit gradient angle");
                    write_gradient(app, id, fills, index, g.clone());
                    if done {
                        let _ = app.session.commit_interaction();
                    }
                }
                x += 36.0 + 56.0 + GAP;
            }

            let mut action_btn = |w: f32, label: &str| {
                let r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(w, CELL));
                let resp = ui.interact(r, ui.scope_id().with(("grad_act", label)), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
                }
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, crate::theme::regular(11.5), t.text);
                x += w + GAP;
                resp.clicked()
            };

            if tool == ToolId::Transparency && action_btn(44.0, tr("Clear")) {
                let _ = app.session.begin_interaction("Clear transparency");
                if let Ok(doc) = app.session.doc_mut()
                    && let Ok(n) = doc.get_mut(id)
                {
                    n.transparency.clear();
                    n.transparency_targets.clear();
                }
                let _ = app.session.commit_interaction();
            }
            if action_btn(40.0, tr("Flip")) {
                for s in &mut g.stops {
                    s.position = 1.0 - s.position;
                }
                let _ = app.session.begin_interaction("Flip gradient");
                write_gradient(app, id, fills, index, g.clone());
                let _ = app.session.commit_interaction();
            }
            if action_btn(68.0, tr("Rotate 90°")) {
                let (w, h) = app.session.doc().ok().and_then(|d| d.node(id)).map_or((1.0, 1.0), |n| (n.width, n.height));
                g.rotate_quarter(w, h);
                let _ = app.session.begin_interaction("Rotate gradient");
                write_gradient(app, id, fills, index, g.clone());
                let _ = app.session.commit_interaction();
            }
            if g.kind != GradientKind::Freeform && action_btn(52.0, tr("Center")) {
                // Move the whole gradient so its start is at the middle of the layer.
                let (dx, dy) = (0.5 - g.from.0, 0.5 - g.from.1);
                for p in [&mut g.from, &mut g.to, &mut g.width] {
                    *p = (p.0 + dx, p.1 + dy);
                }
                for p in &mut g.points {
                    *p = (p.0 + dx, p.1 + dy);
                }
                let _ = app.session.begin_interaction("Center gradient");
                write_gradient(app, id, fills, index, g.clone());
                let _ = app.session.commit_interaction();
            }
            if matches!(g.kind, GradientKind::Radial | GradientKind::Diamond | GradientKind::Angular)
                && action_btn(52.0, tr(if g.kind == GradientKind::Diamond { "Square" } else { "Round" }))
            {
                // Make it a true circle (or square) again on screen.
                let (w, h) = app.session.doc().ok().and_then(|d| d.node(id)).map_or((1.0, 1.0), |n| (n.width, n.height));
                g.square_linear_width(w, h);
                let _ = app.session.begin_interaction("Round gradient");
                write_gradient(app, id, fills, index, g.clone());
                let _ = app.session.commit_interaction();
            }
            if g.stops.len() > 2 && action_btn(56.0, tr("Remove")) {
                g.stops.remove(sel);
                if sel < g.points.len() {
                    g.points.remove(sel);
                }
                app.session.tool.gradient.selected_stop = sel.saturating_sub(1);
                let _ = app.session.begin_interaction("Remove gradient stop");
                write_gradient(app, id, fills, index, g);
                let _ = app.session.commit_interaction();
            }
        }
        let _ = icons::paint;
    });
}

/// Every bar control writes through the tool's own writer, so with the Transparency tool the
/// change goes to the layer's transparency handle and not into its fill.
fn write_gradient(app: &mut FigApp, id: figcraft_doc::NodeId, fills: bool, index: usize, g: Gradient) {
    let _ = app.session.write_active_gradient(id, fills, index, g);
}
