//! Full-width bottom status bar for [`Workspace::Studio`].
//!
//! Zero duplication contract:
//! - NO X-Y coordinates.
//! - NO panel toggle buttons or color profile (owned by Customize menu & Property Bar).
//! - Left: full active-tool modifier hints (`Ctrl`, `Shift`, `Alt`, `Esc`, `Enter`) + selection size.
//! - Right: Page switcher (`◀ 1/N Page ▶ +`) and Zoom controls (`-`, `%` presets, `+`, `Fit`).

use egui::{CornerRadius, Sense, Stroke, Ui, vec2};
use figcraft_engine::ToolId;
use serde_json::json;

use crate::FigApp;
use crate::a11y::{self, Tip};
use crate::canvas::fmt;
use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::theme::{Tokens, regular, semibold};
use crate::workspace::{check_bar_right_click, mini_icon_button, vsep};

/// Base height of the bottom status bar (multiplied by `studio.scale()`).
pub const BASE_HEIGHT: f32 = 30.0;

/// Draw the Studio status bar along the bottom edge of the window.
pub fn show(app: &mut FigApp, ui: &mut Ui, t: &Tokens) {
    let sc = app.ui.studio.scale();
    let h = (BASE_HEIGHT * sc).round();
    let btn = (24.0 * sc).round();

    let panel_resp = egui::Panel::bottom("studio_status_bar")
        .exact_size(h)
        .resizable(false)
        .frame(egui::Frame::NONE.fill(t.bg).inner_margin(egui::Margin::symmetric(8, 0)))
        .show(ui, |ui| {
            a11y::container(ui, egui::accesskit::Role::Status, tr("Status bar"));
            ui.set_height(h);
            let bar_rect = ui.max_rect();
            ui.painter().hline(bar_rect.x_range(), bar_rect.min.y + 0.5, Stroke::new(1.0, t.border));

            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                left_section(app, ui, t, sc, h);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    right_section(app, ui, t, sc, h, btn);
                });
            });
        });

    let rect = panel_resp.response.rect;
    app.ui.studio.status_bar_rect = Some(rect);
    check_bar_right_click(app, ui.ctx(), rect);
}

fn left_section(app: &mut FigApp, ui: &mut Ui, t: &Tokens, sc: f32, h: f32) {
    let font_size = 11.5 * sc;
    let tool = app.session.tool.tool;
    let badge_label = tr(tool.label());
    let bg = ui.painter().layout_no_wrap(badge_label.to_string(), semibold(11.0 * sc), t.accent_text);
    let (br, _) = ui.allocate_exact_size(vec2(bg.size().x + 14.0, (20.0 * sc).round()), Sense::hover());
    ui.painter().rect_filled(br, CornerRadius::same(4), t.selected_row);
    ui.painter().galley(egui::pos2(br.min.x + 7.0, br.center().y - bg.size().y / 2.0), bg, t.accent_text);

    // Rich tool modifier hints (Ctrl / Shift / Alt / Enter / Esc combinations).
    ui.label(egui::RichText::new(tool_modifier_hints(tool)).font(regular(font_size)).color(t.text_secondary));

    if let Ok(doc) = app.session.doc() {
        let sel = app.session.selection();
        if !sel.is_empty() {
            vsep(ui, t, h - 10.0);
            let size = doc.bounds_of(&sel).map(|b| format!(" · {} × {} px", fmt(b.x1 - b.x0), fmt(b.y1 - b.y0))).unwrap_or_default();
            let summary = if sel.len() == 1 {
                let name = doc.node(sel[0]).map(|n| n.name.as_str()).unwrap_or("Layer");
                format!("{name}{size}")
            } else {
                format!("{}{size}", trf("{n} objects", &[("n", &sel.len())]))
            };
            ui.label(egui::RichText::new(summary).font(regular(font_size)).color(t.text));
        }
    }
}

