//! Batch C TraceDraw / VectorCraft dockers wired strictly to existing FigCraft engine commands.
//!
//! Zero passive buttons: every control dispatches a registered engine command through `app.run`.
//! - **Align & Distribute** (`align`): align, distribute, tidy, pack, round-to-pixel, and z-order.
//! - **Shaping** (`shaping`): boolean ops (union, subtract, intersect, exclude, flatten) & transform.
//! - **Swatches** (`swatches`): reuses `crate::panels::swatch_panel::show`.
//! - **Select Same** (`select`): `select.same*` quick selection matching.
//! - **Repeat** (`repeat`): live `vector.repeat` (Radial, Grid, Mirror, Step), expand & release.

use egui::{CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};
use serde_json::json;

use crate::FigApp;
use crate::a11y::{self, Tip};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::{Tokens, regular, semibold};
use crate::widgets::{self, Lead};
use crate::workspace::ICON_WEIGHT;

const PAD: f32 = 12.0;

fn section_title(ui: &mut Ui, t: &Tokens, title: &str) {
    ui.add_space(10.0);
    ui.label(egui::RichText::new(title).font(semibold(11.5)).color(t.text_secondary));
    ui.add_space(5.0);
}

fn action_button(ui: &mut Ui, t: &Tokens, id: impl egui::AsIdSalt, icon: Option<Icon>, label: &str, enabled: bool, width: f32) -> bool {
    let h = 28.0;
    let (r, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let resp = ui.interact(r, ui.scope_id().with(id), if enabled { Sense::click() } else { Sense::hover() });
    a11y::button(&resp, label);
    let fill = if !enabled {
        t.field.gamma_multiply(0.5)
    } else if resp.hovered() {
        t.hover
    } else {
        t.field
    };
    ui.painter().rect_filled(r, CornerRadius::same(6), fill);
    ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, t.border), StrokeKind::Inside);
    let fg = if enabled { t.text } else { t.text_tertiary };
    let text_x = if let Some(ic) = icon {
        icons::paint_weighted(
            ui.painter(),
            Rect::from_center_size(egui::pos2(r.min.x + 14.0, r.center().y), Vec2::splat(15.0)),
            ic,
            if enabled { t.icon } else { t.text_tertiary },
            ICON_WEIGHT,
        );
        r.min.x + 28.0
    } else {
        r.min.x + 10.0
    };
    ui.painter().text(egui::pos2(text_x, r.center().y), egui::Align2::LEFT_CENTER, label, regular(12.0), fg);
    enabled && resp.clicked()
}

fn icon_tile(ui: &mut Ui, t: &Tokens, id: impl egui::AsIdSalt, icon: Icon, tip: &str, enabled: bool, size: f32) -> bool {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let resp = ui.interact(r, ui.scope_id().with(id), if enabled { Sense::click() } else { Sense::hover() }).tip(tip);
    a11y::button(&resp, tip);
    let fill = if enabled && resp.hovered() { t.selected_row } else { t.field };
    ui.painter().rect_filled(r, CornerRadius::same(6), fill);
    ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, t.border), StrokeKind::Inside);
    let col = if !enabled {
        t.text_tertiary
    } else if resp.hovered() {
        t.accent_text
    } else {
        t.icon
    };
    icons::paint_weighted(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(16.0)), icon, col, ICON_WEIGHT);
    enabled && resp.clicked()
}

