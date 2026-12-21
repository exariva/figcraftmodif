//! Right-panel styles. Style 1, "Classic", is `design()` in `right.rs`, left exactly as it was: one
//! long scrolling list. The styles here show the same sections in other layouts. Nothing here
//! changes a section; it only decides which ones are drawn and adds the bar that switches groups.
//!
//! To add a style: add a `PanelStyle` variant (label, id) and a drawer, and route it in `design_styled`.
//! To add a PANEL (a section or a whole TraceDraw-style docker) to the Tabs style: write one draw
//! function `fn(&mut FigApp, &mut Ui, &mut Cx)` and add one `Def` line in `registry()`. The + button,
//! the hide cross, the reset and the remembered layout all work from that table, nothing else to do.

use egui::{CornerRadius, Id, Rect, Sense, Ui, pos2, vec2};
use figcraft_doc::{Document, NodeId, NodeKind};
use std::sync::Arc;

use super::{arc_section, design_selection, header, menu_check, menu_item, menu_popup, points_section, position};
use crate::FigApp;
use crate::a11y::Tip;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::{Tokens, semibold};
use crate::widgets;

/// How the Design tab lays out its sections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PanelStyle {
    /// Style 1: every section in one scrolling list (today's panel).
    #[default]
    Classic,
    /// Style 2: like TraceDraw's Properties docker: a row of panel buttons, and header bars that open
    /// and close each panel. Panels can be hidden and added back.
    Tabs,
    /// Style 3: like TraceDraw's dockers: a vertical strip of tabs (an icon and a name each) down the
    /// edge, one docker in front, a + that opens more. See `dockers.rs`.
    Dockers,
}

impl PanelStyle {
    pub(crate) const ALL: [PanelStyle; 3] = [PanelStyle::Classic, PanelStyle::Tabs, PanelStyle::Dockers];

    pub(crate) fn label(self) -> &'static str {
        match self {
            PanelStyle::Classic => tr("Panel style: Classic"),
            PanelStyle::Tabs => tr("Panel style: Tabs"),
            PanelStyle::Dockers => tr("Panel style: Dockers"),
        }
    }

    fn key(self) -> &'static str {
        match self {
            PanelStyle::Classic => "classic",
            PanelStyle::Tabs => "tabs",
            PanelStyle::Dockers => "dockers",
        }
    }
}

/// What the Layout panel needs to know about a vector being edited.
#[derive(Clone, Copy)]
pub(crate) struct VectorEditState {
    none: bool,
    points_selected: bool,
}

/// What a panel's draw function gets.
pub(crate) struct Cx<'a> {
    pub doc: &'a Arc<Document>,
    pub shown: &'a Arc<Document>,
    pub sel: &'a [NodeId],
    edit: VectorEditState,
    points: Option<Box<dyn FnOnce(&mut FigApp, &mut Ui)>>,
}

/// One panel of the Tabs style.
pub(crate) struct Def {
    /// Stable name, kept in the saved layout (never change it once shipped).
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    /// Whether the panel has anything to show for this selection.
    pub applies: fn(&Arc<Document>, &[NodeId]) -> bool,
    pub draw: fn(&mut FigApp, &mut Ui, &mut Cx),
}

fn always(_: &Arc<Document>, _: &[NodeId]) -> bool {
    true
}

fn has_text(shown: &Arc<Document>, sel: &[NodeId]) -> bool {
    crate::selection_cache::with_nodes(shown, sel, |it| it.flatten().any(|n| matches!(n.kind, NodeKind::Text(_))))
}

/// Every panel, in the order of the button row. ADD NEW PANELS HERE.
fn registry() -> Vec<Def> {
    vec![
        Def { id: "layout", label: tr("Layout"), icon: Icon::AbsolutePosition, applies: always, draw: draw_layout },
        Def { id: "appearance", label: tr("Appearance"), icon: Icon::Opacity, applies: always, draw: draw_appearance },
        Def { id: "fill", label: tr("Fill"), icon: Icon::Fill, applies: always, draw: draw_fill },
        Def { id: "stroke", label: tr("Stroke"), icon: Icon::StrokeIcon, applies: always, draw: draw_stroke },
        Def { id: "effects", label: tr("Effects"), icon: Icon::Effects, applies: always, draw: draw_effects },
        Def { id: "blur", label: tr("Blur"), icon: Icon::Effects, applies: always, draw: draw_blur },
        Def { id: "text", label: tr("Typography"), icon: Icon::Text, applies: has_text, draw: draw_text },
        Def { id: "export", label: tr("Export"), icon: Icon::Export, applies: always, draw: draw_export },
    ]
}