fn right_section(app: &mut FigApp, ui: &mut Ui, t: &Tokens, sc: f32, h: f32, btn: f32) {
    // Zoom controls (right_to_left order: Fit, +, %, -).
    let fit_w = 34.0 * sc;
    let (fr, _) = ui.allocate_exact_size(vec2(fit_w, btn), Sense::hover());
    let fresp = ui.interact(fr, ui.scope_id().with("st_sb_zfit"), Sense::click()).tip(tr("Zoom to fit"));
    if fresp.hovered() {
        ui.painter().rect_filled(fr, CornerRadius::same(5), t.hover);
    }
    ui.painter().text(fr.center(), egui::Align2::CENTER_CENTER, tr("Fit"), semibold(11.5 * sc), t.text_secondary);
    if fresp.clicked() {
        app.run("view.zoomFit", json!({}));
    }

    if mini_icon_button(ui, t, "st_sb_zin", Icon::Plus, btn, false, true, tr("Zoom in")).clicked() {
        app.run("view.zoomIn", json!({}));
    }

    let zoom = app.session.ds().map(|d| d.view.zoom).unwrap_or(1.0);
    let pct = format!("{}%", (zoom * 100.0).round() as i64);
    let (zr, _) = ui.allocate_exact_size(vec2(48.0 * sc, btn), Sense::hover());
    let zresp = ui.interact(zr, ui.scope_id().with("st_sb_zmenu"), Sense::click()).tip(tr("Zoom presets"));
    a11y::menu_button(&zresp, tr("Zoom presets"), a11y::menu_open(&zresp));
    if zresp.hovered() {
        ui.painter().rect_filled(zr, CornerRadius::same(5), t.hover);
    }
    ui.painter().text(zr.center(), egui::Align2::CENTER_CENTER, pct, semibold(11.5 * sc), t.text);
    crate::right::menu_popup(&zresp).show(|ui| {
        for (label, cmd) in [
            (tr("Zoom to 50%"), "view.zoom50"),
            (tr("Zoom to 100%"), "view.zoom100"),
            (tr("Zoom to 200%"), "view.zoom200"),
            (tr("Zoom to fit"), "view.zoomFit"),
            (tr("Zoom to selection"), "view.zoomSelection"),
        ] {
            if crate::right::menu_item(ui, label, "") {
                app.run(cmd, json!({}));
                ui.close();
            }
        }
    });

    if mini_icon_button(ui, t, "st_sb_zout", Icon::Minus, btn, false, true, tr("Zoom out")).clicked() {
        app.run("view.zoomOut", json!({}));
    }

    vsep(ui, t, h - 10.0);

    // Page navigation (right_to_left: +, next, label, prev).
    if let Ok((page_idx, page_count, page_name)) = page_summary(app) {
        if mini_icon_button(ui, t, "st_sb_padd", Icon::Plus, btn, false, true, tr("Add page")).clicked() {
            app.run("page.add", json!({}));
        }
        if mini_icon_button(ui, t, "st_sb_pnext", Icon::ChevronRight, btn, false, page_idx + 1 < page_count, tr("Next page")).clicked() {
            app.run("view.nextPage", json!({}));
        }
        ui.label(egui::RichText::new(format!("{}/{} {}", page_idx + 1, page_count, page_name)).font(regular(11.5 * sc)).color(t.text));
        if mini_icon_button(ui, t, "st_sb_pprev", Icon::ChevronLeft, btn, false, page_idx > 0, tr("Previous page")).clicked() {
            app.run("view.prevPage", json!({}));
        }
    }
}

fn page_summary(app: &FigApp) -> Result<(usize, usize, String), ()> {
    let doc = app.session.doc().map_err(|_| ())?;
    let current = app.session.page().map_err(|_| ())?;
    if doc.pages.is_empty() {
        return Err(());
    }
    let idx = doc.pages.iter().position(|id| *id == current).unwrap_or(0);
    let name = doc.pages.get(idx).and_then(|id| doc.node(*id)).map(|n| n.name.clone()).unwrap_or_default();
    Ok((idx, doc.pages.len(), name))
}