/// **Align & Distribute** docker (`align`).
pub(super) fn align(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            section_title(ui, &t, tr("Align"));
            let tile = ((w - 5.0 * 4.0) / 6.0).floor().clamp(24.0, 34.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (id, icon, cmd, tip) in [
                    ("dk_al_l", Icon::AlignLeft, "align.left", tr("Align left")),
                    ("dk_al_hc", Icon::AlignHCenter, "align.hcenter", tr("Align horizontal centers")),
                    ("dk_al_r", Icon::AlignRight, "align.right", tr("Align right")),
                    ("dk_al_t", Icon::AlignTop, "align.top", tr("Align top")),
                    ("dk_al_vc", Icon::AlignVCenter, "align.vcenter", tr("Align vertical centers")),
                    ("dk_al_b", Icon::AlignBottom, "align.bottom", tr("Align bottom")),
                ] {
                    if icon_tile(ui, &t, id, icon, tip, count >= 1, tile) {
                        app.run(cmd, json!({"ids": ids}));
                    }
                }
            });

            section_title(ui, &t, tr("Distribute & Pack"));
            let half = ((w - 6.0) / 2.0).max(60.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_dist_h", Some(Icon::DistributeH), tr("Dist. H"), count >= 3, half) {
                    app.run("distribute.horizontal", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_dist_v", Some(Icon::DistributeV), tr("Dist. V"), count >= 3, half) {
                    app.run("distribute.vertical", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_pack_h", Some(Icon::LayoutH), tr("Pack H"), count >= 2, half) {
                    app.run("arrange.packH", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_pack_v", Some(Icon::LayoutV), tr("Pack V"), count >= 2, half) {
                    app.run("arrange.packV", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_tidy", Some(Icon::LayoutGrid), tr("Tidy up"), count >= 3, w) {
                app.run("arrange.tidy", json!({"ids": ids}));
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_round", Some(Icon::Grid), tr("Round to pixels"), count >= 1, w) {
                app.run("arrange.roundToPixels", json!({"ids": ids}));
            }

            section_title(ui, &t, tr("Order"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_z_front", Some(Icon::ChevronUp), tr("Front"), count >= 1, half) {
                    app.run("arrange.front", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_z_back", Some(Icon::Chevron), tr("Back"), count >= 1, half) {
                    app.run("arrange.back", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_z_fwd", None, tr("Forward"), count >= 1, half) {
                    app.run("arrange.forward", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_z_bwd", None, tr("Backward"), count >= 1, half) {
                    app.run("arrange.backward", json!({"ids": ids}));
                }
            });

            if count == 0 {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(tr("Select objects to align or arrange")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

/// **Shaping** docker (`shaping`): booleans & quick transforms.
pub(super) fn shaping(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Boolean operations"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_bool_u", Some(Icon::Union), tr("Union"), count >= 2, half) {
                    app.run("bool.union", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_bool_s", Some(Icon::Subtract), tr("Subtract"), count >= 2, half) {
                    app.run("bool.subtract", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_bool_i", Some(Icon::Intersect), tr("Intersect"), count >= 2, half) {
                    app.run("bool.intersect", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_bool_e", Some(Icon::Exclude), tr("Exclude"), count >= 2, half) {
                    app.run("bool.exclude", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_bool_f", Some(Icon::Boolean), tr("Flatten boolean"), count >= 1, w) {
                app.run("bool.flatten", json!({"ids": ids}));
            }

            section_title(ui, &t, tr("Transform"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_sh_fh", Some(Icon::FlipH), tr("Flip H"), count >= 1, half) {
                    app.run("object.flipH", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_sh_fv", Some(Icon::FlipV), tr("Flip V"), count >= 1, half) {
                    app.run("object.flipV", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_sh_rl", Some(Icon::Rotate), tr("Rotate -90°"), count >= 1, half) {
                    app.run("object.rotateLeft", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_sh_rr", Some(Icon::Rotate), tr("Rotate +90°"), count >= 1, half) {
                    app.run("object.rotateRight", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_sh_r180", Some(Icon::Rotate), tr("Rotate 180°"), count >= 1, w) {
                app.run("object.rotate180", json!({"ids": ids}));
            }
            if count < 2 {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(tr("Select 2+ objects for boolean shaping")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

/// **Swatches** docker (`swatches`): reuses the existing swatch palette panel.
pub(super) fn swatches(app: &mut FigApp, ui: &mut Ui) {
    crate::panels::swatch_panel::show(app, ui);
}

/// **Select Same** docker (`select`): match objects by fill, stroke, effect, text, font, instance.
pub(super) fn select_same(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let has_sel = !app.session.selection().is_empty();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            section_title(ui, &t, tr("Select same"));
            for (id, icon, label, cmd) in [
                ("dk_sel_fill", Icon::Fill, tr("Same fill"), "select.sameFill"),
                ("dk_sel_stroke", Icon::StrokeIcon, tr("Same stroke"), "select.sameStroke"),
                ("dk_sel_fx", Icon::Effects, tr("Same effect"), "select.sameEffect"),
                ("dk_sel_text", Icon::Text, tr("Same text properties"), "select.sameText"),
                ("dk_sel_font", Icon::Text, tr("Same font"), "select.sameFont"),
                ("dk_sel_inst", Icon::Instance, tr("Same instance"), "select.sameInstance"),
                ("dk_sel_props", Icon::SelectColor, tr("Same properties"), "select.sameProperties"),
            ] {
                if action_button(ui, &t, id, Some(icon), label, has_sel, w) {
                    app.run(cmd, json!({}));
                }
                ui.add_space(4.0);
            }
            section_title(ui, &t, tr("Style & Selection"));
            let half = ((w - 6.0) / 2.0).max(60.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_sel_cp", None, tr("Copy props"), has_sel, half) {
                    app.run("edit.copyProperties", json!({}));
                }
                if action_button(ui, &t, "dk_sel_pp", None, tr("Paste props"), has_sel, half) {
                    app.run("edit.pasteProperties", json!({}));
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_sel_match", None, tr("Matching"), has_sel, half) {
                    app.run("select.matching", json!({}));
                }
                if action_button(ui, &t, "dk_sel_inv", None, tr("Inverse"), true, half) {
                    app.run("select.inverse", json!({}));
                }
            });

            if !has_sel {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select an object to match against")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RepeatKind {
    Radial,
    Grid,
    Mirror,
    Step,
}

#[derive(Clone, Copy)]
struct RepeatUi {
    kind: RepeatKind,
    count: f64,
    radius: f64,
    cols: f64,
    rows: f64,
    gap: f64,
    lines: f64,
    copies: f64,
    dx: f64,
    dy: f64,
    rotate_step: f64,
}

impl Default for RepeatUi {
    fn default() -> Self {
        Self {
            kind: RepeatKind::Step,
            count: 8.0,
            radius: 60.0,
            cols: 3.0,
            rows: 3.0,
            gap: 16.0,
            lines: 1.0,
            copies: 5.0,
            dx: 40.0,
            dy: 0.0,
            rotate_step: 0.0,
        }
    }
}

fn field_val(edit: Option<crate::widgets::FieldEdit>) -> Option<f64> {
    match edit? {
        crate::widgets::FieldEdit::Set(v) | crate::widgets::FieldEdit::Scrub(v, _) => Some(v),
    }
}

fn repeat_params(st: &RepeatUi) -> serde_json::Value {
    match st.kind {
        RepeatKind::Step => json!({
            "kind": "step",
            "copies": st.copies.round() as u32,
            "dx": st.dx,
            "dy": st.dy,
            "rotateStep": st.rotate_step
        }),
        RepeatKind::Grid => json!({
            "kind": "grid",
            "columns": st.cols.round() as u32,
            "rows": st.rows.round() as u32,
            "hGap": st.gap,
            "vGap": st.gap
        }),
        RepeatKind::Radial => json!({
            "kind": "radial",
            "count": st.count.round() as u32,
            "radius": st.radius
        }),
        RepeatKind::Mirror => json!({
            "kind": "mirror",
            "lines": st.lines.round() as u32,
            "axis": 90.0
        }),
    }
}

/// **Step & Repeat** docker (`repeat`): live `vector.repeat` / `vector.repeatUpdate` generator, expand, and release.
pub(super) fn repeat(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let state_id = Id::unique("docker_repeat_state");
    let mut st = ui.ctx().data(|d| d.get_temp::<RepeatUi>(state_id)).unwrap_or_default();
    let sel = app.session.selection();
    let has_sel = !sel.is_empty();

    // Detect if the single selected node is already a live Repeat group.
    let active_repeat: Option<figcraft_doc::NodeId> = if sel.len() == 1 {
        app.session.doc().ok().and_then(|doc| {
            let n = doc.node(sel[0])?;
            n.plugin_data.contains_key("figcraft.repeat").then_some(sel[0])
        })
    } else {
        None
    };

    // Sync UI fields when switching to a different live Repeat group.
    let last_sync_id = Id::unique("docker_repeat_synced");
    let synced: Option<u64> = ui.ctx().data(|d| d.get_temp(last_sync_id));
    if let Some(rid) = active_repeat
        && synced != Some(rid.0)
    {
        if let Ok(doc) = app.session.doc()
            && let Some(raw) = doc.node(rid).and_then(|n| n.plugin_data.get("figcraft.repeat"))
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(raw)
        {
            match v.get("kind").and_then(|k| k.as_str()).unwrap_or("radial") {
                "step" | "steps" => st.kind = RepeatKind::Step,
                "grid" => st.kind = RepeatKind::Grid,
                "mirror" => st.kind = RepeatKind::Mirror,
                _ => st.kind = RepeatKind::Radial,
            }
            if let Some(x) = v.get("count").and_then(|x| x.as_f64()) {
                st.count = x;
            }
            if let Some(x) = v.get("radius").and_then(|x| x.as_f64()) {
                st.radius = x;
            }
            if let Some(x) = v.get("columns").and_then(|x| x.as_f64()) {
                st.cols = x;
            }
            if let Some(x) = v.get("rows").and_then(|x| x.as_f64()) {
                st.rows = x;
            }
            if let Some(x) = v.get("hGap").and_then(|x| x.as_f64()) {
                st.gap = x;
            }
            if let Some(x) = v.get("lines").and_then(|x| x.as_f64()) {
                st.lines = x;
            }
            if let Some(x) = v.get("copies").and_then(|x| x.as_f64()) {
                st.copies = x;
            }
            if let Some(x) = v.get("dx").and_then(|x| x.as_f64()) {
                st.dx = x;
            }
            if let Some(x) = v.get("dy").and_then(|x| x.as_f64()) {
                st.dy = x;
            }
            if let Some(x) = v.get("rotateStep").and_then(|x| x.as_f64()) {
                st.rotate_step = x;
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(last_sync_id, rid.0));
    } else if active_repeat.is_none() {
        ui.ctx().data_mut(|d| d.remove::<u64>(last_sync_id));
    }

    let is_repeat = active_repeat.is_some();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            let mut changed = false;
            section_title(ui, &t, tr("Repeat mode"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (kind, label) in [(RepeatKind::Step, tr("Step")), (RepeatKind::Grid, tr("Grid"))] {
                    let active = st.kind == kind;
                    if mode_chip(ui, &t, ("dk_rep_k", label), label, active, half) {
                        st.kind = kind;
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (kind, label) in [(RepeatKind::Radial, tr("Radial")), (RepeatKind::Mirror, tr("Mirror"))] {
                    let active = st.kind == kind;
                    if mode_chip(ui, &t, ("dk_rep_k", label), label, active, half) {
                        st.kind = kind;
                        changed = true;
                    }
                }
            });

            section_title(ui, &t, tr("Parameters"));
            match st.kind {
                RepeatKind::Step => {
                    if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_copies"), Lead::Text("N"), Some(st.copies), "", w, 1.0)) {
                        st.copies = v.clamp(1.0, 200.0);
                        changed = true;
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_dx"), Lead::Text("dX"), Some(st.dx), "", half, 1.0)) {
                            st.dx = v;
                            changed = true;
                        }
                        if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_dy"), Lead::Text("dY"), Some(st.dy), "", half, 1.0)) {
                            st.dy = v;
                            changed = true;
                        }
                    });
                    ui.add_space(4.0);
                    if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_rot"), Lead::Icon(Icon::Angle, tr("Angle")), Some(st.rotate_step), "°", w, 1.0)) {
                        st.rotate_step = v;
                        changed = true;
                    }
                }
                RepeatKind::Grid => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_cols"), Lead::Text("C"), Some(st.cols), "", half, 1.0)) {
                            st.cols = v.clamp(1.0, 50.0);
                            changed = true;
                        }
                        if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_rows"), Lead::Text("R"), Some(st.rows), "", half, 1.0)) {
                            st.rows = v.clamp(1.0, 50.0);
                            changed = true;
                        }
                    });
                    ui.add_space(4.0);
                    if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_gap"), Lead::Icon(Icon::Gap, tr("Gap")), Some(st.gap), "", w, 1.0)) {
                        st.gap = v.max(0.0);
                        changed = true;
                    }
                }
                RepeatKind::Radial => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_cnt"), Lead::Text("N"), Some(st.count), "", half, 1.0)) {
                            st.count = v.clamp(2.0, 120.0);
                            changed = true;
                        }
                        if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_rad"), Lead::Text("R"), Some(st.radius), "", half, 1.0)) {
                            st.radius = v.max(0.0);
                            changed = true;
                        }
                    });
                }
                RepeatKind::Mirror => {
                    if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_rep_lines"), Lead::Text("K"), Some(st.lines), "", w, 1.0)) {
                        st.lines = v.clamp(1.0, 12.0);
                        changed = true;
                    }
                }
            }

            if changed && is_repeat && has_sel {
                app.run("vector.repeatUpdate", repeat_params(&st));
            }

            ui.add_space(10.0);
            let apply_label = if is_repeat { tr("Update repeat") } else { tr("Apply repeat") };
            if action_button(ui, &t, "dk_rep_apply", Some(if is_repeat { Icon::Check } else { Icon::Plus }), apply_label, has_sel, w) {
                let params = repeat_params(&st);
                if is_repeat {
                    app.run("vector.repeatUpdate", params);
                } else {
                    app.run("vector.repeat", params);
                }
            }
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_rep_expand", None, tr("Expand"), is_repeat, half) {
                    app.run("vector.repeatExpand", json!({}));
                }
                if action_button(ui, &t, "dk_rep_release", None, tr("Release"), is_repeat, half) {
                    app.run("vector.repeatRelease", json!({}));
                }
            });
            if !has_sel {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select an object to repeat")).font(regular(11.5)).color(t.text_tertiary));
            } else if is_repeat {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Editing live Repeat group")).font(regular(11.5)).color(t.accent_text));
            }
        });
    });

    ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
}

