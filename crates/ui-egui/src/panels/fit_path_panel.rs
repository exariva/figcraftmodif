//! The Fit objects to path panel: its own tab in the right panel, open from Vector > Fit objects to
//! path (TraceDraw's docker). Select the objects, then the path last; change the settings (dashed
//! outlines on the canvas show where everything will go) and press Apply.
//!
//! The groups and their order follow TraceDraw's panel: what to place, spacing, copies, placement and
//! reference point, rotation (with its extra turn styles), order. The settings stay while the same
//! layers stay selected. The placement is worked out by `figcraft_geom::fit_path`, the same code for
//! the preview and for Apply (`cmd::fit_path`).

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Context, Id, Ui};
use figcraft_geom::Point;
use figcraft_geom::fit_path::{Between, Copies, Order, PlaceAt, Placement, Reference, Rotation, Settings, Spacing, Style};
use serde_json::json;

use crate::i18n::tr;
use crate::right::row;
use crate::theme::Tokens;
use crate::widgets::{self, FieldEdit, Lead};
use crate::{FigApp, RightTab};

/// Whether the panel is open (the tab shows while it is).
static OPEN: AtomicBool = AtomicBool::new(false);
/// Set while the panel is drawn as a docker (so the canvas draws its preview too).
static SHOWN: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// Open the panel and show its tab.
pub(crate) fn open(app: &mut FigApp) {
    OPEN.store(true, Ordering::Relaxed);
    app.ui.right_tab = RightTab::FitPath;
}

fn close(app: &mut FigApp) {
    OPEN.store(false, Ordering::Relaxed);
    app.ui.right_tab = RightTab::Design;
}

/// Where the panel keeps its settings between frames, with a key of the layers they belong to.
fn store_id() -> Id {
    Id::unique("fit_path_settings")
}

fn selection_key(sel: &[figcraft_doc::NodeId]) -> u64 {
    sel.iter().fold(sel.len() as u64, |h, id| h.wrapping_mul(1_000_003).wrapping_add(id.0 as u64))
}

/// The settings now (the defaults when the selection is not the one they were set for).
fn settings_for(ctx: &Context, key: u64) -> Settings {
    match ctx.data(|d| d.get_temp::<(u64, Settings)>(store_id())) {
        Some((k, s)) if k == key => s,
        _ => Settings::default(),
    }
}

/// The boxes the fit would give, for the canvas to draw as dashed outlines (empty when the panel is
/// closed or the selection cannot be fitted).
pub(crate) fn preview_boxes(app: &FigApp, ctx: &Context) -> Vec<[Point; 4]> {
    if !is_open() || app.ui.right_tab != RightTab::FitPath {
        // As a docker the panel sets SHOWN each frame it is drawn; taking it back here makes it a one-frame flag.
        if !SHOWN.swap(false, Ordering::Relaxed) {
            return Vec::new();
        }
    }
    let sel = app.session.selection();
    let Ok(doc) = app.session.doc() else { return Vec::new() };
    let settings = settings_for(ctx, selection_key(&sel));
    figcraft_engine::cmd::fit_path::preview(doc, &sel, &settings)
}

/// One of `items`, as a segmented row under a label. Returns the new choice when it was clicked.
fn pick<T: Copy + PartialEq>(ui: &mut Ui, label: &str, items: &[(T, &str)], current: T) -> Option<T> {
    widgets::sublabels(ui, label, None);
    let names: Vec<&str> = items.iter().map(|i| i.1).collect();
    let at = items.iter().position(|i| i.0 == current).unwrap_or(0);
    let mut out = None;
    row(ui, 32.0, |ui| {
        out = widgets::segmented_text(ui, &names, at).and_then(|i| items.get(i)).map(|i| i.0);
    });
    out
}

/// Like [`pick`] as a drop-down (for the long lists).
fn choose<T: Copy + PartialEq>(ui: &mut Ui, label: &str, items: &[(T, &str)], current: T) -> Option<T> {
    widgets::sublabels(ui, label, None);
    let shown = items.iter().find(|i| i.0 == current).map_or("", |i| i.1);
    let mut out = None;
    row(ui, 32.0, |ui| {
        let resp = widgets::dropdown(ui, shown, ui.available_width(), None);
        crate::right::menu_popup(&resp).show(|ui| {
            for (value, name) in items {
                if crate::right::menu_check(ui, *value == current, name, "") {
                    out = Some(*value);
                    ui.close();
                }
            }
        });
    });
    out
}

/// A number under a label, kept between `lo` and `hi`.
fn number(ui: &mut Ui, label: &str, key: &str, value: f64, unit: &str, (lo, hi): (f64, f64)) -> Option<f64> {
    widgets::sublabels(ui, label, None);
    let width = widgets::col_width(ui.available_width());
    let mut out = None;
    row(ui, 32.0, |ui| {
        if let Some(FieldEdit::Set(v) | FieldEdit::Scrub(v, _)) =
            widgets::number_field(ui, Id::unique(key), Lead::None, Some(value), unit, width, 1.0)
        {
            out = Some(v.clamp(lo, hi));
        }
    });
    out
}

