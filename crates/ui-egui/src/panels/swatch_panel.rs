//! The Swatches panel: a tab of its own in the left panel (the rail's Swatches icon): palettes of named colours
//! kept in the file.
//!
//! - A strip of palettes, and under it the chips of the current one. Click a chip to apply it to the
//!   selection's fill, Shift-click for the stroke; right-click (or Alt-click) to edit it: its name and colour,
//!   make it global (linked to a colour variable, so every layer that uses it follows) or plain again, delete it.
//! - Generate: colours from a base colour by a rule of the colour wheel, with chips you can lock and a button that
//!   makes the others again; save the result as a palette, or keep single chips as swatches.
//! - Colours from the selection: the colours the selected layers show, most common first.
//! - Palette files: import and export (GIMP palette, hex list, CSS variables, JSON).
//!
//! The panel only asks: every change goes through the `swatch.*` commands. The harmony maths is
//! `figcraft_color::palette`, run here for the live chips. The state of the panel (which palette is open, the
//! generator's chips) is kept in the egui memory, not in the file.

use egui::{Id, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2};
use figcraft_color::palette::{self, Harmony, Wheel};
use figcraft_color::{Color, Paint};
use figcraft_doc::{Document, NodeId, Swatch, SwatchGroup};
use serde_json::{Value, json};

use crate::FigApp;
use crate::i18n::tr;
use crate::right::row;
use crate::theme::Tokens;
use crate::widgets::{self, FieldEdit, Lead};

/// A chip's side, and the space between chips.
const CHIP: f32 = 22.0;
const GAP: f32 = 4.0;
/// The ids of the palette file formats, in the order the format buttons list them.
const FORMATS: [&str; 4] = ["gpl", "hex", "css", "json"];
/// The sort orders, in the order the buttons list them.
const SORTS: [&str; 3] = ["hue", "lightness", "chroma"];

/// The swatch being edited.
#[derive(Clone, Default)]
struct Edit {
    id: String,
    name: String,
    hex: String,
}

/// What the panel remembers between frames.
#[derive(Clone)]
struct Panel {
    /// The palette shown (the first when none, or when it is gone).
    group: Option<String>,
    edit: Option<Edit>,
    /// A new name being typed for the current palette.
    rename: Option<String>,
    gen_open: bool,
    rule: Harmony,
    wheel: Wheel,
    base: String,
    count: f64,
    /// The generator's chips: each colour and whether it is locked.
    slots: Vec<(String, bool)>,
    seed: u64,
    pick_open: bool,
    pick_count: f64,
    picked: Vec<String>,
    files_open: bool,
    format: usize,
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            group: None,
            edit: None,
            rename: None,
            gen_open: false,
            rule: Harmony::default(),
            wheel: Wheel::default(),
            base: "#4F8CFF".into(),
            count: 5.0,
            slots: Vec::new(),
            seed: 1,
            pick_open: false,
            pick_count: 6.0,
            picked: Vec::new(),
            files_open: false,
            format: 0,
        }
    }
}

fn parse(s: &str) -> Option<Color> {
    Color::parse_css(s.trim())
}

/// The first visible solid fill of the selection.
fn selection_fill(doc: &Document, sel: &[NodeId]) -> Option<Color> {
    sel.iter().find_map(|id| doc.node(*id)?.fills.iter().find(|f| f.visible).and_then(|f| f.solid_color()))
}

/// The palette the panel shows.
fn current<'a>(doc: &'a Document, st: &Panel) -> Option<&'a SwatchGroup> {
    st.group.as_deref().and_then(|g| doc.swatches.group(g)).or_else(|| doc.swatches.groups.first())
}

/// A number field in a column `width` wide: the new value when it was edited.
fn number(ui: &mut Ui, id: &str, value: f64, suffix: &str, width: f32, step: f64) -> Option<f64> {
    match widgets::number_field(ui, Id::unique(("swatches", id)), Lead::None, Some(value), suffix, width, step) {
        Some(FieldEdit::Set(v) | FieldEdit::Scrub(v, _)) => Some(v),
        _ => None,
    }
}

/// A heading that opens and closes its part of the panel.
fn fold(ui: &mut Ui, title: &str, open: &mut bool) -> bool {
    let mark = if *open { "v" } else { ">" };
    let text = egui::RichText::new(format!("{mark}  {title}")).strong();
    if ui.add(egui::Label::new(text).sense(Sense::click())).clicked() {
        *open = !*open;
    }
    *open
}

