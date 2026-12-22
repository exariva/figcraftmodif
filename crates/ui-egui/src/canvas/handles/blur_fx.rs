//! The Blur tool's handles (task T30): while the Blur tool is chosen and the one selected object
//! has a Blur FX, its points stay on the canvas to drag after the tool's own drag is over: a ramp's
//! start (hollow) and end (filled), the centre of a Spin or Zoom, and the pins of a Freeform ramp.
//! A drag moves the point through `blurFx.set` inside one interaction (`handles.rs` opens it and
//! commits it, and Escape or Undo ends it), so it is one undo step.
//!
//! A child of `handles.rs`, which has the unit-box to screen conversions and the drag state.

use egui::{Color32, Painter, Pos2, Stroke};
use figcraft_doc::NodeId;
use figcraft_doc::blur_fx::{BlurFx, BlurKind, RampMode};
use serde_json::json;

use super::{screen_to_unit, unit_to_screen};
use crate::FigApp;

/// Which setting a handle moves: the ramp's start, its end, a spin or zoom centre, or (from
/// [`PIN0`]) the pin `which - PIN0`.
pub(super) const START: usize = 0;
pub(super) const END: usize = 1;
pub(super) const CENTER: usize = 2;
pub(super) const PIN0: usize = 3;

/// How near (screen points) the pointer must be to take a handle.
const GRAB: f32 = 8.0;

/// The selected object and its Blur FX, while the Blur tool is chosen and it is visible.
fn target(app: &FigApp) -> Option<(NodeId, BlurFx)> {
    if app.session.tool.tool != figcraft_engine::ToolId::Blur {
        return None;
    }
    let sel = app.session.selection();
    let [id] = sel.as_slice() else { return None };
    let b = app.session.doc().ok()?.node(*id)?.blur_fx()?;
    b.visible.then_some((*id, b))
}

/// The handles of `b` that have a place on the object: (which, screen point).
fn handles(app: &FigApp, id: NodeId, b: &BlurFx) -> Vec<(usize, Pos2)> {
    let mut out = Vec::new();
    let mut add = |which: usize, u: (f64, f64)| {
        if let Some(p) = unit_to_screen(app, id, u) {
            out.push((which, p));
        }
    };
    if b.kind.uses_ramp() {
        if b.ramp.has_line() {
            add(START, b.start);
            add(END, b.end);
        } else if b.ramp.uses_pins() {
            for (i, p) in b.pins.iter().enumerate() {
                add(PIN0 + i, (p.x, p.y));
            }
        }
    }
    if b.kind.uses_center() {
        add(CENTER, b.center);
    }
    out
}

/// Draw the handles; false when there are none to show (the other handles go on).
pub(super) fn draw(app: &FigApp, painter: &Painter) -> bool {
    let Some((id, b)) = target(app) else { return false };
    let pts = handles(app, id, &b);
    if pts.is_empty() {
        return false;
    }
    let accent = crate::theme::canvas_accent(painter.ctx());
    let at = |which: usize| pts.iter().find(|(w, _)| *w == which).map(|(_, p)| *p);
    if b.kind.uses_ramp()
        && b.ramp.has_line()
        && let (Some(a), Some(z)) = (at(START), at(END))
    {
        painter.line_segment([a, z], Stroke::new(2.0, Color32::WHITE));
        painter.line_segment([a, z], Stroke::new(1.0, Color32::from_black_alpha(120)));
        let reach = (z - a).length();
        let ring = |r: f32| {
            painter.circle_stroke(a, r, Stroke::new(2.0, Color32::WHITE));
            painter.circle_stroke(a, r, Stroke::new(1.0, accent));
        };
        match b.ramp {
            RampMode::Radial => {
                ring(reach);
                ring(reach * b.focus as f32);
            }
            RampMode::Tilt if reach > 1.0 => {
                let n = (z - a) / reach;
                let side = egui::vec2(-n.y, n.x) * 4000.0;
                for k in [-1.0_f32, 1.0, -b.focus as f32, b.focus as f32] {
                    let c = a + (z - a) * k;
                    painter.line_segment([c - side, c + side], Stroke::new(1.0, accent.gamma_multiply(0.7)));
                }
            }
            RampMode::Diamond if reach > 1.0 => {
                // Corners on the line and across it.
                let n = (z - a) / reach;
                let m = egui::vec2(-n.y, n.x);
                let corners = [a + n * reach, a + m * reach, a - n * reach, a - m * reach, a + n * reach];
                painter.add(egui::Shape::line(corners.to_vec(), Stroke::new(1.0, accent.gamma_multiply(0.8))));
            }
            _ => {}
        }
    }
    for (which, p) in &pts {
        match *which {
            // The start is hollow (the sharp side), the end filled.
            START => {
                painter.circle_filled(*p, 5.0, Color32::WHITE);
                painter.circle_stroke(*p, 5.0, Stroke::new(1.5, accent));
            }
            END => {
                painter.circle_filled(*p, 5.0, accent);
                painter.circle_stroke(*p, 5.0, Stroke::new(1.5, Color32::WHITE));
            }
            CENTER => {
                painter.circle_stroke(*p, 7.0, Stroke::new(2.0, Color32::WHITE));
                painter.circle_stroke(*p, 7.0, Stroke::new(1.0, accent));
                painter.circle_filled(*p, 2.5, accent);
            }
            _ => {
                painter.circle_filled(*p, 5.0, accent);
                painter.circle_stroke(*p, 5.0, Stroke::new(1.5, Color32::WHITE));
            }
        }
    }
    true
}

/// The handle under `pos`: the object and which handle.
pub(super) fn hit(app: &FigApp, pos: Pos2) -> Option<(NodeId, usize)> {
    let (id, b) = target(app)?;
    handles(app, id, &b).into_iter().find(|(_, p)| (*p - pos).length() <= GRAB).map(|(which, _)| (id, which))
}

/// Move handle `which` of `id`'s Blur FX to the pointer at `pos`.
pub(super) fn drag(app: &mut FigApp, id: NodeId, which: usize, pos: Pos2) {
    let Some(u) = screen_to_unit(app, id, pos) else { return };
    let Some(b) = app.session.doc().ok().and_then(|d| d.node(id)).and_then(|n| n.blur_fx()) else { return };
    let point = json!([u.0, u.1]);
    let params = match which {
        START => json!({"ids": [id], "start": point}),
        END => json!({"ids": [id], "end": point}),
        CENTER if b.kind != BlurKind::Gaussian => json!({"ids": [id], "center": point}),
        w if w >= PIN0 => {
            let mut pins = b.pins.clone();
            let Some(p) = pins.get_mut(w - PIN0) else { return };
            (p.x, p.y) = u;
            json!({"ids": [id], "pins": pins})
        }
        _ => return,
    };
    let _ = app.session.execute("blurFx.set", &params);
}
