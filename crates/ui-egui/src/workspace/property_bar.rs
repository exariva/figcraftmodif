//! Context-sensitive horizontal property bar docked below the menu bar in [`Workspace::Studio`].
//!
//! Zero duplication contract: zoom controls live exclusively on the Status Bar.
//! - **Page / no selection**: page badge, background color swatch + hex, color profile, view
//!   toggles (rulers, layout grids, pixel grid, outlines), and snap toggles (objects, geometry, px).
//! - **Object selection**: transform (`X`, `Y`, `W`, `H`, rotation, flip), appearance (fill swatch,
//!   stroke swatch + width, opacity, corner radius), alignment buttons, and quick object actions.
//! - **Vector edit / Shape builder**: focused mode actions and Done button.

use egui::{CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use figcraft_color::Paint;
use figcraft_doc::{Document, Node, NodeId, NodeKind};
use figcraft_engine::ToolId;
use serde_json::json;

use crate::FigApp;
use crate::a11y::{self, Tip};
use crate::i18n::{tr, trf};
use crate::icons::{self, Icon};
use crate::right::common;
use crate::theme::{Tokens, regular, semibold};
use crate::widgets::{self, Lead};
use crate::workspace::{ICON_WEIGHT, check_bar_right_click, mini_icon_button, vsep};

/// Base height of the horizontal context property bar (multiplied by `studio.scale()`).
pub const BASE_HEIGHT: f32 = 42.0;

/// Draw the Studio context property bar as a top panel.
pub fn show(app: &mut FigApp, ui: &mut Ui, t: &Tokens) {
    let sc = app.ui.studio.scale();
    let h = (BASE_HEIGHT * sc).round();

    let panel_resp = egui::Panel::top("studio_property_bar")
        .exact_size(h)
        .resizable(false)
        .frame(egui::Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(8, 0)))
        .show(ui, |ui| {
            a11y::container(ui, egui::accesskit::Role::Toolbar, tr("Property bar"));
            ui.set_height(h);
            let bar_rect = ui.max_rect();
            ui.painter().hline(bar_rect.x_range(), bar_rect.max.y - 0.5, Stroke::new(1.0, t.border));

            egui::ScrollArea::horizontal()
                .id_salt("studio_prop_scroll")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        bar_contents(app, ui, t, sc, h);
                    });
                });
        });

    let rect = panel_resp.response.rect;
    app.ui.studio.property_bar_rect = Some(rect);
    check_bar_right_click(app, ui.ctx(), rect);
}

