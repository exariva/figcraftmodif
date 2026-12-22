//! Isolated alternative workspace (`Studio`) so UI adjustments live cleanly apart from the
//! untouched `Normal` workspace.
//!
//! Architecture:
//! - [`header_button`] sits immediately left of the notifications bell in the top tab bar.
//! - [`menu_bar`] full horizontal menu bar + Customize menu + Focus Mode button.
//! - [`property_bar`] contextual property bar (no zoom duplication).
//! - [`toolbar`] flat, snappable, dockable toolbox (Left / Right / Top / Bottom / Floating).
//! - [`status_bar`] tool modifier hints (`Ctrl`/`Shift`/`Alt`), selection summary, page & zoom.
//! - All Studio icons use [`icons::paint_weighted`] at [`ICON_WEIGHT`] (`1.35`) for clarity.

pub mod menu_bar;
pub mod property_bar;
pub mod status_bar;
pub mod toolbar;

use egui::{CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::FigApp;
use crate::a11y::{self, Tip};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::Tokens;

/// Default stroke weight multiplier for Studio icons (`0.9` is Normal mode).
pub const ICON_WEIGHT: f32 = 1.35;

/// Active UI workspace mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Workspace {
    /// Original layout, left untouched as the baseline.
    #[default]
    Normal,
    /// Studio workspace with Google-inspired styling, dockers-only right panel, and customizable bars.
    Studio,
    /// Stripe workspace with ultra-refined Stripe-inspired modern aesthetic, purple accents, crisp borders and dockers.
    Stripe,
}

impl Workspace {
    pub fn id(self) -> &'static str {
        match self {
            Workspace::Normal => "normal",
            Workspace::Studio => "studio",
            Workspace::Stripe => "stripe",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "normal" | "default" => Some(Workspace::Normal),
            "studio" | "alt" | "custom" => Some(Workspace::Studio),
            "stripe" | "stripeui" => Some(Workspace::Stripe),
            _ => None,
        }
    }

    pub fn is_studio(self) -> bool {
        matches!(self, Workspace::Studio | Workspace::Stripe)
    }

    pub fn is_stripe(self) -> bool {
        self == Workspace::Stripe
    }
}

/// Dock edge (or free-floating) for the Studio toolbox.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolbarDock {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
    Floating,
}

impl ToolbarDock {
    pub fn id(self) -> &'static str {
        match self {
            ToolbarDock::Left => "left",
            ToolbarDock::Right => "right",
            ToolbarDock::Top => "top",
            ToolbarDock::Bottom => "bottom",
            ToolbarDock::Floating => "floating",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "left" => Some(ToolbarDock::Left),
            "right" => Some(ToolbarDock::Right),
            "top" => Some(ToolbarDock::Top),
            "bottom" => Some(ToolbarDock::Bottom),
            "floating" | "float" => Some(ToolbarDock::Floating),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ToolbarDock::Left => tr("Dock Left"),
            ToolbarDock::Right => tr("Dock Right"),
            ToolbarDock::Top => tr("Dock Top"),
            ToolbarDock::Bottom => tr("Dock Bottom"),
            ToolbarDock::Floating => tr("Floating"),
        }
    }
}

/// Orientation / arrangement of the moveable Studio toolbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolbarLayout {
    /// Single vertical column (classic slim rail).
    #[default]
    Vertical,
    /// Two vertical columns (compact toolbox).
    Grid,
    /// Single horizontal strip.
    Horizontal,
}

impl ToolbarLayout {
    pub fn id(self) -> &'static str {
        match self {
            ToolbarLayout::Vertical => "vertical",
            ToolbarLayout::Grid => "grid",
            ToolbarLayout::Horizontal => "horizontal",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "vertical" | "v" => Some(ToolbarLayout::Vertical),
            "grid" | "two_column" | "2col" => Some(ToolbarLayout::Grid),
            "horizontal" | "h" => Some(ToolbarLayout::Horizontal),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            ToolbarLayout::Vertical => ToolbarLayout::Grid,
            ToolbarLayout::Grid => ToolbarLayout::Horizontal,
            ToolbarLayout::Horizontal => ToolbarLayout::Vertical,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ToolbarLayout::Vertical => tr("Vertical"),
            ToolbarLayout::Grid => tr("Two columns"),
            ToolbarLayout::Horizontal => tr("Horizontal"),
        }
    }
}