fn toggle(ui: &mut Ui, label: &str, on: bool) -> Option<bool> {
    pick(ui, label, &[(false, tr("Off")), (true, tr("On"))], on)
}

/// Spacing, measuring, offsets and where the row sits.
fn spacing(ui: &mut Ui, s: &mut Settings) {
    if let Some(v) = pick(ui, tr("Spacing"), &[(Spacing::Evenly, tr("Evenly")), (Spacing::Fixed, tr("Fixed distance"))], s.spacing) {
        s.spacing = v;
    }
    if s.spacing == Spacing::Fixed
        && let Some(v) = number(ui, tr("Distance"), "fit_distance", s.distance, "px", (0.0, 100_000.0))
    {
        s.distance = v;
    }
    if let Some(v) = pick(ui, tr("Measure between"), &[(Between::Centers, tr("Centers")), (Between::Edges, tr("Edges"))], s.between) {
        s.between = v;
    }
    if let Some(v) = number(ui, tr("Start offset"), "fit_start", s.start_offset, "px", (-100_000.0, 100_000.0)) {
        s.start_offset = v;
    }
    if let Some(v) = number(ui, tr("End offset"), "fit_end", s.end_offset, "px", (-100_000.0, 100_000.0)) {
        s.end_offset = v;
    }
    if s.spacing == Spacing::Fixed
        && let Some(v) =
            pick(ui, tr("Place row at"), &[(PlaceAt::Start, tr("Start")), (PlaceAt::Middle, tr("Middle")), (PlaceAt::End, tr("End"))], s.place_at)
    {
        s.place_at = v;
    }
}

/// How many copies.
fn copies(ui: &mut Ui, s: &mut Settings) {
    let names = [(Copies::Once, tr("Each once")), (Copies::Number, tr("Number")), (Copies::Fill, tr("Fill the path"))];
    if let Some(v) = pick(ui, tr("Copies"), &names, s.copies) {
        s.copies = v;
    }
    if s.copies == Copies::Number
        && let Some(v) = number(ui, tr("Number of objects"), "fit_count", s.count as f64, "", (1.0, 1000.0))
    {
        s.count = v.round() as usize;
    }
    if s.copies == Copies::Fill && s.spacing != Spacing::Fixed {
        widgets::label(ui, tr("Fill needs a fixed distance."), Tokens::get(ui.ctx()).text_secondary);
    }
}

/// On, above or below the path; the reference point of each object.
fn placement(ui: &mut Ui, s: &mut Settings) {
    let names = [(Placement::On, tr("On the path")), (Placement::Above, tr("Above")), (Placement::Below, tr("Below"))];
    if let Some(v) = pick(ui, tr("Placement"), &names, s.placement) {
        s.placement = v;
    }
    if s.placement != Placement::On
        && let Some(v) = number(ui, tr("Distance from the path"), "fit_offset", s.offset, "px", (-100_000.0, 100_000.0))
    {
        s.offset = v;
    }
    if let Some(v) = pick(ui, tr("Reference point"), &[(Reference::Center, tr("Center")), (Reference::Box, tr("Box point"))], s.reference) {
        s.reference = v;
    }
    if s.reference == Reference::Box {
        let cols = [(0usize, tr("Left")), (1, tr("Middle")), (2, tr("Right"))];
        let rows = [(0usize, tr("Top")), (1, tr("Middle")), (2, tr("Bottom"))];
        if let Some(v) = pick(ui, tr("Column"), &cols, s.origin.0) {
            s.origin.0 = v;
        }
        if let Some(v) = pick(ui, tr("Row"), &rows, s.origin.1) {
            s.origin.1 = v;
        }
    }
}

/// Following the path or a fixed angle, and the extra turn styles.
fn rotation(ui: &mut Ui, s: &mut Settings) {
    if let Some(v) = pick(ui, tr("Rotation"), &[(Rotation::Fixed, tr("Fixed angle")), (Rotation::Follow, tr("Follow the path"))], s.rotation) {
        s.rotation = v;
    }
    if let Some(v) = number(ui, tr("Angle"), "fit_angle", s.angle, "\u{b0}", (-360.0, 360.0)) {
        s.angle = v;
    }
    if let Some(v) = toggle(ui, tr("Ignore each object's own rotation"), s.ignore_initial) {
        s.ignore_initial = v;
    }
    let styles = [
        (Style::None, tr("No extra turn")),
        (Style::Uniform, tr("Uniform")),
        (Style::Progressive, tr("Progressive")),
        (Style::Jitter, tr("Random")),
        (Style::ProgressiveJitter, tr("Progressive and random")),
    ];
    if let Some(v) = choose(ui, tr("Extra turn"), &styles, s.style) {
        s.style = v;
    }
    if s.style == Style::None {
        return;
    }
    if let Some(v) = number(ui, tr("Starting angle"), "fit_start_angle", s.start_angle, "\u{b0}", (-360.0, 360.0)) {
        s.start_angle = v;
    }
    if matches!(s.style, Style::Progressive | Style::ProgressiveJitter) {
        if let Some(v) = number(ui, tr("Spin"), "fit_spin", s.spin, "\u{b0}", (-3600.0, 3600.0)) {
            s.spin = v;
        }
        if let Some(v) = number(ui, tr("Revolutions"), "fit_revs", s.revolutions, "", (-100.0, 100.0)) {
            s.revolutions = v;
        }
    }
    if matches!(s.style, Style::Jitter | Style::ProgressiveJitter)
        && let Some(v) = number(ui, tr("Random range"), "fit_range", s.range, "\u{b0}", (0.0, 360.0))
    {
        s.range = v;
    }
    if let Some(v) = toggle(ui, tr("Clockwise"), s.clockwise) {
        s.clockwise = v;
    }
}