/// A chip of `color` at `rect`: the colour (a checkerboard under a see-through one), an outline, a ring when `marked`
/// and a dot when `global`.
fn paint_chip(ui: &Ui, t: &Tokens, rect: Rect, color: Color, marked: bool, global: bool, hovered: bool) {
    widgets::paint_swatch(ui.painter(), rect, &Paint::solid(color));
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, t.border), StrokeKind::Inside);
    if hovered {
        ui.painter().rect_stroke(rect.shrink(1.0), 4.0, Stroke::new(1.5, t.icon), StrokeKind::Inside);
    }
    if marked {
        ui.painter().rect_stroke(rect.shrink(1.0), 4.0, Stroke::new(2.0, t.accent), StrokeKind::Inside);
    }
    if global {
        let on_dark = color.luminance() < 0.4;
        let dot = if on_dark { egui::Color32::WHITE } else { egui::Color32::BLACK };
        ui.painter().circle_filled(rect.right_bottom() - vec2(5.0, 5.0), 2.5, dot);
    }
}

/// The Swatches tab of the left panel: its own panel, scrolling, with room at the sides. The panel's header
/// (with the name) is the left panel's.
pub(crate) fn show(app: &mut FigApp, ui: &mut Ui) {
    let Ok(ds) = app.session.ds() else { return };
    let doc = ds.doc.clone();
    let sel = app.session.selection();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let inner = ui.available_rect_before_wrap().shrink2(vec2(16.0, 8.0));
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| body(app, ui, &doc, &sel));
    });
}

fn body(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId]) {
    let t = Tokens::get(ui.ctx());
    let state_id = Id::unique("swatches_panel_state");
    let mut st: Panel = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();
    palettes(app, ui, doc, &mut st);
    chips(app, ui, doc, sel, &mut st, &t);
    editor(app, ui, doc, &mut st);
    actions(app, ui, doc, sel, &mut st);
    ui.add_space(4.0);
    generator(app, ui, doc, sel, &mut st, &t);
    from_picture(app, ui, doc, &mut st, &t);
    files(app, ui, doc, &mut st);
    ui.add_space(8.0);
    ui.data_mut(|d| d.insert_temp(state_id, st));
}

/// The strip of palettes, with the button that makes a new one.
fn palettes(app: &mut FigApp, ui: &mut Ui, doc: &Document, st: &mut Panel) {
    let shown = current(doc, st).map(|g| g.id.clone());
    ui.horizontal_wrapped(|ui| {
        for g in &doc.swatches.groups {
            if widgets::button(ui, &g.name, shown.as_deref() == Some(g.id.as_str()), true).clicked() {
                st.group = Some(g.id.clone());
                st.edit = None;
                st.rename = None;
            }
        }
        if widgets::button(ui, "+", false, true).clicked() {
            let name = format!("{} {}", tr("Palette"), doc.swatches.groups.len() + 1);
            if let Some(v) = app.run("swatch.createGroup", json!({"name": name})) {
                st.group = v["id"].as_str().map(str::to_string);
            }
        }
    });
}

/// The chips of the current palette.
fn chips(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId], st: &mut Panel, t: &Tokens) {
    let Some(g) = current(doc, st) else {
        ui.label(tr("No swatches yet. Add the selection's colour, or make a palette below."));
        return;
    };
    let used = selection_fill(doc, sel);
    let stroke = ui.input(|i| i.modifiers.shift);
    let alt = ui.input(|i| i.modifiers.alt);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for sw in &g.swatches {
            let (rect, resp) = ui.allocate_exact_size(vec2(CHIP, CHIP), Sense::click());
            paint_chip(ui, t, rect, sw.color, used == Some(sw.color), sw.variable.is_some(), resp.hovered());
            let tip = format!("{}  {}{}", sw.name, sw.color.to_css_hex(), if sw.variable.is_some() { "  (global)" } else { "" });
            let resp = resp.on_hover_text(tip);
            if resp.secondary_clicked() || (resp.clicked() && alt) {
                st.edit = Some(Edit { id: sw.id.clone(), name: sw.name.clone(), hex: sw.color.to_css_hex() });
            } else if resp.clicked() {
                if sel.is_empty() {
                    app.toast(tr("Select a layer first."));
                } else {
                    app.run("swatch.apply", json!({"swatch": sw.id, "target": if stroke { "stroke" } else { "fill" }}));
                }
            }
        }
    });
    if !g.swatches.is_empty() {
        ui.label(egui::RichText::new(tr("Click: fill. Shift-click: stroke. Right-click: edit.")).small().weak());
    }
}