/// State belonging strictly to [`Workspace::Studio`], leaving `Normal` state untouched.
#[derive(Clone, Debug, PartialEq)]
pub struct StudioState {
    /// Dock edge or `Floating`.
    pub toolbar_dock: ToolbarDock,
    /// Offset of the floating toolbar's top-left corner relative to the canvas's top-left corner.
    pub toolbar_offset: Option<Vec2>,
    /// Toolbar layout (single column, two columns, or horizontal).
    pub toolbar_layout: ToolbarLayout,
    /// Studio UI font/icon scale multiplier (0.85..=1.4, default 1.0).
    pub ui_scale: f32,
    /// Bar & panel visibility in normal Studio mode.
    pub show_menu_bar: bool,
    pub show_property_bar: bool,
    pub show_toolbar: bool,
    pub show_status_bar: bool,
    pub show_right_panel: bool,
    /// Fullscreen focus mode state & per-element keep flags.
    pub focus_mode: bool,
    pub focus_keep_menu_bar: bool,
    pub focus_keep_property_bar: bool,
    pub focus_keep_toolbar: bool,
    pub focus_keep_status_bar: bool,
    pub focus_keep_layers: bool,
    pub focus_keep_dockers: bool,
    /// Currently open top-level menu in the Studio menu bar.
    pub open_menu: Option<&'static str>,
    /// Active flyout group key inside the Studio toolbar.
    pub flyout: Option<&'static str>,
    /// Tool group keys hidden by user customization in the Studio toolbar.
    pub hidden_tool_groups: std::collections::BTreeSet<String>,
    /// Whether the Studio toolbar is currently being dragged.
    pub dragging_toolbar: bool,
    /// Pending right-click position for bar customization context menu.
    pub customize_popup_pos: Option<Pos2>,
    /// Latest rendered bar rects (`ui.inspect`).
    pub menu_bar_rect: Option<Rect>,
    pub toolbar_rect: Option<Rect>,
    pub property_bar_rect: Option<Rect>,
    pub status_bar_rect: Option<Rect>,
}

impl Default for StudioState {
    fn default() -> Self {
        Self {
            toolbar_dock: ToolbarDock::Left,
            toolbar_offset: None,
            toolbar_layout: ToolbarLayout::Vertical,
            ui_scale: 1.0,
            show_menu_bar: true,
            show_property_bar: true,
            show_toolbar: true,
            show_status_bar: true,
            show_right_panel: true,
            focus_mode: false,
            focus_keep_menu_bar: false,
            focus_keep_property_bar: false,
            focus_keep_toolbar: false,
            focus_keep_status_bar: false,
            focus_keep_layers: false,
            focus_keep_dockers: false,
            open_menu: None,
            flyout: None,
            hidden_tool_groups: std::collections::BTreeSet::new(),
            dragging_toolbar: false,
            customize_popup_pos: None,
            menu_bar_rect: None,
            toolbar_rect: None,
            property_bar_rect: None,
            status_bar_rect: None,
        }
    }
}

impl StudioState {
    /// Effective scale clamped to safe bounds.
    pub fn scale(&self) -> f32 {
        self.ui_scale.clamp(0.85, 1.4)
    }

    /// Reset toolbar dock & position back to left docked vertical strip.
    pub fn reset_toolbar(&mut self) {
        self.toolbar_dock = ToolbarDock::Left;
        self.toolbar_layout = ToolbarLayout::Vertical;
        self.toolbar_offset = None;
    }

    /// Snap toolbar to a dock edge and pick a natural orientation.
    pub fn dock_toolbar(&mut self, dock: ToolbarDock) {
        self.toolbar_dock = dock;
        match dock {
            ToolbarDock::Top | ToolbarDock::Bottom => {
                self.toolbar_layout = ToolbarLayout::Horizontal;
                self.toolbar_offset = None;
            }
            ToolbarDock::Left | ToolbarDock::Right => {
                if self.toolbar_layout == ToolbarLayout::Horizontal {
                    self.toolbar_layout = ToolbarLayout::Vertical;
                }
                self.toolbar_offset = None;
            }
            ToolbarDock::Floating => {}
        }
    }

