//! Blur FX: the settings of the dedicated Blur tool (task T30), a second, independent blur next to
//! the Layer / Background blur effects (which this module never touches).
//!
//! Pure data: one [`BlurFx`] per object, kept in the node's plugin data under [`PLUGIN_KEY`] (so no
//! change to `Node`, and files without it open as before). Every field has a default, so a file
//! written by an older or newer build still reads. The pixels are made in `figcraft-render`
//! (`blur_fx`), the commands and the tool live in `figcraft-engine`, the panel in `ui-egui`.
//!
//! All sizes are in document units; centre, start and end are points in the object's unit box
//! (0..1 across and down), so the blur follows the object when it moves or is resized.

use serde::{Deserialize, Serialize};

use crate::Node;

/// Where the settings live in a node's plugin data.
pub const PLUGIN_KEY: &str = "figcraft.blurFx";
/// Largest Gaussian radius (units): the same ceiling as TraceDraw's Gaussian Blur.
pub const MAX_RADIUS: f64 = 250.0;
/// Largest motion distance (units).
pub const MAX_DISTANCE: f64 = 200.0;
/// Largest edge-aware / jagged-edges window, in pixels.
pub const MAX_WINDOW: f64 = 10.0;
/// Most pins a Freeform ramp keeps.
pub const MAX_PINS: usize = 16;

/// Which blur is made. The first four are the common ones; the rest are TraceDraw's other blur
/// effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlurKind {
    /// A Gaussian, uniform or following a ramp (see [`RampMode`]).
    #[default]
    Gaussian,
    /// A flat disc (bokeh), with bright spots that can be boosted.
    Lens,
    /// A streak along an angle.
    Motion,
    /// A rotational smear round a centre.
    Spin,
    /// A radial smear towards a centre.
    Zoom,
    /// Smooths flat areas, keeps edges.
    Smart,
    /// Smooths along edges.
    Directional,
    /// A Gaussian mixed back with the original.
    LowPass,
    /// A very light Gaussian mixed back with the original.
    Soften,
    /// A 3 by 3 box mixed back with the original.
    Smooth,
    /// Smooths stair steps.
    Jagged,
}

impl BlurKind {
    /// Every kind, in the order the panel lists them.
    pub const ALL: [BlurKind; 11] = [
        BlurKind::Gaussian,
        BlurKind::Lens,
        BlurKind::Motion,
        BlurKind::Spin,
        BlurKind::Zoom,
        BlurKind::Smart,
        BlurKind::Directional,
        BlurKind::LowPass,
        BlurKind::Soften,
        BlurKind::Smooth,
        BlurKind::Jagged,
    ];

    /// The English name, also the translation key.
    pub fn label(self) -> &'static str {
        match self {
            BlurKind::Gaussian => "Gaussian blur",
            BlurKind::Lens => "Lens blur",
            BlurKind::Motion => "Motion blur",
            BlurKind::Spin => "Spin blur",
            BlurKind::Zoom => "Zoom blur",
            BlurKind::Smart => "Smart blur",
            BlurKind::Directional => "Directional smooth",
            BlurKind::LowPass => "Low pass",
            BlurKind::Soften => "Soften",
            BlurKind::Smooth => "Smooth",
            BlurKind::Jagged => "Jagged edges",
        }
    }

    /// Has a radius (Gaussian, Lens, Low pass).
    pub fn uses_radius(self) -> bool {
        matches!(self, BlurKind::Gaussian | BlurKind::Lens | BlurKind::LowPass)
    }
    /// Has an amount in percent (everything but Gaussian, Lens, Motion and Jagged edges).
    pub fn uses_amount(self) -> bool {
        !matches!(self, BlurKind::Gaussian | BlurKind::Lens | BlurKind::Motion | BlurKind::Jagged)
    }
    /// Has a streak distance and an angle (Motion).
    pub fn uses_distance(self) -> bool {
        self == BlurKind::Motion
    }
    /// Has a centre point (Spin, Zoom).
    pub fn uses_center(self) -> bool {
        matches!(self, BlurKind::Spin | BlurKind::Zoom)
    }
    /// Has a ramp from a start to an end point (Gaussian).
    pub fn uses_ramp(self) -> bool {
        self == BlurKind::Gaussian
    }
    /// Has a window width and height (Jagged edges).
    pub fn uses_window(self) -> bool {
        self == BlurKind::Jagged
    }
    /// Has a highlight boost in percent (Lens).
    pub fn uses_boost(self) -> bool {
        self == BlurKind::Lens
    }
}

/// What a Blur FX blurs: the object's own pixels, or what lies behind it (through its shape).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlurMode {
    /// The layer: the object and what it holds.
    #[default]
    Layer,
    /// The background: what is drawn under the object, seen through its shape.
    Background,
}

