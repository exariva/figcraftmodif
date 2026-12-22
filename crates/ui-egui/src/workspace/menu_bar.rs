//! Horizontal menu bar, Customize menu, and customizable Focus Mode pill for [`Workspace::Studio`].

use egui::{CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::FigApp;
use crate::a11y::{self, Tip};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::menus::{self, TOP_MENUS};
use crate::theme::{Tokens, regular, semibold};
use crate::workspace::{ICON_WEIGHT, check_bar_right_click, customize_bars_menu, focus_keep_items, mini_icon_button, toggle_focus_mode};

/// Base height of the Studio menu bar (multiplied by `studio.scale()`).
pub const BASE_HEIGHT: f32 = 34.0;

fn popup_id() -> Id {
    Id::unique("studio_menubar_popup")
}

/// Draw the Studio horizontal menu bar (or Stripe command header) below the tab bar.
pub fn show(app: &mut FigApp, ui: &mut Ui, t: &Tokens) {
    if app.ui.workspace.is_stripe() {
        show_stripe(app, ui, t);
        return;
    }
    let sc = app.ui.studio.scale();
    let h = (BASE_HEIGHT * sc).round();
    let btn_h = (26.0 * sc).round();
    let font_size = 13.0 * sc;

    let panel_resp = egui::Panel::top("studio_menu_bar")
        .exact_size(h)
        .resizable(false)
        .frame(egui::Frame::NONE.fill(t.bg).inner_margin(egui::Margin::symmetric(8, 0)))
        .show(ui, |ui| {
            a11y::container(ui, egui::accesskit::Role::MenuBar, tr("Menu bar"));
            ui.set_height(h);
            let bar_rect = ui.max_rect();
            ui.painter().hline(bar_rect.x_range(), bar_rect.max.y - 0.5, Stroke::new(1.0, t.border));

            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;

                // Top-level menus (single interact per button, zero click-stealing).
                let mut open_anchor: Option<(Rect, bool)> = None;
                for &name in TOP_MENUS {
                    if name == "Plugins" && ui.ctx().embed_viewports() {
                        continue;
                    }
                    let label = tr(name);
                    let galley = ui.painter().layout_no_wrap(label.to_string(), regular(font_size), t.text);
                    let w = galley.size().x + 16.0;
                    let (r, _) = ui.allocate_exact_size(vec2(w, btn_h), Sense::hover());
                    let resp = ui.interact(r, ui.scope_id().with(("st_mb", name)), Sense::click());
                    let active = app.ui.studio.open_menu == Some(name);
                    a11y::menu_button(&resp, label, active);

                    if active {
                        ui.painter().rect_filled(r, CornerRadius::same(6), t.selected_row);
                        open_anchor = Some((r, false));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
                        if app.ui.studio.open_menu.is_some() {
                            app.ui.studio.open_menu = Some(name);
                            menus::forget_tree(ui.ctx(), popup_id());
                            open_anchor = Some((r, true));
                        }
                    }
                    ui.painter().galley(
                        pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0),
                        galley,
                        if active { t.accent_text } else { t.text },
                    );

                    if resp.clicked() {
                        if active {
                            app.ui.studio.open_menu = None;
                            menus::forget_tree(ui.ctx(), popup_id());
                        } else {
                            app.ui.studio.open_menu = Some(name);
                            menus::forget_tree(ui.ctx(), popup_id());
                            open_anchor = Some((r, true));
                        }
                    }
                }

                // Right-aligned controls: Account/People, Present, Share, Customize, Fullscreen focus mode.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    if mini_icon_button(
                        ui,
                        t,
                        "st_mb_focus",
                        Icon::WinMaximize,
                        btn_h,
                        app.ui.studio.focus_mode,
                        true,
                        tr("Fullscreen focus mode"),
                    )
                    .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        toggle_focus_mode(app, &ctx);
                    }

                    let cust_label = tr("Customize");
                    let galley = ui.painter().layout_no_wrap(cust_label.to_string(), regular(12.0 * sc), t.text_secondary);
                    let cw = galley.size().x + 28.0 * sc;
                    let (cr, _) = ui.allocate_exact_size(vec2(cw, btn_h), Sense::hover());
                    let cresp = ui.interact(cr, ui.scope_id().with("st_mb_cust"), Sense::click()).tip(tr("Customize workspace bars"));
                    if cresp.hovered() {
                        ui.painter().rect_filled(cr, CornerRadius::same(6), t.hover);
                    }
                    icons::paint_weighted(
                        ui.painter(),
                        Rect::from_center_size(pos2(cr.min.x + 12.0 * sc, cr.center().y), vec2(15.0 * sc, 15.0 * sc)),
                        Icon::Adjust,
                        t.icon,
                        ICON_WEIGHT,
                    );
                    ui.painter().galley(pos2(cr.min.x + 22.0 * sc, cr.center().y - galley.size().y / 2.0), galley, t.text);
                    crate::right::menu_popup(&cresp).width(230.0).show(|ui| {
                        customize_bars_menu(app, ui);
                    });

                    crate::workspace::vsep(ui, t, h - 12.0);

                    // Share button (moved out of Dockers panel).
                    let sh_label = ui.painter().layout_no_wrap(tr("Share").to_string(), semibold(11.5 * sc), t.accent_on);
                    let sh_w = (sh_label.size().x + 20.0 * sc).max(52.0 * sc);
                    let (sh_r, _) = ui.allocate_exact_size(vec2(sh_w, btn_h), Sense::hover());
                    let sh_resp = ui.interact(sh_r, ui.scope_id().with("st_mb_share"), Sense::click()).tip(tr("Share: live session, export"));
                    ui.painter().rect_filled(sh_r, CornerRadius::same(6), if sh_resp.hovered() { t.accent_hover } else { t.accent });
                    ui.painter().galley(sh_r.center() - sh_label.size() / 2.0, sh_label, t.accent_on);
                    crate::live::share_popover(app, &sh_resp);

                    // Present button + preview menu (moved out of Dockers panel).
                    let (pl_r, _) = ui.allocate_exact_size(vec2(38.0 * sc, btn_h), Sense::hover());
                    let (tri_r, chev_r) = (
                        Rect::from_min_max(pl_r.min, pos2(pl_r.max.x - 14.0 * sc, pl_r.max.y)),
                        Rect::from_min_max(pos2(pl_r.max.x - 14.0 * sc, pl_r.min.y), pl_r.max),
                    );
                    let present_keys = crate::toolbar::pretty_shortcut(crate::shortcuts::shortcut("proto.present").unwrap_or(""));
                    let presp = ui.interact(tri_r, ui.scope_id().with("st_mb_play"), Sense::click()).tip(format!("{}  {present_keys}", tr("Present")));
                    let mresp = ui.interact(chev_r, ui.scope_id().with("st_mb_play_menu"), Sense::click()).tip(tr("Present or preview"));
                    if presp.hovered() || mresp.hovered() {
                        ui.painter().rect_filled(pl_r, CornerRadius::same(6), t.hover);
                    }
                    icons::paint_weighted(
                        ui.painter(),
                        Rect::from_center_size(tri_r.center(), vec2(15.0 * sc, 15.0 * sc)),
                        Icon::Play,
                        t.icon,
                        ICON_WEIGHT,
                    );
                    icons::paint_weighted(
                        ui.painter(),
                        Rect::from_center_size(chev_r.center(), vec2(10.0 * sc, 10.0 * sc)),
                        Icon::Chevron,
                        t.icon_secondary,
                        ICON_WEIGHT,
                    );
                    if presp.clicked() {
                        app.run("proto.present", serde_json::json!({}));
                    }
                    crate::right::menu_popup(&mresp).width(190.0).show(|ui| {
                        if crate::right::menu_item(ui, tr("Present"), &present_keys) {
                            app.run("proto.present", serde_json::json!({}));
                            ui.close();
                        }
                        let (label, cmd) = if app.ui.preview.is_some() {
                            (tr("Close preview"), "proto.closePreview")
                        } else {
                            (tr("Preview"), "proto.preview")
                        };
                        if crate::right::menu_item(ui, label, "") {
                            app.run(cmd, serde_json::json!({}));
                            ui.close();
                        }
                    });

                    // Account / live session people bar (moved out of Dockers panel).
                    let (pb_r, _) = ui.allocate_exact_size(vec2(72.0 * sc, h), Sense::hover());
                    crate::live::people_bar(app, ui, pb_r);
                });

                if let Some((anchor, just_opened)) = open_anchor {
                    draw_dropdown(app, ui.ctx(), t, anchor, just_opened);
                }
            });
        });

    let rect = panel_resp.response.rect;
    app.ui.studio.menu_bar_rect = Some(rect);
    check_bar_right_click(app, ui.ctx(), rect);
}

