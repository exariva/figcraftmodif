//! Linked text frames (T33), like CorelDRAW's: two or more text layers connected so the text flows
//! from one into the next. A frame holds as much of the story as fits and the rest goes on in the
//! next one, so no frame has to be too long and a story can be split over columns, pages or boxes.
//!
//! The frames' own texts, end to end, are the story: there is no hidden copy. Each frame records its
//! neighbours in its `plugin_data`; after any edit of a frame (typing, a resize, a change of style)
//! `normalize` calls [`refresh_live`], which merges what the frames hold and cuts it again where each
//! frame is full. Nothing runs for text that is not linked.
//!
//! The pieces: `story` (cutting and joining text with its styles: pure), `chain` (the links),
//! `flow` (the layout and the reflow). Commands: `textflow.link` (a new frame after a frame, or an
//! existing text layer), `textflow.unlink`, `textflow.removeFrame` (its text goes to the others),
//! `textflow.reflow`, `textflow.status`.

mod chain;
mod flow;
mod story;
#[cfg(test)]
mod tests;

use figcraft_doc::{Document, NodeId, Sizing, TextAutoResize};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::{opt_id, req_targets};
use crate::{DocState, Result, Session, bad, spec};

pub use chain::{KEY, chain, read as links_of};
pub use flow::{overflows, refresh_live, reflow};

/// The space between a frame and the new frame made after it.
const GAP: f64 = 24.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "textflow.link",
            "Link text frames",
            "{from, to? (a text layer that is linked to nothing; default: a new frame, as big as `from`, right of it)} → {id (the frame after `from`), frames: [id]}",
            true,
            link_cmd
        ),
        spec!(
            "textflow.unlink",
            "Break text link",
            "{ids? (default: the selection)} (cuts the link after each frame: the text stays where it is, in separate frames)",
            true,
            unlink_cmd
        ),
        spec!(
            "textflow.removeFrame",
            "Remove text frame",
            "{ids? (default: the selection)} (the frame goes and its text flows on in the frames that are left)",
            true,
            remove_cmd
        ),
        spec!("textflow.reflow", "Reflow linked text", "{ids? (default: the selection)} (flows the text across the frames again)", true, reflow_cmd),
        spec!("textflow.status", "Linked text frames", "{ids? (default: the selection)} → [{id, frames: [id], index, overflow}]", false, status_cmd),
    ]
}

// ---------------------------------------------------------------------------------------------
// What the apps use
// ---------------------------------------------------------------------------------------------

/// A frame's place in its chain, for the bar and the connector lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameInfo {
    /// The frames of the chain, first to last.
    pub frames: Vec<NodeId>,
    /// This frame's index in `frames`.
    pub index: usize,
    /// The story is longer than the last frame (only the last frame can overflow).
    pub overflow: bool,
}

