//! The progressive blur options: shown when one layer is selected and has a progressive, radial
//! (round focus area) or tilt-shift blur. The start and end points are dragged on the canvas
//! (`canvas/handles.rs`); here are the type, the radii, how the radius eases, the sharp share of a
//! radial or tilt-shift blur, Flip (swap the radii) and Reset (back to a uniform blur).

use egui::{Id, Ui};
use figcraft_doc::{BlurEase, BlurType, Document, Effect, MAX_BLUR_RADIUS, NodeId};
use serde_json::json;

use crate::FigApp;
use crate::i18n::tr;
use crate::right::{menu_item, menu_popup, row};
use crate::widgets::{self, FieldEdit, Lead};

/// The layer's first visible ramped blur: its place in the effect list and the effect.
pub(crate) fn target(doc: &Document, sel: &[NodeId]) -> Option<(NodeId, usize, Effect)> {
    let [id] = sel else { return None };
    let n = doc.node(*id)?;
    let (i, e) = n.effects.iter().enumerate().find(|(_, e)| e.visible && e.blur().is_some_and(|b| b.is_progressive()))?;
    Some((*id, i, e.clone()))
}

/// Change the blur of effect `i`; a scrub is a live preview that commits as one undo step.
fn change(app: &mut FigApp, id: NodeId, i: usize, e: &Effect, scrub: Option<bool>, f: &dyn Fn(&mut figcraft_doc::Blur)) {
    let mut e2 = e.clone();
    if let Some(b) = e2.blur_mut() {
        f(b);
    }
    let p = json!({"ids": [id], "index": i, "effect": e2});
    match scrub {
        None => {
            app.run("effect.set", p);
        }
        Some(done) => {
            let _ = app.session.begin_interaction("Progressive blur");
            let _ = app.session.execute("effect.set", &p);
            if done {
                let _ = app.session.commit_interaction();
            }
        }
    }
}

/// The options of a selected layer's progressive blur. Returns whether it showed.
pub(crate) fn section(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId]) -> bool {
    let Some((id, i, e)) = target(doc, sel) else { return false };
    let Some(b) = e.blur().map(|b| b.sanitized()) else { return false };
    widgets::section_header(ui, tr("Blur"), &[], false);
    let col = widgets::col_width(ui.available_width());
    // The type and the easing.
    row(ui, 32.0, |ui| {
        let resp = widgets::dropdown(ui, tr(b.blur_type.label()), col, None);
        menu_popup(&resp).show(|ui| {
            for t in BlurType::ALL {
                if menu_item(ui, tr(t.label()), "") {
                    change(app, id, i, &e, None, &|b2| b2.blur_type = t);
                    ui.close();
                }
            }
        });
        let resp = widgets::dropdown(ui, tr(b.ease.label()), ui.available_width(), None);
        menu_popup(&resp).show(|ui| {
            for k in BlurEase::ALL {
                if menu_item(ui, tr(k.label()), "") {
                    change(app, id, i, &e, None, &|b2| b2.ease = k);
                    ui.close();
                }
            }
        });
    });
    // The two radii: the sharp side (or the focus area) and the blurred side.
    let (first, second) = if b.blur_type == BlurType::Progressive { ("Start", "End") } else { ("Inside", "Outside") };
    row(ui, 32.0, |ui| {
        let a = widgets::number_field(ui, Id::unique(("blur_panel", "start")), Lead::Text(tr(first)), Some(b.start_radius), "", col, 1.0);
        let z = widgets::number_field(ui, Id::unique(("blur_panel", "end")), Lead::Text(tr(second)), Some(b.radius), "", col, 1.0);
        match a {
            Some(FieldEdit::Set(v)) => change(app, id, i, &e, None, &|b2| b2.start_radius = v.clamp(0.0, MAX_BLUR_RADIUS)),
            Some(FieldEdit::Scrub(v, d)) => change(app, id, i, &e, Some(d), &|b2| b2.start_radius = v.clamp(0.0, MAX_BLUR_RADIUS)),
            None => {}
        }
        match z {
            Some(FieldEdit::Set(v)) => change(app, id, i, &e, None, &|b2| b2.radius = v.clamp(0.0, MAX_BLUR_RADIUS)),
            Some(FieldEdit::Scrub(v, d)) => change(app, id, i, &e, Some(d), &|b2| b2.radius = v.clamp(0.0, MAX_BLUR_RADIUS)),
            None => {}
        }
    });
    // The sharp share (radial and tilt-shift only).
    if b.blur_type != BlurType::Progressive {
        row(ui, 32.0, |ui| {
            let f = widgets::number_field(
                ui,
                Id::unique(("blur_panel", "focus")),
                Lead::Text(tr("Sharp area")),
                Some((b.focus * 100.0).round()),
                "%",
                col,
                1.0,
            );
            match f {
                Some(FieldEdit::Set(v)) => change(app, id, i, &e, None, &|b2| b2.focus = (v / 100.0).clamp(0.0, 0.95)),
                Some(FieldEdit::Scrub(v, d)) => change(app, id, i, &e, Some(d), &|b2| b2.focus = (v / 100.0).clamp(0.0, 0.95)),
                None => {}
            }
        });
    }
    row(ui, 32.0, |ui| {
        if widgets::button(ui, tr("Flip"), false, true).clicked() {
            change(app, id, i, &e, None, &|b2| std::mem::swap(&mut b2.radius, &mut b2.start_radius));
        }
        if widgets::button(ui, tr("Reset"), false, true).clicked() {
            change(app, id, i, &e, None, &|b2| b2.blur_type = BlurType::Uniform);
        }
    });
    ui.add_space(8.0);
    true
}