impl BlurMode {
    pub const ALL: [BlurMode; 2] = [BlurMode::Layer, BlurMode::Background];

    /// The English name, also the translation key.
    pub fn label(self) -> &'static str {
        match self {
            BlurMode::Layer => "Layer blur",
            BlurMode::Background => "Background blur",
        }
    }
}

/// How a Gaussian's radius varies over the object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RampMode {
    /// One radius everywhere.
    #[default]
    Uniform,
    /// From the start radius at the start point to the radius at the end point, along the line.
    Linear,
    /// By the distance from the start point (a round sharp area).
    Radial,
    /// By the distance from the line through the start point, either side (tilt-shift).
    Tilt,
    /// By the angle round the start point, from the direction of the line: sharp along it, softest
    /// straight behind it.
    Angular,
    /// By the distance from the start point measured as a diamond turned with the line.
    Diamond,
    /// By pins: each has a point and a radius, and the radius between them is interpolated.
    Freeform,
}

impl RampMode {
    pub const ALL: [RampMode; 7] =
        [RampMode::Uniform, RampMode::Linear, RampMode::Radial, RampMode::Tilt, RampMode::Angular, RampMode::Diamond, RampMode::Freeform];

    pub fn label(self) -> &'static str {
        match self {
            RampMode::Uniform => "Uniform",
            RampMode::Linear => "Linear",
            RampMode::Radial => "Radial",
            RampMode::Tilt => "Tilt-shift",
            RampMode::Angular => "Angular",
            RampMode::Diamond => "Diamond",
            RampMode::Freeform => "Freeform",
        }
    }

    /// A ramp that has a start and an end point on the canvas.
    pub fn has_line(self) -> bool {
        !matches!(self, RampMode::Uniform | RampMode::Freeform)
    }

    /// A ramp with a sharp share round its start (every shape but Linear).
    pub fn has_focus(self) -> bool {
        matches!(self, RampMode::Radial | RampMode::Tilt | RampMode::Angular | RampMode::Diamond)
    }

    /// A ramp made from pins.
    pub fn uses_pins(self) -> bool {
        self == RampMode::Freeform
    }
}

/// How the radius changes along a ramp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RampEase {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

impl RampEase {
    pub const ALL: [RampEase; 4] = [RampEase::Linear, RampEase::EaseIn, RampEase::EaseOut, RampEase::EaseInOut];

    pub fn label(self) -> &'static str {
        match self {
            RampEase::Linear => "Linear",
            RampEase::EaseIn => "Ease in",
            RampEase::EaseOut => "Ease out",
            RampEase::EaseInOut => "Ease in and out",
        }
    }

    /// `t` (clamped to 0..1) through the curve; 0 stays 0 and 1 stays 1.
    pub fn apply(self, t: f64) -> f64 {
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        match self {
            RampEase::Linear => t,
            RampEase::EaseIn => t * t,
            RampEase::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            RampEase::EaseInOut => t * t * (3.0 - 2.0 * t),
        }
    }
}

/// One pin of a Freeform ramp: a point in the object's unit box and the radius there (units).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
}

impl Default for Pin {
    fn default() -> Pin {
        Pin { x: 0.5, y: 0.5, radius: 8.0 }
    }
}

/// The settings of one Blur FX.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BlurFx {
    pub kind: BlurKind,
    /// Layer (the object's own pixels) or Background (what lies under it).
    pub mode: BlurMode,
    /// Off keeps the settings but draws nothing.
    pub visible: bool,
    /// Gaussian and Low pass: the radius (units), about two standard deviations.
    pub radius: f64,
    /// Percent, 1..100: Spin and Zoom reach, Smart blur threshold and size, the mix of Directional,
    /// Low pass, Soften and Smooth.
    pub amount: f64,
    /// Motion: the streak length (units).
    pub distance: f64,
    /// Motion: the direction in degrees, 0 = right, counter-clockwise.
    pub angle: f64,
    /// Spin and Zoom: the centre, in the object's unit box.
    pub center: (f64, f64),
    /// Gaussian: how the radius varies.
    pub ramp: RampMode,
    /// A ramp's radius at its start point (units); `radius` is at its end point.
    pub start_radius: f64,
    /// A ramp's start and end points, in the object's unit box.
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub ease: RampEase,
    /// Radial and Tilt ramps: the share (0..0.95) of the ramp kept sharp round the start.
    pub focus: f64,
    /// Jagged edges: the window in pixels, 1..10.
    pub width: f64,
    pub height: f64,
    /// Lens: percent, 0..100, how much more bright spots weigh in the disc.
    pub boost: f64,
    /// A Freeform ramp's pins (at most [`MAX_PINS`]); with none it blurs by `radius` everywhere.
    pub pins: Vec<Pin>,
}

