//! The Palette tab of the left panel (a second, simpler take on swatches): build a colour palette, then turn it into
//! colour styles. One palette is shared by every part of the tab: it is shown as a strip of chips at the top, the
//! Studio edits it, and what it holds is what "Apply to selection", "Save as colour styles" and "Copy all hex"
//! send out. The palette keeps up to 100 steps of undo.
//!
//! All colour maths and the palette state are in `figcraft_color` (`studio`, `spaces`, `palette`); this module
//! only draws and asks. The palette lives in the egui memory (it is kept while the app runs, not in the file).

mod inspector;
mod studio;
mod wheel;

use egui::{Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2};
use figcraft_color::spaces::nearest_name;
use figcraft_color::studio::Studio;
use figcraft_color::{Color, Paint};
use figcraft_doc::NodeId;
use serde_json::json;

use crate::FigApp;
use crate::i18n::tr;
use crate::theme::Tokens;
use crate::widgets;

/// The parts of the tab.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Studio,
}

/// What the tab remembers between frames.
#[derive(Clone)]
struct PaletteUi {
    studio: Studio,
    tab: Tab,
    wheel: wheel::WheelState,
    inspector: inspector::InspectorState,
    /// The folder the colour styles are made in ("Palette/Teal").
    folder: String,
}

impl PaletteUi {
    fn new(seed: u64) -> Self {
        PaletteUi { studio: Studio::new(seed), tab: Tab::default(), wheel: wheel::WheelState::default(), inspector: inspector::InspectorState::default(), folder: "Palette".into() }
    }
}

/// The Palette tab: its own panel in the left panel, scrolling, with room at the sides.
pub(crate) fn show(app: &mut FigApp, ui: &mut Ui) {
    let sel = app.session.selection();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let inner = ui.available_rect_before_wrap().shrink2(vec2(16.0, 8.0));
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| body(app, ui, &sel));
    });
}

fn body(app: &mut FigApp, ui: &mut Ui, sel: &[NodeId]) {
    let t = Tokens::get(ui.ctx());
    let state_id = Id::new("palette_panel_state");
    let mut st: PaletteUi = match ui.data(|d| d.get_temp::<PaletteUi>(state_id)) {
        Some(s) => s,
        None => PaletteUi::new(((ui.input(|i| i.time) * 1000.0) as u64) ^ 0x5EED),
    };
    ui.label(RichText::new(tr("Build a colour palette, then turn it into colour styles.")).weak());
    ui.add_space(6.0);
    strip(ui, &mut st, &t);
    ui.add_space(6.0);
    send_out(app, ui, sel, &mut st);
    ui.add_space(8.0);
    match st.tab {
        Tab::Studio => studio::show(app, ui, &mut st, &t),
    }
    ui.add_space(8.0);
    ui.data_mut(|d| d.insert_temp(state_id, st));
}

/// A chip of `color` at `rect`: the colour (over a checkerboard when see-through), an outline, and a ring when
/// `selected`.
fn paint_chip(ui: &Ui, t: &Tokens, rect: Rect, color: Color, selected: bool) {
    widgets::paint_swatch(ui.painter(), rect, &Paint::solid(color));
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, t.border), StrokeKind::Inside);
    if selected {
        ui.painter().rect_stroke(rect.shrink(1.0), 4.0, Stroke::new(2.0, t.accent), StrokeKind::Inside);
    }
}

/// The palette as a strip of chips, always on show: click one to select it.
fn strip(ui: &mut Ui, st: &mut PaletteUi, t: &Tokens) {
    let n = st.studio.len().max(1);
    let gap = 3.0;
    let w = ui.available_width();
    let cw = ((w - gap * (n as f32 - 1.0)) / n as f32).max(8.0);
    let (area, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
    let selected = st.studio.selected();
    let mut clicked = None;
    for (i, slot) in st.studio.slots().iter().enumerate() {
        let r = Rect::from_min_size(area.min + vec2(i as f32 * (cw + gap), 0.0), vec2(cw, 28.0));
        let resp = ui.interact(r, Id::new(("palette_strip", i)), Sense::click());
        paint_chip(ui, t, r, slot.color, i == selected);
        let hex = slot.color.to_css_hex();
        let resp = resp.on_hover_text(format!("{}  {hex}", nearest_name(slot.color)));
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    if let Some(i) = clicked {
        st.studio.select(i);
    }
}

/// Send the palette out: to the selected layers, to colour styles, or to the clipboard.
fn send_out(app: &mut FigApp, ui: &mut Ui, sel: &[NodeId], st: &mut PaletteUi) {
    let chosen = st.studio.slots().get(st.studio.selected()).map(|s| s.color);
    crate::right::row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Apply to selection"), false, chosen.is_some() && !sel.is_empty()).clicked() {
            if let Some(c) = chosen {
                app.run("node.set", json!({"ids": sel, "props": {"fill": c.to_css_hex()}}));
            }
        }
        if widgets::button(ui, tr("Copy all hex"), false, true).clicked() {
            ui.ctx().copy_text(st.studio.hexes().join("\n"));
            app.toast(tr("Palette copied to the clipboard."));
        }
    });
    crate::right::row(ui, 32.0, |ui| {
        let w = (ui.available_width() - 84.0).max(60.0);
        widgets::text_input(ui, Id::new(("palette", "folder")), &mut st.folder, w, tr("Style folder"));
        if widgets::button(ui, tr("Save as colour styles"), true, true).clicked() {
            save_styles(app, st);
        }
    });
}

/// Make a colour style for each colour of the palette, named "folder/Name" after the nearest colour name (a second
/// colour with the same name gets its number).
fn save_styles(app: &mut FigApp, st: &PaletteUi) {
    let folder = match st.folder.trim() {
        "" => "Palette",
        f => f,
    };
    let mut used: Vec<String> = Vec::new();
    let mut made = 0;
    for (i, slot) in st.studio.slots().iter().enumerate() {
        let base = nearest_name(slot.color);
        let mut name = format!("{folder}/{base}");
        if used.contains(&name) {
            name = format!("{folder}/{base} {}", i + 1);
        }
        used.push(name.clone());
        if app.run("style.create", json!({"type": "paint", "name": name, "value": slot.color.to_css_hex()})).is_some() {
            made += 1;
        }
    }
    if made > 0 {
        app.toast(tr("Colour styles made. Find them under Styles."));
    }
}
