//! The bar floating over a selected text box of the Universal text box tool (T32), and over any text
//! layer linked to a file: "Import file…" while the box is empty; once it holds a file, the file's
//! name, "Update" when the file changed on disk, Formatted / Source for a Markdown file, "Replace
//! file…" and "Unlink". The work is the engine's (`text.importFile` with `target`,
//! `text.updateFromFile`, `text.linkMode`, `text.unlinkFile`; `cmd/textlink.rs`): this file lays the
//! bar out, like `widget_bar.rs` does for plugin widgets, and sends those commands.

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use figcraft_doc::NodeId;
use figcraft_engine::cmd::textlink::{self, State};
use serde_json::json;

use crate::FigApp;
use crate::a11y;
use crate::board_bar::{divider, place};
use crate::i18n::tr;
use crate::theme::{Tokens, semibold};

const HEIGHT: f32 = 40.0;
const CELL: f32 = 28.0;
const GAP: f32 = 4.0;
/// A button's padding on each side.
const PAD: f32 = 8.0;

/// What a button of the bar does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Import,
    Update,
    Unlink,
    Mode,
}

/// One thing in the bar: a button (with its action) or a plain label.
struct Item {
    act: Option<Act>,
    label: String,
    tip: String,
    /// Drawn as the main button (the accent colour).
    main: bool,
}

impl Item {
    fn button(act: Act, label: &str, tip: &str, main: bool) -> Item {
        Item { act: Some(act), label: label.to_string(), tip: tip.to_string(), main }
    }
    fn label(label: String, tip: String) -> Item {
        Item { act: None, label, tip, main: false }
    }
}

/// The bar's items for layer `id` of the document in front: none when the layer is neither a text
/// box of the tool nor linked to a file.
fn items(app: &FigApp, id: NodeId) -> Vec<Item> {
    let Ok(ds) = app.session.ds() else { return Vec::new() };
    let Some(info) = textlink::info(ds, id) else {
        if textlink::is_text_box(&ds.doc, id) {
            return vec![Item::button(Act::Import, tr("Import file…"), tr("Fill this box with a .txt or .md file, and keep it connected to the file"), true)];
        }
        return Vec::new();
    };
    let mut out = vec![Item::label(info.name.clone(), info.link.path.clone())];
    match &info.state {
        State::Changed { edited_here } => {
            let tip = if *edited_here {
                format!("{}. {}", tr("The file changed on disk. Update the text from it"), tr("Your edits in FigCraft will be replaced"))
            } else {
                tr("The file changed on disk. Update the text from it").to_string()
            };
            out.push(Item::button(Act::Update, tr("Update"), &tip, true));
        }
        State::Missing => out.push(Item::label(tr("File not found").to_string(), info.link.path.clone())),
        State::Unreadable(why) => out.push(Item::label(tr("Can't read the file").to_string(), why.clone())),
        State::Current | State::Unknown => {}
    }
    if info.link.is_markdown() {
        let formatted = info.link.mode == textlink::Mode::Formatted;
        let (label, tip) = if formatted {
            (tr("Formatted"), tr("Show the file's own text"))
        } else {
            (tr("Source"), tr("Show the Markdown as styled text"))
        };
        out.push(Item::button(Act::Mode, label, tip, false));
    }
    out.push(Item::button(Act::Import, tr("Replace file…"), tr("Fill this box with a .txt or .md file, and keep it connected to the file"), false));
    out.push(Item::button(Act::Unlink, tr("Unlink"), tr("Stop following the file; the text stays"), false));
    out
}

/// What one item takes across the bar, its trailing gap included.
fn width(ctx: &egui::Context, it: &Item) -> f32 {
    ctx.fonts_mut(|f| f.layout_no_wrap(it.label.clone(), semibold(11.0), Color32::WHITE).size().x) + PAD * 2.0 + GAP
}