/// Stripe workspace top command header (`42px`):
/// Left: `☰ Menu` dropdown + `Search commands... Ctrl+K` pill.
/// Center: Segmented mode switcher (`Design | Prototype | Inspect`).
/// Right: Account, Preview, Share CTA, Customize, Focus.
fn show_stripe(app: &mut FigApp, ui: &mut Ui, t: &Tokens) {
    let sc = app.ui.studio.scale();
    let h = (42.0 * sc).round();
    let btn_h = (28.0 * sc).round();
    let font_size = 12.5 * sc;

    let panel_resp = egui::Panel::top("studio_menu_bar")
        .exact_size(h)
        .resizable(false)
        .frame(egui::Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(12, 0)))
        .show(ui, |ui| {
            a11y::container(ui, egui::accesskit::Role::MenuBar, tr("Command header"));
            ui.set_height(h);
            let bar_rect = ui.max_rect();
            ui.painter().hline(bar_rect.x_range(), bar_rect.max.y - 0.5, Stroke::new(1.0, t.border));

            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                // 1. Compact Menu dropdown pill.
                let menu_label = tr("Menu");
                let menu_g = ui.painter().layout_no_wrap(menu_label.to_string(), semibold(font_size), t.text);
                let mw = menu_g.size().x + 36.0 * sc;
                let (mr, _) = ui.allocate_exact_size(vec2(mw, btn_h), Sense::hover());
                let mresp = ui.interact(mr, ui.scope_id().with("stripe_menu_btn"), Sense::click()).tip(tr("Application menu"));
                let mopen = app.ui.studio.open_menu.is_some();
                ui.painter().rect_filled(mr, CornerRadius::same(6), if mopen { t.selected_row } else if mresp.hovered() { t.hover } else { t.field });
                ui.painter().rect_stroke(mr, CornerRadius::same(6), Stroke::new(1.0, if mopen { t.accent } else { t.border }), StrokeKind::Inside);
                icons::paint_weighted(ui.painter(), Rect::from_center_size(pos2(mr.min.x + 13.0 * sc, mr.center().y), vec2(14.0 * sc, 14.0 * sc)), Icon::Menu, if mopen { t.accent_text } else { t.icon }, ICON_WEIGHT);
                ui.painter().galley(pos2(mr.min.x + 25.0 * sc, mr.center().y - menu_g.size().y / 2.0), menu_g, if mopen { t.accent_text } else { t.text });
                let mut just_opened = false;
                if mresp.clicked() {
                    if mopen {
                        app.ui.studio.open_menu = None;
                        menus::forget_tree(ui.ctx(), popup_id());
                    } else {
                        app.ui.studio.open_menu = Some("File");
                        menus::forget_tree(ui.ctx(), popup_id());
                        just_opened = true;
                    }
                }

                // 2. Stripe Command Search pill (opens Actions / Command palette).
                let search_w = (210.0 * sc).min((ui.available_width() * 0.25).max(120.0));
                let (sr, _) = ui.allocate_exact_size(vec2(search_w, btn_h), Sense::hover());
                let sresp = ui.interact(sr, ui.scope_id().with("stripe_cmd_search"), Sense::click()).tip(tr("Search tools & commands (Ctrl+K)"));
                ui.painter().rect_filled(sr, CornerRadius::same(6), if sresp.hovered() { t.hover } else { t.field });
                ui.painter().rect_stroke(sr, CornerRadius::same(6), Stroke::new(1.0, if sresp.hovered() { t.border_strong } else { t.border }), StrokeKind::Inside);
                icons::paint_weighted(ui.painter(), Rect::from_center_size(pos2(sr.min.x + 13.0 * sc, sr.center().y), vec2(13.0 * sc, 13.0 * sc)), Icon::Search, t.icon_secondary, ICON_WEIGHT);
                let ph = ui.painter().layout_no_wrap(tr("Search commands...").to_string(), regular(11.5 * sc), t.text_tertiary);
                ui.painter().galley(pos2(sr.min.x + 25.0 * sc, sr.center().y - ph.size().y / 2.0), ph, t.text_tertiary);
                let kbd = ui.painter().layout_no_wrap("Ctrl+K".to_string(), regular(10.0 * sc), t.text_tertiary);
                ui.painter().galley(pos2(sr.max.x - kbd.size().x - 8.0 * sc, sr.center().y - kbd.size().y / 2.0), kbd, t.text_tertiary);
                if sresp.clicked() {
                    crate::menus::toggle_palette(&mut app.ui);
                }

                // 3. Segmented Mode Switcher (Design | Prototype | Inspect).
                let tabs = [
                    (crate::RightTab::Design, tr("Design")),
                    (crate::RightTab::Prototype, tr("Prototype")),
                    (crate::RightTab::Inspect, tr("Inspect")),
                ];
                let seg_w = 216.0 * sc;
                let (segr, _) = ui.allocate_exact_size(vec2(seg_w, btn_h), Sense::hover());
                ui.painter().rect_filled(segr, CornerRadius::same(6), t.field);
                ui.painter().rect_stroke(segr, CornerRadius::same(6), Stroke::new(1.0, t.border), StrokeKind::Inside);
                let each_w = (seg_w - 4.0) / 3.0;
                for (i, (tab, label)) in tabs.iter().enumerate() {
                    let tr_rect = Rect::from_min_size(pos2(segr.min.x + 2.0 + i as f32 * each_w, segr.min.y + 2.0), vec2(each_w, btn_h - 4.0));
                    let resp = ui.interact(tr_rect, ui.scope_id().with(("stripe_mode", i)), Sense::click());
                    let active = app.ui.right_tab == *tab;
                    if active {
                        ui.painter().rect_filled(tr_rect, CornerRadius::same(4), t.panel);
                        ui.painter().rect_stroke(tr_rect, CornerRadius::same(4), Stroke::new(1.0, t.border), StrokeKind::Inside);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(tr_rect, CornerRadius::same(4), t.hover);
                    }
                    ui.painter().text(
                        tr_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        if active { semibold(11.5 * sc) } else { regular(11.5 * sc) },
                        if active { t.accent_text } else { t.text_secondary },
                    );
                    if resp.clicked() {
                        app.ui.right_tab = *tab;
                    }
                }

                // 4. Right-aligned actions: Focus, Customize, Share CTA, Preview, People.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if mini_icon_button(ui, t, "st_mb_focus", Icon::WinMaximize, btn_h, app.ui.studio.focus_mode, true, tr("Fullscreen focus mode")).clicked() {
                        let ctx = ui.ctx().clone();
                        toggle_focus_mode(app, &ctx);
                    }
                    if mini_icon_button(ui, t, "st_mb_cust", Icon::Adjust, btn_h, false, true, tr("Customize workspace bars")).clicked() {
                        app.ui.studio.customize_popup_pos = Some(pos2(bar_rect.max.x - 220.0, bar_rect.max.y + 4.0));
                    }
                    let sh_label = ui.painter().layout_no_wrap(tr("Share").to_string(), semibold(11.5 * sc), t.accent_on);
                    let sh_w = (sh_label.size().x + 22.0 * sc).max(56.0 * sc);
                    let (sh_r, _) = ui.allocate_exact_size(vec2(sh_w, btn_h), Sense::hover());
                    let sh_resp = ui.interact(sh_r, ui.scope_id().with("stripe_mb_share"), Sense::click()).tip(tr("Share: live session, export"));
                    ui.painter().rect_filled(sh_r, CornerRadius::same(6), if sh_resp.hovered() { t.accent_hover } else { t.accent });
                    ui.painter().galley(sh_r.center() - sh_label.size() / 2.0, sh_label, t.accent_on);
                    crate::live::share_popover(app, &sh_resp);

                    if mini_icon_button(ui, t, "stripe_mb_play", Icon::Play, btn_h, false, true, tr("Present")).clicked() {
                        app.run("proto.present", serde_json::json!({}));
                    }
                    let (pb_r, _) = ui.allocate_exact_size(vec2(68.0 * sc, h), Sense::hover());
                    crate::live::people_bar(app, ui, pb_r);
                });

                if app.ui.studio.open_menu.is_some() {
                    draw_stripe_menu_popup(app, ui.ctx(), t, mr, just_opened);
                }
            });
        });

    let rect = panel_resp.response.rect;
    app.ui.studio.menu_bar_rect = Some(rect);
    check_bar_right_click(app, ui.ctx(), rect);
}

