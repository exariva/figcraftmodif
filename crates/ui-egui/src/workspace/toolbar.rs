//! Flat, snappable, dockable toolbox for [`Workspace::Studio`].
//!
//! Features:
//! - **Zero drop shadow**: crisp Material 3 border (`1.0` stroke).
//! - **Snappable anywhere**: Left, Right, Top, Bottom dock edges, or free-floating.
//!   Dragging within `SNAP_DIST` of any canvas edge previews a Google-blue snap line and docks on release.
//! - **Clear, bold, scaled icons**: uses `icons::paint_weighted` at `ICON_WEIGHT` (`1.35`).
//! - **Full tool coverage**: reuses all engine tool groups (including TraceDraw/VectorCraft tools).

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use figcraft_engine::ToolId;
use figcraft_engine::vectoredit::VTool;
use serde_json::json;

use crate::FigApp;
use crate::a11y::{self, Region, Tip};
use crate::i18n::{tr, tr_noop, trf};
use crate::icons::{self, Icon};
use crate::theme::{Tokens, regular, semibold};
use crate::toolbar::{self, Group, Options};
use crate::workspace::{ICON_WEIGHT, ToolbarDock, ToolbarLayout, check_bar_right_click, clamp_pos};

const BASE_CELL: f32 = 34.0;
const BASE_GLYPH: f32 = 20.0;
const GAP: f32 = 3.0;
const SEP_GAP: f32 = 7.0;
const PAD: f32 = 5.0;
const HANDLE_THICK: f32 = 22.0;
const CTRL_SIZE: f32 = 18.0;
const SNAP_DIST: f32 = 28.0;
const RULER_INSET: f32 = 20.0;

const STUDIO_MOVE: Group = Group {
    key: "move",
    name: tr_noop("Move & Navigation"),
    tools: &[(ToolId::Move, Icon::Move), (ToolId::Hand, Icon::Hand), (ToolId::Scale, Icon::Scale)],
    options: Options::None,
};
const STUDIO_FRAME: Group = Group {
    key: "frame",
    name: tr_noop("Frame & Slice"),
    tools: &[(ToolId::Frame, Icon::Frame), (ToolId::Section, Icon::Section), (ToolId::Slice, Icon::Slice)],
    options: Options::None,
};
const STUDIO_PEN: Group = Group {
    key: "pen",
    name: tr_noop("Pen & Drawing"),
    tools: &[
        (ToolId::Pen, Icon::Pen),
        (ToolId::Bspline, Icon::Bspline),
        (ToolId::Polyline, Icon::Polyline),
        (ToolId::ThreePointArc, Icon::ThreePointArc),
        (ToolId::Curvature, Icon::Curvature),
        (ToolId::Pencil, Icon::Pencil),
        (ToolId::SlideAnchor, Icon::SlideAnchor),
        (ToolId::Width, Icon::VariableWidth),
    ],
    options: Options::None,
};
const STUDIO_SHAPE: Group = Group {
    key: "shape",
    name: tr_noop("Shapes"),
    tools: &[
        (ToolId::Rectangle, Icon::Rectangle),
        (ToolId::RoundedRect, Icon::CornerRadius),
        (ToolId::Ellipse, Icon::Ellipse),
        (ToolId::Circle, Icon::Circle),
        (ToolId::Polygon, Icon::Polygon),
        (ToolId::Star, Icon::Star),
        (ToolId::Line, Icon::Line),
        (ToolId::Arrow, Icon::Arrow),
        (ToolId::ThreePointRectangle, Icon::ThreePointRectangle),
        (ToolId::ThreePointEllipse, Icon::ThreePointEllipse),
        (ToolId::Spiral, Icon::Spiral),
        (ToolId::RectGrid, Icon::RectGrid),
        (ToolId::PolarGrid, Icon::PolarGrid),
        (ToolId::Arc, Icon::Arc),
        (ToolId::Diamond, Icon::Diamond),
        (ToolId::SpeechBalloon, Icon::SpeechBalloon),
        (ToolId::Callout, Icon::Callout),
        (ToolId::Cross, Icon::Cross),
        (ToolId::BlockArrow, Icon::BlockArrow),
        (ToolId::Heart, Icon::Heart),
        (ToolId::Shield, Icon::Shield),
    ],
    options: Options::None,
};
const STUDIO_CUT: Group = Group {
    key: "cut",
    name: tr_noop("Cut, Crop & Build"),
    tools: &[
        (ToolId::Knife, Icon::Knife),
        (ToolId::TrimCrossings, Icon::Cut),
        (ToolId::VectorCrop, Icon::Crop),
        (ToolId::TrimJoin, Icon::TrimJoin),
        (ToolId::ExtendPath, Icon::ExtendPath),
        (ToolId::ShapeBuilder, Icon::ShapeBuilder),
    ],
    options: Options::None,
};
const STUDIO_SCULPT: Group = Group {
    key: "sculpt",
    name: tr_noop("Sculpt & Distort"),
    tools: &[
        (ToolId::Smooth, Icon::Smooth),
        (ToolId::Smear, Icon::Smear),
        (ToolId::Smudge, Icon::Smudge),
        (ToolId::Twirl, Icon::Twirl),
        (ToolId::Attract, Icon::Attract),
        (ToolId::Pucker, Icon::Pucker),
        (ToolId::Bloat, Icon::Bloat),
        (ToolId::Scallop, Icon::Scallop),
        (ToolId::Crystallize, Icon::Crystallize),
        (ToolId::Wrinkle, Icon::Wrinkle),
        (ToolId::Roughen, Icon::Roughen),
    ],
    options: Options::None,
};
const STUDIO_FX: Group = Group {
    key: "fx",
    name: tr_noop("Effects & Perspective"),
    tools: &[
        (ToolId::Blur, Icon::Blur),
        (ToolId::BlockShadow, Icon::BlockShadow),
        (ToolId::Perspective, Icon::Perspective),
    ],
    options: Options::None,
};
const STUDIO_GRADIENT: Group = Group {
    key: "gradient",
    name: tr_noop("Gradient"),
    tools: &[(ToolId::Gradient, Icon::Gradient)],
    options: Options::None,
};
const STUDIO_TRANSPARENCY: Group = Group {
    key: "transparency",
    name: tr_noop("Transparency"),
    tools: &[(ToolId::Transparency, Icon::Transparency)],
    options: Options::None,
};
const STUDIO_TEXT: Group = Group {
    key: "text",
    name: tr_noop("Text"),
    tools: &[(ToolId::Text, Icon::Text), (ToolId::TextOnPath, Icon::TextOnPath), (ToolId::UniversalText, Icon::TextBox)],
    options: Options::None,
};
const STUDIO_COMMENT: Group = Group {
    key: "comment",
    name: tr_noop("Comment"),
    tools: &[(ToolId::Comment, Icon::Comment)],
    options: Options::None,
};
const STUDIO_ANNOTATE: Group = Group {
    key: "annotation",
    name: tr_noop("Annotation"),
    tools: &[(ToolId::Annotation, Icon::Annotate)],
    options: Options::None,
};