/// The saved layout: the style, which panels are open and which are hidden (the plus lists them).
#[derive(Clone, Debug, Default)]
struct Layout {
    style: PanelStyle,
    open: Vec<String>,
    hidden: Vec<String>,
}

fn layout_id() -> Id {
    Id::unique("figcraft.panel_layout")
}

impl Layout {
    /// Kept as plain strings (`style=tabs`, `open=fill`, `hide=stroke`) so it saves with the rest of
    /// the window's memory.
    fn load(ctx: &egui::Context) -> Layout {
        let lines: Vec<String> = ctx.data_mut(|d| d.get_persisted::<Vec<String>>(layout_id())).unwrap_or_default();
        let mut l = Layout::default();
        for line in lines {
            match line.split_once('=') {
                Some(("style", v)) => l.style = PanelStyle::ALL.into_iter().find(|s| s.key() == v).unwrap_or_default(),
                Some(("open", v)) => l.open.push(v.to_string()),
                Some(("hide", v)) => l.hidden.push(v.to_string()),
                _ => {}
            }
        }
        l
    }

    fn save(&self, ctx: &egui::Context) {
        let mut lines = vec![format!("style={}", self.style.key())];
        lines.extend(self.open.iter().map(|o| format!("open={o}")));
        lines.extend(self.hidden.iter().map(|h| format!("hide={h}")));
        ctx.data_mut(|d| d.insert_persisted(layout_id(), lines));
    }
}

/// The chosen style (Classic until the person picks another).
pub(crate) fn current(ctx: &egui::Context) -> PanelStyle {
    Layout::load(ctx).style
}

pub(crate) fn set_style(ctx: &egui::Context, style: PanelStyle) {
    let mut l = Layout::load(ctx);
    l.style = style;
    l.save(ctx);
}

/// The style choices, for the zoom menu in the panel's tab row.
pub(crate) fn menu_items(ui: &mut Ui) {
    let now = current(ui.ctx());
    for style in PanelStyle::ALL {
        if menu_check(ui, now == style, style.label(), "") {
            set_style(ui.ctx(), style);
            ui.close();
        }
    }
}

/// Whether the Dockers style is chosen (it takes the whole panel, under the top bar).
pub(crate) fn is_dockers(ctx: &egui::Context) -> bool {
    current(ctx) == PanelStyle::Dockers
}

/// Run `f` with the selection's documents and the vector-edit state, the way the Tabs style gives
/// them to a panel. False (and `f` not run) when nothing is selected.
pub(crate) fn with_cx(app: &mut FigApp, ui: &mut Ui, f: impl FnOnce(&mut FigApp, &mut Ui, &mut Cx)) -> bool {
    let sel = design_selection(app, ui.ctx());
    let Ok(ds) = app.session.ds() else { return false };
    let doc = ds.text_preview.clone().unwrap_or_else(|| ds.doc.clone());
    let shown = crate::selection_cache::moved(ds).filter(|_| ds.text_preview.is_none()).map_or_else(|| doc.clone(), |(b, _)| b);
    let vector_edit = ds.vector_edit.clone();
    if sel.is_empty() {
        return false;
    }
    crate::selection_cache::show(&shown, &sel);
    let edit = VectorEditState {
        none: vector_edit.is_none(),
        points_selected: vector_edit.as_ref().is_some_and(|ve| !ve.vertices.is_empty() || !ve.segments.is_empty()),
    };
    let shown2 = shown.clone();
    let points: Option<Box<dyn FnOnce(&mut FigApp, &mut Ui)>> = vector_edit.map(|ve| {
        Box::new(move |app: &mut FigApp, ui: &mut Ui| crate::vector_panel::points(app, ui, &shown2, &ve)) as Box<dyn FnOnce(&mut FigApp, &mut Ui)>
    });
    let mut cx = Cx { doc: &doc, shown: &shown, sel: &sel, edit, points };
    f(app, ui, &mut cx);
    true
}

/// The Design tab in the chosen style.
pub(crate) fn design_styled(app: &mut FigApp, ui: &mut Ui) {
    match current(ui.ctx()) {
        PanelStyle::Classic | PanelStyle::Dockers => super::design(app, ui),
        PanelStyle::Tabs => tabs(app, ui),
    }
}

