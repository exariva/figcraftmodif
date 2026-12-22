//! The Curvature bar: while the Curvature tool is chosen, its five curves float above the toolbar
//! as chips, in the order of the reference editor and of keys 1 to 5: Hybrid, S9, Cubic G2, Yuksel
//! Hybrid, Hobby. It works before the first point exists, while drawing, and with a finished curve
//! selected; choosing a curve never moves a point or loses a corner.

use egui::{CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::FigApp;
use crate::a11y::{self, Region};
use crate::board_bar::{GAP, bar};
use crate::theme::Tokens;

const HEIGHT: f32 = 40.0;
/// Space either side of a chip's name.
const PAD: f32 = 12.0;

/// The Curvature bar above the toolbar pill at `pill`.
pub(crate) fn show(app: &mut FigApp, ui: &Ui, pill: Rect) {
    let t = Tokens::get(ui.ctx());
    let current = app.session.curvature_kind();
    let labels: Vec<&'static str> = (0..5).map(|i| app.session.curvature_kind_label(i)).collect();
    let font = egui::FontId::proportional(13.0);
    let text_w = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font.clone(), t.icon).size().x;
    let widths: Vec<f32> = labels.iter().map(|l| text_w(l) + 2.0 * PAD).collect();
    let note = if app.session.curvature_fell_back() {
        "S9 could not solve this path: Hybrid is drawn"
    } else if app.session.curvature_next_corner() {
        "Next point: corner (X)"
    } else {
        ""
    };
    let chips: f32 = widths.iter().sum::<f32>() + GAP * (widths.len() as f32 - 1.0);
    let note_w = if note.is_empty() { 0.0 } else { text_w(note) + 16.0 };
    let width = 8.0 + chips + note_w + 8.0;
    let at = pos2(pill.center().x - width / 2.0, pill.min.y - 8.0 - HEIGHT);
    egui::Area::new(Id::unique("curvature_bar")).fixed_pos(at).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        let rect = bar(ui, vec2(width, HEIGHT), &t);
        a11y::area(&mut app.ui.nav, Region::Toolbar, rect);
        let cy = rect.center().y;
        let mut x = rect.min.x + 8.0;
        let mut chosen = None;
        for (i, label) in labels.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x, cy - 14.0), vec2(widths[i], 28.0));
            let resp = ui.interact(r, ui.scope_id().with(("curvature_kind", i)), Sense::click()).on_hover_text(format!("{label} ({})", i + 1));
            let on = i as u8 == current;
            a11y::toggle(&resp, label, on);
            if on {
                ui.painter().rect_stroke(r.shrink(1.0), CornerRadius::same(6), Stroke::new(2.0, t.accent), StrokeKind::Inside);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
            }
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *label, font.clone(), t.icon);
            if resp.clicked() {
                chosen = Some(i as u8);
            }
            x += widths[i] + GAP;
        }
        if !note.is_empty() {
            ui.painter().text(pos2(x + 8.0, cy), egui::Align2::LEFT_CENTER, note, font.clone(), t.icon);
        }
        if let Some(i) = chosen {
            app.session.curvature_pick_kind(i);
        }
    });
    // Hybrid has its own controls: sharpness, circle snap and inflection ease (all 0 is the smoothest
    // curve). One thin row right above the chip bar, so it stays clear of the shape being edited.
    if current == 0 {
        let [mut sharp, mut snap, mut ease] = app.session.curvature_hybrid();
        egui::Area::new(Id::unique("curvature_hybrid_bar"))
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(pill.center().x, at.y - 6.0))
            .order(egui::Order::Middle)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().slider_width = 56.0;
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let mut changed = false;
                        let controls = [
                            ("Sharp", &mut sharp, "Sharpness: how tightly the curve bends at a point"),
                            ("Snap", &mut snap, "Circle snap: follow a circle through points that lie nearly on one"),
                            ("Ease", &mut ease, "Inflection ease: soften points where the bend changes direction"),
                        ];
                        for (name, value, tip) in controls {
                            ui.label(egui::RichText::new(name).small());
                            let r =
                                ui.add(egui::Slider::new(&mut *value, 0.0..=1.0).show_value(false)).on_hover_text(format!("{tip} ({:.2})", *value));
                            changed |= r.changed();
                        }
                        if ui.small_button("Smoothest").clicked() {
                            (sharp, snap, ease) = (0.0, 0.0, 0.0);
                            changed = true;
                        }
                        if changed {
                            app.session.curvature_set_hybrid(sharp, snap, ease);
                        }
                    });
                });
            });
    }
}