const STUDIO_GROUPS: &[Group] = &[
    STUDIO_MOVE,
    STUDIO_FRAME,
    STUDIO_PEN,
    STUDIO_SHAPE,
    STUDIO_CUT,
    STUDIO_SCULPT,
    STUDIO_FX,
    STUDIO_GRADIENT,
    STUDIO_TRANSPARENCY,
    STUDIO_TEXT,
    STUDIO_COMMENT,
];

const STUDIO_DEV_GROUPS: &[Group] = &[
    STUDIO_MOVE,
    STUDIO_FRAME,
    STUDIO_PEN,
    STUDIO_SHAPE,
    STUDIO_CUT,
    STUDIO_SCULPT,
    STUDIO_FX,
    STUDIO_GRADIENT,
    STUDIO_TRANSPARENCY,
    STUDIO_TEXT,
    STUDIO_COMMENT,
    STUDIO_ANNOTATE,
];

fn studio_groups_for(app: &FigApp, board: bool) -> &'static [Group] {
    if board {
        toolbar::groups_for(app, true)
    } else if app.ui.right_tab == crate::RightTab::Inspect {
        STUDIO_DEV_GROUPS
    } else {
        STUDIO_GROUPS
    }
}

/// Anchor rect for floating tool context bars (`ink_bar`, `gradient_bar`, `perspective_bar`, `extend_bar`)
/// in Studio workspace: centered near the bottom of the canvas (above a bottom-docked toolbar).
fn context_bar_anchor(app: &FigApp, canvas: Rect) -> Rect {
    let bottom_y = if app.ui.studio.toolbar_dock == ToolbarDock::Bottom {
        app.ui.studio.toolbar_rect.map_or(canvas.max.y - 8.0, |r| r.min.y)
    } else {
        canvas.max.y - 8.0
    };
    Rect::from_center_size(pos2(canvas.center().x, bottom_y), vec2(320.0, 1.0))
}

/// Category index for visual separators between tool groups.
fn group_category(key: &str) -> u8 {
    match key {
        "move" | "bmove" | "frame" | "section" => 0,
        "pen" | "draw_pen" | "draw_pencil" | "shape" | "bshape" | "ink" => 1,
        "cut" => 2,
        "sculpt" | "fx" => 3,
        "gradient" | "transparency" | "text" | "btext" => 4,
        _ => 5,
    }
}

/// Compute total pixel size of the toolbox for `count` items, layout, and scale.
pub(crate) fn compute_size(layout: ToolbarLayout, count: usize, seps: usize, include_actions: bool, sc: f32) -> Vec2 {
    let cell = (BASE_CELL * sc).round();
    let items = (count + usize::from(include_actions)).max(1);
    let extra_sep = match layout {
        ToolbarLayout::Vertical | ToolbarLayout::Horizontal => seps as f32 * SEP_GAP,
        ToolbarLayout::Grid => 0.0,
    };
    match layout {
        ToolbarLayout::Vertical => {
            let w = PAD * 2.0 + cell;
            let h = HANDLE_THICK + PAD + items as f32 * cell + (items.saturating_sub(1)) as f32 * GAP + extra_sep + PAD;
            vec2(w, h)
        }
        ToolbarLayout::Grid => {
            let cols = 2usize;
            let rows = items.div_ceil(cols);
            let w = PAD * 2.0 + cols as f32 * cell + GAP;
            let h = HANDLE_THICK + PAD + rows as f32 * cell + (rows.saturating_sub(1)) as f32 * GAP + PAD;
            vec2(w, h)
        }
        ToolbarLayout::Horizontal => {
            let w = HANDLE_THICK + PAD + items as f32 * cell + (items.saturating_sub(1)) as f32 * GAP + extra_sep + PAD;
            let h = PAD * 2.0 + cell;
            vec2(w, h)
        }
    }
}

/// Detect which canvas edge `pos` / `size` should snap to (if within `SNAP_DIST`).
fn snap_candidate(pos: Pos2, size: Vec2, canvas: Rect, inset: f32) -> Option<ToolbarDock> {
    let rect = Rect::from_min_size(pos, size);
    let left_d = (rect.min.x - (canvas.min.x + inset)).abs();
    let right_d = ((canvas.max.x - 4.0) - rect.max.x).abs();
    let top_d = (rect.min.y - (canvas.min.y + inset)).abs();
    let bottom_d = ((canvas.max.y - 4.0) - rect.max.y).abs();
    let min_d = left_d.min(right_d).min(top_d).min(bottom_d);
    if min_d > SNAP_DIST {
        return None;
    }
    if min_d == left_d {
        Some(ToolbarDock::Left)
    } else if min_d == right_d {
        Some(ToolbarDock::Right)
    } else if min_d == top_d {
        Some(ToolbarDock::Top)
    } else {
        Some(ToolbarDock::Bottom)
    }
}