/// The name and colour of the swatch being edited.
fn editor(app: &mut FigApp, ui: &mut Ui, doc: &Document, st: &mut Panel) {
    let Some(mut e) = st.edit.take() else { return };
    let Some(sw): Option<Swatch> = doc.swatches.get(&e.id).cloned() else { return };
    let col = widgets::col_width(ui.available_width());
    let mut keep = true;
    widgets::sublabels(ui, tr("Name"), Some(tr("Color")));
    row(ui, 32.0, |ui| {
        widgets::text_input(ui, Id::unique(("swatches", "name")), &mut e.name, col, "");
        widgets::text_input(ui, Id::unique(("swatches", "hex")), &mut e.hex, col, "#RRGGBB");
    });
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Save"), true, parse(&e.hex).is_some()).clicked() {
            app.run("swatch.update", json!({"swatch": sw.id, "name": e.name, "color": e.hex}));
            keep = false;
        }
        let label = if sw.variable.is_some() { tr("Make plain") } else { tr("Make global") };
        if widgets::button(ui, label, false, true).clicked() {
            app.run("swatch.setGlobal", json!({"swatch": sw.id, "on": sw.variable.is_none()}));
            keep = false;
        }
    });
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Delete"), false, true).clicked() {
            app.run("swatch.delete", json!({"swatch": sw.id}));
            keep = false;
        }
        if widgets::button(ui, tr("Done"), false, true).clicked() {
            keep = false;
        }
    });
    if keep {
        st.edit = Some(e);
    }
}

/// Add, sort, rename and delete.
fn actions(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId], st: &mut Panel) {
    let shown = current(doc, st).map(|g| (g.id.clone(), g.name.clone()));
    let can_add = selection_fill(doc, sel).is_some();
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Add selection color"), false, can_add).clicked() {
            let group = shown.as_ref().map(|(id, _)| id.clone());
            app.run("swatch.add", json!({"group": group}));
        }
    });
    let Some((group, name)) = shown else { return };
    widgets::sublabels(ui, tr("Sort"), None);
    row(ui, 32.0, |ui| {
        if let Some(i) = widgets::segmented_text(ui, &[tr("Hue"), tr("Lightness"), tr("Chroma")], SORTS.len()) {
            app.run("swatch.sort", json!({"group": group, "by": SORTS[i]}));
        }
    });
    if let Some(mut text) = st.rename.take() {
        let mut keep = true;
        row(ui, 32.0, |ui| {
            let w = (ui.available_width() - 72.0).max(60.0);
            widgets::text_input(ui, Id::unique(("swatches", "rename")), &mut text, w, &name);
            if widgets::button(ui, tr("OK"), true, !text.trim().is_empty()).clicked() {
                app.run("swatch.renameGroup", json!({"group": group, "name": text}));
                keep = false;
            }
        });
        if keep {
            st.rename = Some(text);
        }
    } else {
        row(ui, 32.0, |ui| {
            if widgets::button(ui, tr("Rename palette"), false, true).clicked() {
                st.rename = Some(name.clone());
            }
            if widgets::button(ui, tr("Delete palette"), false, true).clicked() {
                app.run("swatch.deleteGroup", json!({"group": group}));
                st.group = None;
            }
        });
    }
}

/// The generator's chips made again from the base colour, the rule and the wheel (nothing stays locked).
fn reset_slots(st: &mut Panel) {
    if let Some(base) = parse(&st.base) {
        st.slots = palette::harmony(base, st.rule, st.count.round() as usize, st.wheel).iter().map(|c| (c.to_css_hex(), false)).collect();
    }
}

