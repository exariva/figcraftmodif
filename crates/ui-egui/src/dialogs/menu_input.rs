use super::{Context, FigApp, Tokens, i18n, json, tr, window};

/// Values collected by a menu or Actions command before dispatching it to the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuInput {
    Link(String),
    Offset(f64),
    Contour(ContourOptions),
    MoveToPage,
}

/// What the Contour dialog collects (the choices are indexes into the label lists below).
#[derive(Clone, Debug, PartialEq)]
pub struct ContourOptions {
    pub steps: f64,
    pub offset: f64,
    pub direction: usize,
    pub corners: usize,
    pub fill_to: String,
    pub blend: usize,
    pub accel_objects: f64,
    pub accel_colors: f64,
}

impl Default for ContourOptions {
    fn default() -> Self {
        Self { steps: 3.0, offset: 10.0, direction: 0, corners: 1, fill_to: "#FFFFFF".into(), blend: 0, accel_objects: 0.0, accel_colors: 0.0 }
    }
}

impl ContourOptions {
    const DIRECTIONS: [&'static str; 4] = ["outside", "inside", "both", "center"];
    const CORNERS: [&'static str; 3] = ["miter", "round", "bevel"];
    const BLENDS: [&'static str; 3] = ["rgb", "hsbClockwise", "hsbCounterClockwise"];

    /// The options a Contour group saved (the JSON `vector.contour` stores), with defaults for any missing.
    pub fn from_json(text: &str) -> Self {
        let v: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
        let d = Self::default();
        let num = |k: &str, dv: f64| v.get(k).and_then(|x| x.as_f64()).unwrap_or(dv);
        let pick = |k: &str, names: &[&str], dv: usize| {
            v.get(k).and_then(|x| x.as_str()).and_then(|x| names.iter().position(|n| n.eq_ignore_ascii_case(x))).unwrap_or(dv)
        };
        Self {
            steps: num("steps", d.steps),
            offset: num("offset", d.offset),
            direction: pick("direction", &Self::DIRECTIONS, d.direction),
            corners: pick("corners", &Self::CORNERS, d.corners),
            fill_to: v.get("fillTo").and_then(|x| x.as_str()).map_or(d.fill_to, str::to_string),
            blend: pick("colorBlend", &Self::BLENDS, d.blend),
            accel_objects: num("accelObjects", d.accel_objects),
            accel_colors: num("accelColors", d.accel_colors),
        }
    }

    /// The arguments of `vector.contour`.
    pub fn params(&self) -> serde_json::Value {
        json!({
            "steps": self.steps,
            "offset": self.offset,
            "direction": Self::DIRECTIONS[self.direction.min(3)],
            "corners": Self::CORNERS[self.corners.min(2)],
            "fillTo": self.fill_to.trim(),
            "colorBlend": Self::BLENDS[self.blend.min(2)],
            "accelObjects": self.accel_objects,
            "accelColors": self.accel_colors,
        })
    }
}

/// A labelled number field; returns the new value when it was edited.
fn number_row(ui: &mut egui::Ui, label: &str, id: &str, value: f64, range: (f64, f64), step: f64, color: egui::Color32) -> Option<f64> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.allocate_ui(egui::vec2(110.0, 20.0), |ui| crate::widgets::label(ui, label, color));
        if let Some(crate::widgets::FieldEdit::Set(v) | crate::widgets::FieldEdit::Scrub(v, _)) =
            crate::widgets::number_field(ui, egui::Id::unique(id), crate::widgets::Lead::None, Some(value), "", 90.0, step)
        {
            out = Some(v.clamp(range.0, range.1));
        }
    });
    out
}