impl Default for BlurFx {
    fn default() -> BlurFx {
        BlurFx {
            kind: BlurKind::Gaussian,
            mode: BlurMode::Layer,
            visible: true,
            radius: 8.0,
            amount: 50.0,
            distance: 20.0,
            angle: 0.0,
            center: (0.5, 0.5),
            ramp: RampMode::Uniform,
            start_radius: 0.0,
            start: (0.5, 0.0),
            end: (0.5, 1.0),
            ease: RampEase::Linear,
            // The Effects blur's default sharp share.
            focus: 0.4,
            width: 1.0,
            height: 1.0,
            boost: 0.0,
            pins: Vec::new(),
        }
    }
}

/// `v` if finite, held to `lo..=hi`; `fallback` if not.
fn clean(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if v.is_finite() { v.clamp(lo, hi) } else { fallback }
}

/// A unit-box point made finite and within a generous range (a ramp may start off the object).
fn clean_point(p: (f64, f64), fallback: (f64, f64)) -> (f64, f64) {
    (clean(p.0, -1000.0, 1000.0, fallback.0), clean(p.1, -1000.0, 1000.0, fallback.1))
}

impl BlurFx {
    /// The same settings with every value finite and in range: a hostile file cannot make the
    /// renderer allocate or loop without bound.
    pub fn sanitized(&self) -> BlurFx {
        let d = BlurFx::default();
        BlurFx {
            kind: self.kind,
            mode: self.mode,
            visible: self.visible,
            radius: clean(self.radius, 0.0, MAX_RADIUS, 0.0),
            amount: clean(self.amount, 1.0, 100.0, d.amount),
            distance: clean(self.distance, 0.0, MAX_DISTANCE, 0.0),
            angle: clean(self.angle, -3600.0, 3600.0, 0.0),
            center: clean_point(self.center, d.center),
            ramp: self.ramp,
            start_radius: clean(self.start_radius, 0.0, MAX_RADIUS, 0.0),
            start: clean_point(self.start, d.start),
            end: clean_point(self.end, d.end),
            ease: self.ease,
            focus: clean(self.focus, 0.0, 0.95, 0.0),
            width: clean(self.width, 1.0, MAX_WINDOW, 1.0).round(),
            height: clean(self.height, 1.0, MAX_WINDOW, 1.0).round(),
            boost: clean(self.boost, 0.0, 100.0, 0.0),
            pins: self
                .pins
                .iter()
                .take(MAX_PINS)
                .map(|p| {
                    let (x, y) = clean_point((p.x, p.y), (0.5, 0.5));
                    Pin { x, y, radius: clean(p.radius, 0.0, MAX_RADIUS, 0.0) }
                })
                .collect(),
        }
    }

    /// Whether drawing it changes nothing (hidden, or a zero radius or distance).
    pub fn is_noop(&self) -> bool {
        if !self.visible {
            return true;
        }
        let b = self.sanitized();
        match b.kind {
            BlurKind::Gaussian => b.max_radius() <= 0.0,
            BlurKind::Motion => b.distance <= 0.0,
            BlurKind::LowPass | BlurKind::Lens => b.radius <= 0.0,
            _ => false,
        }
    }

    /// The largest Gaussian radius it blurs with (units): the radius, the start radius if larger on a
    /// ramp, or the largest pin of a Freeform ramp that has pins.
    pub fn max_radius(&self) -> f64 {
        if self.ramp.uses_pins() && !self.pins.is_empty() {
            self.pins.iter().fold(0.0, |m, p| m.max(p.radius))
        } else if self.ramp.has_line() {
            self.radius.max(self.start_radius)
        } else {
            self.radius
        }
    }

    /// How far (units) the blur spreads a shape's pixels past its box, so the layer can grow by
    /// that much and nothing is cut off. Zero for the kinds that only move pixels within the box.
    pub fn reach(&self) -> f64 {
        self.reach_in(0.0, 0.0)
    }