fn tabs(app: &mut FigApp, ui: &mut Ui) {
    let sel = design_selection(app, ui.ctx());
    let Ok(ds) = app.session.ds() else { return };
    let doc = ds.text_preview.clone().unwrap_or_else(|| ds.doc.clone());
    let shown = crate::selection_cache::moved(ds).filter(|_| ds.text_preview.is_none()).map_or_else(|| doc.clone(), |(b, _)| b);
    let vector_edit = ds.vector_edit.clone();
    // Nothing selected: the page's own sections, as in Classic. (Panels that need no selection, like
    // TraceDraw's Align or Transformations, would be drawn here once there are some.)
    if sel.is_empty() {
        super::design(app, ui);
        return;
    }
    crate::selection_cache::show(&shown, &sel);
    header(app, ui, &shown, &sel);
    widgets::separator(ui);
    let mut layout = Layout::load(ui.ctx());
    let defs = registry();
    let applicable: Vec<&Def> = defs.iter().filter(|d| (d.applies)(&shown, &sel)).collect();
    if applicable.is_empty() {
        return;
    }
    // Hidden panels stay out, but never all of them.
    let mut visible: Vec<&Def> = applicable.iter().copied().filter(|d| !layout.hidden.iter().any(|h| h == d.id)).collect();
    if visible.is_empty() {
        visible = applicable.clone();
    }
    // The open panels stay across selections while they show; with none left, the first opens.
    let mut open: Vec<String> = layout.open.iter().filter(|o| visible.iter().any(|d| d.id == o.as_str())).cloned().collect();
    if open.is_empty() {
        open.push(visible.first().map(|d| d.id.to_string()).unwrap_or_default());
    }
    let before = (open.clone(), layout.hidden.clone());
    let reset = button_row(ui, &defs, &visible, &mut open, &mut layout.hidden);
    if reset {
        layout.hidden.clear();
        open.clear();
        open.push(visible[0].id.to_string());
    }
    // Hiding from the row's menu may have taken a panel out of this pass's list.
    if visible.len() > 1 {
        visible.retain(|d| !layout.hidden.iter().any(|h| h == d.id));
    }
    let edit = VectorEditState {
        none: vector_edit.is_none(),
        points_selected: vector_edit.as_ref().is_some_and(|ve| !ve.vertices.is_empty() || !ve.segments.is_empty()),
    };
    // The points panel of a vector being edited stands in for position and size.
    let shown2 = shown.clone();
    let points: Option<Box<dyn FnOnce(&mut FigApp, &mut Ui)>> = vector_edit.map(|ve| {
        Box::new(move |app: &mut FigApp, ui: &mut Ui| crate::vector_panel::points(app, ui, &shown2, &ve)) as Box<dyn FnOnce(&mut FigApp, &mut Ui)>
    });
    let mut cx = Cx { doc: &doc, shown: &shown, sel: &sel, edit, points };
    // With one panel open its button already names it, so it gets no bar and keeps its own titles.
    let single = open.len() == 1;
    let mut hide: Option<&str> = None;
    for d in &visible {
        let is_open = open.iter().any(|o| o == d.id);
        if !single {
            match header_bar(ui, d.label, is_open, visible.len() > 1) {
                BarClick::Toggle => {
                    if is_open {
                        open.retain(|o| o != d.id);
                    } else {
                        open.push(d.id.to_string());
                    }
                }
                BarClick::Hide => hide = Some(d.id),
                BarClick::None => {}
            }
        }
        if is_open {
            // The section's own title would repeat the bar above it: quiet it.
            widgets::set_quiet_title(ui.ctx(), (!single).then_some(d.label));
            (d.draw)(app, ui, &mut cx);
            widgets::set_quiet_title(ui.ctx(), None);
        }
    }
    if let Some(id) = hide {
        layout.hidden.push(id.to_string());
        open.retain(|o| o != id);
    }
    if open.is_empty() {
        open.push(
            visible.iter().find(|d| !layout.hidden.iter().any(|h| h == d.id)).or(visible.first()).map(|d| d.id.to_string()).unwrap_or_default(),
        );
    }
    layout.open = open;
    let after = (layout.open.clone(), layout.hidden.clone());
    if before != after {
        layout.save(ui.ctx());
    }
}