    /// Restore all Studio bars, dock, scale, and panels to defaults.
    pub fn reset_layout(&mut self) {
        self.reset_toolbar();
        self.ui_scale = 1.0;
        self.show_menu_bar = true;
        self.show_property_bar = true;
        self.show_toolbar = true;
        self.show_status_bar = true;
        self.show_right_panel = true;
        self.focus_mode = false;
        self.focus_keep_menu_bar = false;
        self.focus_keep_property_bar = false;
        self.focus_keep_toolbar = false;
        self.focus_keep_status_bar = false;
        self.focus_keep_layers = false;
        self.focus_keep_dockers = false;
        self.hidden_tool_groups.clear();
    }

    pub fn menu_bar_visible(&self) -> bool {
        if self.focus_mode { self.focus_keep_menu_bar } else { self.show_menu_bar }
    }

    pub fn property_bar_visible(&self) -> bool {
        if self.focus_mode { self.focus_keep_property_bar } else { self.show_property_bar }
    }

    pub fn toolbar_visible(&self) -> bool {
        if self.focus_mode { self.focus_keep_toolbar } else { self.show_toolbar }
    }

    pub fn status_bar_visible(&self) -> bool {
        if self.focus_mode { self.focus_keep_status_bar } else { self.show_status_bar }
    }

    pub fn layers_visible(&self, normal_left_open: bool) -> bool {
        if self.focus_mode { self.focus_keep_layers } else { normal_left_open }
    }

    pub fn dockers_visible(&self) -> bool {
        if self.focus_mode { self.focus_keep_dockers } else { self.show_right_panel }
    }

    /// JSON snapshot for `ui.inspect`.
    pub fn inspect(&self) -> Value {
        let rect_json = |r: Option<Rect>| r.map(|r| json!([r.min.x, r.min.y, r.max.x, r.max.y]));
        json!({
            "toolbarDock": self.toolbar_dock.id(),
            "toolbarOffset": self.toolbar_offset.map(|v| [v.x, v.y]),
            "toolbarLayout": self.toolbar_layout.id(),
            "uiScale": self.ui_scale,
            "menuBar": self.show_menu_bar,
            "propertyBar": self.show_property_bar,
            "toolbar": self.show_toolbar,
            "statusBar": self.show_status_bar,
            "rightPanel": self.show_right_panel,
            "focusMode": self.focus_mode,
            "focusKeep": {
                "menuBar": self.focus_keep_menu_bar,
                "propertyBar": self.focus_keep_property_bar,
                "toolbar": self.focus_keep_toolbar,
                "statusBar": self.focus_keep_status_bar,
                "layers": self.focus_keep_layers,
                "dockers": self.focus_keep_dockers,
            },
            "menuBarRect": rect_json(self.menu_bar_rect),
            "toolbarRect": rect_json(self.toolbar_rect),
            "propertyBarRect": rect_json(self.property_bar_rect),
            "statusBarRect": rect_json(self.status_bar_rect),
        })
    }
}

/// Toggle button sizing in the top tab bar (matches `tabs::BAR_BUTTON`).
const BTN_SIZE: f32 = 32.0;
const ICON_SIZE: f32 = 18.0;
const GAP: f32 = 4.0;
/// Total horizontal space reserved before the notifications bell.
const ROOM: f32 = BTN_SIZE + GAP;
/// Minimum tab-bar width to show the button.
const MIN_BAR: f32 = 420.0;

fn toggle_visible(app: &FigApp, bar_width: f32) -> bool {
    bar_width >= MIN_BAR && !app.ui.home && app.ui.present.is_none()
}

/// Horizontal width the workspace switcher takes before the notifications bell (0 when hidden).
pub(crate) fn room(app: &FigApp, bar_width: f32) -> f32 {
    if toggle_visible(app, bar_width) { ROOM } else { 0.0 }
}

/// Widget id of the workspace switch button in the header.
pub(crate) fn toggle_id() -> egui::Id {
    egui::Id::unique("workspace_toggle")
}