fn bar_contents(app: &mut FigApp, ui: &mut Ui, t: &Tokens, sc: f32, h: f32) {
    let btn = (28.0 * sc).round();

    // 1. Vector edit mode.
    if app.session.ds().is_ok_and(|d| d.vector_edit.is_some()) {
        mode_badge(ui, t, Icon::Pen, tr("Vector edit"), sc);
        vsep(ui, t, h - 12.0);
        ui.label(egui::RichText::new(tr("Click or drag points to reshape paths")).font(regular(12.0 * sc)).color(t.text_secondary));
        vsep(ui, t, h - 12.0);
        if accent_button(ui, t, "st_pb_vec_done", tr("Done"), tr("Done editing  Esc"), btn, sc) {
            app.run("vector.edit.end", json!({}));
        }
        return;
    }

    // 2. Shape builder mode.
    if app.session.tool.tool == ToolId::ShapeBuilder {
        let remove = app.session.tool.builder_remove;
        mode_badge(ui, t, Icon::ShapeBuilder, tr("Shape builder"), sc);
        vsep(ui, t, h - 12.0);
        if mini_icon_button(ui, t, "st_pb_sb_merge", Icon::ShapeBuilder, btn, !remove, true, tr("Merge regions")).clicked() {
            app.run("shapeBuilder.mode", json!({"mode": "merge"}));
        }
        if mini_icon_button(ui, t, "st_pb_sb_rm", Icon::ShapeBuilderRemove, btn, remove, true, tr("Remove regions")).clicked() {
            app.run("shapeBuilder.mode", json!({"mode": "remove"}));
        }
        vsep(ui, t, h - 12.0);
        if accent_button(ui, t, "st_pb_sb_done", tr("Done"), tr("Exit shape builder"), btn, sc) {
            app.run("tool.set", json!({"tool": "move"}));
        }
        return;
    }

    // 3. Pencil tool UX bar (Batch A): smoothness presets, auto-close loop, keep selected, stroke width.
    if app.session.tool.tool == ToolId::Pencil {
        mode_badge(ui, t, Icon::Pencil, tr("Pencil"), sc);
        vsep(ui, t, h - 12.0);
        ui.label(egui::RichText::new(tr("Smooth")).font(regular(12.0 * sc)).color(t.text_secondary));
        for (id, label, tol) in [
            ("st_pc_acc", tr("Accurate"), 0.25_f64),
            ("st_pc_bal", tr("Balanced"), 0.75_f64),
            ("st_pc_smo", tr("Smooth"), 2.0_f64),
        ] {
            let active = (app.session.tool.pencil_ux.smoothness - tol).abs() < 0.1;
            if text_toggle(ui, t, id, label, active, tr("Curve smoothing tolerance"), btn, sc) {
                app.session.tool.pencil_ux.smoothness = tol;
            }
        }
        vsep(ui, t, h - 12.0);
        let auto_close = app.session.tool.pencil_ux.auto_close;
        if text_toggle(ui, t, "st_pc_close", tr("Auto-close"), auto_close, tr("Close loop when ending near start point"), btn, sc) {
            app.session.tool.pencil_ux.auto_close = !auto_close;
        }
        let keep_sel = app.session.tool.pencil_ux.keep_selected;
        if text_toggle(ui, t, "st_pc_keep", tr("Keep selected"), keep_sel, tr("Keep new stroke selected after drawing"), btn, sc) {
            app.session.tool.pencil_ux.keep_selected = !keep_sel;
        }
        vsep(ui, t, h - 12.0);
        let w = app.session.tool.pencil_ink.weight;
        if let Some(crate::widgets::FieldEdit::Set(v)) =
            widgets::number_field(ui, Id::unique("st_pc_w"), Lead::Icon(Icon::StrokeIcon, tr("Stroke width")), Some(w), "", 64.0 * sc, 0.5)
        {
            app.run("tool.ink", json!({"tool": "pencil", "weight": v.clamp(0.5, 64.0)}));
        }
        vsep(ui, t, h - 12.0);
        ui.label(egui::RichText::new(tr("Shift+Ctrl: Recognize shape")).font(regular(11.5 * sc)).color(t.text_tertiary));
        return;
    }

    let sel = app.session.selection();
    let Ok(doc) = app.session.doc().cloned() else { return };
    let Ok(page) = app.session.page() else { return };

    if sel.is_empty() {
        page_bar(app, ui, t, &doc, page, sc, h, btn);
    } else {
        selection_bar(app, ui, t, &doc, &sel, sc, h, btn);
    }
}