/// **Type Ops** docker (`type_ops`): case transforms, decoration, direction, and text-on-path.
pub(super) fn type_ops(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Letter case"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_tp_up", None, tr("UPPER"), count >= 1, half) {
                    app.run("text.caseUpper", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_tp_lo", None, tr("lower"), count >= 1, half) {
                    app.run("text.caseLower", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_tp_ti", None, tr("Title Case"), count >= 1, half) {
                    app.run("text.caseTitle", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_tp_sc", None, tr("Small Caps"), count >= 1, half) {
                    app.run("text.caseSmallCaps", json!({"ids": ids}));
                }
            });

            section_title(ui, &t, tr("Decoration & Direction"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_tp_ul", None, tr("Underline"), count >= 1, half) {
                    app.run("text.decoration", json!({"decoration": "underline", "ids": ids}));
                }
                if action_button(ui, &t, "dk_tp_st", None, tr("Strike"), count >= 1, half) {
                    app.run("text.decoration", json!({"decoration": "strikethrough", "ids": ids}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_tp_none", None, tr("Clear decoration"), count >= 1, w) {
                app.run("text.decoration", json!({"decoration": "none", "ids": ids}));
            }
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_tp_ltr", None, tr("LTR"), count >= 1, half) {
                    app.run("text.directionLtr", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_tp_rtl", None, tr("RTL"), count >= 1, half) {
                    app.run("text.directionRtl", json!({"ids": ids}));
                }
            });

            section_title(ui, &t, tr("Path & Linked Text"));
            if action_button(ui, &t, "dk_tp_path", Some(Icon::TextOnPath), tr("Text on path"), count >= 2, w) {
                app.run("text.onPath", json!({}));
            }
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_tp_link_ref", None, tr("Refresh links"), true, half) {
                    app.run("textlink.refresh", json!({}));
                }
                if action_button(ui, &t, "dk_tp_unlink", None, tr("Unlink file"), count >= 1, half) {
                    app.run("text.unlinkFile", json!({"ids": ids}));
                }
            });
            if count == 0 {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select text layers to format")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

/// **Block Shadow** docker (`block_shadow`): Batch J extrude/block-shadow tool & clearing.
pub(super) fn block_shadow(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();
    let active_tool = app.session.tool.tool == figcraft_engine::ToolId::BlockShadow;

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);

            section_title(ui, &t, tr("Block Shadow tool"));
            if mode_chip(ui, &t, "dk_bs_tool", tr("Activate Block Shadow tool"), active_tool, w) {
                app.run("tool.set", json!({"tool": "blockShadow"}));
            }
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(tr("Drag from a shape on canvas to extrude a live vector block shadow."))
                    .font(regular(11.5))
                    .color(t.text_secondary),
            );

            section_title(ui, &t, tr("Actions"));
            if action_button(ui, &t, "dk_bs_clear", Some(Icon::Close), tr("Clear block shadow"), count >= 1, w) {
                app.run("vector.blockShadowClear", json!({"ids": ids}));
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_bs_flat", Some(Icon::Vector), tr("Flatten to vector"), count >= 1, w) {
                app.run("vector.flatten", json!({"ids": ids}));
            }
        });
    });
}