fn draw_stripe_menu_popup(app: &mut FigApp, ctx: &egui::Context, t: &Tokens, anchor: Rect, just_opened: bool) {
    let mut ran = false;
    let screen = ctx.content_rect();
    let max_h = (screen.max.y - anchor.max.y - 16.0).max(160.0);
    let height_key = popup_id().with("stripe_content_h");
    let last_h = ctx.data(|d| d.get_temp::<f32>(height_key)).unwrap_or(0.0);
    let area = egui::Area::new(popup_id())
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(anchor.min.x, anchor.max.y + 4.0))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(t.menu)
                .stroke(Stroke::new(1.0, t.border_strong))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_min_width(220.0);
                    let mut draw_items = |ui: &mut Ui| {
                        for &cat in TOP_MENUS {
                            if cat == "Plugins" && ctx.embed_viewports() {
                                continue;
                            }
                            if crate::menus::submenu(ui, cat, tr(cat), t, |ui| {
                                if menus::menu_level(app, ui, cat) { Some(()) } else { None }
                            }).is_some() {
                                ran = true;
                            }
                        }
                    };
                    if last_h <= max_h {
                        let top = ui.cursor().min.y;
                        draw_items(ui);
                        let h = ui.min_rect().max.y - top;
                        ctx.data_mut(|d| d.insert_temp(height_key, h));
                        if h > max_h {
                            ctx.request_repaint();
                        }
                    } else {
                        let shown = egui::ScrollArea::vertical()
                            .max_height(max_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| draw_items(ui));
                        ctx.data_mut(|d| d.insert_temp(height_key, shown.content_size.y));
                    }
                });
        });

    let outside = !just_opened
        && ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p))
        });
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if ran || outside || esc {
        app.ui.studio.open_menu = None;
        menus::forget_tree(ctx, popup_id());
    }
}