/// Draw the workspace switcher button immediately to the left of the notifications bell.
pub(crate) fn header_button(app: &mut FigApp, ui: &mut Ui, t: &Tokens, bar: Rect, bell_left: f32) -> f32 {
    if !toggle_visible(app, bar.width()) {
        return bell_left;
    }
    let next = match app.ui.workspace {
        Workspace::Normal => Workspace::Studio,
        Workspace::Studio => Workspace::Stripe,
        Workspace::Stripe => Workspace::Normal,
    };
    let label = match app.ui.workspace {
        Workspace::Normal => tr("Switch to Studio workspace"),
        Workspace::Studio => tr("Switch to Stripe workspace"),
        Workspace::Stripe => tr("Switch to Normal workspace"),
    };

    let active = app.ui.workspace.is_studio();
    let r = Rect::from_min_size(pos2(bell_left - ROOM, bar.center().y - BTN_SIZE / 2.0), Vec2::splat(BTN_SIZE));
    let resp = ui.interact(r, toggle_id(), Sense::click()).tip(label);
    a11y::toggle(&resp, label, active);

    if app.ui.workspace == Workspace::Stripe {
        ui.painter().rect_filled(r.shrink(2.0), CornerRadius::same(6), t.accent);
        ui.painter().rect_stroke(r.shrink(2.0), CornerRadius::same(6), Stroke::new(1.0, egui::Color32::from_rgb(0x63, 0x5B, 0xFF)), StrokeKind::Inside);
    } else if active {
        ui.painter().rect_filled(r.shrink(2.0), CornerRadius::same(6), t.accent);
        ui.painter().rect_stroke(r.shrink(2.0), CornerRadius::same(6), Stroke::new(1.0, t.accent_hover), StrokeKind::Inside);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
    }
    let glyph_color = if active { t.accent_on } else { t.icon };
    icons::paint_weighted(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(ICON_SIZE)), Icon::Panels, glyph_color, if active { ICON_WEIGHT } else { 0.9 });
    if active {
        let dot = pos2(r.max.x - 6.0, r.min.y + 6.0);
        ui.painter().circle(dot, 2.5, t.accent_on, Stroke::new(1.0, t.accent));
    }
    if resp.clicked() {
        set_workspace(app, next);
    }
    r.min.x
}

/// Switch between `Normal` and `Studio` workspaces without disturbing document, selection, or camera.
pub fn set_workspace(app: &mut FigApp, ws: Workspace) {
    if app.ui.workspace == ws {
        return;
    }
    app.ui.workspace = ws;
    app.ui.tool_flyout = None;
    app.ui.studio.flyout = None;
    app.ui.studio.open_menu = None;
    app.ui.studio.dragging_toolbar = false;
    app.ui.studio.customize_popup_pos = None;
    if ws == Workspace::Stripe {
        app.ui.studio.dock_toolbar(ToolbarDock::Top);
    } else if ws == Workspace::Studio {
        app.ui.studio.dock_toolbar(ToolbarDock::Left);
    } else if ws == Workspace::Normal {
        app.ui.studio.menu_bar_rect = None;
        app.ui.studio.toolbar_rect = None;
        app.ui.studio.property_bar_rect = None;
        app.ui.studio.status_bar_rect = None;
        if app.ui.studio.focus_mode {
            app.ui.studio.focus_mode = false;
            if let Some(ctx) = &app.ui_context {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
        }
    }
    let msg = match ws {
        Workspace::Normal => tr("Normal workspace"),
        Workspace::Studio => tr("Studio workspace"),
        Workspace::Stripe => tr("Stripe workspace"),
    };
    app.toast(msg);
    if let Some(ctx) = &app.ui_context {
        ctx.request_repaint();
    }
}

/// Toggle fullscreen focus mode in Studio workspace.
pub fn toggle_focus_mode(app: &mut FigApp, ctx: &egui::Context) {
    app.ui.studio.focus_mode = !app.ui.studio.focus_mode;
    app.ui.studio.open_menu = None;
    app.ui.studio.flyout = None;
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(app.ui.studio.focus_mode));
}