/// **Components & Instances** docker (`components`): Batch K component lifecycle & instance actions.
pub(super) fn components(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();

    let (has_comp, has_inst) = app
        .session
        .doc()
        .map(|doc| {
            let c = sel.iter().any(|id| {
                doc.node(*id).is_some_and(|n| matches!(n.kind, figcraft_doc::NodeKind::Component { .. } | figcraft_doc::NodeKind::ComponentSet { .. }))
            });
            let i = sel.iter().any(|id| {
                doc.node(*id).is_some_and(|n| matches!(n.kind, figcraft_doc::NodeKind::Instance { .. }))
            });
            (c, i)
        })
        .unwrap_or((false, false));

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Create"));
            if action_button(ui, &t, "dk_cmp_mk", Some(Icon::Component), tr("Create component(s)"), count >= 1, w) {
                app.run("component.createMultiple", json!({"ids": ids}));
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_cmp_inst", Some(Icon::Instance), tr("Insert instance"), has_comp && count == 1, w) {
                app.run("instance.create", json!({"component": sel[0].0}));
            }

            section_title(ui, &t, tr("Instance actions"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_cmp_det", Some(Icon::Detach), tr("Detach"), has_inst, half) {
                    app.run("component.detach", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_cmp_rst", None, tr("Reset"), has_inst, half) {
                    app.run("component.resetInstance", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_cmp_push", None, tr("Push changes to main"), has_inst && count == 1, w) {
                app.run("component.pushChanges", json!({"id": sel[0].0}));
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_cmp_sel", Some(Icon::SelectColor), tr("Select same instance"), has_inst, w) {
                app.run("select.sameInstance", json!({}));
            }

            if count == 0 {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select layers, components, or instances")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

/// **Find & Select** docker (`find`): Batch L layer search by name & tree navigation.
pub(super) fn find_select(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let query_id = Id::unique("docker_find_query");
    let scope_id = Id::unique("docker_find_all_pages");
    let mut query: String = ui.ctx().data(|d| d.get_temp(query_id)).unwrap_or_default();
    let mut all_pages: bool = ui.ctx().data(|d| d.get_temp(scope_id)).unwrap_or(false);
    let has_sel = !app.session.selection().is_empty();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Find by layer name"));
            widgets::text_input(ui, Id::unique("dk_find_input"), &mut query, w, tr("Layer name..."));
            ui.add_space(5.0);
            if mode_chip(ui, &t, "dk_find_scope", tr("Search all pages"), all_pages, w) {
                all_pages = !all_pages;
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_find_go", Some(Icon::Search), tr("Find & select"), !query.trim().is_empty(), w) {
                let params = if all_pages {
                    json!({"query": query.trim(), "page": "all"})
                } else {
                    json!({"query": query.trim()})
                };
                app.run("select.byName", params);
            }

            section_title(ui, &t, tr("Selection navigation"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_f_all", None, tr("Select all"), true, half) {
                    app.run("select.all", json!({}));
                }
                if action_button(ui, &t, "dk_f_inv", None, tr("Inverse"), true, half) {
                    app.run("select.inverse", json!({}));
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_f_ch", None, tr("Children"), has_sel, half) {
                    app.run("select.children", json!({}));
                }
                if action_button(ui, &t, "dk_f_par", None, tr("Parent"), has_sel, half) {
                    app.run("select.parent", json!({}));
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_f_prev", None, tr("Prev sibling"), has_sel, half) {
                    app.run("select.previous", json!({}));
                }
                if action_button(ui, &t, "dk_f_next", None, tr("Next sibling"), has_sel, half) {
                    app.run("select.next", json!({}));
                }
            });
        });
    });

    ui.ctx().data_mut(|d| {
        d.insert_temp(query_id, query);
        d.insert_temp(scope_id, all_pages);
    });
}

/// **Shape Generators** docker (`generate`): Batch N procedural action lines, graph paper, speech balloons, common shapes.
pub(super) fn generators(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let lines_id = Id::unique("dk_gen_lines");
    let cols_id = Id::unique("dk_gen_cols");
    let rows_id = Id::unique("dk_gen_rows");
    let mut lines: f64 = ui.ctx().data(|d| d.get_temp(lines_id)).unwrap_or(48.0);
    let mut cols: f64 = ui.ctx().data(|d| d.get_temp(cols_id)).unwrap_or(8.0);
    let mut rows: f64 = ui.ctx().data(|d| d.get_temp(rows_id)).unwrap_or(6.0);

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Action lines"));
            if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_gen_lcnt"), Lead::Text("N"), Some(lines), "", w, 1.0)) {
                lines = v.clamp(4.0, 300.0);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_gen_rad", Some(Icon::Star), tr("Radial"), true, half) {
                    app.run("shape.actionLines", json!({"kind": "radial", "lines": lines.round() as u32}));
                }
                if action_button(ui, &t, "dk_gen_par", Some(Icon::Line), tr("Parallel"), true, half) {
                    app.run("shape.actionLines", json!({"kind": "parallel", "lines": lines.round() as u32}));
                }
            });

            section_title(ui, &t, tr("Graph paper"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_gen_gc"), Lead::Text("C"), Some(cols), "", half, 1.0)) {
                    cols = v.clamp(1.0, 100.0);
                }
                if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_gen_gr"), Lead::Text("R"), Some(rows), "", half, 1.0)) {
                    rows = v.clamp(1.0, 100.0);
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_gen_grid", Some(Icon::RectGrid), tr("Grid"), true, half) {
                    app.run("shape.graphPaper", json!({"columns": cols.round() as u32, "rows": rows.round() as u32}));
                }
                if action_button(ui, &t, "dk_gen_pgrid", Some(Icon::PolarGrid), tr("Polar"), true, half) {
                    app.run("shape.graphPaper", json!({"radial": true, "rings": rows.round() as u32, "spokes": cols.round() as u32}));
                }
            });

            section_title(ui, &t, tr("Callouts & Balloons"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_gen_sp", Some(Icon::SpeechBalloon), tr("Speech"), true, half) {
                    app.run("shape.speechBalloon", json!({"style": "speech"}));
                }
                if action_button(ui, &t, "dk_gen_th", Some(Icon::Comment), tr("Thought"), true, half) {
                    app.run("shape.speechBalloon", json!({"style": "thought"}));
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_gen_sh", None, tr("Shout"), true, half) {
                    app.run("shape.speechBalloon", json!({"style": "shout"}));
                }
                if action_button(ui, &t, "dk_gen_cap", None, tr("Caption"), true, half) {
                    app.run("shape.speechBalloon", json!({"style": "caption"}));
                }
            });

            section_title(ui, &t, tr("Common shapes"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_gen_hex", None, tr("Hexagon"), true, half) {
                    app.run("shape.common", json!({"shape": "hexagon"}));
                }
                if action_button(ui, &t, "dk_gen_ban", None, tr("Banner"), true, half) {
                    app.run("shape.common", json!({"shape": "banner"}));
                }
            });
        });
    });

    ui.ctx().data_mut(|d| {
        d.insert_temp(lines_id, lines);
        d.insert_temp(cols_id, cols);
        d.insert_temp(rows_id, rows);
    });
}

/// **Trace & Image** docker (`image_ops`): Batch O bitmap vectorization, crop, and external edit sync.
pub(super) fn image_ops(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();
    let colors_id = Id::unique("dk_img_colors");
    let detail_id = Id::unique("dk_img_detail");
    let keep_id = Id::unique("dk_img_keep");
    let mut colors: f64 = ui.ctx().data(|d| d.get_temp(colors_id)).unwrap_or(8.0);
    let mut detail: f64 = ui.ctx().data(|d| d.get_temp(detail_id)).unwrap_or(0.5);
    let mut keep_orig: bool = ui.ctx().data(|d| d.get_temp(keep_id)).unwrap_or(true);

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Vectorize bitmap"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_img_col"), Lead::Text("C"), Some(colors), "", half, 1.0)) {
                    colors = v.clamp(1.0, 32.0);
                }
                if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_img_det"), Lead::Text("D"), Some(detail), "", half, 0.05)) {
                    detail = v.clamp(0.05, 1.0);
                }
            });
            ui.add_space(5.0);
            if mode_chip(ui, &t, "dk_img_keep", tr("Keep original image"), keep_orig, w) {
                keep_orig = !keep_orig;
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_img_vec", Some(Icon::Vector), tr("Trace to vector"), count >= 1, w) {
                app.run("image.vectorize", json!({
                    "ids": ids,
                    "colors": colors.round() as u32,
                    "detail": detail,
                    "keepOriginal": keep_orig,
                }));
            }

            section_title(ui, &t, tr("Image editing"));
            if action_button(ui, &t, "dk_img_crop", Some(Icon::Crop), tr("Crop image"), count == 1, w) {
                app.run("image.crop", json!({"ids": ids}));
            }
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_img_ext", None, tr("External edit"), count == 1, half) {
                    app.run("image.editInPhotoCraft", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_img_sync", None, tr("Sync edits"), true, half) {
                    app.run("image.syncEdits", json!({}));
                }
            });

            if count == 0 {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select a layer with an image fill")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });

    ui.ctx().data_mut(|d| {
        d.insert_temp(colors_id, colors);
        d.insert_temp(detail_id, detail);
        d.insert_temp(keep_id, keep_orig);
    });
}