fn draw_dropdown(app: &mut FigApp, ctx: &egui::Context, t: &Tokens, anchor: Rect, just_opened: bool) {
    let Some(name) = app.ui.studio.open_menu else { return };
    let mut ran = false;
    let screen = ctx.content_rect();
    let max_h = (screen.max.y - anchor.max.y - 16.0).max(160.0);
    let height_key = popup_id().with(("content_h", name));
    let last_h = ctx.data(|d| d.get_temp::<f32>(height_key)).unwrap_or(0.0);
    let area = egui::Area::new(popup_id())
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(anchor.min.x.min((screen.max.x - 240.0).max(screen.min.x)), anchor.max.y + 2.0))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(t.menu)
                .stroke(Stroke::new(1.0, t.border_strong))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_min_width(220.0);
                    if last_h <= max_h {
                        let top = ui.cursor().min.y;
                        ran = menus::menu_level(app, ui, name);
                        let h = ui.min_rect().max.y - top;
                        ctx.data_mut(|d| d.insert_temp(height_key, h));
                        if h > max_h {
                            ctx.request_repaint();
                        }
                    } else {
                        let shown = egui::ScrollArea::vertical()
                            .max_height(max_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| menus::menu_level(app, ui, name));
                        ran = shown.inner;
                        ctx.data_mut(|d| d.insert_temp(height_key, shown.content_size.y));
                    }
                });
        });

    let outside = !just_opened
        && ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p))
        });
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if ran || outside || esc {
        app.ui.studio.open_menu = None;
        menus::forget_tree(ctx, popup_id());
    }
}