/// Property bar when nothing is selected: page background, profile, view & snap toggles.
#[allow(clippy::too_many_arguments)]
fn page_bar(app: &mut FigApp, ui: &mut Ui, t: &Tokens, doc: &Document, page: NodeId, sc: f32, h: f32, btn: f32) {
    let page_name = doc.node(page).map(|n| n.name.as_str()).unwrap_or("Page");
    mode_badge(ui, t, Icon::Page, page_name, sc);
    vsep(ui, t, h - 12.0);

    let bg = match doc.node(page).map(|n| &n.kind) {
        Some(NodeKind::Page { background, .. }) => *background,
        _ => figcraft_color::Color::DEFAULT_PAGE,
    };
    ui.label(egui::RichText::new(tr("Page")).font(regular(12.0 * sc)).color(t.text_secondary));
    let sw = widgets::swatch_named(ui, &Paint::solid(bg), (20.0 * sc).round(), tr("Page background"));
    app.picker_control(crate::colorpicker::PickerTarget::PageBackground, &sw);
    ui.label(egui::RichText::new(bg.to_hex()).font(regular(12.0 * sc)).color(t.text));
    vsep(ui, t, h - 12.0);

    let view = app.session.ds().map(|d| d.view.clone()).ok();
    if let Some(v) = view {
        ui.label(egui::RichText::new(tr("View")).font(regular(12.0 * sc)).color(t.text_secondary));
        if mini_icon_button(ui, t, "st_pb_rulers", Icon::Grid, btn, v.rulers, true, tr("Rulers")).clicked() {
            app.run("view.rulers", json!({}));
        }
        if mini_icon_button(ui, t, "st_pb_lgrid", Icon::LayoutGrid, btn, v.layout_grids, true, tr("Layout grids")).clicked() {
            app.run("view.layoutGrids", json!({}));
        }
        if mini_icon_button(ui, t, "st_pb_pgrid", Icon::ViewGrid, btn, v.pixel_grid, true, tr("Pixel grid")).clicked() {
            app.run("view.pixelGrid", json!({}));
        }
        if mini_icon_button(ui, t, "st_pb_outline", Icon::Vector, btn, v.outlines, true, tr("Outlines")).clicked() {
            app.run("view.outlines", json!({}));
        }
        vsep(ui, t, h - 12.0);

        ui.label(egui::RichText::new(tr("Snap")).font(regular(12.0 * sc)).color(t.text_secondary));
        if text_toggle(ui, t, "st_pb_snap_obj", tr("Obj"), v.snap_objects, tr("Snap to objects"), btn, sc) {
            app.run("view.snapObjects", json!({}));
        }
        if text_toggle(ui, t, "st_pb_snap_geo", tr("Geo"), v.snap_geometry, tr("Snap to geometry"), btn, sc) {
            app.run("view.snapGeometry", json!({}));
        }
        if text_toggle(ui, t, "st_pb_snap_px", tr("Px"), v.snap_pixel, tr("Snap to pixel grid"), btn, sc) {
            app.run("view.snapPixel", json!({}));
        }
    }

    vsep(ui, t, h - 12.0);
    ui.label(egui::RichText::new(doc.color_profile.label()).font(regular(12.0 * sc)).color(t.text_secondary));
    ui.label(egui::RichText::new("· px").font(regular(12.0 * sc)).color(t.text_tertiary));
}

