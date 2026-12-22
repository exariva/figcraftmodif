//! The Blur docker (task T30): the settings of the selection's Blur FX, the second blur next to the
//! Layer blur effect (`figcraft_doc::blur_fx`). Shows a type menu with "Add blur" for an object that
//! has none, then only the fields its blur type uses. Every edit is `blurFx.set` with the one
//! setting that changed; a scrub is a live preview that commits as one undo step.
//!
//! To add a field: one `Field` in the arm of its kind in [`fields_of`]. To add a kind: its label in
//! [`kind_label`] and its arm in [`fields_of`] (the kind itself is in `figcraft_doc::blur_fx`).

use egui::{Id, Ui};
use figcraft_doc::blur_fx::{BlurFx, BlurKind, BlurMode, MAX_PINS, Pin, RampEase, RampMode};
use figcraft_doc::{Document, NodeId};
use serde_json::{Value, json};

use crate::FigApp;
use crate::i18n::tr;
use crate::right::row;
use crate::widgets::{self, FieldEdit, Lead};

fn kind_label(k: BlurKind) -> &'static str {
    match k {
        BlurKind::Gaussian => tr("Gaussian blur"),
        BlurKind::Lens => tr("Lens blur"),
        BlurKind::Motion => tr("Motion blur"),
        BlurKind::Spin => tr("Spin blur"),
        BlurKind::Zoom => tr("Zoom blur"),
        BlurKind::Smart => tr("Smart blur"),
        BlurKind::Directional => tr("Directional smooth"),
        BlurKind::LowPass => tr("Low pass"),
        BlurKind::Soften => tr("Soften"),
        BlurKind::Smooth => tr("Smooth"),
        BlurKind::Jagged => tr("Jagged edges"),
    }
}

fn mode_label(m: BlurMode) -> &'static str {
    match m {
        BlurMode::Layer => tr("Layer blur"),
        BlurMode::Background => tr("Background blur"),
    }
}

fn ramp_label(m: RampMode) -> &'static str {
    match m {
        RampMode::Uniform => tr("Uniform"),
        RampMode::Linear => tr("Linear"),
        RampMode::Radial => tr("Radial"),
        RampMode::Tilt => tr("Tilt-shift"),
        RampMode::Angular => tr("Angular"),
        RampMode::Diamond => tr("Diamond"),
        RampMode::Freeform => tr("Freeform"),
    }
}

fn ease_label(e: RampEase) -> &'static str {
    match e {
        RampEase::Linear => tr("Linear"),
        RampEase::EaseIn => tr("Ease in"),
        RampEase::EaseOut => tr("Ease out"),
        RampEase::EaseInOut => tr("Ease in and out"),
    }
}