/// The chain layer `id` is in, or `None` when it is linked to nothing.
pub fn info(ds: &DocState, id: NodeId) -> Option<FrameInfo> {
    let frames = chain::chain(&ds.doc, id);
    if frames.len() < 2 {
        return None;
    }
    let index = frames.iter().position(|f| *f == id)?;
    let overflow = frames.last().is_some_and(|last| flow::overflows(&ds.doc, *last));
    Some(FrameInfo { frames, index, overflow })
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

fn text_frame(doc: &Document, cmd: &str, id: NodeId) -> Result<()> {
    if doc.node(id).and_then(|n| n.kind.text()).is_none() {
        return Err(bad(cmd, format!("{id} is not a text layer")));
    }
    Ok(())
}

/// Make layer `id` a fixed-size box (a frame of a chain does not resize to its text).
fn make_frame(doc: &mut Document, id: NodeId) -> Result<()> {
    let n = doc.get_mut(id)?;
    n.child_layout.sizing_h = Sizing::Fixed;
    n.child_layout.sizing_v = Sizing::Fixed;
    if let Some(t) = n.kind.text_mut() {
        t.auto_resize = TextAutoResize::None;
    }
    Ok(())
}

/// A new, empty text layer like `from` (style, size, parent), right of it. Returns its id.
fn new_frame_after(doc: &mut Document, cmd: &str, from: NodeId) -> Result<NodeId> {
    let src = doc.get(from)?.clone();
    let parent = src.parent.ok_or_else(|| bad(cmd, "the frame has no parent to put a new frame in"))?;
    let mut copy = src.clone();
    copy.id = doc.alloc_id();
    // Its own text and its own links: a copy of the file link would be a second layer following the file.
    copy.plugin_data.remove(KEY);
    copy.plugin_data.remove("figcraft.textlink");
    copy.transform = src.transform * figcraft_geom::Affine::translate((src.width + GAP, 0.0));
    if let Some(t) = copy.kind.text_mut() {
        t.characters.clear();
        t.runs.clear();
        t.paragraphs.clear();
        t.saved_breaks = None;
        t.saved_size = None;
    }
    let id = copy.id;
    doc.insert(copy, parent, None)?;
    Ok(id)
}

fn link_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "textflow.link";
    let from = opt_id(cmd, p, "from")?.ok_or_else(|| bad(cmd, "pass `from`"))?;
    let to = opt_id(cmd, p, "to")?;
    let doc = s.ds_mut()?.doc_mut();
    text_frame(doc, cmd, from)?;
    let (to, made) = match to {
        Some(t) => {
            text_frame(doc, cmd, t)?;
            if t == from || chain::chain(doc, from).contains(&t) {
                return Err(bad(cmd, "a frame can't follow itself"));
            }
            if chain::chain(doc, t).len() > 1 {
                return Err(bad(cmd, format!("{t} is already linked: break its link first (textflow.unlink)")));
            }
            (t, false)
        }
        None => (new_frame_after(doc, cmd, from)?, true),
    };
    // The story flows from the first frame on: what `to` already holds goes after the story's end.
    let story_before = flow::story_of(doc, &chain::chain(doc, from));
    let extra = flow::story_of(doc, &[to]);
    chain::insert_after(doc, from, to)?;
    make_frame(doc, from)?;
    make_frame(doc, to)?;
    let frames = chain::chain(doc, from);
    let story = if !extra.is_empty() { story::merge(&[story_before, extra]) } else { story_before };
    flow::flow_into(doc, &frames, &story);
    if made {
        s.ds_mut()?.selection = vec![to];
    }
    Ok(json!({"id": to, "frames": frames}))
}

fn unlink_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "textflow.unlink";
    let ids = req_targets(cmd, s, p)?;
    let doc = s.ds_mut()?.doc_mut();
    let mut cut = Vec::new();
    for id in ids {
        if let Some(next) = chain::cut_after(doc, id)? {
            cut.push(id);
            // Each half is its own chain again (or a single frame, which is linked to nothing).
            for half in [chain::chain(doc, id), chain::chain(doc, next)] {
                flow::reflow(doc, &half);
                if half.len() == 1 {
                    chain::update(doc, half[0], |l| *l = chain::Links::default())?;
                }
            }
        }
    }
    if cut.is_empty() {
        return Err(bad(cmd, "no frame with a frame after it"));
    }
    Ok(json!({"cut": cut}))
}

fn remove_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "textflow.removeFrame";
    let ids = req_targets(cmd, s, p)?;
    let doc = s.ds_mut()?.doc_mut();
    let mut removed = Vec::new();
    for id in ids {
        let frames = chain::chain(doc, id);
        if frames.len() < 2 {
            return Err(bad(cmd, format!("{id} is not a linked frame (delete it like any layer)")));
        }
        // The story first: what the frame holds goes on in the others.
        let story = flow::story_of(doc, &frames);
        chain::take_out(doc, id)?;
        let _ = doc.remove(id);
        let rest: Vec<NodeId> = frames.into_iter().filter(|f| *f != id).collect();
        flow::flow_into(doc, &rest, &story);
        if rest.len() == 1 {
            chain::update(doc, rest[0], |l| *l = chain::Links::default())?;
        }
        removed.push(id);
    }
    s.ds_mut()?.selection.retain(|i| !removed.contains(i));
    Ok(json!({"removed": removed}))
}

fn reflow_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = req_targets("textflow.reflow", s, p)?;
    let doc = s.ds_mut()?.doc_mut();
    let mut changed = 0;
    for id in ids {
        let frames = chain::chain(doc, id);
        if flow::reflow(doc, &frames) {
            changed += 1;
        }
    }
    Ok(json!({"changed": changed}))
}

fn status_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = req_targets("textflow.status", s, p)?;
    let ds = s.ds()?;
    let rows: Vec<Value> = ids
        .into_iter()
        .map(|id| match info(ds, id) {
            Some(i) => json!({"id": id, "frames": i.frames, "index": i.index, "overflow": i.overflow}),
            None => json!({"id": id, "frames": [id], "index": 0, "overflow": false}),
        })
        .collect();
    Ok(Value::Array(rows))
}
