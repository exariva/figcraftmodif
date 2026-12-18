use super::{Context, FigApp, Tokens, i18n, json, tr, window};

/// Values collected by a menu or Actions command before dispatching it to the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuInput {
    Link(String),
    Offset(f64),
    Contour(ContourOptions),
    Perspective(PerspectiveOptions),
    MoveToPage,
}

/// What the Perspective dialog collects: which edge to pull in, by how much and how far to slide it
/// (percent of the edge's length).
#[derive(Clone, Debug, PartialEq)]
pub struct PerspectiveOptions {
    pub edge: usize,
    pub amount: f64,
    pub slide: f64,
}

impl Default for PerspectiveOptions {
    fn default() -> Self {
        Self { edge: 0, amount: 25.0, slide: 0.0 }
    }
}

impl PerspectiveOptions {
    const EDGES: [&'static str; 4] = ["top", "bottom", "left", "right"];

    /// The arguments of `vector.perspective`.
    pub fn params(&self) -> serde_json::Value {
        json!({
            "edge": Self::EDGES[self.edge.min(3)],
            "amount": self.amount.clamp(0.0, 95.0) / 100.0,
            "slide": self.slide.clamp(-100.0, 100.0) / 100.0,
        })
    }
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

/// Menus and Actions cannot pass a value themselves. Gather it here, then run the regular
/// command so the same validation and undo behaviour apply as for programmatic callers.
pub(super) fn menu_input_dialog(app: &mut FigApp, ctx: &Context) {
    let Some(mut input) = app.ui.menu_input.take() else { return };
    let t = Tokens::get(ctx);
    let title = match &input {
        MenuInput::Link(_) => i18n::command("text.link", "Create link"),
        MenuInput::Offset(_) => i18n::command("vector.offset", "Offset path"),
        MenuInput::Contour(_) => i18n::command("vector.contour", "Contour"),
        MenuInput::Perspective(_) => i18n::command("vector.perspective", "Perspective"),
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
                crate::panels::contour_panel::controls(ui, o);
                if crate::widgets::button(ui, tr("Done"), true, true).clicked() {
                    action = Some(("vector.contour", o.params()));
                }
            }
            MenuInput::Perspective(o) => {
                ui.horizontal(|ui| {
                    crate::widgets::label(ui, tr("Edge"), t.text_secondary);
                    for (i, name) in [tr("Top"), tr("Bottom"), tr("Left"), tr("Right")].into_iter().enumerate() {
                        if crate::widgets::button(ui, name, o.edge == i, true).clicked() {
                            o.edge = i;
                        }
                    }
                });
                for (label, value, lo, hi, key) in [
                    (tr("Amount"), &mut o.amount, 0.0, 95.0, "menu_input_perspective_amount"),
                    (tr("Slide"), &mut o.slide, -100.0, 100.0, "menu_input_perspective_slide"),
                ] {
                    ui.horizontal(|ui| {
                        crate::widgets::label(ui, label, t.text_secondary);
                        if let Some(crate::widgets::FieldEdit::Set(v) | crate::widgets::FieldEdit::Scrub(v, _)) =
                            crate::widgets::number_field(ui, egui::Id::unique(key), crate::widgets::Lead::None, Some(*value), "%", 90.0, 1.0)
                        {
                            *value = v.clamp(lo, hi);
                        }
                    });
                }
                if crate::widgets::button(ui, tr("Done"), true, true).clicked() {
                    action = Some(("vector.perspective", o.params()));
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