/// One number field: what it is called, the value shown, its unit and step, and how an edited
/// value becomes the setting to send (a key and its JSON).
struct Field {
    id: &'static str,
    label: &'static str,
    value: f64,
    suffix: &'static str,
    step: f64,
    write: Box<dyn Fn(f64) -> (&'static str, Value)>,
}

/// A plain number setting.
fn plain(id: &'static str, label: &'static str, key: &'static str, value: f64, suffix: &'static str, step: f64) -> Field {
    Field { id, label, value, suffix, step, write: Box::new(move |v| (key, json!(v))) }
}

/// One axis of a unit-box point, shown in percent of the object.
fn axis(id: &'static str, label: &'static str, key: &'static str, point: (f64, f64), x: bool) -> Field {
    let value = if x { point.0 } else { point.1 } * 100.0;
    Field {
        id,
        label,
        value,
        suffix: "%",
        step: 1.0,
        write: Box::new(move |v| {
            let v = v / 100.0;
            (key, if x { json!([v, point.1]) } else { json!([point.0, v]) })
        }),
    }
}

/// The number fields the blur's type uses, in the order they show.
fn fields_of(b: &BlurFx) -> Vec<Field> {
    let mut out = Vec::new();
    // Pins carry their own radii, so a Freeform ramp that has some has no single radius.
    let pinned = b.kind.uses_ramp() && b.ramp.uses_pins() && !b.pins.is_empty();
    let ramped = b.kind.uses_ramp() && b.ramp.has_line();
    if ramped {
        // As in the Effects blur panel: the two radii, the sharp side first. Linear is Start and
        // End; the round and banded shapes are Inside and Outside.
        let (first, second) = if b.ramp == RampMode::Linear { (tr("Start"), tr("End")) } else { (tr("Inside"), tr("Outside")) };
        out.push(plain("start_radius", first, "startRadius", b.start_radius, "px", 1.0));
        out.push(plain("radius", second, "radius", b.radius, "px", 1.0));
    } else if b.kind.uses_radius() && !pinned {
        out.push(plain("radius", tr("Radius"), "radius", b.radius, "px", 1.0));
    }
    if b.kind.uses_boost() {
        out.push(plain("boost", tr("Highlights"), "boost", b.boost, "%", 1.0));
    }
    if ramped {
        if b.ramp.has_focus() {
            // Kept as a share (0..0.95) in the settings, shown in percent.
            out.push(Field {
                id: "focus",
                label: tr("Sharp area"),
                value: b.focus * 100.0,
                suffix: "%",
                step: 1.0,
                write: Box::new(|v| ("focus", json!(v / 100.0))),
            });
        }
    }
    if b.kind.uses_distance() {
        out.push(plain("distance", tr("Distance"), "distance", b.distance, "px", 1.0));
        out.push(plain("angle", tr("Angle"), "angle", b.angle, "°", 1.0));
    }
    if b.kind.uses_amount() {
        out.push(plain("amount", tr("Amount"), "amount", b.amount, "%", 1.0));
    }
    if b.kind.uses_center() {
        out.push(axis("center_x", tr("Center X"), "center", b.center, true));
        out.push(axis("center_y", tr("Center Y"), "center", b.center, false));
    }
    if b.kind.uses_window() {
        out.push(plain("width", tr("Width"), "width", b.width, "px", 1.0));
        out.push(plain("height", tr("Height"), "height", b.height, "px", 1.0));
    }
    out
}

/// Send one setting to every selected object. A scrub is a live preview (`Some(done)`: committed as
/// one undo step when `done`); a typed value (`None`) is its own step.
fn send(app: &mut FigApp, sel: &[NodeId], key: &str, value: Value, scrub: Option<bool>) {
    let params = json!({"ids": sel, key: value});
    match scrub {
        None => {
            app.run("blurFx.set", params);
        }
        Some(done) => {
            let _ = app.session.begin_interaction("Blur");
            let _ = app.session.execute("blurFx.set", &params);
            if done {
                let _ = app.session.commit_interaction();
            }
        }
    }
}

/// A combo box over `items`, returning the one picked.
fn pick<T: Copy + PartialEq>(ui: &mut Ui, salt: &str, current: T, items: &[T], label: fn(T) -> &'static str) -> Option<T> {
    let mut chosen = None;
    egui::ComboBox::from_id_salt(egui::IdSalt::new(("blur_fx", salt))).width((ui.available_width() - 16.0).max(80.0)).selected_text(label(current)).show_ui(
        ui,
        |ui| {
            for it in items {
                if ui.selectable_label(*it == current, label(*it)).clicked() {
                    chosen = Some(*it);
                }
            }
        },
    );
    chosen
}

/// Which number of a pin a field edits.
#[derive(Clone, Copy)]
enum PinPart {
    X,
    Y,
    Radius,
}

impl PinPart {
    /// The value shown for `pin`: a position in percent of the object, a radius in pixels.
    fn shown(self, pin: &Pin) -> f64 {
        match self {
            PinPart::X => pin.x * 100.0,
            PinPart::Y => pin.y * 100.0,
            PinPart::Radius => pin.radius,
        }
    }

    fn suffix(self) -> &'static str {
        if matches!(self, PinPart::Radius) { "px" } else { "%" }
    }

    /// `pins` with this number of pin `i` set to the typed value `v`; unchanged if there is no pin `i`.
    fn set(self, pins: &[Pin], i: usize, v: f64) -> Vec<Pin> {
        let mut out = pins.to_vec();
        if let Some(p) = out.get_mut(i) {
            match self {
                PinPart::X => p.x = v / 100.0,
                PinPart::Y => p.y = v / 100.0,
                PinPart::Radius => p.radius = v,
            }
        }
        out
    }
}