fn generator(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId], st: &mut Panel, t: &Tokens) {
    if !fold(ui, tr("Generate palette"), &mut st.gen_open) {
        return;
    }
    if st.slots.is_empty() {
        reset_slots(st);
    }
    let col = widgets::col_width(ui.available_width());
    let mut changed = false;
    widgets::sublabels(ui, tr("Rule"), None);
    row(ui, 32.0, |ui| {
        let all = Harmony::ALL;
        let at = all.iter().position(|h| *h == st.rule).unwrap_or(0);
        if widgets::button(ui, "<", false, true).clicked() {
            st.rule = all[(at + all.len() - 1) % all.len()];
            changed = true;
        }
        ui.label(st.rule.label());
        if widgets::button(ui, ">", false, true).clicked() {
            st.rule = all[(at + 1) % all.len()];
            changed = true;
        }
    });
    widgets::sublabels(ui, tr("Color wheel"), None);
    row(ui, 32.0, |ui| {
        let at = Wheel::ALL.iter().position(|w| *w == st.wheel).unwrap_or(0);
        if let Some(i) = widgets::segmented_text(ui, &[tr("Classic"), tr("Perceptual")], at) {
            st.wheel = Wheel::ALL[i.min(Wheel::ALL.len() - 1)];
            changed = true;
        }
    });
    widgets::sublabels(ui, tr("Colors"), Some(tr("Base color")));
    row(ui, 32.0, |ui| {
        if let Some(v) = number(ui, "gen_count", st.count, "", col, 1.0) {
            st.count = v.round().clamp(2.0, palette::MAX_COLORS as f64);
            changed = true;
        }
        let base = parse(&st.base).unwrap_or(Color::WHITE);
        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
        widgets::paint_swatch(ui.painter(), rect, &Paint::solid(base));
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, t.border), StrokeKind::Inside);
        let w = (ui.available_width() - 8.0).max(60.0);
        if widgets::text_input(ui, Id::unique(("swatches", "base")), &mut st.base, w, "#RRGGBB").changed() && parse(&st.base).is_some() {
            changed = true;
        }
    });
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Use selection color"), false, selection_fill(doc, sel).is_some()).clicked() {
            if let Some(c) = selection_fill(doc, sel) {
                st.base = c.to_css_hex();
                changed = true;
            }
        }
        if widgets::button(ui, tr("Random base"), false, true).clicked() {
            let seed = (ui.input(|i| i.time) * 1000.0) as u64;
            st.base = palette::random_base(seed).to_css_hex();
            changed = true;
        }
    });
    if changed {
        reset_slots(st);
    }
    // The chips: click to lock or unlock, right-click to keep one as a swatch.
    let group = current(doc, st).map(|g| g.id.clone());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for (hex, locked) in st.slots.iter_mut() {
            let Some(c) = parse(hex) else { continue };
            let (rect, resp) = ui.allocate_exact_size(vec2(CHIP + 8.0, CHIP + 8.0), Sense::click());
            paint_chip(ui, t, rect, c, *locked, false, resp.hovered());
            if *locked {
                let mark = if c.luminance() < 0.4 { egui::Color32::WHITE } else { egui::Color32::BLACK };
                ui.painter().rect_filled(Rect::from_min_size(rect.left_top() + vec2(4.0, 4.0), vec2(6.0, 6.0)), 1.0, mark);
            }
            let resp = resp.on_hover_text(format!("{hex}\n{}", tr("Click to lock or unlock. Right-click to keep as a swatch.")));
            if resp.clicked() {
                *locked = !*locked;
            }
            if resp.secondary_clicked() {
                app.run("swatch.add", json!({"color": hex.as_str(), "group": group}));
            }
        }
    });
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Generate"), true, !st.slots.is_empty()).clicked() {
            let slots: Vec<(Color, bool)> = st.slots.iter().filter_map(|(h, l)| parse(h).map(|c| (c, *l))).collect();
            st.seed = ((ui.input(|i| i.time) * 1000.0) as u64).wrapping_add(st.seed.wrapping_mul(6_364_136_223_846_793_005));
            let made = palette::regenerate(&slots, st.rule, st.wheel, st.seed);
            for ((hex, _), c) in st.slots.iter_mut().zip(made) {
                *hex = c.to_css_hex();
            }
        }
        if widgets::button(ui, tr("Save as palette"), false, !st.slots.is_empty()).clicked() {
            let colors: Vec<&str> = st.slots.iter().map(|(h, _)| h.as_str()).collect();
            let name = st.rule.label();
            if let Some(v) = app.run("swatch.addPalette", json!({"name": name, "colors": colors})) {
                st.group = v["group"].as_str().map(str::to_string);
            }
        }
    });
    ui.add_space(4.0);
}