/// Check for a right-click on `bar_rect` without inserting a click-stealing widget.
pub(crate) fn check_bar_right_click(app: &mut FigApp, ctx: &egui::Context, bar_rect: Rect) {
    if let Some(pos) = ctx.input(|i| i.pointer.secondary_clicked().then_some(i.pointer.interact_pos()).flatten())
        && bar_rect.contains(pos)
    {
        app.ui.studio.customize_popup_pos = Some(pos);
        app.ui.studio.open_menu = None;
    }
}

/// Draw the floating Customize Bars popup if triggered by right-clicking any Studio bar.
pub(crate) fn draw_customize_popup(app: &mut FigApp, ctx: &egui::Context, t: &Tokens) {
    let Some(pos) = app.ui.studio.customize_popup_pos else { return };
    let mut close = false;
    let area = egui::Area::new(egui::Id::unique("studio_customize_popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(t.menu)
                .stroke(Stroke::new(1.0, t.border_strong))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_min_width(220.0);
                    customize_bars_menu(app, ui);
                });
        });
    let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p)));
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if outside || esc {
        close = true;
    }
    if close {
        app.ui.studio.customize_popup_pos = None;
    }
}

/// TraceDraw-style bar customization menu: visibility, dock side, UI size, and Focus Mode keeps.
pub(crate) fn customize_bars_menu(app: &mut FigApp, ui: &mut Ui) {
    if crate::right::menu_check(ui, app.ui.studio.show_menu_bar, tr("Menu bar"), "") {
        app.ui.studio.show_menu_bar = !app.ui.studio.show_menu_bar;
    }
    if crate::right::menu_check(ui, app.ui.studio.show_property_bar, tr("Property bar"), "") {
        app.ui.studio.show_property_bar = !app.ui.studio.show_property_bar;
    }
    if crate::right::menu_check(ui, app.ui.studio.show_toolbar, tr("Toolbox"), "") {
        app.ui.studio.show_toolbar = !app.ui.studio.show_toolbar;
    }
    if crate::right::menu_check(ui, app.ui.studio.show_status_bar, tr("Status bar"), "") {
        app.ui.studio.show_status_bar = !app.ui.studio.show_status_bar;
    }
    ui.separator();
    let left_on = !app.ui.left_collapsed;
    if crate::right::menu_check(ui, left_on, tr("Layers panel"), "") {
        if left_on {
            app.ui.close_left_panel();
        } else {
            app.ui.open_left_panel();
        }
    }
    if crate::right::menu_check(ui, app.ui.studio.show_right_panel, tr("Dockers panel"), "") {
        app.ui.studio.show_right_panel = !app.ui.studio.show_right_panel;
    }
    ui.separator();
    // Toolbox docking shortcuts.
    for dock in [ToolbarDock::Left, ToolbarDock::Right, ToolbarDock::Top, ToolbarDock::Bottom, ToolbarDock::Floating] {
        if crate::right::menu_check(ui, app.ui.studio.toolbar_dock == dock, dock.label(), "") {
            app.ui.studio.dock_toolbar(dock);
        }
    }
    ui.menu_button(tr("Toolbox groups"), |ui| {
        let board = app.session.doc().is_ok_and(figcraft_engine::board::is_board);
        for g in crate::toolbar::groups_for(app, board) {
            let shown = !app.ui.studio.hidden_tool_groups.contains(g.key);
            if crate::right::menu_check(ui, shown, tr(g.name), "") {
                if shown {
                    app.ui.studio.hidden_tool_groups.insert(g.key.to_string());
                } else {
                    app.ui.studio.hidden_tool_groups.remove(g.key);
                }
            }
        }
    });
    ui.separator();
    // Studio text & icon scale presets.
    for (label, scale) in [(tr("Size: Compact"), 0.9), (tr("Size: Standard"), 1.0), (tr("Size: Large"), 1.15), (tr("Size: XL"), 1.3)] {
        let on = (app.ui.studio.ui_scale - scale).abs() < 0.02;
        if crate::right::menu_check(ui, on, label, "") {
            app.ui.studio.ui_scale = scale;
            if let Some(ctx) = &app.ui_context {
                ctx.request_repaint();
            }
        }
    }
    ui.separator();
    // Focus mode customization: pick what stays visible.
    if crate::right::menu_check(ui, app.ui.studio.focus_mode, tr("Focus mode (Fullscreen)"), "") {
        let ctx = ui.ctx().clone();
        toggle_focus_mode(app, &ctx);
        app.ui.studio.customize_popup_pos = None;
        ui.close();
    }
    focus_keep_items(app, ui);
    ui.separator();
    if crate::right::menu_item(ui, tr("Reset Studio layout"), "") {
        app.ui.studio.reset_layout();
        app.ui.studio.customize_popup_pos = None;
        ui.close();
    }
}