/// **Styles & Variables** docker (`styles_vars`): Batch Q document styles, variable collections & modes.
pub(super) fn styles_vars(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let name_id = Id::unique("dk_sv_col_name");
    let mut col_name: String = ui.ctx().data(|d| d.get_temp(name_id)).unwrap_or_else(|| "Tokens".to_string());

    let Ok((styles_list, cols_list, var_count)) = app.session.doc().map(|doc| {
        let s: Vec<_> = doc.styles.iter().map(|st| (st.id.clone(), st.name.clone())).collect();
        let c: Vec<_> = doc.variables.collections.iter().map(|col| (col.id.clone(), col.name.clone(), col.modes.len())).collect();
        (s, c, doc.variables.variables.len())
    }) else {
        return;
    };

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Variables"));
            ui.label(
                egui::RichText::new(format!("{}: {} · {}: {}", tr("Collections"), cols_list.len(), tr("Variables"), var_count))
                    .font(regular(11.5))
                    .color(t.text_secondary),
            );
            ui.add_space(4.0);
            widgets::text_input(ui, Id::unique("dk_sv_colname"), &mut col_name, w, tr("Collection name"));
            ui.add_space(4.0);
            if action_button(ui, &t, "dk_sv_mkcol", Some(Icon::Plus), tr("New collection"), !col_name.trim().is_empty(), w) {
                app.run("variable.createCollection", json!({"name": col_name.trim()}));
            }
            for (cid, cname, modes) in cols_list.iter().take(6) {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("{cname} ({modes})")).font(regular(11.5)).color(t.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if action_button(ui, &t, ("dk_sv_addm", cid.as_str()), Some(Icon::Plus), tr("+ Mode"), true, 70.0) {
                            app.run("variable.addMode", json!({"collection": cid, "name": format!("Mode {}", modes + 1)}));
                        }
                    });
                });
            }

            section_title(ui, &t, tr("Document styles"));
            if styles_list.is_empty() {
                ui.label(egui::RichText::new(tr("No styles in this file yet")).font(regular(11.5)).color(t.text_tertiary));
            } else {
                for (sid, sname) in styles_list.iter().take(8) {
                    ui.label(egui::RichText::new(sname).font(semibold(11.5)).color(t.text));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if action_button(ui, &t, ("dk_sv_dup", sid.as_str()), None, tr("Duplicate"), true, half) {
                            app.run("style.duplicate", json!({"style": sid}));
                        }
                        if action_button(ui, &t, ("dk_sv_del", sid.as_str()), None, tr("Delete"), true, half) {
                            app.run("style.delete", json!({"style": sid}));
                        }
                    });
                    ui.add_space(4.0);
                }
            }
        });
    });

    ui.ctx().data_mut(|d| d.insert_temp(name_id, col_name));
}

