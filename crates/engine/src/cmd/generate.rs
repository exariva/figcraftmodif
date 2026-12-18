//! Generated shapes as commands: action lines, graph paper, speech balloons and common shapes
//! (ported from TraceDraw; the geometry is `figcraft_geom::shapegen`). Each command reads its
//! settings (every one optional, with a default), draws the shape in a box, and makes it a vector
//! layer through `vector.create`, so placing, naming, parents and undo behave as for any layer.
//! Nothing here is a tool: they are menu items and commands, headless like the rest.
//!
//! To add a generator: geometry in `figcraft_geom::shapegen`, then a function here that reads its
//! settings and calls [`make`], and a row in [`specs`] (plus a menu entry in `catalog.rs`).

use figcraft_color::{Color, Paint};
use figcraft_doc::{BoolOp, StrokeAlign, StrokeJoin};
use figcraft_geom::shapegen::action_lines::{self, ActionLines, Ends, Kind, Side};
use figcraft_geom::shapegen::balloon::{self, Balloon, Style};
use figcraft_geom::shapegen::common;
use figcraft_geom::shapegen::graph_paper::{self, GraphPaper};
use figcraft_geom::{BezPath, Point};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::{boolean, color as colour, id_of, num, num_or, string};
use crate::{Result, Session, bad, spec};

/// The largest box a generator draws in, in pixels.
const MAX_BOX: f64 = 100_000.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "shape.actionLines",
            "Action lines",
            "{x?, y?, width? (box, default 400), height? (default 300), kind? (parallel|radial, default radial), lines? (1 to 500, default 48), length? (0 to 100: how much shorter than the longest a line may be, default 70), middle? (0 to 90: radial, the empty middle as a % of the radius, default 30), thickness? (px where a line is widest, 0 draws thin lines, default 8), thicknessVariation? (0 to 100, default 50), ends? (square|pointed|both, default pointed), spacing? (0 to 100: how far a line may stray from even spacing, default 0), angle? (degrees, default 0), oval? (radial lines reach the box's ellipse), from? (right|left|centre: where parallel lines end, default right), seed? (default 1: the same seed draws the same lines), color? (default black), parent?, name?, select? (default true)} makes speed or impact lines as one vector layer → {id}",
            true,
            action_lines_command
        ),
        spec!(
            "shape.graphPaper",
            "Graph paper",
            "{x?, y?, width? (box, default 400), height? (default 300), columns? (1 to 200, default 8), rows? (1 to 200, default 6), radial? (rings and spokes instead of cells), rings? (default 5), spokes? (default 8), stroke? (colour, default grey), weight? (px, default 1), fill? (colour of the cells, default none), parent?, name?, select? (default true)} makes a grid of cells (or rings and spokes) as one vector layer → {id}",
            true,
            graph_paper_command
        ),
        spec!(
            "shape.speechBalloon",
            "Speech balloon",
            "{x?, y?, width? (box, default 240), height? (default 140), style? (speech|thought|shout|caption, default speech), tipX?, tipY? (the page point the tail points at, default below the box), tailWidth? (5 to 100: % of the box's shorter side, default 25), bend? (-100 to 100: how far the tail bows sideways, default 0), fill? (default white), stroke? (default black), weight? (px, default 2), parent?, name?, select? (default true)} makes a balloon with its tail joined to it (a thought cloud has bubbles instead) as one vector layer → {id}",
            true,
            balloon_command
        ),
        spec!(
            "shape.common",
            "Common shape",
            "{shape? (a name from shape.commonList, default hexagon), x?, y?, width? (default 160), height? (default 160), fill? (default the usual shape colour), stroke? (colour, default none), weight? (px, default 1), parent?, name?, select? (default true)} makes a ready-made shape (arrows, flowchart symbols, banners and basic shapes) as one vector layer → {id}",
            true,
            common_command
        ),
        spec!(
            "shape.commonList",
            "List common shapes",
            "{set? (basic|arrows|flowchart|banners)} → {shapes: [{name, label, set}]}: the shapes shape.common makes",
            false,
            common_list
        ),
    ]
}

/// A size from `key`: a positive number up to [`MAX_BOX`], else `default`.
fn size(p: &Value, key: &str, default: f64) -> f64 {
    let v = num_or(p, key, default);
    if v.is_finite() && v > 0.0 { v.min(MAX_BOX) } else { default }
}

/// A percentage setting (0 to 100) as a share (0 to 1).
fn percent(p: &Value, key: &str, default: f64) -> f64 {
    let v = num_or(p, key, default);
    if v.is_finite() { (v / 100.0).clamp(0.0, 1.0) } else { default / 100.0 }
}