/// Compute top-left position for a docked or floating toolbox inside `canvas`.
fn toolbox_pos(app: &FigApp, canvas: Rect, size: Vec2) -> Pos2 {
    let rulers = app.session.ds().is_ok_and(|d| d.view.rulers);
    let inset = if rulers { RULER_INSET + 4.0 } else { 4.0 };
    match app.ui.studio.toolbar_dock {
        ToolbarDock::Left => {
            let y = (canvas.min.y + inset + (canvas.height() - inset - size.y).max(0.0) * 0.0 + 4.0).min(canvas.max.y - size.y - 4.0);
            pos2(canvas.min.x + inset, y.max(canvas.min.y + inset))
        }
        ToolbarDock::Right => pos2((canvas.max.x - size.x - 4.0).max(canvas.min.x + inset), canvas.min.y + inset),
        ToolbarDock::Top => pos2(canvas.center().x - size.x / 2.0, canvas.min.y + inset),
        ToolbarDock::Bottom => pos2(canvas.center().x - size.x / 2.0, (canvas.max.y - size.y - 4.0).max(canvas.min.y + inset)),
        ToolbarDock::Floating => {
            let raw = match app.ui.studio.toolbar_offset {
                Some(off) => canvas.min + off,
                None => pos2(canvas.min.x + inset + 6.0, canvas.min.y + inset + 6.0),
            };
            clamp_pos(raw, size, canvas, 4.0)
        }
    }
}

/// Draw the snappable Studio toolbox over `canvas`.
pub fn show(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let canvas = app.canvas.rect;
    if canvas.width() < 60.0 || canvas.height() < 60.0 {
        app.ui.studio.toolbar_rect = None;
        return;
    }
    let sc = app.ui.studio.scale();
    let cell = (BASE_CELL * sc).round();
    let glyph = (BASE_GLYPH * sc).round();
    app.ui.actions_rect = None;

    if let Some(why) = app.session.active_read_only() {
        show_view_only(app, ui, canvas, &t, why, sc, cell, glyph);
        return;
    }
    if let Some(current) = app.session.ds().ok().and_then(|d| d.vector_edit.as_ref()).map(|v| v.tool) {
        show_vector_edit(app, ui, canvas, &t, current, sc, cell, glyph);
        return;
    }
    if app.session.tool.tool == ToolId::ShapeBuilder {
        show_shape_builder(app, ui, canvas, &t, sc, cell, glyph);
        return;
    }

    let board = app.session.doc().is_ok_and(figcraft_engine::board::is_board);
    let all_groups = studio_groups_for(app, board);
    let groups: Vec<&Group> = all_groups
        .iter()
        .filter(|g| !app.ui.studio.hidden_tool_groups.contains(g.key))
        .collect();
    let mut seps = usize::from(!groups.is_empty()); // separator before Actions
    for pair in groups.windows(2) {
        if group_category(pair[0].key) != group_category(pair[1].key) {
            seps += 1;
        }
    }
    let layout = app.ui.studio.toolbar_layout;
    let size = compute_size(layout, groups.len(), seps, true, sc);
    let rect = begin_shell(app, ui, canvas, size, &t, "studio_toolbar");
    let handle_rect = draw_handle(app, ui, rect, size, layout, &t, canvas);

    let origin = match layout {
        ToolbarLayout::Vertical | ToolbarLayout::Grid => pos2(rect.min.x + PAD, handle_rect.max.y + PAD),
        ToolbarLayout::Horizontal => pos2(handle_rect.max.x + PAD, rect.min.y + PAD),
    };
    let cols = match layout {
        ToolbarLayout::Grid => 2,
        ToolbarLayout::Vertical => 1,
        ToolbarLayout::Horizontal => groups.len() + 1,
    };

    let mut cursor_offset = 0.0f32;
    let mut prev_cat: Option<u8> = None;
    for (i, g) in groups.iter().enumerate() {
        let cat = group_category(g.key);
        if layout != ToolbarLayout::Grid && prev_cat.is_some_and(|p| p != cat) {
            let line_pos = match layout {
                ToolbarLayout::Horizontal => origin.x + cursor_offset + SEP_GAP * 0.5 - GAP * 0.5,
                ToolbarLayout::Vertical => origin.y + cursor_offset + SEP_GAP * 0.5 - GAP * 0.5,
                ToolbarLayout::Grid => 0.0,
            };
            match layout {
                ToolbarLayout::Horizontal => {
                    ui.painter().vline(line_pos, (rect.min.y + 7.0)..=(rect.max.y - 7.0), Stroke::new(1.0, t.border));
                }
                ToolbarLayout::Vertical => {
                    ui.painter().hline((rect.min.x + 7.0)..=(rect.max.x - 7.0), line_pos, Stroke::new(1.0, t.border));
                }
                ToolbarLayout::Grid => {}
            }
            cursor_offset += SEP_GAP;
        }
        let cell_pos = match layout {
            ToolbarLayout::Horizontal => pos2(origin.x + cursor_offset, origin.y),
            ToolbarLayout::Vertical => pos2(origin.x, origin.y + cursor_offset),
            ToolbarLayout::Grid => {
                pos2(origin.x + (i % cols) as f32 * (cell + GAP), origin.y + (i / cols) as f32 * (cell + GAP))
            }
        };
        draw_group_cell(app, ui, g, Rect::from_min_size(cell_pos, Vec2::splat(cell)), rect, canvas, layout, &t, glyph);
        cursor_offset += cell + GAP;
        prev_cat = Some(cat);
    }

    if layout != ToolbarLayout::Grid && !groups.is_empty() {
        let line_pos = match layout {
            ToolbarLayout::Horizontal => origin.x + cursor_offset + SEP_GAP * 0.5 - GAP * 0.5,
            ToolbarLayout::Vertical => origin.y + cursor_offset + SEP_GAP * 0.5 - GAP * 0.5,
            ToolbarLayout::Grid => 0.0,
        };
        match layout {
            ToolbarLayout::Horizontal => {
                ui.painter().vline(line_pos, (rect.min.y + 7.0)..=(rect.max.y - 7.0), Stroke::new(1.0, t.border));
            }
            ToolbarLayout::Vertical => {
                ui.painter().hline((rect.min.x + 7.0)..=(rect.max.x - 7.0), line_pos, Stroke::new(1.0, t.border));
            }
            ToolbarLayout::Grid => {}
        }
        cursor_offset += SEP_GAP;
    }

    let ai = groups.len();
    let act_pos = match layout {
        ToolbarLayout::Horizontal => pos2(origin.x + cursor_offset, origin.y),
        ToolbarLayout::Vertical => pos2(origin.x, origin.y + cursor_offset),
        ToolbarLayout::Grid => {
            pos2(origin.x + (ai % cols) as f32 * (cell + GAP), origin.y + (ai / cols) as f32 * (cell + GAP))
        }
    };
    let ar = Rect::from_min_size(act_pos, Vec2::splat(cell));
    let aresp = ui.interact(ar, ui.scope_id().with("studio_actions"), Sense::click()).tip(crate::shortcuts::tip(tr("Actions"), "app.actions"));
    app.ui.actions_rect = Some(ar);
    let open = app.ui.palette.is_some();
    if open {
        ui.painter().rect_filled(ar, CornerRadius::same(6), t.accent);
    } else if aresp.hovered() {
        ui.painter().rect_filled(ar, CornerRadius::same(6), t.hover);
    }
    icons::paint_weighted(
        ui.painter(),
        Rect::from_center_size(ar.center(), Vec2::splat(glyph)),
        Icon::Actions,
        if open { t.accent_on } else { t.icon },
        ICON_WEIGHT,
    );
    if aresp.clicked() {
        crate::menus::toggle_palette(&mut app.ui);
    }

    let anchor = context_bar_anchor(app, canvas);
    crate::canvas::ink_bar::show(app, ui, anchor);
    crate::canvas::gradient_bar::show(app, ui, anchor);
    crate::canvas::perspective_bar::show(app, ui, anchor);
    crate::canvas::extend_bar::show(app, ui, anchor);
}