/// The colours of the selected layers.
fn from_picture(app: &mut FigApp, ui: &mut Ui, doc: &Document, st: &mut Panel, t: &Tokens) {
    if !fold(ui, tr("Colors from selection"), &mut st.pick_open) {
        return;
    }
    let col = widgets::col_width(ui.available_width());
    widgets::sublabels(ui, tr("Colors"), None);
    row(ui, 32.0, |ui| {
        if let Some(v) = number(ui, "pick_count", st.pick_count, "", col, 1.0) {
            st.pick_count = v.round().clamp(1.0, palette::MAX_EXTRACTED as f64);
        }
        if widgets::button(ui, tr("Extract"), true, true).clicked() {
            if let Some(v) = app.run("swatch.extract", json!({"count": st.pick_count as usize})) {
                st.picked = v["colors"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
            }
        }
    });
    let group = current(doc, st).map(|g| g.id.clone());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for hex in &st.picked {
            let Some(c) = parse(hex) else { continue };
            let (rect, resp) = ui.allocate_exact_size(vec2(CHIP, CHIP), Sense::click());
            paint_chip(ui, t, rect, c, false, false, resp.hovered());
            if resp.on_hover_text(format!("{hex}\n{}", tr("Click to keep as a swatch."))).clicked() {
                app.run("swatch.add", json!({"color": hex, "group": group}));
            }
        }
    });
    if !st.picked.is_empty() {
        row(ui, 32.0, |ui| {
            if widgets::button(ui, tr("Save as palette"), false, true).clicked() {
                if let Some(v) = app.run("swatch.addPalette", json!({"name": tr("From selection"), "colors": st.picked})) {
                    st.group = v["group"].as_str().map(str::to_string);
                }
            }
        });
    }
    ui.add_space(4.0);
}

/// Palette files in and out.
fn files(app: &mut FigApp, ui: &mut Ui, doc: &Document, st: &mut Panel) {
    if !fold(ui, tr("Import and export"), &mut st.files_open) {
        return;
    }
    let group = current(doc, st).map(|g| g.id.clone());
    widgets::sublabels(ui, tr("Format"), None);
    row(ui, 32.0, |ui| {
        if let Some(i) = widgets::segmented_text(ui, &["GPL", "HEX", "CSS", "JSON"], st.format) {
            st.format = i.min(FORMATS.len() - 1);
        }
    });
    let format = FORMATS[st.format.min(FORMATS.len() - 1)];
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Import..."), false, true).clicked() {
            import(app);
        }
        if widgets::button(ui, tr("Export..."), false, doc.swatches.count() > 0).clicked() {
            export(app, ui.ctx(), format, group.as_deref());
        }
    });
    ui.add_space(4.0);
}

/// Ask for a palette file and add it as a new palette.
fn import(app: &mut FigApp) {
    #[cfg(not(target_arch = "wasm32"))]
    app.pick_open(tr("Import palette"), &["gpl", "hex", "css", "json", "txt"], |app, path| match std::fs::read_to_string(&path) {
        Ok(text) => {
            let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            app.run("swatch.import", json!({"text": text, "name": name}));
        }
        Err(e) => app.show_error(e.to_string()),
    });
    #[cfg(target_arch = "wasm32")]
    app.toast(tr("Importing a palette file works in the desktop app."));
}

/// Save the palette (or every swatch) as a file; in the browser, copy it instead.
fn export(app: &mut FigApp, ctx: &egui::Context, format: &str, group: Option<&str>) {
    let Some(v) = app.run("swatch.export", json!({"format": format, "group": group})) else { return };
    let text = v["text"].as_str().unwrap_or_default().to_string();
    let ext = v["extension"].as_str().unwrap_or("txt").to_string();
    let name = v["name"].as_str().unwrap_or("Swatches").to_string();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = ctx;
        app.pick_save(tr("Export palette"), &format!("{name}.{ext}"), &[ext.as_str()], move |app, path| match std::fs::write(&path, &text) {
            Ok(()) => app.toast(tr("Palette saved.")),
            Err(e) => app.show_error(e.to_string()),
        });
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (&name, &ext);
        ctx.copy_text(text);
        app.toast(tr("Palette copied to the clipboard."));
    }
}