/// **Dev & Sections** docker (`dev_review`): Batch R section visibility, dev compare & resolve.
pub(super) fn dev_review(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);

            section_title(ui, &t, tr("Sections"));
            if action_button(ui, &t, "dk_dev_sec", Some(Icon::EyeOff), tr("Toggle section contents"), count >= 1, w) {
                app.run("section.toggleContents", json!({"ids": ids}));
            }

            section_title(ui, &t, tr("Design review & Diff"));
            if action_button(ui, &t, "dk_dev_cmp", Some(Icon::Code), tr("Compare changes"), count >= 1, w) {
                app.run("dev.compare", json!({"id": sel[0].0, "show": true}));
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_dev_res", Some(Icon::Check), tr("Resolve change"), count >= 1, w) {
                app.run("dev.resolveChange", json!({"ids": ids}));
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_dev_unf", None, tr("Exit focus view"), true, w) {
                app.run("dev.unfocus", json!({}));
            }
            if count == 0 {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select a section or frame")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

/// **Assets** docker (`assets`): Batch S reusable assets panel in dockers style.
pub(super) fn assets(app: &mut FigApp, ui: &mut Ui) {
    crate::panels::assets_panel::show(app, ui);
}

/// **Icons** docker (`icons`): Batch S built-in icon browser panel in dockers style.
pub(super) fn icons_docker(app: &mut FigApp, ui: &mut Ui) {
    crate::panels::icons_panel::show(app, ui);
}

/// **Frame Presets** docker (`presets`): Batch S device/print frame presets in dockers style.
pub(super) fn frame_presets(app: &mut FigApp, ui: &mut Ui) {
    crate::panels::frame_presets::panel(app, ui);
}

/// **History** docker (`versions`): Batch S document version history in dockers style.
pub(super) fn versions(app: &mut FigApp, ui: &mut Ui) {
    crate::panels::versions::panel(app, ui);
}

/// **Motion** docker (`motion`): Batch T timeline toggle, animation clips, keyframes & prototype preview.
pub(super) fn motion(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let timeline_on = app.ui.motion_open;

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Timeline"));
            if mode_chip(ui, &t, "dk_mo_tl", tr("Motion timeline"), timeline_on, w) {
                app.run("motion.timeline", json!({}));
            }

            section_title(ui, &t, tr("Animation"));
            if action_button(ui, &t, "dk_mo_clip", Some(Icon::Plus), tr("Add animation"), count >= 1, w) {
                app.run("motion.clip", json!({"node": sel[0].0}));
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_mo_kf", Some(Icon::Diamond), tr("Add keyframe"), count >= 1, w) {
                app.run("motion.keyframe", json!({"node": sel[0].0}));
            }

            section_title(ui, &t, tr("Prototype & Preview"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_mo_pres", Some(Icon::Play), tr("Present"), true, half) {
                    app.run("proto.present", json!({}));
                }
                if action_button(ui, &t, "dk_mo_prev", None, tr("Preview"), true, half) {
                    app.run("proto.preview", json!({}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_mo_flow", Some(Icon::Prototype), tr("Add flow start"), count >= 1, w) {
                app.run("proto.flow.add", json!({"start": sel[0].0}));
            }
            if count == 0 {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select a layer to animate")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

/// **Auto Layout** docker (`autolayout`): Batch U quick horizontal/vertical/grid auto-layout & flow cleanup.
pub(super) fn autolayout(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let third = ((w - 8.0) / 3.0).max(40.0);

            section_title(ui, &t, tr("Add Auto Layout"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if action_button(ui, &t, "dk_al_h", Some(Icon::LayoutH), tr("Row"), count >= 1, third) {
                    app.run("layout.add", json!({"ids": ids, "direction": "horizontal"}));
                }
                if action_button(ui, &t, "dk_al_v", Some(Icon::LayoutV), tr("Col"), count >= 1, third) {
                    app.run("layout.add", json!({"ids": ids, "direction": "vertical"}));
                }
                if action_button(ui, &t, "dk_al_g", Some(Icon::LayoutGrid), tr("Grid"), count >= 1, third) {
                    app.run("layout.add", json!({"ids": ids, "direction": "grid"}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_al_rm", Some(Icon::Close), tr("Remove Auto Layout"), count >= 1, w) {
                app.run("layout.remove", json!({"ids": ids}));
            }

            section_title(ui, &t, tr("Flow maintenance"));
            if action_button(ui, &t, "dk_al_sweep", Some(Icon::Smooth), tr("Tidy Auto Layout"), count >= 1, w) {
                app.run("layout.fixSweep", json!({"ids": ids}));
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_al_abs", None, tr("Return absolutes to flow"), count >= 1, w) {
                app.run("layout.detachAbsolutes", json!({"ids": ids}));
            }
            if count == 0 {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select frames or layers")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

/// **Facilitation** docker (`board_tools`): Batch V collaborative board timer & voting controls.
pub(super) fn board_tools(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Board timer"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_bt_5m", Some(Icon::Timer), tr("5 min"), true, half) {
                    app.run("board.timer", json!({"seconds": 300, "action": "start"}));
                }
                if action_button(ui, &t, "dk_bt_10m", Some(Icon::Timer), tr("10 min"), true, half) {
                    app.run("board.timer", json!({"seconds": 600, "action": "start"}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_bt_stop", Some(Icon::Close), tr("Stop timer"), true, w) {
                app.run("board.timer", json!({"action": "stop"}));
            }

            section_title(ui, &t, tr("Voting session"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_bt_vstart", Some(Icon::Vote), tr("Start vote"), true, half) {
                    app.run("board.vote", json!({"action": "start"}));
                }
                if action_button(ui, &t, "dk_bt_vend", Some(Icon::Check), tr("End vote"), true, half) {
                    app.run("board.vote", json!({"action": "end"}));
                }
            });
        });
    });
}

fn mode_chip(ui: &mut Ui, t: &Tokens, id: impl egui::AsIdSalt, label: &str, active: bool, width: f32) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
    a11y::toggle(&resp, label, active);
    let fill = if active {
        t.selected_row
    } else if resp.hovered() {
        t.hover
    } else {
        t.field
    };
    ui.painter().rect_filled(r, CornerRadius::same(6), fill);
    if active {
        ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, t.accent_text.gamma_multiply(0.5)), StrokeKind::Inside);
    }
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, semibold(11.5), if active { t.accent_text } else { t.text });
    resp.clicked()
}

/// **Pages** docker (`pages`): switch, add, duplicate, and delete document pages.
pub(super) fn pages(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let Ok((current, list)) = app.session.doc().and_then(|doc| {
        let cur = app.session.page()?;
        let items: Vec<_> = doc
            .pages
            .iter()
            .filter_map(|id| doc.node(*id).map(|n| (*id, n.name.clone())))
            .collect();
        Ok((cur, items))
    }) else {
        return;
    };

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Pages"));
            for (id, name) in &list {
                let active = *id == current;
                let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
                let resp = ui.interact(r, ui.scope_id().with(("dk_pg", id.0)), Sense::click());
                a11y::toggle(&resp, name, active);
                if active {
                    ui.painter().rect_filled(r, CornerRadius::same(6), t.selected_row);
                    ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, t.accent_text.gamma_multiply(0.45)), StrokeKind::Inside);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
                }
                icons::paint_weighted(
                    ui.painter(),
                    Rect::from_center_size(egui::pos2(r.min.x + 14.0, r.center().y), Vec2::splat(14.0)),
                    Icon::Page,
                    if active { t.accent_text } else { t.icon_secondary },
                    ICON_WEIGHT,
                );
                ui.painter().text(
                    egui::pos2(r.min.x + 28.0, r.center().y),
                    egui::Align2::LEFT_CENTER,
                    name,
                    if active { semibold(12.0) } else { regular(12.0) },
                    if active { t.accent_text } else { t.text },
                );
                if resp.clicked() && !active {
                    app.run("page.select", json!({"id": id.0}));
                }
                ui.add_space(3.0);
            }

            section_title(ui, &t, tr("Page actions"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_pg_add", Some(Icon::Plus), tr("Add"), true, half) {
                    app.run("page.add", json!({}));
                }
                if action_button(ui, &t, "dk_pg_dup", Some(Icon::Page), tr("Duplicate"), true, half) {
                    app.run("page.duplicate", json!({"id": current.0}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_pg_del", Some(Icon::Close), tr("Delete page"), list.len() > 1, w) {
                app.run("page.delete", json!({"id": current.0}));
            }
        });
    });
}

/// **Vector & Path** docker (`vector`): join, simplify, reverse, offset, outline, flatten, mask, paint.
pub(super) fn vector_ops(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            section_title(ui, &t, tr("Path operations"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_vec_flat", Some(Icon::Vector), tr("Flatten"), count >= 1, half) {
                    app.run("vector.flatten", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_vec_out", Some(Icon::StrokeIcon), tr("Outline"), count >= 1, half) {
                    app.run("vector.outlineStroke", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_vec_offset", Some(Icon::Scale), tr("Offset path"), count >= 1, half) {
                    app.run("vector.offset", json!({"ids": ids, "offset": 10.0}));
                }
                if action_button(ui, &t, "dk_vec_rough", Some(Icon::Curvature), tr("Roughen"), count >= 1, half) {
                    app.run("vector.roughen", json!({"ids": ids, "size": 5.0, "detail": 3.0, "smooth": false}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_vec_rev", Some(Icon::Swap), tr("Reverse"), count >= 1, half) {
                    app.run("vector.reverse", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_vec_simp", Some(Icon::Smooth), tr("Simplify"), count >= 1, half) {
                    app.run("vector.simplify", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_vec_join", Some(Icon::TrimJoin), tr("Join"), count >= 1, half) {
                    app.run("vector.join", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_vec_sjoin", Some(Icon::Curvature), tr("Smooth join"), count >= 1, half) {
                    app.run("vector.smoothJoin", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_vec_textpath", Some(Icon::TextOnPath), tr("Text on path"), count >= 2, w) {
                app.run("text.onPath", json!({}));
            }

            section_title(ui, &t, tr("Structure & Frame"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_obj_frame", Some(Icon::Frame), tr("Frame selection"), count >= 1, half) {
                    app.run("object.frameSelection", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_obj_unframe", Some(Icon::Detach), tr("Remove frame"), count >= 1, half) {
                    app.run("object.removeFrame", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_obj_grp", Some(Icon::Group), tr("Group"), count >= 2, half) {
                    app.run("object.group", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_obj_ugrp", Some(Icon::Detach), tr("Ungroup"), count >= 1, half) {
                    app.run("object.ungroup", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_obj_mask", Some(Icon::Mask), tr("Mask"), count >= 2, half) {
                    app.run("object.mask", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_obj_rmask", None, tr("Unmask"), count >= 1, half) {
                    app.run("object.releaseMask", json!({"ids": ids}));
                }
            });

            section_title(ui, &t, tr("Quick paint & Raster"));
            if action_button(ui, &t, "dk_obj_swap", Some(Icon::Swap), tr("Swap fill / stroke"), count >= 1, w) {
                app.run("object.swapFillStroke", json!({"ids": ids}));
            }
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_obj_rmf", None, tr("No fill"), count >= 1, half) {
                    app.run("object.removeFill", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_obj_rms", None, tr("No stroke"), count >= 1, half) {
                    app.run("object.removeStroke", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_obj_rast2x", Some(Icon::Grid), tr("Rasterize 2x"), count >= 1, half) {
                    app.run("object.rasterize", json!({"ids": ids, "scale": 2.0}));
                }
                if action_button(ui, &t, "dk_obj_thumb", Some(Icon::Vector), tr("Set thumbnail"), count == 1, half) {
                    if let Some(id) = ids.first() {
                        app.run("object.setThumbnail", json!({"id": id}));
                    }
                }
            });

            if count == 0 {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select paths or shapes to edit")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

/// **Guidelines & Grid** docker (`guides`): view overlays, snapping, and clearing guides.
pub(super) fn guides(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let Ok(v) = app.session.ds().map(|d| d.view.clone()) else { return };

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            section_title(ui, &t, tr("Display"));
            for (id, label, cmd, on) in [
                ("dk_gd_rulers", tr("Rulers"), "view.rulers", v.rulers),
                ("dk_gd_lgrid", tr("Layout grids"), "view.layoutGrids", v.layout_grids),
                ("dk_gd_pgrid", tr("Pixel grid"), "view.pixelGrid", v.pixel_grid),
                ("dk_gd_out", tr("Outlines"), "view.outlines", v.outlines),
            ] {
                if mode_chip(ui, &t, id, label, on, w) {
                    app.run(cmd, json!({}));
                }
                ui.add_space(4.0);
            }

            section_title(ui, &t, tr("Snapping"));
            for (id, label, cmd, on) in [
                ("dk_gd_sobj", tr("Snap to objects"), "view.snapObjects", v.snap_objects),
                ("dk_gd_sgeo", tr("Snap to geometry"), "view.snapGeometry", v.snap_geometry),
                ("dk_gd_spx", tr("Snap to pixel grid"), "view.snapPixel", v.snap_pixel),
            ] {
                if mode_chip(ui, &t, id, label, on, w) {
                    app.run(cmd, json!({}));
                }
                ui.add_space(4.0);
            }

            section_title(ui, &t, tr("Snap targets"));
            for (id, label, mode) in [
                ("dk_gd_m_node", tr("Nodes"), "node"),
                ("dk_gd_m_mid", tr("Midpoints"), "midpoint"),
                ("dk_gd_m_quad", tr("Quadrants"), "quadrant"),
                ("dk_gd_m_ctr", tr("Centers"), "center"),
                ("dk_gd_m_int", tr("Intersections"), "intersection"),
            ] {
                let on = figcraft_engine::snap_mode_on(mode);
                if mode_chip(ui, &t, id, label, on, w) {
                    app.run("view.snapMode", json!({"mode": mode}));
                }
                ui.add_space(4.0);
            }

            section_title(ui, &t, tr("Guides"));
            if action_button(ui, &t, "dk_gd_clear", Some(Icon::Close), tr("Clear all guides"), true, w) {
                app.run("guide.clear", json!({}));
            }
        });
    });
}

/// **Hints** docker (`hints`): live TraceDraw-style guide for the active tool & modifiers.
pub(super) fn hints(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let tool = app.session.tool.tool;
    let shortcut = crate::toolbar::pretty_shortcut(tool.shortcut());
    let hint = crate::workspace::status_bar::tool_modifier_hints(tool);

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            section_title(ui, &t, tr("Active tool"));
            ui.label(egui::RichText::new(tr(tool.label())).font(semibold(14.0)).color(t.text));
            if !shortcut.is_empty() {
                ui.add_space(2.0);
                ui.label(egui::RichText::new(format!("{} {shortcut}", tr("Shortcut:"))).font(regular(11.5)).color(t.accent_text));
            }
            section_title(ui, &t, tr("Controls & modifiers"));
            for part in hint.split(" · ") {
                let (r, _) = ui.allocate_exact_size(vec2(w, 0.0), Sense::hover());
                let _ = r;
                ui.label(egui::RichText::new(format!("• {part}")).font(regular(12.0)).color(t.text_secondary));
                ui.add_space(3.0);
            }
        });
    });
}

/// **Transformations** docker (`transform`): direct X/Y/W/H/Rot editing, nudge, flip & rotate.
pub(super) fn transform(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();
    let Ok(doc) = app.session.doc().cloned() else { return };

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);

            if count == 0 {
                section_title(ui, &t, tr("Transformations"));
                ui.label(egui::RichText::new(tr("Select objects to transform")).font(regular(11.5)).color(t.text_tertiary));
                return;
            }

            let x_of = |n: &figcraft_doc::Node| (doc.frame_relative(n.id).as_coeffs()[4] * 100.0).round() / 100.0;
            let y_of = |n: &figcraft_doc::Node| (doc.frame_relative(n.id).as_coeffs()[5] * 100.0).round() / 100.0;
            let w_of = |n: &figcraft_doc::Node| (n.width * 100.0).round() / 100.0;
            let h_of = |n: &figcraft_doc::Node| (n.height * 100.0).round() / 100.0;
            let r_of = |n: &figcraft_doc::Node| (figcraft_geom::rotation_degrees(doc.world_transform(n.id)) * 100.0).round() / 100.0;

            section_title(ui, &t, tr("Position"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let ex = widgets::number_field_mixed(ui, Id::unique("dk_tr_x"), Lead::Text("X"), crate::right::common(&doc, &sel, x_of), "", half, 1.0);
                app.field_of(&ids, "x", ex, x_of, |v| json!(v));
                let ey = widgets::number_field_mixed(ui, Id::unique("dk_tr_y"), Lead::Text("Y"), crate::right::common(&doc, &sel, y_of), "", half, 1.0);
                app.field_of(&ids, "y", ey, y_of, |v| json!(v));
            });

            section_title(ui, &t, tr("Size"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let ew = widgets::number_field_mixed(ui, Id::unique("dk_tr_w"), Lead::Text("W"), crate::right::common(&doc, &sel, w_of), "", half, 1.0);
                app.field_of(&ids, "width", ew, w_of, |v| json!(v.max(0.01)));
                let eh = widgets::number_field_mixed(ui, Id::unique("dk_tr_h"), Lead::Text("H"), crate::right::common(&doc, &sel, h_of), "", half, 1.0);
                app.field_of(&ids, "height", eh, h_of, |v| json!(v.max(0.01)));
            });

            section_title(ui, &t, tr("Angle & Mirror"));
            let er = widgets::number_field_mixed(ui, Id::unique("dk_tr_rot"), Lead::Icon(Icon::Angle, tr("Rotation")), crate::right::common(&doc, &sel, r_of), "°", w, 1.0);
            app.field_of(&ids, "absoluteRotation", er, r_of, |v| json!(v));
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_tr_fh", Some(Icon::FlipH), tr("Flip H"), true, half) {
                    app.run("object.flipH", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_tr_fv", Some(Icon::FlipV), tr("Flip V"), true, half) {
                    app.run("object.flipV", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_tr_rl", Some(Icon::Rotate), tr("-90°"), true, half) {
                    app.run("object.rotateLeft", json!({"ids": ids}));
                }
                if action_button(ui, &t, "dk_tr_rr", Some(Icon::Rotate), tr("+90°"), true, half) {
                    app.run("object.rotateRight", json!({"ids": ids}));
                }
            });
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_tr_r180", Some(Icon::Rotate), tr("Rotate 180°"), true, w) {
                app.run("object.rotate180", json!({"ids": ids}));
            }

            if let Some(bounds) = doc.bounds_of(&sel) {
                section_title(ui, &t, tr("Rotation origin (9-pt)"));
                let cell = 24.0;
                for row in 0..3 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for col in 0..3 {
                            let fx = col as f64 * 0.5;
                            let fy = row as f64 * 0.5;
                            let px = bounds.x0 + (bounds.x1 - bounds.x0) * fx;
                            let py = bounds.y0 + (bounds.y1 - bounds.y0) * fy;
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(cell), Sense::hover());
                            let resp = ui.interact(r, ui.scope_id().with(("dk_tr_orig", row, col)), Sense::click());
                            ui.painter().rect_filled(r, CornerRadius::same(4), if resp.hovered() { t.selected_row } else { t.field });
                            ui.painter().rect_stroke(r, CornerRadius::same(4), Stroke::new(1.0, t.border), StrokeKind::Inside);
                            ui.painter().circle_filled(r.center(), if row == 1 && col == 1 { 3.5 } else { 2.5 }, t.icon);
                            if resp.clicked() {
                                if row == 1 && col == 1 {
                                    app.run("transform.setRotationOrigin", json!({"reset": true}));
                                } else {
                                    app.run("transform.setRotationOrigin", json!({"x": px, "y": py}));
                                }
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            }
        });
    });
}

/// **Object Info & Cleanup** docker (`cleanup`): document stats and one-click vector cleanup.
pub(super) fn cleanup(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let sel = app.session.selection();
    let count = sel.len();
    let ids = sel.clone();
    let Ok(doc) = app.session.doc() else { return };
    let total_nodes = doc.ids().count();
    let bounds_text = doc
        .bounds_of(&sel)
        .map(|b| format!("{} × {} px", crate::canvas::fmt(b.x1 - b.x0), crate::canvas::fmt(b.y1 - b.y0)))
        .unwrap_or_else(|| "—".to_string());

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);

            section_title(ui, &t, tr("Document summary"));
            ui.label(egui::RichText::new(format!("{}: {total_nodes}", tr("Total objects"))).font(regular(12.0)).color(t.text));
            ui.label(egui::RichText::new(format!("{}: {count}", tr("Selected"))).font(regular(12.0)).color(t.text_secondary));
            ui.label(egui::RichText::new(format!("{}: {bounds_text}", tr("Bounds"))).font(regular(12.0)).color(t.text_secondary));

            section_title(ui, &t, tr("Cleanup actions"));
            for (id, icon, label, cmd) in [
                ("dk_cl_round", Icon::Grid, tr("Round to pixels"), "arrange.roundToPixels"),
                ("dk_cl_simp", Icon::Smooth, tr("Simplify paths"), "vector.simplify"),
                ("dk_cl_flat", Icon::Vector, tr("Flatten vectors"), "vector.flatten"),
                ("dk_cl_bflat", Icon::Boolean, tr("Flatten booleans"), "bool.flatten"),
                ("dk_cl_out", Icon::StrokeIcon, tr("Outline strokes"), "vector.outlineStroke"),
            ] {
                if action_button(ui, &t, id, Some(icon), label, count >= 1, w) {
                    let params = if cmd == "vector.simplify" {
                        json!({"ids": ids, "tolerance": 1.0})
                    } else {
                        json!({"ids": ids})
                    };
                    app.run(cmd, params);
                    app.toast(format!("{label} ({count})"));
                }
                ui.add_space(4.0);
            }
            section_title(ui, &t, tr("Prepress & Export"));
            let half = ((w - 6.0) / 2.0).max(60.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if action_button(ui, &t, "dk_cl_exp", Some(Icon::Export), tr("Export..."), true, half) {
                    crate::menus::invoke(app, "file.export");
                }
                if action_button(ui, &t, "dk_cl_svg", Some(Icon::Vector), tr("Export SVG"), true, half) {
                    crate::menus::invoke(app, "file.exportSvg");
                }
            });
            if count == 0 {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(tr("Select objects to clean up")).font(regular(11.5)).color(t.text_tertiary));
            }
        });
    });
}