/// One number field of pin `i`. A pin edit sends the whole list, with that one number changed.
fn pin_field(app: &mut FigApp, ui: &mut Ui, sel: &[NodeId], pins: &[Pin], i: usize, part: PinPart, col: f32) {
    let Some(pin) = pins.get(i) else { return };
    let id = Id::unique(("blur_fx_pin", i, part as u8));
    match widgets::number_field(ui, id, Lead::None, Some(part.shown(pin)), part.suffix(), col, 1.0) {
        Some(FieldEdit::Set(v)) => send(app, sel, "pins", json!(part.set(pins, i, v)), None),
        Some(FieldEdit::Scrub(v, done)) => send(app, sel, "pins", json!(part.set(pins, i, v)), Some(done)),
        None => {}
    }
}

/// The pins of a Freeform ramp: a position and a radius for each, and a button to add more. (The
/// Blur tool also adds one per click and sets its radius by dragging.)
fn pins_ui(app: &mut FigApp, ui: &mut Ui, sel: &[NodeId], b: &BlurFx) {
    let col = widgets::col_width(ui.available_width());
    for i in 0..b.pins.len() {
        widgets::sublabels(ui, tr("Pin X"), Some(tr("Pin Y")));
        row(ui, 32.0, |ui| {
            pin_field(app, ui, sel, &b.pins, i, PinPart::X, col);
            pin_field(app, ui, sel, &b.pins, i, PinPart::Y, col);
        });
        widgets::sublabels(ui, tr("Pin radius"), None);
        row(ui, 32.0, |ui| {
            pin_field(app, ui, sel, &b.pins, i, PinPart::Radius, col);
            if widgets::button(ui, tr("Remove pin"), false, true).clicked() {
                let mut rest = b.pins.clone();
                if i < rest.len() {
                    rest.remove(i);
                }
                send(app, sel, "pins", json!(rest), None);
            }
        });
    }
    if b.pins.len() < MAX_PINS {
        row(ui, 32.0, |ui| {
            if widgets::button(ui, tr("Add pin"), false, true).clicked() {
                let mut next = b.pins.clone();
                next.push(Pin { radius: b.radius, ..Pin::default() });
                send(app, sel, "pins", json!(next), None);
            }
        });
    }
}