/// Sub-items controlling which elements stay visible during Focus Mode.
pub(crate) fn focus_keep_items(app: &mut FigApp, ui: &mut Ui) {
    if crate::right::menu_check(ui, app.ui.studio.focus_keep_menu_bar, tr("Focus: keep Menu bar"), "") {
        app.ui.studio.focus_keep_menu_bar = !app.ui.studio.focus_keep_menu_bar;
    }
    if crate::right::menu_check(ui, app.ui.studio.focus_keep_property_bar, tr("Focus: keep Property bar"), "") {
        app.ui.studio.focus_keep_property_bar = !app.ui.studio.focus_keep_property_bar;
    }
    if crate::right::menu_check(ui, app.ui.studio.focus_keep_toolbar, tr("Focus: keep Toolbox"), "") {
        app.ui.studio.focus_keep_toolbar = !app.ui.studio.focus_keep_toolbar;
    }
    if crate::right::menu_check(ui, app.ui.studio.focus_keep_status_bar, tr("Focus: keep Status bar"), "") {
        app.ui.studio.focus_keep_status_bar = !app.ui.studio.focus_keep_status_bar;
    }
    if crate::right::menu_check(ui, app.ui.studio.focus_keep_layers, tr("Focus: keep Layers"), "") {
        app.ui.studio.focus_keep_layers = !app.ui.studio.focus_keep_layers;
    }
    if crate::right::menu_check(ui, app.ui.studio.focus_keep_dockers, tr("Focus: keep Dockers"), "") {
        app.ui.studio.focus_keep_dockers = !app.ui.studio.focus_keep_dockers;
    }
}

/// Clamp a floating panel rect's top-left corner inside `bounds` with a small margin.
pub(crate) fn clamp_pos(pos: Pos2, size: Vec2, bounds: Rect, margin: f32) -> Pos2 {
    let min_x = bounds.min.x + margin;
    let min_y = bounds.min.y + margin;
    let max_x = (bounds.max.x - size.x - margin).max(min_x);
    let max_y = (bounds.max.y - size.y - margin).max(min_y);
    pos2(pos.x.clamp(min_x, max_x), pos.y.clamp(min_y, max_y))
}

/// Crisp single-interaction icon button used across Studio bars (bold `ICON_WEIGHT`).
pub(crate) fn mini_icon_button(ui: &mut Ui, t: &Tokens, id: impl egui::AsIdSalt, icon: Icon, size: f32, active: bool, enabled: bool, tip: &str) -> egui::Response {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let resp = ui.interact(r, ui.scope_id().with(id), if enabled { Sense::click() } else { Sense::hover() }).tip(tip);
    a11y::toggle(&resp, tip, active);
    if active {
        ui.painter().rect_filled(r, CornerRadius::same(6), t.selected_row);
        ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, t.accent_text.gamma_multiply(0.45)), StrokeKind::Inside);
    } else if enabled && resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
    }
    let col = if !enabled {
        t.text_tertiary
    } else if active {
        t.accent_text
    } else {
        t.icon
    };
    let glyph = (size - 8.0).clamp(15.0, 22.0);
    icons::paint_weighted(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(glyph)), icon, col, ICON_WEIGHT);
    resp
}

/// Thin vertical divider inside horizontal Studio bars.
pub(crate) fn vsep(ui: &mut Ui, t: &Tokens, height: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(9.0, height), Sense::hover());
    ui.painter().line_segment([pos2(r.center().x, r.min.y + 4.0), pos2(r.center().x, r.max.y - 4.0)], Stroke::new(1.0, t.border));
}