#[derive(Clone, Copy)]
struct ContourUi {
    steps: f64,
    offset: f64,
    direction: &'static str,
    corners: &'static str,
    fill_to: [u8; 4],
}

impl Default for ContourUi {
    fn default() -> Self {
        Self { steps: 3.0, offset: 10.0, direction: "outside", corners: "miter", fill_to: [255, 255, 255, 255] }
    }
}

fn contour_params(st: &ContourUi) -> serde_json::Value {
    json!({
        "steps": st.steps.round().clamp(1.0, 100.0) as u32,
        "offset": st.offset.max(0.5),
        "direction": st.direction,
        "corners": st.corners,
        "fillTo": format!("#{:02X}{:02X}{:02X}", st.fill_to[0], st.fill_to[1], st.fill_to[2]),
    })
}

/// **Contour** docker (`contour`): live `vector.contour` / `vector.contourUpdate` / `vector.contourExpand`.
pub(super) fn contour(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let state_id = Id::unique("docker_contour_state");
    let mut st = ui.ctx().data(|d| d.get_temp::<ContourUi>(state_id)).unwrap_or_default();
    let sel = app.session.selection();
    let has_sel = !sel.is_empty();

    let active_contour = if sel.len() == 1 {
        app.session.doc().ok().and_then(|doc| {
            doc.node(sel[0])?.plugin_data.contains_key("figcraft.contour").then_some(sel[0])
        })
    } else {
        None
    };

    let last_sync_id = Id::unique("docker_contour_synced");
    let synced: Option<u64> = ui.ctx().data(|d| d.get_temp(last_sync_id));
    if let Some(cid) = active_contour
        && synced != Some(cid.0)
    {
        if let Ok(doc) = app.session.doc()
            && let Some(raw) = doc.node(cid).and_then(|n| n.plugin_data.get("figcraft.contour"))
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(raw)
        {
            if let Some(x) = v.get("steps").and_then(|x| x.as_f64()) {
                st.steps = x.clamp(1.0, 100.0);
            }
            if let Some(x) = v.get("offset").and_then(|x| x.as_f64()) {
                st.offset = x.max(0.5);
            }
            if let Some(d) = v.get("direction").and_then(|x| x.as_str()) {
                st.direction = match d {
                    "inside" => "inside",
                    "both" => "both",
                    "center" => "center",
                    _ => "outside",
                };
            }
            if let Some(c) = v.get("corners").and_then(|x| x.as_str()) {
                st.corners = match c {
                    "round" => "round",
                    "bevel" => "bevel",
                    _ => "miter",
                };
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(last_sync_id, cid.0));
    } else if active_contour.is_none() {
        ui.ctx().data_mut(|d| d.remove::<u64>(last_sync_id));
    }

    let is_contour = active_contour.is_some();

    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            let w = (ui.available_width() - PAD).max(140.0);
            let half = ((w - 6.0) / 2.0).max(60.0);
            let third = ((w - 8.0) / 3.0).max(40.0);
            let mut changed = false;

            section_title(ui, &t, tr("Direction"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (dir, label) in [("outside", tr("Outside")), ("inside", tr("Inside"))] {
                    if mode_chip(ui, &t, ("dk_cnt_d", dir), label, st.direction == dir, half) {
                        st.direction = dir;
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (dir, label) in [("both", tr("Both")), ("center", tr("Center"))] {
                    if mode_chip(ui, &t, ("dk_cnt_d", dir), label, st.direction == dir, half) {
                        st.direction = dir;
                        changed = true;
                    }
                }
            });

            section_title(ui, &t, tr("Parameters"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_cnt_steps"), Lead::Text("N"), Some(st.steps), "", half, 1.0)) {
                    st.steps = v.clamp(1.0, 100.0);
                    changed = true;
                }
                if let Some(v) = field_val(widgets::number_field(ui, Id::unique("dk_cnt_off"), Lead::Icon(Icon::Gap, tr("Offset")), Some(st.offset), "", half, 0.5)) {
                    st.offset = v.clamp(0.5, 200.0);
                    changed = true;
                }
            });

            section_title(ui, &t, tr("Corners"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (c, label) in [("miter", tr("Miter")), ("round", tr("Round")), ("bevel", tr("Bevel"))] {
                    if mode_chip(ui, &t, ("dk_cnt_c", c), label, st.corners == c, third) {
                        st.corners = c;
                        changed = true;
                    }
                }
            });

            section_title(ui, &t, tr("End color"));
            ui.horizontal(|ui| {
                if ui.color_edit_button_srgba_unmultiplied(&mut st.fill_to).changed() {
                    changed = true;
                }
                ui.label(egui::RichText::new(format!("#{:02X}{:02X}{:02X}", st.fill_to[0], st.fill_to[1], st.fill_to[2])).font(regular(12.0)).color(t.text_secondary));
            });

            if changed && is_contour && has_sel {
                app.run("vector.contourUpdate", contour_params(&st));
            }

            ui.add_space(10.0);
            let label = if is_contour { tr("Update contour") } else { tr("Apply contour") };
            if action_button(ui, &t, "dk_cnt_apply", Some(if is_contour { Icon::Check } else { Icon::Plus }), label, has_sel, w) {
                if is_contour {
                    app.run("vector.contourUpdate", contour_params(&st));
                } else {
                    app.run("vector.contour", contour_params(&st));
                }
            }
            ui.add_space(5.0);
            if action_button(ui, &t, "dk_cnt_expand", None, tr("Expand contour"), is_contour, w) {
                app.run("vector.contourExpand", json!({}));
            }
            if !has_sel {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Select a shape to contour")).font(regular(11.5)).color(t.text_tertiary));
            } else if is_contour {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(tr("Editing live Contour group")).font(regular(11.5)).color(t.accent_text));
            }
        });
    });

    ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
}