/// Floating pill shown in Focus Mode so the user can customize kept elements or exit cleanly.
pub fn focus_exit_pill(app: &mut FigApp, ctx: &egui::Context, t: &Tokens) {
    if !app.ui.studio.focus_mode {
        return;
    }
    let canvas = app.canvas.rect;
    if canvas.width() < 160.0 {
        return;
    }
    let label = tr("Exit focus mode");
    let w = 166.0;
    let h = 34.0;
    let pos = pos2(canvas.max.x - w - 12.0, canvas.min.y + 12.0);
    egui::Area::new(Id::unique("studio_focus_exit"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let (pill_r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            ui.painter().rect_filled(pill_r, CornerRadius::same(17), t.panel);
            ui.painter().rect_stroke(pill_r, CornerRadius::same(17), Stroke::new(1.0, t.border_strong), StrokeKind::Inside);

            // Exit button on the left side of the pill.
            let exit_r = Rect::from_min_max(pill_r.min, pos2(pill_r.max.x - 32.0, pill_r.max.y));
            let resp = ui.interact(exit_r, ui.scope_id().with("st_focus_exit_btn"), Sense::click()).tip(tr("Exit fullscreen focus mode"));
            a11y::button(&resp, label);
            if resp.hovered() {
                ui.painter().rect_filled(exit_r.shrink(2.0), CornerRadius::same(15), t.hover);
            }
            icons::paint_weighted(
                ui.painter(),
                Rect::from_center_size(pos2(exit_r.min.x + 17.0, exit_r.center().y), vec2(15.0, 15.0)),
                Icon::WinRestore,
                t.accent_text,
                ICON_WEIGHT,
            );
            ui.painter().text(pos2(exit_r.min.x + 31.0, exit_r.center().y), egui::Align2::LEFT_CENTER, label, semibold(12.0), t.text);
            if resp.clicked() {
                toggle_focus_mode(app, ctx);
            }

            // Customize kept-elements gear button on the right side of the pill.
            let gear_r = Rect::from_min_max(pos2(pill_r.max.x - 32.0, pill_r.min.y), pill_r.max);
            let gresp = ui.interact(gear_r, ui.scope_id().with("st_focus_gear_btn"), Sense::click()).tip(tr("Customize focus mode"));
            if gresp.hovered() {
                ui.painter().rect_filled(gear_r.shrink(2.0), CornerRadius::same(15), t.hover);
            }
            icons::paint_weighted(
                ui.painter(),
                Rect::from_center_size(gear_r.center(), vec2(15.0, 15.0)),
                Icon::Adjust,
                t.icon,
                ICON_WEIGHT,
            );
            crate::right::menu_popup(&gresp).width(220.0).show(|ui| {
                focus_keep_items(app, ui);
            });
        });
}
