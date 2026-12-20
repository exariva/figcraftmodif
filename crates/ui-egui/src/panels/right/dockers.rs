//! Style 3 of the right panel: TraceDraw's dockers. A vertical strip of tabs (an icon on top, the
//! name running downwards) down the edge, the docker in front beside it with a title bar, and a +
//! under the tabs that opens more. A close cross shows on a tab while the pointer is over it.
//! (`docs/help/en/reference/dockers.md` in TraceDraw.)
//!
//! To add a docker: write `fn(&mut FigApp, &mut Ui)` and add one `Docker` line in `registry()`.
//! `plan/tracedraw-dockers.md` lists every TraceDraw docker and which ones FigCraft has.

use std::f32::consts::FRAC_PI_2;

use egui::{CornerRadius, Id, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use super::styles;
use super::{menu_check, menu_item, menu_popup};
use crate::FigApp;
use crate::a11y::Tip;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::{Tokens, semibold};
use crate::widgets;
use figcraft_engine::vectoredit::VTool;

/// Width of the tab strip.
const STRIP_W: f32 = 28.0;
/// Height of a docker's title bar.
const TITLE_H: f32 = 27.0;

/// One docker.
struct Docker {
    /// Stable name kept in the saved layout; never rename.
    id: &'static str,
    label: &'static str,
    icon: Icon,
    draw: fn(&mut FigApp, &mut Ui),
}

/// Every docker FigCraft has, in the order of the + menu. ADD NEW DOCKERS HERE.
fn registry() -> Vec<Docker> {
    vec![
        Docker { id: "properties", label: tr("Properties"), icon: Icon::Styles, draw: properties },
        Docker { id: "layout", label: tr("Layout"), icon: Icon::AbsolutePosition, draw: layout },
        Docker { id: "appearance", label: tr("Appearance"), icon: Icon::Opacity, draw: appearance },
        Docker { id: "fill", label: tr("Fill"), icon: Icon::Fill, draw: fill },
        Docker { id: "stroke", label: tr("Stroke"), icon: Icon::StrokeIcon, draw: stroke },
        Docker { id: "effects", label: tr("Effects"), icon: Icon::Effects, draw: effects },
        Docker { id: "text", label: tr("Typography"), icon: Icon::Text, draw: text },
        Docker { id: "export", label: tr("Export"), icon: Icon::Export, draw: export },
        Docker { id: "comments", label: tr("Comments"), icon: Icon::Comment, draw: comments },
        Docker { id: "prototype", label: tr("Prototype"), icon: Icon::Prototype, draw: prototype },
        Docker { id: "inspect", label: tr("Inspect"), icon: Icon::Code, draw: inspect },
    ]
}

/// The dockers that are open the first time.
const DEFAULT_OPEN: [&str; 4] = ["properties", "layout", "fill", "stroke"];

fn properties(app: &mut FigApp, ui: &mut Ui) {
    super::design(app, ui);
}

/// A panel that edits the selection: a note when there is none.
fn on_selection(app: &mut FigApp, ui: &mut Ui, draw: fn(&mut FigApp, &mut Ui, &mut styles::Cx)) {
    if !styles::with_cx(app, ui, draw) {
        ui.add_space(12.0);
        ui.label(tr("Select a layer"));
    }
}

fn layout(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_layout);
}
fn appearance(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_appearance);
}
fn fill(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_fill);
}
fn stroke(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_stroke);
}
fn effects(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_effects);
}
fn text(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_text);
}
fn export(app: &mut FigApp, ui: &mut Ui) {
    on_selection(app, ui, styles::draw_export);
}
fn comments(app: &mut FigApp, ui: &mut Ui) {
    crate::comments::panel(app, ui);
}
fn prototype(app: &mut FigApp, ui: &mut Ui) {
    crate::proto_panel::prototype(app, ui);
}
fn inspect(app: &mut FigApp, ui: &mut Ui) {
    super::inspect::inspect(app, ui);
}

/// The saved layout: the open dockers, top to bottom of the strip, and the one in front.
#[derive(Clone, Debug, Default, PartialEq)]
struct Saved {
    open: Vec<String>,
    front: String,
}

fn saved_id() -> Id {
    Id::unique("figcraft.dockers")
}