/// The bar above the selected text box, while it is the only layer selected, nothing is being dragged
/// and the file can be edited.
pub fn show(app: &mut FigApp, ctx: &egui::Context) {
    if app.session.tool.busy() || app.session.active_read_only().is_some() {
        return;
    }
    let Ok(ds) = app.session.ds() else { return };
    let [id] = ds.selection.as_slice() else { return };
    let id = *id;
    // Typing in another layer: no bar. Typing in this box keeps it (a new box is being typed in).
    if ds.text_edit.as_ref().is_some_and(|te| te.id != id) {
        return;
    }
    let bounds = ds.doc.world_bounds(id);
    let items = items(app, id);
    let Some(b) = bounds.filter(|_| !items.is_empty()) else { return };
    let sel = Rect::from_two_pos(app.to_screen(b.x0, b.y0), app.to_screen(b.x1, b.y1));
    // Scrolled out of view: no bar (it would float over the rest of the window).
    if !sel.intersects(app.canvas.rect) {
        return;
    }
    let widths: Vec<f32> = items.iter().map(|it| width(ctx, it)).collect();
    let size = vec2(8.0 + widths.iter().sum::<f32>() + 8.0 * (items.len() - 1) as f32 + 4.0, HEIGHT);
    let at = place(sel, size, app.canvas.rect);
    let t = Tokens::get(ctx);
    let mut clicked = None;
    egui::Area::new(egui::Id::unique("text_box_bar")).fixed_pos(at).order(egui::Order::Middle).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(size, Sense::click());
        a11y::container_bounds(ui, rect);
        let p = ui.painter();
        p.rect_filled(rect.expand(2.0).translate(vec2(0.0, 1.0)), CornerRadius::same(12), Color32::from_black_alpha(18));
        p.rect_filled(rect, CornerRadius::same(10), t.panel);
        p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, t.border), StrokeKind::Inside);
        let cy = rect.center().y;
        let mut x = rect.min.x + 8.0;
        for (i, (it, wd)) in items.iter().zip(&widths).enumerate() {
            if i > 0 {
                x = divider(ui, &t, x, cy);
            }
            let r = Rect::from_min_size(pos2(x, cy - CELL / 2.0), vec2(wd - GAP, CELL));
            match it.act {
                Some(act) => {
                    let resp = ui.interact(r, ui.scope_id().with(("text_box_bar", i)), Sense::click()).on_hover_text(&it.tip);
                    a11y::button(&resp, &it.label);
                    let bg = if it.main {
                        t.accent
                    } else if resp.hovered() {
                        t.hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect_filled(r, CornerRadius::same(5), bg);
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, &it.label, semibold(11.0), if it.main { t.accent_on } else { t.text });
                    if resp.clicked() {
                        clicked = Some(act);
                    }
                }
                None => {
                    // A name or a status: not a button; its tip shows what the full path or reason is.
                    let resp = ui.interact(r, ui.scope_id().with(("text_box_bar", i)), Sense::hover()).on_hover_text(&it.tip);
                    let _ = resp;
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, &it.label, semibold(11.0), t.icon_secondary);
                }
            }
            x += wd;
        }
    });
    if let Some(act) = clicked {
        run(app, id, act);
    }
}

/// What pressing a button does to box `id`.
fn run(app: &mut FigApp, id: NodeId, act: Act) {
    match act {
        Act::Import => {
            app.pick_file(tr("Import file…"), &["txt", "md", "markdown"], true, move |app, mut file| {
                if let Some(o) = file.as_object_mut() {
                    o.insert("target".into(), json!(id));
                }
                if let Some(result) = app.run_user("text.importFile", file)
                    && result["lossy"].as_bool().unwrap_or(false)
                {
                    app.toast(tr("Some characters could not be read"));
                }
            });
        }
        Act::Update => {
            if app.run_user("text.updateFromFile", json!({"ids": [id]})).is_some() {
                app.toast(tr("Updated linked text"));
            }
        }
        Act::Unlink => {
            app.run_user("text.unlinkFile", json!({"ids": [id]}));
        }
        Act::Mode => {
            app.run_user("text.linkMode", json!({"ids": [id]}));
        }
    }
}