/// Menus and Actions cannot pass a value themselves. Gather it here, then run the regular
/// command so the same validation and undo behaviour apply as for programmatic callers.
pub(super) fn menu_input_dialog(app: &mut FigApp, ctx: &Context) {
    let Some(mut input) = app.ui.menu_input.take() else { return };
    let t = Tokens::get(ctx);
    let title = match &input {
        MenuInput::Link(_) => i18n::command("text.link", "Create link"),
        MenuInput::Offset(_) => i18n::command("vector.offset", "Offset path"),
        MenuInput::Contour(_) => i18n::command("vector.contour", "Contour"),
        MenuInput::MoveToPage => i18n::command("object.moveToPage", "Move to page"),
    };
    let mut open = true;
    let mut action: Option<(&str, serde_json::Value)> = None;
    window(&title, ctx).open(&mut open).show(ctx, |ui| {
        ui.set_width(320.0);
        match &mut input {
            MenuInput::Link(url) => {
                ui.horizontal(|ui| {
                    let field = crate::widgets::text_input(ui, egui::Id::unique("menu_input_link"), url, 250.0, "https://");
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let ok = !url.trim().is_empty();
                    if (crate::widgets::button(ui, tr("Done"), true, ok).clicked() || enter) && ok {
                        action = Some(("text.link", json!({"url": url.trim()})));
                    }
                });
            }
            MenuInput::Offset(offset) => {
                ui.horizontal(|ui| {
                    let id = egui::Id::unique("menu_input_offset");
                    if let Some(crate::widgets::FieldEdit::Set(v) | crate::widgets::FieldEdit::Scrub(v, _)) =
                        crate::widgets::number_field(ui, id, crate::widgets::Lead::None, Some(*offset), "", 120.0, 1.0)
                    {
                        *offset = v.clamp(-100_000.0, 100_000.0);
                    }
                    if crate::widgets::button(ui, tr("Offset"), true, true).clicked() {
                        action = Some(("vector.offset", json!({"offset": *offset})));
                    }
                });
            }
            MenuInput::Contour(o) => {
                contour_controls(ui, &t, o);
                if crate::widgets::button(ui, tr("Done"), true, true).clicked() {
                    action = Some(("vector.contour", o.params()));
                }
            }
            MenuInput::MoveToPage => {
                let mut choices = 0;
                if let Ok(ds) = app.session.ds() {
                    for &page in &ds.doc.pages {
                        if page == ds.page || ds.doc.is_divider(page) {
                            continue;
                        }
                        if let Some(node) = ds.doc.node(page)
                            && crate::widgets::button(ui, &node.name, false, true).clicked()
                        {
                            action = Some(("object.moveToPage", json!({"page": page})));
                        }
                        choices += 1;
                    }
                }
                if choices == 0 {
                    crate::widgets::label(ui, tr("No other pages"), t.text_secondary);
                }
            }
        }
    });
    if let Some((id, params)) = action {
        app.run(id, params);
    } else if open {
        app.ui.menu_input = Some(input);
    }
}

/// The Contour options as fields: shared by the dialog and the properties panel. Returns whether
/// anything was edited.
pub fn contour_controls(ui: &mut egui::Ui, t: &Tokens, o: &mut ContourOptions) -> bool {
    let before = o.clone();
    if let Some(v) = number_row(ui, tr("Steps"), "contour_steps", o.steps, (1.0, 100.0), 1.0, t.text_secondary) {
        o.steps = v.round();
    }
    if let Some(v) = number_row(ui, tr("Distance"), "contour_offset", o.offset, (0.1, 10_000.0), 1.0, t.text_secondary) {
        o.offset = v;
    }
    crate::widgets::label(ui, tr("Direction"), t.text_secondary);
    if let Some(i) = crate::widgets::segmented_text(ui, &[tr("Outside"), tr("Inside"), tr("Both"), tr("Center")], o.direction) {
        o.direction = i;
    }
    crate::widgets::label(ui, tr("Corners"), t.text_secondary);
    if let Some(i) = crate::widgets::segmented_text(ui, &[tr("Miter"), tr("Round"), tr("Bevel")], o.corners) {
        o.corners = i;
    }
    ui.horizontal(|ui| {
        ui.allocate_ui(egui::vec2(110.0, 20.0), |ui| crate::widgets::label(ui, tr("End color"), t.text_secondary));
        crate::widgets::text_input(ui, egui::Id::unique("contour_fill_to"), &mut o.fill_to, 90.0, "#FFFFFF");
    });
    crate::widgets::label(ui, tr("Color blend"), t.text_secondary);
    if let Some(i) = crate::widgets::segmented_text(ui, &[tr("RGB"), tr("Clockwise"), tr("Counter-clockwise")], o.blend) {
        o.blend = i;
    }
    if let Some(v) = number_row(ui, tr("Spacing"), "contour_accel_objects", o.accel_objects, (-1.0, 1.0), 0.1, t.text_secondary) {
        o.accel_objects = v;
    }
    if let Some(v) = number_row(ui, tr("Color speed"), "contour_accel_colors", o.accel_colors, (-1.0, 1.0), 0.1, t.text_secondary) {
        o.accel_colors = v;
    }
    *o != before
}
