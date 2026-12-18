//! Trim and join as commands: the headless side of the Trim and join tool (see
//! `canvas/tools/trim_join.rs`). Page points are in page units (pixels at 100% zoom). Like the tool,
//! they work on every path and shape on the page, or on the selected layers only when something is
//! selected.

use figcraft_geom::{Point, Rect};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::{boolean, num_or};
use crate::vectoredit::join_ends::{OpenEnd, end_near, ends_along, join_new_ends, join_pairs, open_ends};
use crate::vectoredit::trim_crossings::{MAX_LINE_POINTS, Pick, trim_in_ends};
use crate::{Result, Session, bad, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "vector.trimJoin",
            "Trim and join",
            "{x?, y?, tolerance? (default 4), x2?, y2?, points?, join? (default true), mergeWithin? (default 1)} removes the stretches of paths and shapes between crossings, then joins the open ends that meet (page points): x, y a click; with x2, y2 every stretch that rectangle touches; points [[x, y]...] every stretch that line crosses; join false only trims; ends within mergeWithin of each other become one point → {deleted, joined}",
            true,
            trim_join
        ),
        spec!(
            "vector.joinEnds",
            "Join ends",
            "{ax?, ay?, bx?, by?, points?, tolerance? (default 6), mergeWithin? (default tolerance)} joins open ends of paths (page points): the end near ax, ay with the end near bx, by; or the ends the line points [[x, y]...] passes over, in pairs in the order it reaches them. Ends within mergeWithin of each other become one point halfway between them, others get a straight segment; ends of two layers make one layer → {joined}",
            true,
            join_ends
        ),
    ]
}

/// The line `points` [[x, y]...] of the params, if given.
fn line_of(p: &Value) -> Option<Vec<Point>> {
    let pts = p.get("points").and_then(Value::as_array)?;
    Some(
        pts.iter()
            .filter_map(|q| {
                let q = q.as_array()?;
                Some(Point::new(q.first()?.as_f64()?, q.get(1)?.as_f64()?))
            })
            .take(MAX_LINE_POINTS)
            .collect(),
    )
}

fn scope_of(s: &Session) -> Result<(figcraft_doc::NodeId, Vec<figcraft_doc::NodeId>)> {
    let ds = s.ds()?;
    Ok((ds.page, ds.selection.clone()))
}

fn trim_join(s: &mut Session, p: &Value) -> Result<Value> {
    let pick = if let Some(line) = line_of(p) {
        Pick::Line(line)
    } else {
        let a = Point::new(num_or(p, "x", 0.0), num_or(p, "y", 0.0));
        if p.get("x2").is_some() {
            Pick::Rect(Rect::from_points(a, Point::new(num_or(p, "x2", a.x), num_or(p, "y2", a.y))))
        } else {
            Pick::Click { at: a, tol: num_or(p, "tolerance", 4.0).max(0.0) }
        }
    };
    let (page, scope) = scope_of(s)?;
    let trimmed = trim_in_ends(s.doc_mut()?, page, &pick, &scope)?;
    let joined = if boolean(p, "join").unwrap_or(true) && !trimmed.ends.is_empty() {
        join_new_ends(s.doc_mut()?, page, &scope, &trimmed.ends, num_or(p, "mergeWithin", 1.0).max(0.0))?
    } else {
        0
    };
    Ok(json!({"deleted": trimmed.stretches, "joined": joined}))
}

fn join_ends(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "vector.joinEnds";
    let tol = num_or(p, "tolerance", 6.0).max(0.0);
    let merge = num_or(p, "mergeWithin", tol).max(0.0);
    let (page, scope) = scope_of(s)?;
    let pairs: Vec<(OpenEnd, OpenEnd)> = if let Some(line) = line_of(p) {
        let ends = open_ends(s.doc()?, page, &scope, None);
        ends_along(&ends, &line, tol).chunks_exact(2).map(|c| (c[0], c[1])).collect()
    } else {
        let a = end_near(s.doc()?, page, &scope, Point::new(num_or(p, "ax", 0.0), num_or(p, "ay", 0.0)), tol);
        let b = end_near(s.doc()?, page, &scope, Point::new(num_or(p, "bx", 0.0), num_or(p, "by", 0.0)), tol);
        match (a, b) {
            (Some(a), Some(b)) => vec![(a, b)],
            _ => Vec::new(),
        }
    };
    if pairs.is_empty() {
        return Err(bad(CMD, "there are no open ends to join there (give ax, ay and bx, by, or a line of points over two ends)"));
    }
    let joined = join_pairs(s.doc_mut()?, &pairs, merge)?;
    Ok(json!({"joined": joined}))
}