/// Allocate, position, and paint the toolbar shell:
/// - **Docked** (`Left`/`Right`/`Top`/`Bottom`): flush edge-to-edge rail with a single divider
///   stroke facing the canvas (zero floating rounded box, zero drop shadow).
/// - **Floating**: crisp flat border shell (`1.0` stroke, zero drop shadow).
fn begin_shell(app: &mut FigApp, ui: &mut Ui, canvas: Rect, size: Vec2, t: &Tokens, id_salt: &'static str) -> Rect {
    let dock = app.ui.studio.toolbar_dock;
    let docked = dock != ToolbarDock::Floating;
    let rulers = app.session.ds().is_ok_and(|d| d.view.rulers);
    let inset = if rulers { RULER_INSET } else { 0.0 };

    let rect = if docked {
        match dock {
            ToolbarDock::Left => Rect::from_min_max(pos2(canvas.min.x + inset, canvas.min.y + inset), pos2((canvas.min.x + inset + size.x).min(canvas.max.x), canvas.max.y)),
            ToolbarDock::Right => Rect::from_min_max(pos2((canvas.max.x - size.x).max(canvas.min.x + inset), canvas.min.y + inset), pos2(canvas.max.x, canvas.max.y)),
            ToolbarDock::Top => Rect::from_min_max(pos2(canvas.min.x + inset, canvas.min.y + inset), pos2(canvas.max.x, (canvas.min.y + inset + size.y).min(canvas.max.y))),
            ToolbarDock::Bottom => Rect::from_min_max(pos2(canvas.min.x + inset, (canvas.max.y - size.y).max(canvas.min.y + inset)), pos2(canvas.max.x, canvas.max.y)),
            ToolbarDock::Floating => unreachable!(),
        }
    } else {
        let pos = clamp_pos(toolbox_pos(app, canvas, size), size, canvas, 4.0);
        Rect::from_min_size(pos, size)
    };
    app.ui.studio.toolbar_rect = Some(rect);

    // Block clicks/drags from falling through to the canvas beneath.
    ui.interact(rect, ui.scope_id().with(id_salt), Sense::CLICK | Sense::DRAG);
    a11y::area(&mut app.ui.nav, Region::Toolbar, rect);
    a11y::container_bounds(ui, rect);

    let painter = ui.painter();
    if docked {
        painter.rect_filled(rect, CornerRadius::ZERO, t.panel);
        let div = Stroke::new(1.0, t.border);
        match dock {
            ToolbarDock::Left => { painter.vline(rect.max.x - 0.5, rect.y_range(), div); }
            ToolbarDock::Right => { painter.vline(rect.min.x + 0.5, rect.y_range(), div); }
            ToolbarDock::Top => { painter.hline(rect.x_range(), rect.max.y - 0.5, div); }
            ToolbarDock::Bottom => { painter.hline(rect.x_range(), rect.min.y + 0.5, div); }
            ToolbarDock::Floating => {}
        }
    } else {
        painter.rect_filled(rect, CornerRadius::same(6), t.panel);
        painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, t.border_strong), StrokeKind::Inside);
    }
    rect
}