/// Property bar when one or more objects are selected.
#[allow(clippy::too_many_arguments)]
fn selection_bar(app: &mut FigApp, ui: &mut Ui, t: &Tokens, doc: &Document, sel: &[NodeId], sc: f32, h: f32, btn: f32) {
    let field_w = 70.0 * sc;
    let small_field_w = 62.0 * sc;
    let ids = sel.to_vec();
    let (badge_icon, badge_text) = if sel.len() == 1 {
        let n = doc.node(sel[0]);
        let ic = n.map(|n| node_icon(&n.kind)).unwrap_or(Icon::Rectangle);
        let name = n.map(|n| n.name.as_str()).unwrap_or("Layer");
        (ic, truncate(name, 16))
    } else {
        (Icon::Layers, trf("{n} selected", &[("n", &sel.len())]))
    };
    mode_badge(ui, t, badge_icon, &badge_text, sc);
    vsep(ui, t, h - 12.0);

    // Transform: X, Y, W, H, Rotation (same conventions as the Design panel).
    let x_of = |n: &Node| (doc.frame_relative(n.id).as_coeffs()[4] * 100.0).round() / 100.0;
    let y_of = |n: &Node| (doc.frame_relative(n.id).as_coeffs()[5] * 100.0).round() / 100.0;
    let w_of = |n: &Node| (n.width * 100.0).round() / 100.0;
    let h_of = |n: &Node| (n.height * 100.0).round() / 100.0;
    let r_of = |n: &Node| (figcraft_geom::rotation_degrees(doc.world_transform(n.id)) * 100.0).round() / 100.0;

    let ex = widgets::number_field_mixed(ui, Id::unique("st_pb_x"), Lead::Text("X"), common(doc, sel, x_of), "", field_w, 1.0);
    app.field_of(&ids, "x", ex, x_of, |v| json!(v));
    let ey = widgets::number_field_mixed(ui, Id::unique("st_pb_y"), Lead::Text("Y"), common(doc, sel, y_of), "", field_w, 1.0);
    app.field_of(&ids, "y", ey, y_of, |v| json!(v));
    let ew = widgets::number_field_mixed(ui, Id::unique("st_pb_w"), Lead::Text("W"), common(doc, sel, w_of), "", field_w, 1.0);
    app.field_of(&ids, "width", ew, w_of, |v| json!(v.max(0.01)));
    let eh = widgets::number_field_mixed(ui, Id::unique("st_pb_h"), Lead::Text("H"), common(doc, sel, h_of), "", field_w, 1.0);
    app.field_of(&ids, "height", eh, h_of, |v| json!(v.max(0.01)));
    let er = widgets::number_field_mixed(
        ui,
        Id::unique("st_pb_rot"),
        Lead::Icon(Icon::Angle, tr("Rotation")),
        common(doc, sel, r_of),
        "°",
        small_field_w,
        1.0,
    );
    app.field_of(&ids, "absoluteRotation", er, r_of, |v| json!(v));

    if mini_icon_button(ui, t, "st_pb_fliph", Icon::FlipH, btn, false, true, tr("Flip horizontal")).clicked() {
        app.run("object.flipH", json!({"ids": ids}));
    }
    if mini_icon_button(ui, t, "st_pb_flipv", Icon::FlipV, btn, false, true, tr("Flip vertical")).clicked() {
        app.run("object.flipV", json!({"ids": ids}));
    }
    vsep(ui, t, h - 12.0);

    // Appearance: Fill swatch, Stroke swatch + width, Opacity, Corner radius.
    let fill_paint = doc.node(sel[0]).and_then(|n| n.fills.first().cloned());
    if let Some(p) = fill_paint {
        let sw = widgets::swatch_named(ui, &p, (20.0 * sc).round(), tr("Fill"));
        app.picker_control(crate::colorpicker::PickerTarget::Paint { fills: true, index: 0, ids: ids.clone() }, &sw);
    } else if mini_icon_button(ui, t, "st_pb_add_fill", Icon::Fill, btn, false, true, tr("Add fill")).clicked() {
        app.run("fill.add", json!({"ids": ids, "replace": false}));
    }

    let stroke_paint = doc.node(sel[0]).and_then(|n| n.strokes.first().cloned());
    if let Some(p) = stroke_paint {
        let sw = widgets::swatch_named(ui, &p, (20.0 * sc).round(), tr("Stroke"));
        app.picker_control(crate::colorpicker::PickerTarget::Paint { fills: false, index: 0, ids: ids.clone() }, &sw);
        let sw_of = |n: &Node| (n.stroke.weight * 100.0).round() / 100.0;
        let esw = widgets::number_field_mixed(
            ui,
            Id::unique("st_pb_sw"),
            Lead::Icon(Icon::StrokeIcon, tr("Stroke width")),
            common(doc, sel, sw_of),
            "",
            small_field_w,
            0.5,
        );
        app.field_of(&ids, "strokeWeight", esw, sw_of, |v| json!(v.max(0.0)));
    } else if mini_icon_button(ui, t, "st_pb_add_stroke", Icon::StrokeIcon, btn, false, true, tr("Add stroke")).clicked() {
        app.run("stroke.add", json!({"ids": ids, "replace": false}));
    }

    let op_of = |n: &Node| (f64::from(n.opacity) * 100.0).round();
    let eop = widgets::number_field_mixed(
        ui,
        Id::unique("st_pb_op"),
        Lead::Icon(Icon::Opacity, tr("Opacity")),
        common(doc, sel, op_of),
        "%",
        small_field_w,
        1.0,
    );
    app.field_of(&ids, "opacity", eop, op_of, |v| json!((v / 100.0).clamp(0.0, 1.0)));

    if sel.iter().all(|id| doc.node(*id).is_some_and(|n| n.kind.has_corner_radius())) {
        let rad_of = |n: &Node| n.corners.radii.first().copied().unwrap_or(0.0);
        let rad_common = common(doc, sel, |n| n.corners.uniform().map(|v| (v * 100.0).round() / 100.0)).flatten();
        let erad = widgets::number_field_mixed(
            ui,
            Id::unique("st_pb_rad"),
            Lead::Icon(Icon::CornerRadius, tr("Corner radius")),
            rad_common,
            "",
            small_field_w,
            1.0,
        );
        app.field_of(&ids, "cornerRadius", erad, rad_of, |v| json!(v.max(0.0)));
    }
    vsep(ui, t, h - 12.0);

    // Quick align controls.
    for (id, icon, cmd, tip) in [
        ("st_pb_al_l", Icon::AlignLeft, "align.left", tr("Align left")),
        ("st_pb_al_hc", Icon::AlignHCenter, "align.hcenter", tr("Align horizontal centers")),
        ("st_pb_al_r", Icon::AlignRight, "align.right", tr("Align right")),
        ("st_pb_al_t", Icon::AlignTop, "align.top", tr("Align top")),
        ("st_pb_al_vc", Icon::AlignVCenter, "align.vcenter", tr("Align vertical centers")),
        ("st_pb_al_b", Icon::AlignBottom, "align.bottom", tr("Align bottom")),
    ] {
        if mini_icon_button(ui, t, id, icon, btn, false, true, tip).clicked() {
            app.run(cmd, json!({"ids": ids}));
        }
    }
    vsep(ui, t, h - 12.0);

    // Quick object actions.
    let can_ungroup = sel.iter().any(|id| doc.node(*id).is_some_and(|n| matches!(n.kind, NodeKind::Group)));
    if can_ungroup {
        if mini_icon_button(ui, t, "st_pb_ungroup", Icon::Detach, btn, false, true, tr("Ungroup")).clicked() {
            app.run("object.ungroup", json!({"ids": ids}));
        }
    } else if sel.len() > 1 && mini_icon_button(ui, t, "st_pb_group", Icon::Group, btn, false, true, tr("Group")).clicked() {
        app.run("object.group", json!({"ids": ids}));
    }

    if sel.len() > 1 && mini_icon_button(ui, t, "st_pb_mask", Icon::Mask, btn, false, true, tr("Mask")).clicked() {
        app.run("object.mask", json!({"ids": ids}));
    }
    if mini_icon_button(ui, t, "st_pb_comp", Icon::Component, btn, false, true, tr("Create component")).clicked() {
        app.run("component.createMultiple", json!({"ids": ids}));
    }
    if mini_icon_button(ui, t, "st_pb_swap", Icon::Swap, btn, false, true, tr("Swap fill / stroke")).clicked() {
        app.run("object.swapFillStroke", json!({"ids": ids}));
    }
    if mini_icon_button(ui, t, "st_pb_fwd", Icon::ChevronUp, btn, false, true, tr("Bring forward")).clicked() {
        app.run("arrange.forward", json!({"ids": ids}));
    }
    if mini_icon_button(ui, t, "st_pb_bwd", Icon::Chevron, btn, false, true, tr("Send backward")).clicked() {
        app.run("arrange.backward", json!({"ids": ids}));
    }

    let visible = common(doc, sel, |n| n.visible).unwrap_or(true);
    let locked = common(doc, sel, |n| n.locked).unwrap_or(false);
    if mini_icon_button(ui, t, "st_pb_vis", if visible { Icon::Eye } else { Icon::EyeOff }, btn, !visible, true, tr("Show/Hide")).clicked() {
        app.run("object.toggleVisible", json!({"ids": ids}));
    }
    if mini_icon_button(ui, t, "st_pb_lock", if locked { Icon::Lock } else { Icon::Unlock }, btn, locked, true, tr("Lock/Unlock")).clicked() {
        app.run("object.toggleLock", json!({"ids": ids}));
    }
    if mini_icon_button(ui, t, "st_pb_del", Icon::Close, btn, false, true, tr("Delete")).clicked() {
        app.run("edit.delete", json!({"ids": ids}));
    }
}