/// Comprehensive modifier-key combinations (`Shift`, `Ctrl`, `Alt`, `Enter`, `Esc`) per tool.
pub(crate) fn tool_modifier_hints(tool: ToolId) -> &'static str {
    match tool {
        ToolId::Move => tr("Click: Select · Shift+Click: Add · Alt+Drag: Duplicate · Ctrl+Drag: Ignore snap · Double-click: Edit"),
        ToolId::Hand => tr("Drag: Pan canvas · Scroll: Pan · Ctrl+Scroll: Zoom"),
        ToolId::Scale => tr("Drag handle: Scale · Shift: Keep ratio · Alt: From center"),
        ToolId::Frame => tr("Drag: Create frame · Shift: Square · Alt: From center · Ctrl: Ignore constraints"),
        ToolId::Section => tr("Drag: Create section · Shift: Square · Alt: From center"),
        ToolId::Slice => tr("Drag: Create slice · Shift: Square · Alt: From center"),
        ToolId::Rectangle | ToolId::ThreePointRectangle => tr("Drag: Rectangle · Shift: Square · Alt: From center · Ctrl: Disable snap"),
        ToolId::Ellipse | ToolId::ThreePointEllipse | ToolId::Circle => tr("Drag: Ellipse · Shift: Circle · Alt: From center · Ctrl: Disable snap"),
        ToolId::Line | ToolId::Arrow => tr("Drag: Draw · Shift: Snap 45° · Alt: From center · Ctrl: Disable snap"),
        ToolId::Polygon | ToolId::Star | ToolId::Spiral => tr("Drag: Draw · Shift: Constrain · Alt: From center"),
        ToolId::RectGrid => tr("Drag: 4×4 grid · Shift: Square · Alt: From center · Ctrl: Disable snap"),
        ToolId::PolarGrid => tr("Drag: Polar grid · Shift: Circle · Alt: From center · Ctrl: Disable snap"),
        ToolId::Arc => tr("Drag: Quarter arc · Shift: Circular · Alt: From center · Ctrl: Disable snap"),
        ToolId::SpeechBalloon => tr("Drag: Speech balloon · Shift: Square · Alt: From center"),
        ToolId::Callout => tr("Drag: Callout box · Shift: Square · Alt: From center"),
        ToolId::RoundedRect => tr("Drag: Rounded rectangle · Shift: Square · Alt: From center · Ctrl: Disable snap"),
        ToolId::Diamond => tr("Drag: Diamond · Shift: Square · Alt: From center · Ctrl: Disable snap"),
        ToolId::Cross => tr("Drag: Cross · Shift: Square · Alt: From center · Ctrl: Disable snap"),
        ToolId::BlockArrow => tr("Drag: Block arrow · Shift: Constrain · Alt: From center · Ctrl: Disable snap"),
        ToolId::Heart => tr("Drag: Heart · Shift: Square · Alt: From center · Ctrl: Disable snap"),
        ToolId::Shield => tr("Drag: Shield · Shift: Square · Alt: From center · Ctrl: Disable snap"),
        ToolId::Knife => tr("Drag: Straight cut across paths · Shift: Snap 45° · Esc: Cancel"),
        ToolId::VectorCrop => tr("Drag: Crop selected layers into clipping frame · Shift: Square · Alt: From center"),
        ToolId::Pucker => tr("Drag: Pull outline inward · Alt/Shift: Push outward"),
        ToolId::Bloat => tr("Drag: Push outline outward · Alt/Shift: Pull inward"),
        ToolId::Scallop => tr("Drag: Ripple scalloped edge · Alt/Shift: Invert wave"),
        ToolId::Crystallize => tr("Drag: Add sharp crystal spikes along outline"),
        ToolId::Wrinkle => tr("Drag: Add organic wrinkle ripples along outline"),
        ToolId::Pen => tr("Click: Corner · Drag: Curve · Shift: 45° · Alt: Break handle · Ctrl: Move node · Enter/Esc: Finish"),
        ToolId::Bspline => tr("Click: Add control point · Shift: Constrain · Enter/Esc: Finish"),
        ToolId::Polyline => tr("Click: Line · Drag: Curve · Shift: 45° · Enter/Esc: Finish"),
        ToolId::ThreePointArc => tr("Drag: Start to end · Move: Bend arc · Shift: Constrain · Esc: Cancel"),
        ToolId::Pencil => tr("Drag: Smooth freehand · Shift: Straight 45° · Shift+Ctrl: Recognize shape · End near start: Auto-close"),
        ToolId::Curvature => tr("Click: Curve point · Double-click: Corner point · Esc: Finish"),
        ToolId::Text | ToolId::TextOnPath => tr("Click: Point text · Drag: Text box · Ctrl+Enter: Commit · Esc: Exit"),
        ToolId::Comment => tr("Click: Place comment · Arrows: Cycle threads · Esc: Close"),
        ToolId::Gradient => tr("Drag: Set gradient · Shift: Snap 45° · Click line: Add stop · Del: Remove stop"),
        ToolId::Transparency => tr("Drag: Fade alpha · Shift: Snap 45°"),
        ToolId::ShapeBuilder => tr("Drag: Merge regions · Alt+Drag: Remove regions · Enter: Done"),
        ToolId::TrimCrossings => tr("Click/Drag over segment to trim at crossings"),
        ToolId::TrimJoin => tr("Drag across two crossing ends to trim and join"),
        ToolId::ExtendPath => tr("Drag path endpoint to extend along curve · Shift: Straight"),
        ToolId::BlockShadow => tr("Drag from shape to set shadow depth and angle · Shift: 45°"),
        ToolId::Blur => tr("Select object and adjust blur controls in Blur docker"),
        ToolId::Perspective => tr("Drag corners to distort perspective · Shift: Constrain axis"),
        ToolId::SlideAnchor => tr("Drag anchor along path without changing shape"),
        ToolId::Smear | ToolId::Smudge | ToolId::Smooth | ToolId::Twirl | ToolId::Attract | ToolId::Roughen => {
            tr("Drag across path to sculpt · Shift: Constrain · Alt: Alternate mode")
        }
        _ => tr("Drag: Apply · Shift: Constrain · Alt: Center/Alternate · Ctrl: Ignore snap"),
    }
}