/// The order the objects are placed in, and the direction.
fn order(ui: &mut Ui, s: &mut Settings) {
    let orders = [
        (Order::AsSelected, tr("As selected")),
        (Order::Reversed, tr("Reversed")),
        (Order::LeftToRight, tr("Left to right")),
        (Order::RightToLeft, tr("Right to left")),
        (Order::TopToBottom, tr("Top to bottom")),
        (Order::BottomToTop, tr("Bottom to top")),
        (Order::LargestFirst, tr("Largest first")),
        (Order::SmallestFirst, tr("Smallest first")),
        (Order::LargeAndSmall, tr("Large and small in turn")),
        (Order::TallToShort, tr("Tall to short")),
        (Order::ShortToTall, tr("Short to tall")),
        (Order::WideToNarrow, tr("Wide to narrow")),
        (Order::NarrowToWide, tr("Narrow to wide")),
        (Order::Random, tr("Random")),
    ];
    if let Some(v) = choose(ui, tr("Order"), &orders, s.order) {
        s.order = v;
    }
    if let Some(v) = toggle(ui, tr("Start from the path's end"), s.reverse) {
        s.reverse = v;
    }
}

/// The panel as the Fit to path tab.
pub(crate) fn panel(app: &mut FigApp, ui: &mut Ui) {
    if !is_open() {
        app.ui.right_tab = RightTab::Design;
        return;
    }
    draw(app, ui, false);
}

/// The panel as a docker (Studio workspace and the Dockers style): always shown, no Close button.
pub(crate) fn docker(app: &mut FigApp, ui: &mut Ui) {
    SHOWN.store(true, Ordering::Relaxed);
    draw(app, ui, true);
}

fn draw(app: &mut FigApp, ui: &mut Ui, docked: bool) {
    let sel = app.session.selection();
    let key = selection_key(&sel);
    let found = app.session.doc().ok().and_then(|d| figcraft_engine::cmd::fit_path::summary(d, &sel));
    let mut s = settings_for(ui.ctx(), key);

    if !docked {
        widgets::section_header(ui, tr("Fit objects to path"), &[], false);
    }
    let t = Tokens::get(ui.ctx());
    match found {
        Some((n, kind)) => {
            let what = if kind == "path" { tr("Placing along a path") } else { tr("Placing along a shape's outline") };
            widgets::label(ui, &format!("{n} {} \u{b7} {what}", tr("objects")), t.text_secondary);
        }
        None => widgets::label(ui, tr("Select the objects, then the path last."), t.text_secondary),
    }
    let skipped = app.session.doc().map_or(0, |d| figcraft_engine::cmd::fit_path::skipped(d, &sel));
    if skipped > 0 {
        widgets::label(ui, &format!("{skipped} {}", tr("objects in auto layout frames are left out.")), t.text_secondary);
    }
    ui.add_space(6.0);

    if let Some(v) = toggle(ui, tr("Keep the originals (place copies)"), s.keep_originals) {
        s.keep_originals = v;
    }
    if let Some(v) = toggle(ui, tr("Group the placed objects"), s.group) {
        s.group = v;
    }
    if let Some(v) = toggle(ui, tr("Walk all of the path's parts"), s.contiguous) {
        s.contiguous = v;
    }
    widgets::separator(ui);
    spacing(ui, &mut s);
    widgets::separator(ui);
    copies(ui, &mut s);
    widgets::separator(ui);
    placement(ui, &mut s);
    widgets::separator(ui);
    rotation(ui, &mut s);
    widgets::separator(ui);
    order(ui, &mut s);
    widgets::separator(ui);

    let ready = found.is_some();
    let mut apply = false;
    let mut reset = false;
    let mut done = false;
    row(ui, 32.0, |ui| {
        apply = widgets::button(ui, tr("Apply"), true, ready).clicked();
        reset = widgets::button(ui, tr("Reset"), false, true).clicked();
        if !docked {
            done = widgets::button(ui, tr("Close"), false, true).clicked();
        }
    });
    if reset {
        s = Settings::default();
    }
    if apply {
        app.run("object.fitToPath", json!({"ids": sel, "settings": s}));
    }
    // Keep the settings with the layers selected now (Apply changes the selection to the placed objects).
    let key = selection_key(&app.session.selection());
    ui.ctx().data_mut(|d| d.insert_temp(store_id(), (key, s)));
    if done {
        close(app);
    }
}