fn mode_badge(ui: &mut Ui, t: &Tokens, icon: Icon, label: &str, sc: f32) {
    let galley = ui.painter().layout_no_wrap(label.to_string(), semibold(12.0 * sc), t.text);
    let bh = (26.0 * sc).round();
    let w = 8.0 + 16.0 * sc + 6.0 + galley.size().x + 10.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, bh), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(6), t.field);
    icons::paint_weighted(
        ui.painter(),
        Rect::from_center_size(pos2(r.min.x + 14.0 * sc, r.center().y), egui::Vec2::splat(16.0 * sc)),
        icon,
        t.accent_text,
        ICON_WEIGHT,
    );
    ui.painter().galley(pos2(r.min.x + 26.0 * sc, r.center().y - galley.size().y / 2.0), galley, t.text);
}

#[allow(clippy::too_many_arguments)]
fn text_toggle(ui: &mut Ui, t: &Tokens, id: &str, label: &str, active: bool, tip: &str, btn_h: f32, sc: f32) -> bool {
    let galley = ui.painter().layout_no_wrap(label.to_string(), regular(12.0 * sc), if active { t.accent_text } else { t.text_secondary });
    let w = galley.size().x + 14.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, btn_h), Sense::hover());
    let resp = ui.interact(r, ui.scope_id().with(id), Sense::click()).tip(tip);
    a11y::toggle(&resp, tip, active);
    if active {
        ui.painter().rect_filled(r, CornerRadius::same(6), t.selected_row);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
    }
    ui.painter().galley(
        pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0),
        galley,
        if active { t.accent_text } else { t.text },
    );
    resp.clicked()
}