/// Draw the draggable, snappable grip handle plus layout toggle.
fn draw_handle(app: &mut FigApp, ui: &mut Ui, rect: Rect, float_size: Vec2, layout: ToolbarLayout, t: &Tokens, canvas: Rect) -> Rect {
    let (handle_rect, orient_rect) = match layout {
        ToolbarLayout::Vertical | ToolbarLayout::Grid => {
            let hr = Rect::from_min_size(rect.min, vec2(rect.width(), HANDLE_THICK));
            let or = Rect::from_center_size(pos2(hr.max.x - 11.0, hr.center().y), Vec2::splat(CTRL_SIZE));
            (hr, or)
        }
        ToolbarLayout::Horizontal => {
            let hr = Rect::from_min_size(rect.min, vec2(HANDLE_THICK, rect.height()));
            let or = Rect::from_center_size(pos2(hr.center().x, hr.min.y + 11.0), Vec2::splat(CTRL_SIZE));
            (hr, or)
        }
    };

    let docked = app.ui.studio.toolbar_dock != ToolbarDock::Floating;
    ui.painter().rect_filled(
        handle_rect,
        if docked {
            CornerRadius::ZERO
        } else {
            match layout {
                ToolbarLayout::Horizontal => CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 },
                _ => CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 },
            }
        },
        t.field,
    );
    match layout {
        ToolbarLayout::Horizontal => {
            ui.painter().line_segment([pos2(handle_rect.max.x, handle_rect.min.y), pos2(handle_rect.max.x, handle_rect.max.y)], Stroke::new(1.0, t.border));
        }
        _ => {
            ui.painter().line_segment([pos2(handle_rect.min.x, handle_rect.max.y), pos2(handle_rect.max.x, handle_rect.max.y)], Stroke::new(1.0, t.border));
        }
    }

    // Drag zone excludes the orientation button.
    let drag_zone = match layout {
        ToolbarLayout::Horizontal => Rect::from_min_max(pos2(handle_rect.min.x, orient_rect.max.y + 1.0), handle_rect.max),
        _ => Rect::from_min_max(handle_rect.min, pos2(orient_rect.min.x - 1.0, handle_rect.max.y)),
    };
    let drag_resp = ui
        .interact(drag_zone, ui.scope_id().with("studio_tb_drag"), Sense::click_and_drag())
        .on_hover_text(tr("Drag to move or snap to any edge · Double-click to reset · Right-click to customize"));

    if drag_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }

    let rulers = app.session.ds().is_ok_and(|d| d.view.rulers);
    let inset = if rulers { RULER_INSET + 4.0 } else { 4.0 };

    if drag_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        app.ui.studio.dragging_toolbar = true;
        let cur_min = rect.min;
        let next_pos = clamp_pos(cur_min + drag_resp.drag_delta(), float_size, canvas, 4.0);
        app.ui.studio.toolbar_dock = ToolbarDock::Floating;
        app.ui.studio.toolbar_offset = Some(next_pos - canvas.min);

        // Draw crisp Google-blue snap preview bar when near an edge.
        if let Some(dock) = snap_candidate(next_pos, float_size, canvas, inset) {
            let line_stroke = Stroke::new(3.0, t.accent);
            let p = ui.painter();
            match dock {
                ToolbarDock::Left => {
                    p.vline(canvas.min.x + inset, canvas.y_range(), line_stroke);
                }
                ToolbarDock::Right => {
                    p.vline(canvas.max.x - 2.0, canvas.y_range(), line_stroke);
                }
                ToolbarDock::Top => {
                    p.hline(canvas.x_range(), canvas.min.y + inset, line_stroke);
                }
                ToolbarDock::Bottom => {
                    p.hline(canvas.x_range(), canvas.max.y - 2.0, line_stroke);
                }
                ToolbarDock::Floating => {}
            }
        }
    } else if drag_resp.drag_stopped() {
        app.ui.studio.dragging_toolbar = false;
        if let Some(dock) = snap_candidate(rect.min, float_size, canvas, inset) {
            app.ui.studio.dock_toolbar(dock);
        }
    }
    if drag_resp.double_clicked() {
        app.ui.studio.reset_toolbar();
    }
    check_bar_right_click(app, ui.ctx(), handle_rect);

    // Paint grip dots inside drag zone.
    let dot_col = t.text_tertiary;
    match layout {
        ToolbarLayout::Horizontal => {
            for dx in [-2.5f32, 2.5] {
                for dy in [-3.0f32, 0.0, 3.0] {
                    ui.painter().circle_filled(pos2(drag_zone.center().x + dx, drag_zone.center().y + dy), 1.1, dot_col);
                }
            }
        }
        _ => {
            for dy in [-2.5f32, 2.5] {
                for dx in [-3.0f32, 0.0, 3.0] {
                    ui.painter().circle_filled(pos2(drag_zone.center().x + dx, drag_zone.center().y + dy), 1.1, dot_col);
                }
            }
        }
    }

    // Orientation cycle button (Vertical -> Two columns -> Horizontal).
    let o_tip = format!("{}: {}", tr("Toolbar layout"), layout.next().label());
    let o_resp = ui.interact(orient_rect, ui.scope_id().with("studio_tb_layout"), Sense::click()).tip(&o_tip);
    a11y::toggle(&o_resp, &o_tip, false);
    if o_resp.hovered() {
        ui.painter().rect_filled(orient_rect, CornerRadius::same(4), t.hover);
    }
    let orient_icon = match layout {
        ToolbarLayout::Vertical => Icon::LayoutGrid,
        ToolbarLayout::Grid => Icon::LayoutH,
        ToolbarLayout::Horizontal => Icon::LayoutV,
    };
    icons::paint_weighted(
        ui.painter(),
        Rect::from_center_size(orient_rect.center(), Vec2::splat(13.0)),
        orient_icon,
        t.icon,
        ICON_WEIGHT,
    );
    if o_resp.clicked() {
        app.ui.studio.toolbar_layout = layout.next();
    }

    handle_rect
}