/// The row of buttons at the top, one per visible panel, lit while its panel is open, then a plus
/// that opens the menu of all panels. A click shows that panel alone; a click on the only open one
/// opens them all; Ctrl or Shift click adds or removes one (TraceDraw's Properties docker). True
/// when "Reset panel layout" was picked.
fn button_row(ui: &mut Ui, defs: &[Def], visible: &[&Def], open: &mut Vec<String>, hidden: &mut Vec<String>) -> bool {
    let t = Tokens::get(ui.ctx());
    let per_row = (((ui.available_width() - 2.0 * widgets::PAD) / 28.0) as usize).max(1);
    let mods = ui.input(|i| i.modifiers);
    let mut reset = false;
    // The buttons, then the plus as the last cell.
    let cells = visible.len() + 1;
    ui.add_space(6.0);
    let mut cell = 0;
    while cell < cells {
        let n = per_row.min(cells - cell);
        let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
        let mut x = strip.min.x + widgets::PAD;
        for c in cell..cell + n {
            let r = Rect::from_min_size(pos2(x, strip.center().y - 12.0), vec2(24.0, 24.0));
            x += 28.0;
            if let Some(d) = visible.get(c) {
                let on = open.iter().any(|o| o == d.id);
                if on {
                    ui.painter().rect_filled(r, CornerRadius::same(5), t.hover);
                }
                let id = ui.scope_id().with(("panel_button", d.id));
                let tip = format!("{}: {}", d.label, tr("Click: show only this one. Ctrl+click: add it to the open ones."));
                if widgets::icon_button_at(ui, id, r, d.icon, &tip) {
                    if mods.ctrl || mods.shift || mods.command {
                        if on && open.len() > 1 {
                            open.retain(|o| o != d.id);
                        } else if !on {
                            open.push(d.id.to_string());
                        }
                    } else if open.len() == 1 && on {
                        *open = visible.iter().map(|d| d.id.to_string()).collect();
                    } else {
                        *open = vec![d.id.to_string()];
                    }
                }
            } else {
                // The plus: every panel, ticked while shown, and a reset.
                let resp = ui.interact(r, ui.scope_id().with("panel_plus"), Sense::click()).tip(tr("Add or remove panels"));
                if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(5), t.hover);
                }
                icons::paint(ui.painter(), widgets::icon_glyph_rect(r), Icon::Plus, t.icon);
                menu_popup(&resp).width(220.0).show(|ui| {
                    let shown_count = visible.len();
                    for d in defs {
                        let applies = visible.iter().any(|v| v.id == d.id) || hidden.iter().any(|h| h == d.id);
                        if !applies {
                            continue; // Not for this selection (Typography without text).
                        }
                        let on = !hidden.iter().any(|h| h == d.id);
                        // The last shown panel stays.
                        if on && shown_count <= 1 {
                            continue;
                        }
                        if menu_check(ui, on, d.label, "") {
                            if on {
                                hidden.push(d.id.to_string());
                                open.retain(|o| o != d.id);
                            } else {
                                hidden.retain(|h| h != d.id);
                                open.push(d.id.to_string());
                            }
                        }
                    }
                    ui.separator();
                    if menu_item(ui, tr("Reset panel layout"), "") {
                        reset = true;
                        ui.close();
                    }
                });
            }
        }
        cell += n;
    }
    ui.add_space(6.0);
    reset
}

enum BarClick {
    None,
    Toggle,
    Hide,
}

/// A panel's header bar (the accent down its left edge while open); a cross shows while the
/// pointer is over it when `can_hide`.
fn header_bar(ui: &mut Ui, label: &str, open: bool, can_hide: bool) -> BarClick {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let resp = ui.interact(rect, ui.scope_id().with(("panel_bar", label)), Sense::click());
    crate::a11y::tab(&resp, label, open);
    let cross = Rect::from_center_size(pos2(rect.max.x - 38.0, rect.center().y), vec2(20.0, 20.0));
    let cross_resp = can_hide.then(|| ui.interact(cross, ui.scope_id().with(("panel_bar_hide", label)), Sense::click()).tip(tr("Hide this panel")));
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, t.hover.gamma_multiply(0.5));
    }
    if open {
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(2.0, rect.height())), CornerRadius::ZERO, t.accent);
    }
    ui.painter().text(
        pos2(rect.min.x + widgets::PAD, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        semibold(11.0),
        if open { t.text } else { t.text_secondary },
    );
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.max.x - 16.0, rect.center().y), vec2(10.0, 10.0)), Icon::Chevron, t.icon_secondary);
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], egui::Stroke::new(1.0, t.border));
    if let Some(c) = cross_resp {
        if resp.hovered() || c.hovered() {
            icons::paint(ui.painter(), Rect::from_center_size(cross.center(), vec2(10.0, 10.0)), Icon::Close, t.icon_secondary);
        }
        if c.clicked() {
            return BarClick::Hide;
        }
    }
    if resp.clicked() { BarClick::Toggle } else { BarClick::None }
}

use super::effects::{effects, grids};
use super::paints::{appearance, paints, variable_modes};