    /// [`BlurFx::reach`] for an object `w` by `h` units: Spin, Zoom and Jagged edges spread by how far
    /// the object's points are swept, so they need its size (0 by 0 measures none of that).
    pub fn reach_in(&self, w: f64, h: f64) -> f64 {
        let b = self.sanitized();
        let (w, h) = (if w.is_finite() { w.max(0.0) } else { 0.0 }, if h.is_finite() { h.max(0.0) } else { 0.0 });
        match b.kind {
            BlurKind::Spin => spin_overshoot(w, h, (b.center.0 * w, b.center.1 * h), b.amount / 100.0 * 0.5) + 2.0,
            BlurKind::Zoom => {
                let (cx, cy) = (b.center.0 * w, b.center.1 * h);
                let far = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)].iter().fold(0.0f64, |m, (x, y)| m.max((x - cx).hypot(y - cy)));
                let k = b.amount / 100.0 * 0.3;
                far * k / (1.0 - k) + 2.0
            }
            BlurKind::Jagged => b.width.max(b.height) + 2.0,
            BlurKind::Smart => 2.0 + b.amount / 25.0,
            BlurKind::Directional => 2.0,
            // Three standard deviations (radius is about two) and a little for the box passes.
            BlurKind::Gaussian => b.max_radius() * 1.5 + 2.0,
            BlurKind::LowPass => b.radius * 1.5 + 2.0,
            // A flat disc reaches exactly its radius.
            BlurKind::Lens => b.radius + 2.0,
            BlurKind::Motion => b.distance / 2.0 + 2.0,
            BlurKind::Soften | BlurKind::Smooth => 2.0,
        }
    }

    /// The settings with every size scaled by `k` (a resize of the object); points are unit-box and
    /// stay. Percent, angle and pixel windows stay as well.
    pub fn scaled(&self, k: f64) -> BlurFx {
        let k = if k.is_finite() && k > 0.0 { k } else { 1.0 };
        let pins = self.pins.iter().map(|p| Pin { radius: p.radius * k, ..*p }).collect();
        BlurFx { radius: self.radius * k, start_radius: self.start_radius * k, distance: self.distance * k, pins, ..self.clone() }.sanitized()
    }
}

impl BlurFx {
    /// The settings as the text kept in plugin data (made safe first).
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.sanitized()).unwrap_or_default()
    }

    /// Settings from plugin-data text, made safe; `None` if it is not valid.
    pub fn from_json(text: &str) -> Option<BlurFx> {
        serde_json::from_str::<BlurFx>(text).ok().map(|b| b.sanitized())
    }
}

/// Reading a node's Blur FX. Writing is a command (`figcraft-engine`), so it is one undo step.
impl Node {
    /// This node's Blur FX settings, if it has any (hidden ones too).
    pub fn blur_fx(&self) -> Option<BlurFx> {
        self.plugin_data.get(PLUGIN_KEY).and_then(|text| BlurFx::from_json(text))
    }

    /// This node's Blur FX if it blurs the layer (not the background), is visible and would change
    /// something: what the renderer draws on the layer.
    pub fn blur_fx_live(&self) -> Option<BlurFx> {
        self.blur_fx().filter(|b| b.mode == BlurMode::Layer && !b.is_noop())
    }

    /// This node's Blur FX if it blurs the background (what lies under the node), is visible and
    /// would change something.
    pub fn blur_fx_backdrop(&self) -> Option<BlurFx> {
        self.blur_fx().filter(|b| b.mode == BlurMode::Background && !b.is_noop())
    }

    /// How far (units) this node's Blur FX spreads its pixels past its box; zero without one (and
    /// for a background blur, which spreads nothing: see [`Node::blur_fx_backdrop_reach`]).
    pub fn blur_fx_reach(&self) -> f64 {
        self.blur_fx_live().map_or(0.0, |b| b.reach_in(self.width, self.height))
    }

    /// How far (units) this node's background blur reads around its box; zero without one.
    pub fn blur_fx_backdrop_reach(&self) -> f64 {
        self.blur_fx_backdrop().map_or(0.0, |b| b.reach_in(self.width, self.height))
    }
}

/// How far (units) the points of a `w` by `h` box land outside it when each is swept `spread`
/// radians either way round `c`.
fn spin_overshoot(w: f64, h: f64, c: (f64, f64), spread: f64) -> f64 {
    const STEPS: usize = 16;
    let mut worst = 0.0f64;
    let mut visit = |x: f64, y: f64| {
        let (dx, dy) = (x - c.0, y - c.1);
        let (r, a0) = (dx.hypot(dy), dy.atan2(dx));
        for i in 0..=4 {
            let a = a0 + spread * (i as f64 / 2.0 - 1.0);
            let (px, py) = (c.0 + r * a.cos(), c.1 + r * a.sin());
            worst = worst.max(-px).max(px - w).max(-py).max(py - h);
        }
    };
    for i in 0..=STEPS {
        let t = i as f64 / STEPS as f64;
        visit(t * w, 0.0);
        visit(t * w, h);
        visit(0.0, t * h);
        visit(w, t * h);
    }
    worst.max(0.0)
}

#[cfg(test)]
#[path = "blur_fx_tests.rs"]
mod tests;