/// A count from `key`, held between 1 and `most`.
fn count(p: &Value, key: &str, default: f64, most: f64) -> usize {
    let v = num_or(p, key, default);
    (if v.is_finite() { v } else { default }).clamp(1.0, most) as usize
}

/// A word setting: one of `options` (any case), or `default` when the setting is absent.
fn choice<T: Copy>(cmd: &str, p: &Value, key: &str, options: &[(&str, T)], default: T) -> Result<T> {
    let Some(v) = string(p, key) else { return Ok(default) };
    match options.iter().find(|(name, _)| name.eq_ignore_ascii_case(v.trim())) {
        Some((_, found)) => Ok(*found),
        None => Err(bad(cmd, format!("{key} must be one of: {}", options.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ")))),
    }
}

/// The box's top left: `x`, `y`, else centred on what the view shows.
fn origin(s: &Session, p: &Value, w: f64, h: f64) -> Result<(f64, f64)> {
    let ds = s.ds()?;
    Ok((num(p, "x").unwrap_or_else(|| (ds.view.cx - w / 2.0).round()), num(p, "y").unwrap_or_else(|| (ds.view.cy - h / 2.0).round())))
}

/// How a generated layer is painted: a fill and/or an outline (colour and weight).
struct Look {
    fill: Option<Color>,
    stroke: Option<(Color, f64)>,
}

/// Make `path` (drawn in a box whose top left is the origin) a vector layer with its box at `at`,
/// paint it and select it (unless `select` is false). Returns `{id}`.
fn make(s: &mut Session, cmd: &str, p: &Value, path: &BezPath, at: (f64, f64), name: &str, look: Look) -> Result<Value> {
    if path.elements().is_empty() {
        return Err(bad(cmd, "these settings draw nothing"));
    }
    let mut args =
        json!({"path": path.to_svg(), "x": at.0, "y": at.1, "name": string(p, "name").unwrap_or_else(|| name.to_string()), "select": false});
    if let Some(parent) = p.get("parent") {
        args["parent"] = parent.clone();
    }
    let made = s.execute("vector.create", &args)?;
    let Some(id) = made.get("id").and_then(id_of) else { return Err(bad(cmd, "the layer was not made")) };
    {
        let node = s.doc_mut()?.get_mut(id)?;
        node.fills = look.fill.map(|c| vec![Paint::solid(c)]).unwrap_or_default();
        match look.stroke {
            Some((c, weight)) => {
                node.strokes = vec![Paint::solid(c)];
                node.stroke.weight = weight;
                node.stroke.align = StrokeAlign::Center;
                node.stroke.join = StrokeJoin::Round;
            }
            None => node.strokes.clear(),
        }
    }
    if boolean(p, "select").unwrap_or(true) {
        s.set_selection(vec![id]);
    }
    Ok(json!({"id": id}))
}

fn black() -> Color {
    Color::new(0.0, 0.0, 0.0, 1.0)
}

fn action_lines_command(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "shape.actionLines";
    let (w, h) = (size(p, "width", 400.0), size(p, "height", 300.0));
    let at = origin(s, p, w, h)?;
    let thickness = num_or(p, "thickness", 8.0);
    let thickness = if thickness.is_finite() { thickness.clamp(0.0, MAX_BOX) } else { 8.0 };
    let settings = ActionLines {
        kind: choice(CMD, p, "kind", &[("parallel", Kind::Parallel), ("radial", Kind::Radial)], Kind::Radial)?,
        lines: count(p, "lines", 48.0, action_lines::MAX_LINES as f64),
        length: percent(p, "length", 70.0),
        middle: percent(p, "middle", 30.0).min(0.9),
        thickness,
        thickness_variation: percent(p, "thicknessVariation", 50.0),
        ends: choice(CMD, p, "ends", &[("square", Ends::Square), ("pointed", Ends::Pointed), ("both", Ends::Both)], Ends::Pointed)?,
        spacing: percent(p, "spacing", 0.0),
        angle: num_or(p, "angle", 0.0),
        oval: boolean(p, "oval").unwrap_or(false),
        side: choice(
            CMD,
            p,
            "from",
            &[("right", Side::Right), ("left", Side::Left), ("centre", Side::Centre), ("center", Side::Centre)],
            Side::Right,
        )?,
        seed: num_or(p, "seed", 1.0).max(0.0) as u64,
    };
    let path = action_lines::action_lines(w, h, &settings);
    let paint = colour(p, "color").unwrap_or_else(black);
    // Thin lines are strokes; filled ones are shapes.
    let look = if thickness > 0.0 { Look { fill: Some(paint), stroke: None } } else { Look { fill: None, stroke: Some((paint, 1.0)) } };
    make(s, CMD, p, &path, at, "Action lines", look)
}

fn graph_paper_command(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "shape.graphPaper";
    let (w, h) = (size(p, "width", 400.0), size(p, "height", 300.0));
    let at = origin(s, p, w, h)?;
    let settings = GraphPaper {
        rows: count(p, "rows", 6.0, graph_paper::MAX_DIVISIONS as f64),
        columns: count(p, "columns", 8.0, graph_paper::MAX_DIVISIONS as f64),
        radial: boolean(p, "radial").unwrap_or(false),
        rings: count(p, "rings", 5.0, graph_paper::MAX_DIVISIONS as f64),
        spokes: num_or(p, "spokes", 8.0).clamp(0.0, graph_paper::MAX_DIVISIONS as f64) as usize,
    };
    let path = graph_paper::graph_paper(w, h, &settings);
    let weight = size(p, "weight", 1.0);
    let grey = Color::new(0.55, 0.55, 0.55, 1.0);
    let look = Look { fill: colour(p, "fill"), stroke: Some((colour(p, "stroke").unwrap_or(grey), weight)) };
    make(s, CMD, p, &path, at, "Graph paper", look)
}

fn balloon_command(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "shape.speechBalloon";
    let (w, h) = (size(p, "width", 240.0), size(p, "height", 140.0));
    let at = origin(s, p, w, h)?;
    let style = choice(
        CMD,
        p,
        "style",
        &[("speech", Style::Speech), ("thought", Style::Thought), ("shout", Style::Shout), ("caption", Style::Caption)],
        Style::Speech,
    )?;
    // The tip is a page point; the geometry takes it in the box's own space.
    let tip = Point::new(num(p, "tipX").unwrap_or(at.0 + 0.25 * w) - at.0, num(p, "tipY").unwrap_or(at.1 + 1.5 * h) - at.1);
    let bend = num_or(p, "bend", 0.0);
    let b =
        Balloon { style, tip, tail_width: percent(p, "tailWidth", 25.0), bend: if bend.is_finite() { (bend / 100.0).clamp(-1.0, 1.0) } else { 0.0 } };
    let parts = balloon::balloon(w, h, &b);
    // The tail starts inside the body: their union is the one outline (kept apart if it can't be made).
    let mut path = match &parts.tail {
        Some(tail) => match figcraft_pathops::boolean(&[parts.body.clone(), tail.clone()], BoolOp::Union) {
            Ok(joined) => joined,
            Err(_) => {
                let mut both = parts.body.clone();
                both.extend(tail.iter());
                both
            }
        },
        None => parts.body.clone(),
    };
    for bubble in &parts.bubbles {
        path.extend(bubble.iter());
    }
    let look = Look {
        fill: Some(colour(p, "fill").unwrap_or(Color::new(1.0, 1.0, 1.0, 1.0))),
        stroke: Some((colour(p, "stroke").unwrap_or_else(black), size(p, "weight", 2.0))),
    };
    make(s, CMD, p, &path, at, "Speech balloon", look)
}

fn common_command(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "shape.common";
    let wanted = string(p, "shape").unwrap_or_else(|| "hexagon".to_string());
    let Some(shape) = common::find(wanted.trim()) else {
        return Err(bad(CMD, format!("no common shape called \"{wanted}\"; shape.commonList names them")));
    };
    let (w, h) = (size(p, "width", 160.0), size(p, "height", 160.0));
    let at = origin(s, p, w, h)?;
    let path = shape.path(w, h);
    let look =
        Look { fill: Some(colour(p, "fill").unwrap_or(Color::DEFAULT_SHAPE)), stroke: colour(p, "stroke").map(|c| (c, size(p, "weight", 1.0))) };
    make(s, CMD, p, &path, at, shape.label, look)
}

fn common_list(_: &mut Session, p: &Value) -> Result<Value> {
    let set = string(p, "set").map(|v| v.trim().to_ascii_lowercase());
    if let Some(wanted) = &set
        && !["basic", "arrows", "flowchart", "banners"].contains(&wanted.as_str())
    {
        return Err(bad("shape.commonList", "set must be one of: basic, arrows, flowchart, banners"));
    }
    let shapes: Vec<Value> = common::SHAPES
        .iter()
        .filter(|sh| set.as_deref().is_none_or(|w| w == sh.set.name()))
        .map(|sh| json!({"name": sh.name, "label": sh.label, "set": sh.set.name()}))
        .collect();
    Ok(json!({"shapes": shapes}))
}