/// The Blur panel for the selection. Returns whether it showed (false for an empty selection).
pub(crate) fn section(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId]) -> bool {
    let Some(first) = sel.first() else { return false };
    widgets::section_header(ui, tr("Blur"), &[], false);
    let Some(b) = doc.node(*first).and_then(|n| n.blur_fx()) else {
        row(ui, 32.0, |ui| {
            if widgets::button(ui, tr("Add blur"), false, true).clicked() {
                app.run("blurFx.set", json!({"ids": sel}));
            }
        });
        ui.add_space(8.0);
        return true;
    };
    // What it blurs: the layer itself, or what lies behind it.
    row(ui, 32.0, |ui| {
        if let Some(m) = pick(ui, "mode", b.mode, &BlurMode::ALL, mode_label) {
            send(app, sel, "mode", json!(m), None);
        }
    });
    // The type, and for a Gaussian how its radius varies.
    row(ui, 32.0, |ui| {
        if let Some(k) = pick(ui, "kind", b.kind, &BlurKind::ALL, kind_label) {
            send(app, sel, "kind", json!(k), None);
        }
    });
    if b.kind.uses_ramp() {
        widgets::sublabels(ui, tr("Mode"), None);
        row(ui, 32.0, |ui| {
            if let Some(m) = pick(ui, "ramp", b.ramp, &RampMode::ALL, ramp_label) {
                send(app, sel, "ramp", json!(m), None);
            }
        });
    }
    // Number fields, two to a row.
    let col = widgets::col_width(ui.available_width());
    let fields = fields_of(&b);
    for pair in fields.chunks(2) {
        widgets::sublabels(ui, pair[0].label, pair.get(1).map(|f| f.label));
        row(ui, 32.0, |ui| {
            for f in pair {
                match widgets::number_field(ui, Id::unique(("blur_fx", f.id)), Lead::None, Some(f.value), f.suffix, col, f.step) {
                    Some(FieldEdit::Set(v)) => {
                        let (key, value) = (f.write)(v);
                        send(app, sel, key, value, None);
                    }
                    Some(FieldEdit::Scrub(v, done)) => {
                        let (key, value) = (f.write)(v);
                        send(app, sel, key, value, Some(done));
                    }
                    None => {}
                }
            }
        });
    }
    if b.kind.uses_ramp() && b.ramp.uses_pins() {
        pins_ui(app, ui, sel, &b);
    }
    if b.kind.uses_ramp() && b.ramp.has_line() {
        widgets::sublabels(ui, tr("Easing"), None);
        row(ui, 32.0, |ui| {
            if let Some(e) = pick(ui, "ease", b.ease, &RampEase::ALL, ease_label) {
                send(app, sel, "ease", json!(e), None);
            }
        });
    }
    if b.kind.uses_ramp() && b.ramp.has_line() {
        // As in the Effects blur panel: Flip swaps the two radii, Reset goes back to a uniform blur.
        row(ui, 32.0, |ui| {
            if widgets::button(ui, tr("Flip"), false, true).clicked() {
                app.run("blurFx.set", json!({"ids": sel, "radius": b.start_radius, "startRadius": b.radius}));
            }
            if widgets::button(ui, tr("Reset"), false, true).clicked() {
                send(app, sel, "ramp", json!(RampMode::Uniform), None);
            }
        });
    }
    row(ui, 32.0, |ui| {
        let mut visible = b.visible;
        if ui.checkbox(&mut visible, tr("Visible")).changed() {
            send(app, sel, "visible", json!(visible), None);
        }
        if widgets::button(ui, tr("Remove blur"), false, true).clicked() {
            app.run("blurFx.clear", json!({"ids": sel}));
        }
    });
    ui.add_space(8.0);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_shows_a_field_and_only_its_own() {
        for kind in BlurKind::ALL {
            let b = BlurFx { kind, ramp: RampMode::Radial, ..BlurFx::default() };
            let f = fields_of(&b);
            assert!(!f.is_empty(), "{kind:?} shows no field");
            // Field ids are unique, or two fields would share one text-edit state.
            for (i, a) in f.iter().enumerate() {
                assert!(f.iter().skip(i + 1).all(|o| o.id != a.id), "{kind:?}: duplicate {}", a.id);
            }
        }
        let ids = |k: BlurKind| fields_of(&BlurFx { kind: k, ..BlurFx::default() }).iter().map(|f| f.id).collect::<Vec<_>>();
        assert_eq!(ids(BlurKind::Motion), ["distance", "angle"]);
        assert_eq!(ids(BlurKind::Gaussian), ["radius"], "a uniform Gaussian has only its radius");
    }

    #[test]
    fn a_lens_shows_a_radius_and_highlights_and_pins_replace_the_radius() {
        let ids = |b: BlurFx| fields_of(&b).iter().map(|f| f.id).collect::<Vec<_>>();
        assert_eq!(ids(BlurFx { kind: BlurKind::Lens, ..BlurFx::default() }), ["radius", "boost"]);
        let free = BlurFx { ramp: RampMode::Freeform, ..BlurFx::default() };
        assert_eq!(ids(free.clone()), ["radius"], "no pins: the plain radius");
        assert!(ids(BlurFx { pins: vec![Pin::default()], ..free }).is_empty(), "pins carry their own radii");
        for ramp in [RampMode::Angular, RampMode::Diamond] {
            assert_eq!(ids(BlurFx { ramp, ..BlurFx::default() }), ["start_radius", "radius", "focus"], "{ramp:?}");
        }
    }

    #[test]
    fn a_pin_field_changes_one_number_of_one_pin() {
        let pins = vec![Pin { x: 0.1, y: 0.2, radius: 3.0 }, Pin { x: 0.5, y: 0.5, radius: 9.0 }];
        assert_eq!(pins.first().map(|p| PinPart::X.shown(p)), Some(10.0));
        let next = PinPart::Radius.set(&pins, 1, 20.0);
        assert_eq!(next, vec![Pin { x: 0.1, y: 0.2, radius: 3.0 }, Pin { x: 0.5, y: 0.5, radius: 20.0 }]);
        assert_eq!(PinPart::Y.set(&pins, 0, 40.0).first().map(|p| p.y), Some(0.4));
        assert_eq!(PinPart::X.set(&pins, 9, 1.0), pins, "no such pin: unchanged");
    }

    #[test]
    fn a_point_field_changes_one_axis_and_keeps_the_other() {
        let b = BlurFx { kind: BlurKind::Zoom, center: (0.25, 0.75), ..BlurFx::default() };
        let f = fields_of(&b);
        let (x, y) = (&f[f.len() - 2], &f[f.len() - 1]);
        assert_eq!((x.value, y.value), (25.0, 75.0));
        assert_eq!((x.write)(50.0), ("center", json!([0.5, 0.75])));
        assert_eq!((y.write)(10.0), ("center", json!([0.25, 0.1])));
    }
}