pub(crate) fn draw_layout(app: &mut FigApp, ui: &mut Ui, cx: &mut Cx) {
    let (doc, shown, sel) = (cx.doc, cx.shown, cx.sel);
    let (points_selected, vector_edit_none) = (cx.edit.points_selected, cx.edit.none);
    if crate::mind_outline::section(app, ui, shown, sel) {
        widgets::separator(ui);
    }
    match cx.points.take() {
        Some(draw) => {
            // The panel of the tool chosen (Variable width: its points), above the points' fields.
            if super::tool_panels::sections(app, ui, &super::tool_panels::Cx { shown, sel }) {
                widgets::separator(ui);
            }
            draw(app, ui)
        }
        None => {
            crate::section_panel::section(app, ui, shown, sel);
            if super::tool_panels::sections(app, ui, &super::tool_panels::Cx { shown, sel }) {
                widgets::separator(ui);
            }
            position(app, ui, doc, shown, sel);
        }
    }
    widgets::separator(ui);
    if !points_selected {
        crate::layout_panel::layout_section(app, ui, shown, sel);
        widgets::separator(ui);
    }
    if vector_edit_none && arc_section(app, ui, shown, sel) || points_section(app, ui, shown, sel) {
        widgets::separator(ui);
    }
}

pub(crate) fn draw_appearance(app: &mut FigApp, ui: &mut Ui, cx: &mut Cx) {
    let (shown, sel) = (cx.shown, cx.sel);
    if crate::panels::contour_panel::section(app, ui, shown, sel) {
        widgets::separator(ui);
    }
    if crate::panels::block_shadow_panel::section(app, ui, shown, sel) {
        widgets::separator(ui);
    }
    appearance(app, ui, shown, sel);
    widgets::separator(ui);
    if variable_modes(app, ui, shown, sel) {
        widgets::separator(ui);
    }
}

pub(crate) fn draw_fill(app: &mut FigApp, ui: &mut Ui, cx: &mut Cx) {
    paints(app, ui, cx.shown, cx.sel, true, None);
    widgets::separator(ui);
    crate::selection_colors::section(app, ui, cx.shown, cx.sel);
}

pub(crate) fn draw_stroke(app: &mut FigApp, ui: &mut Ui, cx: &mut Cx) {
    paints(app, ui, cx.shown, cx.sel, false, None);
    widgets::separator(ui);
}

pub(crate) fn draw_effects(app: &mut FigApp, ui: &mut Ui, cx: &mut Cx) {
    if crate::panels::blur_panel::section(app, ui, cx.shown, cx.sel) {
        widgets::separator(ui);
    }
    effects(app, ui, cx.shown, cx.sel);
    widgets::separator(ui);
    if crate::selection_cache::every(cx.shown, cx.sel, |n| n.kind.is_frame_like()) {
        grids(app, ui, cx.shown, cx.sel);
        widgets::separator(ui);
    }
}

/// The Blur panel (task T30): the selection's Blur FX, the second blur next to the Layer blur.
pub(crate) fn draw_blur(app: &mut FigApp, ui: &mut Ui, cx: &mut Cx) {
    crate::panels::blur_fx_panel::section(app, ui, cx.shown, cx.sel);
}

pub(crate) fn draw_text(app: &mut FigApp, ui: &mut Ui, cx: &mut Cx) {
    crate::typography::typography(app, ui, cx.shown, cx.sel);
    widgets::separator(ui);
}

pub(crate) fn draw_export(app: &mut FigApp, ui: &mut Ui, cx: &mut Cx) {
    crate::export_panel::section(app, ui, cx.shown, cx.sel);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_ids_are_unique_and_every_panel_has_a_name() {
        let defs = registry();
        for (i, d) in defs.iter().enumerate() {
            assert!(!d.label.is_empty());
            assert!(defs.iter().skip(i + 1).all(|o| o.id != d.id), "duplicate panel id {}", d.id);
        }
    }

    #[test]
    fn the_layout_survives_a_save_and_load() {
        let ctx = egui::Context::default();
        assert_eq!(current(&ctx), PanelStyle::Classic);
        let mut l = Layout::load(&ctx);
        l.style = PanelStyle::Tabs;
        l.open = vec!["fill".into(), "stroke".into()];
        l.hidden = vec!["export".into()];
        l.save(&ctx);
        let back = Layout::load(&ctx);
        assert_eq!(back.style, PanelStyle::Tabs);
        assert_eq!(back.open, ["fill", "stroke"]);
        assert_eq!(back.hidden, ["export"]);
    }
}