/// Draw a single tool group cell with bold icon, active highlight, corner flyout mark, and popover.
#[allow(clippy::too_many_arguments)]
fn draw_group_cell(app: &mut FigApp, ui: &mut Ui, g: &Group, r: Rect, bar_rect: Rect, canvas: Rect, layout: ToolbarLayout, t: &Tokens, glyph: f32) {
    let current = app.session.tool.tool;
    let in_group = g.tools.iter().any(|(tid, _)| *tid == current);
    let shown = if in_group { current } else { toolbar::remembered(ui, g.key, g.tools.first().map(|x| x.0).unwrap_or(ToolId::Move)) };
    let icon = g.tools.iter().find(|(tid, _)| *tid == shown).map(|(_, i)| *i).unwrap_or(Icon::Move);

    let tip = format!("{}  {}", tr(shown.label()), toolbar::pretty_shortcut(shown.shortcut()));
    let resp = ui.interact(r, ui.scope_id().with(("studio_tool", g.key)), Sense::click()).on_hover_text(&tip);
    a11y::toggle(&resp, &tip, in_group);
    if in_group {
        a11y::prefer(&mut app.ui.nav, Region::Toolbar, resp.id);
    }

    let is_stripe = app.ui.workspace.is_stripe();
    let bg = if in_group {
        if is_stripe { t.selected_row } else { t.accent }
    } else if resp.hovered() {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, CornerRadius::same(6), bg);
    if in_group && is_stripe {
        ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, t.accent), StrokeKind::Inside);
    }
    let fg = if in_group {
        if is_stripe { t.accent_text } else { t.accent_on }
    } else {
        t.icon
    };
    icons::paint_weighted(
        ui.painter(),
        Rect::from_center_size(r.center(), Vec2::splat(glyph)),
        icon,
        fg,
        ICON_WEIGHT,
    );

    if g.has_flyout() {
        let tri_col = if in_group { fg.gamma_multiply(0.85) } else { t.text_tertiary };
        let b = r.max - vec2(3.0, 3.0);
        ui.painter().add(egui::Shape::convex_polygon(vec![b, pos2(b.x - 5.0, b.y), pos2(b.x, b.y - 5.0)], tri_col, Stroke::NONE));
    }

    let is_open = app.ui.studio.flyout == Some(g.key);
    if resp.double_clicked() {
        toolbar::choose(app, shown);
        app.ui.studio.flyout = if g.has_flyout() { Some(g.key) } else { None };
    } else if resp.clicked() {
        if g.has_flyout() && in_group {
            app.ui.studio.flyout = if is_open { None } else { Some(g.key) };
        } else {
            app.ui.studio.flyout = None;
            toolbar::choose(app, shown);
        }
    } else if resp.secondary_clicked() && g.has_flyout() {
        app.ui.studio.flyout = if is_open { None } else { Some(g.key) };
    }

    if app.ui.studio.flyout == Some(g.key) {
        draw_flyout(app, ui, g, r, bar_rect, canvas, layout, t);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_flyout(app: &mut FigApp, ui: &mut Ui, g: &Group, cell: Rect, bar: Rect, canvas: Rect, layout: ToolbarLayout, t: &Tokens) {
    let area_id = egui::Id::unique(("studio_flyout", g.key));
    let mut chosen: Option<(ToolId, serde_json::Value)> = None;
    let mut close = false;

    if g.options != Options::None {
        let Some(&(tool, _)) = g.tools.first() else { return };
        let items = crate::board_bar::choices(g.options, &app.session.tool.board, app.session.tool.tool);
        let (sq, pad) = (32.0, 6.0);
        let cols = items.len().clamp(1, 8);
        let rows = items.len().div_ceil(cols);
        let size = vec2(cols as f32 * (sq + 4.0) - 4.0 + 2.0 * pad, rows as f32 * (sq + 4.0) - 4.0 + 2.0 * pad);
        let anchor = flyout_anchor(cell, bar, size, canvas, layout);
        let area_resp = egui::Area::new(area_id).fixed_pos(anchor).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(10), t.menu);
            ui.painter().rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, t.border_strong), StrokeKind::Inside);
            for (i, c) in items.iter().enumerate() {
                let at = vec2((i % cols) as f32, (i / cols) as f32) * (sq + 4.0);
                let ir = Rect::from_min_size(rect.min + vec2(pad, pad) + at, Vec2::splat(sq));
                let ir_resp = ui.interact(ir, ui.scope_id().with(("st_opt", g.key, i)), Sense::click()).on_hover_text(tr(c.label));
                a11y::menu_item(&ir_resp, tr(c.label), "", Some(c.on));
                if c.on || ir_resp.hovered() {
                    ui.painter().rect_filled(ir, CornerRadius::same(6), t.menu_hover);
                }
                crate::board_bar::paint_choice(ui.painter(), ir.shrink(4.0), &c.mark, t.menu_text);
                if ir_resp.clicked() {
                    chosen = Some((c.tool.unwrap_or(tool), c.params.clone()));
                }
            }
        });
        if ui.input(|i| i.key_pressed(egui::Key::Escape) || (i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area_resp.response.rect.contains(p) && !cell.contains(p)))) {
            close = true;
        }
    } else {
        let item_h = 32.0;
        let w = 232.0;
        let h = item_h * g.tools.len() as f32 + 12.0;
        let size = vec2(w, h);
        let anchor = flyout_anchor(cell, bar, size, canvas, layout);
        let area_resp = egui::Area::new(area_id).fixed_pos(anchor).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(10), t.menu);
            ui.painter().rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, t.border_strong), StrokeKind::Inside);
            let mut y = rect.min.y + 6.0;
            for &(tid, icon) in g.tools {
                let ir = Rect::from_min_size(pos2(rect.min.x + 6.0, y), vec2(w - 12.0, item_h));
                let ir_resp = ui.interact(ir, ui.scope_id().with(("st_fly", tid.id())), Sense::click());
                a11y::menu_item(&ir_resp, tr(tid.label()), tid.shortcut(), Some(tid == app.session.tool.tool));
                if ir_resp.hovered() {
                    ui.painter().rect_filled(ir, CornerRadius::same(6), t.menu_hover);
                }
                if tid == app.session.tool.tool {
                    icons::paint_weighted(
                        ui.painter(),
                        Rect::from_center_size(pos2(ir.min.x + 11.0, ir.center().y), Vec2::splat(13.0)),
                        Icon::Check,
                        t.accent_text,
                        ICON_WEIGHT,
                    );
                }
                icons::paint_weighted(
                    ui.painter(),
                    Rect::from_center_size(pos2(ir.min.x + 30.0, ir.center().y), Vec2::splat(18.0)),
                    icon,
                    t.menu_text,
                    ICON_WEIGHT,
                );
                ui.painter().text(pos2(ir.min.x + 46.0, ir.center().y), Align2::LEFT_CENTER, tr(tid.label()), regular(12.5), t.menu_text);
                ui.painter().text(pos2(ir.max.x - 8.0, ir.center().y), Align2::RIGHT_CENTER, toolbar::pretty_shortcut(tid.shortcut()), regular(11.0), t.menu_dim);
                if ir_resp.clicked() {
                    chosen = Some((tid, json!({})));
                }
                y += item_h;
            }
        });
        if ui.input(|i| i.key_pressed(egui::Key::Escape) || (i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area_resp.response.rect.contains(p) && !cell.contains(p)))) {
            close = true;
        }
    }

    if let Some((tid, params)) = chosen {
        if let Some(i) = ToolId::ALL.iter().position(|x| *x == tid) {
            ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tb_last", g.key)), i as u8));
        }
        if g.options == Options::None {
            toolbar::choose(app, tid);
        } else {
            app.run(&format!("tool.{}", tid.id()), params);
        }
        app.ui.studio.flyout = None;
    } else if close {
        app.ui.studio.flyout = None;
    }
}