impl Saved {
    fn load(ctx: &egui::Context) -> Saved {
        let lines: Option<Vec<String>> = ctx.data_mut(|d| d.get_persisted::<Vec<String>>(saved_id()));
        let Some(lines) = lines else {
            let open: Vec<String> = DEFAULT_OPEN.iter().map(|s| s.to_string()).collect();
            return Saved { front: open[0].clone(), open };
        };
        let mut s = Saved::default();
        for line in lines {
            match line.split_once('=') {
                Some(("open", v)) => s.open.push(v.to_string()),
                Some(("front", v)) => s.front = v.to_string(),
                _ => {}
            }
        }
        s
    }

    fn save(&self, ctx: &egui::Context) {
        let mut lines: Vec<String> = self.open.iter().map(|o| format!("open={o}")).collect();
        lines.push(format!("front={}", self.front));
        ctx.data_mut(|d| d.insert_persisted(saved_id(), lines));
    }
}

/// Draw the panel body (under the people / present / share bar): the docker in front, and the strip.
pub(super) fn body(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let defs = registry();
    let mut saved = Saved::load(ui.ctx());
    let before = saved.clone();
    // Dockers no longer in FigCraft (an old saved layout) drop out.
    saved.open.retain(|o| defs.iter().any(|d| d.id == o));
    if saved.open.is_empty() {
        saved.open.push(defs[0].id.to_string());
    }
    if !saved.open.contains(&saved.front) {
        saved.front = saved.open[0].clone();
    }
    // The Variable width tool's panel is a section of Properties: bring Properties forward the moment
    // the tool is chosen (not on every frame, so the user can still switch away).
    let width_now = app.session.ds().ok().and_then(|ds| ds.vector_edit.as_ref().map(|ve| ve.tool == VTool::Width)).unwrap_or(false);
    let width_was = ui.ctx().data(|d| d.get_temp::<bool>(Id::new("width_tool_was"))).unwrap_or(false);
    ui.ctx().data_mut(|d| d.insert_temp(Id::new("width_tool_was"), width_now));
    if width_now && !width_was {
        if !saved.open.iter().any(|o| o == "properties") {
            saved.open.insert(0, "properties".to_string());
        }
        saved.front = "properties".to_string();
    }
    let full = ui.available_rect_before_wrap();
    let mirrored = app.ui.mirrored;
    let (strip, content) = if mirrored {
        (Rect::from_min_max(full.min, pos2(full.min.x + STRIP_W, full.max.y)), Rect::from_min_max(pos2(full.min.x + STRIP_W, full.min.y), full.max))
    } else {
        (Rect::from_min_max(pos2(full.max.x - STRIP_W, full.min.y), full.max), Rect::from_min_max(full.min, pos2(full.max.x - STRIP_W, full.max.y)))
    };
    ui.allocate_rect(full, Sense::hover());
    ui.painter().rect_filled(strip, CornerRadius::ZERO, t.hover.gamma_multiply(0.4));
    let line_x = if mirrored { strip.max.x } else { strip.min.x };
    ui.painter().vline(line_x, full.y_range(), egui::Stroke::new(1.0, t.border));

    // The docker in front: a title bar, then its body in a scroll area.
    let front = defs.iter().find(|d| d.id == saved.front);
    let mut close_front = false;
    if let Some(d) = front {
        let title = Rect::from_min_size(content.min, vec2(content.width(), TITLE_H));
        ui.painter().text(pos2(title.min.x + widgets::PAD, title.center().y), egui::Align2::LEFT_CENTER, d.label, semibold(11.0), t.text);
        ui.painter().hline(title.x_range(), title.max.y, egui::Stroke::new(1.0, t.border));
        let x = Rect::from_center_size(pos2(title.max.x - 16.0, title.center().y), vec2(20.0, 20.0));
        let xr = ui.interact(x, ui.id().with("docker_close"), Sense::click()).tip(tr("Hide this panel"));
        if xr.hovered() {
            ui.painter().rect_filled(x, CornerRadius::same(5), t.hover);
        }
        icons::paint(ui.painter(), Rect::from_center_size(x.center(), vec2(10.0, 10.0)), Icon::Close, t.icon_secondary);
        close_front = xr.clicked() && saved.open.len() > 1;
        let area = Rect::from_min_max(pos2(content.min.x, title.max.y + 1.0), content.max);
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            egui::ScrollArea::vertical().id_salt("dockers_body").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                (d.draw)(app, ui);
                ui.add_space(80.0);
                crate::a11y::scroll_focus(&mut app.ui.nav, ui);
            });
        });
    }

    // The strip: a tab per open docker, then the +.
    let mut y = strip.min.y + 6.0;
    let mut close: Option<String> = close_front.then(|| saved.front.clone());
    for id in saved.open.clone() {
        let Some(d) = defs.iter().find(|d| d.id == id) else { continue };
        let galley = ui.painter().layout_no_wrap(d.label.to_string(), semibold(11.0), t.text);
        let h = 8.0 + 16.0 + 6.0 + galley.size().x + 10.0;
        let tab = Rect::from_min_size(pos2(strip.min.x, y), vec2(STRIP_W, h));
        y += h + 2.0;
        let resp = ui.interact(tab, ui.id().with(("docker_tab", d.id)), Sense::click()).tip(d.label);
        crate::a11y::tab(&resp, d.label, d.id == saved.front);
        let active = d.id == saved.front;
        if active {
            ui.painter().rect_filled(tab.shrink2(vec2(2.0, 0.0)), CornerRadius::same(4), t.hover);
        } else if resp.hovered() {
            ui.painter().rect_filled(tab.shrink2(vec2(2.0, 0.0)), CornerRadius::same(4), t.hover.gamma_multiply(0.6));
        }
        // The icon, or the close cross while the pointer is over the tab.
        let slot = Rect::from_center_size(pos2(tab.center().x, tab.min.y + 16.0), vec2(16.0, 16.0));
        let cross = resp.hovered() && saved.open.len() > 1;
        if cross {
            icons::paint(ui.painter(), slot.shrink(3.0), Icon::Close, t.icon);
        } else {
            icons::paint(ui.painter(), slot, d.icon, if active { t.icon } else { t.icon_secondary });
        }
        // The name, running downwards.
        let at = pos2(tab.center().x + galley.size().y / 2.0, tab.min.y + 30.0);
        ui.painter().add(egui::epaint::TextShape::new(at, galley, if active { t.text } else { t.text_secondary }).with_angle(FRAC_PI_2));
        if resp.clicked() {
            let in_slot = resp.interact_pointer_pos().is_some_and(|p| p.y < tab.min.y + 26.0);
            if cross && in_slot {
                close = Some(d.id.to_string());
            } else {
                saved.front = d.id.to_string();
            }
        }
    }
    // The +: every docker with a tick while open, then the reset and the panel style.
    let plus = Rect::from_min_size(pos2(strip.min.x + 2.0, y + 4.0), vec2(24.0, 24.0));
    let presp = ui.interact(plus, ui.id().with("docker_plus"), Sense::click()).tip(tr("Add or remove panels"));
    if presp.hovered() {
        ui.painter().rect_filled(plus, CornerRadius::same(5), t.hover);
    }
    icons::paint(ui.painter(), widgets::icon_glyph_rect(plus), Icon::Plus, t.icon);
    let mut reset = false;
    menu_popup(&presp).width(220.0).show(|ui| {
        for d in &defs {
            let on = saved.open.contains(&d.id.to_string());
            if on && saved.open.len() <= 1 {
                continue; // the last one stays
            }
            if menu_check(ui, on, d.label, "") {
                if on {
                    close = Some(d.id.to_string());
                } else {
                    saved.open.push(d.id.to_string());
                    saved.front = d.id.to_string();
                }
            }
        }
        ui.separator();
        if menu_item(ui, tr("Reset panel layout"), "") {
            reset = true;
            ui.close();
        }
        ui.separator();
        styles::menu_items(ui);
    });
    if let Some(id) = close {
        saved.open.retain(|o| *o != id);
        if saved.front == id {
            saved.front = saved.open.first().cloned().unwrap_or_default();
        }
    }
    if reset {
        saved = Saved::default();
        saved.open = DEFAULT_OPEN.iter().map(|s| s.to_string()).collect();
        saved.front = saved.open[0].clone();
    }
    if saved != before {
        saved.save(ui.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_ids_are_unique_and_the_defaults_exist() {
        let defs = registry();
        for (i, d) in defs.iter().enumerate() {
            assert!(!d.label.is_empty());
            assert!(defs.iter().skip(i + 1).all(|o| o.id != d.id), "duplicate docker id {}", d.id);
        }
        for id in DEFAULT_OPEN {
            assert!(defs.iter().any(|d| d.id == id), "default docker {id} is not registered");
        }
    }

    #[test]
    fn the_layout_survives_a_save_and_load() {
        let ctx = egui::Context::default();
        let first = Saved::load(&ctx);
        assert_eq!(first.open.len(), DEFAULT_OPEN.len());
        let s = Saved { open: vec!["fill".into(), "export".into()], front: "export".into() };
        s.save(&ctx);
        assert_eq!(Saved::load(&ctx), s);
    }
}