fn accent_button(ui: &mut Ui, t: &Tokens, id: &str, label: &str, tip: &str, btn_h: f32, sc: f32) -> bool {
    let galley = ui.painter().layout_no_wrap(label.to_string(), semibold(12.0 * sc), t.accent_on);
    let w = galley.size().x + 18.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, btn_h), Sense::hover());
    let resp = ui.interact(r, ui.scope_id().with(id), Sense::click()).tip(tip);
    ui.painter().rect_filled(r, CornerRadius::same(6), if resp.hovered() { t.accent_hover } else { t.accent });
    ui.painter().galley(
        pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0),
        galley,
        t.accent_on,
    );
    resp.clicked()
}

fn node_icon(kind: &NodeKind) -> Icon {
    match kind {
        NodeKind::Frame => Icon::Frame,
        NodeKind::Section { .. } => Icon::Section,
        NodeKind::Group => Icon::Group,
        NodeKind::Rectangle => Icon::Rectangle,
        NodeKind::Ellipse { .. } => Icon::Ellipse,
        NodeKind::Polygon { .. } => Icon::Polygon,
        NodeKind::Star { .. } => Icon::Star,
        NodeKind::Line => Icon::Line,
        NodeKind::Vector { .. } => Icon::Vector,
        NodeKind::Text(_) => Icon::Text,
        NodeKind::Component { .. } => Icon::Component,
        NodeKind::ComponentSet { .. } => Icon::ComponentSet,
        NodeKind::Instance { .. } => Icon::Instance,
        NodeKind::BooleanOp { .. } => Icon::Boolean,
        NodeKind::Slice => Icon::Slice,
        _ => Icon::Layers,
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() { format!("{taken}…") } else { taken }
}