fn flyout_anchor(cell: Rect, bar: Rect, size: Vec2, canvas: Rect, layout: ToolbarLayout) -> Pos2 {
    let preferred = match layout {
        ToolbarLayout::Horizontal => {
            if bar.max.y + 6.0 + size.y <= canvas.max.y {
                pos2(cell.min.x, bar.max.y + 6.0)
            } else {
                pos2(cell.min.x, bar.min.y - 6.0 - size.y)
            }
        }
        ToolbarLayout::Vertical | ToolbarLayout::Grid => {
            if bar.max.x + 6.0 + size.x <= canvas.max.x {
                pos2(bar.max.x + 6.0, cell.min.y)
            } else {
                pos2(bar.min.x - 6.0 - size.x, cell.min.y)
            }
        }
    };
    clamp_pos(preferred, size, canvas, 6.0)
}

#[allow(clippy::too_many_arguments)]
fn show_view_only(app: &mut FigApp, ui: &mut Ui, canvas: Rect, t: &Tokens, why: &'static str, sc: f32, cell: f32, glyph: f32) {
    if !figcraft_engine::live::tool_left(why, app.session.tool.tool) {
        app.run("tool.set", json!({"tool": "move"}));
    }
    let comment = why == figcraft_engine::live::COMMENT_ONLY;
    let tools: &[(ToolId, Icon)] = if comment {
        &[(ToolId::Move, Icon::Move), (ToolId::Hand, Icon::Hand), (ToolId::Comment, Icon::Comment)]
    } else {
        &[(ToolId::Move, Icon::Move), (ToolId::Hand, Icon::Hand)]
    };
    let layout = app.ui.studio.toolbar_layout;
    let size = compute_size(layout, tools.len(), 0, false, sc);
    let rect = begin_shell(app, ui, canvas, size, t, "studio_tb_ro");
    let handle_rect = draw_handle(app, ui, rect, size, layout, t, canvas);
    let origin = match layout {
        ToolbarLayout::Horizontal => pos2(handle_rect.max.x + PAD, rect.min.y + PAD),
        _ => pos2(rect.min.x + PAD, handle_rect.max.y + PAD),
    };
    let cols = if layout == ToolbarLayout::Grid { 2 } else { 1 };
    for (i, &(tid, icon)) in tools.iter().enumerate() {
        let p = match layout {
            ToolbarLayout::Horizontal => pos2(origin.x + i as f32 * (cell + GAP), origin.y),
            _ => pos2(origin.x + (i % cols) as f32 * (cell + GAP), origin.y + (i / cols) as f32 * (cell + GAP)),
        };
        let r = Rect::from_min_size(p, Vec2::splat(cell));
        let active = app.session.tool.tool == tid;
        let tip = format!("{}  {}", tr(tid.label()), toolbar::pretty_shortcut(tid.shortcut()));
        let resp = ui.interact(r, ui.scope_id().with(("st_ro", tid.id())), Sense::click()).tip(&tip);
        ui.painter().rect_filled(r, CornerRadius::same(6), if active { t.accent } else if resp.hovered() { t.hover } else { Color32::TRANSPARENT });
        icons::paint_weighted(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(glyph)), icon, if active { t.accent_on } else { t.icon }, ICON_WEIGHT);
        if resp.clicked() {
            app.run("tool.set", json!({"tool": tid.id()}));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn show_vector_edit(app: &mut FigApp, ui: &mut Ui, canvas: Rect, t: &Tokens, current: VTool, sc: f32, cell: f32, glyph: f32) {
    let layout = app.ui.studio.toolbar_layout;
    let count = VTool::ALL.len() + 1;
    let size = compute_size(layout, count, 0, false, sc);
    let rect = begin_shell(app, ui, canvas, size, t, "studio_tb_vec");
    let handle_rect = draw_handle(app, ui, rect, size, layout, t, canvas);
    let origin = match layout {
        ToolbarLayout::Horizontal => pos2(handle_rect.max.x + PAD, rect.min.y + PAD),
        _ => pos2(rect.min.x + PAD, handle_rect.max.y + PAD),
    };
    let cols = if layout == ToolbarLayout::Grid { 2 } else { 1 };
    let held = current == VTool::Move && ui.input(|i| i.modifiers.command);
    for (i, tool) in VTool::ALL.iter().copied().enumerate() {
        let p = match layout {
            ToolbarLayout::Horizontal => pos2(origin.x + i as f32 * (cell + GAP), origin.y),
            _ => pos2(origin.x + (i % cols) as f32 * (cell + GAP), origin.y + (i / cols) as f32 * (cell + GAP)),
        };
        let r = Rect::from_min_size(p, Vec2::splat(cell));
        let tip = if tool == VTool::Bend {
            trf("{tool}  hold {key}", &[("tool", &tr(tool.label())), ("key", &toolbar::pretty_shortcut(tool.shortcut()))])
        } else {
            format!("{}  {}", tr(tool.label()), toolbar::pretty_shortcut(tool.shortcut()))
        };
        let active = tool == current && !held || held && tool == VTool::Bend;
        let icon = match tool {
            VTool::Move => Icon::Move,
            VTool::Pen => Icon::Pen,
            VTool::Bend => Icon::Bend,
            VTool::Paint => Icon::PaintBucket,
            VTool::Lasso => Icon::Lasso,
            VTool::Cut => Icon::Cut,
            VTool::Eraser => Icon::Eraser,
            VTool::Extend => Icon::Pen,
            VTool::Width => Icon::VariableWidth,
        };
        let resp = ui.interact(r, ui.scope_id().with(("st_vt", tool.id())), Sense::click()).tip(&tip);
        ui.painter().rect_filled(r, CornerRadius::same(6), if active { t.accent } else if resp.hovered() { t.hover } else { Color32::TRANSPARENT });
        icons::paint_weighted(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(glyph)), icon, if active { t.accent_on } else { t.icon }, ICON_WEIGHT);
        if resp.clicked() {
            app.run("vector.edit.tool", json!({"tool": tool.id()}));
        }
    }
    let di = VTool::ALL.len();
    let dp = match layout {
        ToolbarLayout::Horizontal => pos2(origin.x + di as f32 * (cell + GAP), origin.y),
        _ => pos2(origin.x + (di % cols) as f32 * (cell + GAP), origin.y + (di / cols) as f32 * (cell + GAP)),
    };
    let dr = Rect::from_min_size(dp, Vec2::splat(cell));
    let dresp = ui.interact(dr, ui.scope_id().with("st_vec_done"), Sense::click()).tip(tr("Done editing  Esc"));
    ui.painter().rect_filled(dr, CornerRadius::same(6), if dresp.hovered() { t.accent_hover } else { t.accent });
    icons::paint_weighted(ui.painter(), Rect::from_center_size(dr.center(), Vec2::splat(16.0)), Icon::Check, t.accent_on, ICON_WEIGHT);
    if dresp.clicked() {
        app.run("vector.edit.end", json!({}));
    }
}

#[allow(clippy::too_many_arguments)]
fn show_shape_builder(app: &mut FigApp, ui: &mut Ui, canvas: Rect, t: &Tokens, sc: f32, cell: f32, glyph: f32) {
    let layout = app.ui.studio.toolbar_layout;
    let size = compute_size(layout, 3, 0, false, sc);
    let rect = begin_shell(app, ui, canvas, size, t, "studio_tb_sb");
    let handle_rect = draw_handle(app, ui, rect, size, layout, t, canvas);
    let origin = match layout {
        ToolbarLayout::Horizontal => pos2(handle_rect.max.x + PAD, rect.min.y + PAD),
        _ => pos2(rect.min.x + PAD, handle_rect.max.y + PAD),
    };
    let cols = if layout == ToolbarLayout::Grid { 2 } else { 1 };
    let remove = app.session.tool.builder_remove;
    for (i, (mode, icon, tip)) in
        [("merge", Icon::ShapeBuilder, tr("Merge regions")), ("remove", Icon::ShapeBuilderRemove, tr("Remove regions"))].iter().enumerate()
    {
        let p = match layout {
            ToolbarLayout::Horizontal => pos2(origin.x + i as f32 * (cell + GAP), origin.y),
            _ => pos2(origin.x + (i % cols) as f32 * (cell + GAP), origin.y + (i / cols) as f32 * (cell + GAP)),
        };
        let r = Rect::from_min_size(p, Vec2::splat(cell));
        let active = (*mode == "remove") == remove;
        let resp = ui.interact(r, ui.scope_id().with(("st_sb", *mode)), Sense::click()).tip(tip);
        ui.painter().rect_filled(r, CornerRadius::same(6), if active { t.accent } else if resp.hovered() { t.hover } else { Color32::TRANSPARENT });
        icons::paint_weighted(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(glyph)), *icon, if active { t.accent_on } else { t.icon }, ICON_WEIGHT);
        if resp.clicked() {
            app.run("shapeBuilder.mode", json!({"mode": mode}));
        }
    }
    let dp = match layout {
        ToolbarLayout::Horizontal => pos2(origin.x + 2.0 * (cell + GAP), origin.y),
        _ => pos2(origin.x + (2 % cols) as f32 * (cell + GAP), origin.y + (2 / cols) as f32 * (cell + GAP)),
    };
    let dr = Rect::from_min_size(dp, Vec2::splat(cell));
    let dresp = ui.interact(dr, ui.scope_id().with("st_sb_done"), Sense::click()).tip(tr("Done"));
    ui.painter().rect_filled(dr, CornerRadius::same(6), if dresp.hovered() { t.accent_hover } else { t.accent });
    ui.painter().text(dr.center(), Align2::CENTER_CENTER, "OK", semibold(11.0 * sc), t.accent_on);
    if dresp.clicked() {
        app.run("tool.set", json!({"tool": "move"}));
    }
}
