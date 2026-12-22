//! The links between linked text frames. Each frame of a chain keeps its neighbours in `plugin_data`
//! (one JSON string), so the chain is saved with the file, copied with its frames and ignored by
//! versions that don't know it. A link counts only when both ends agree (A says "next is B" and B says
//! "previous is A") and both are text layers: a deleted or duplicated frame leaves a chain that ends
//! there, never a broken one.

use std::collections::HashSet;

use figcraft_doc::{Document, Node, NodeId};
use serde_json::{Value, json};

use crate::Result;

/// The `plugin_data` key of a frame's links.
pub const KEY: &str = "figcraft.textflow";
/// A chain longer than this is cut: a guard against a corrupt file's cycle or a runaway.
pub const MAX_FRAMES: usize = 256;

/// A frame's neighbours as it records them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Links {
    pub prev: Option<NodeId>,
    pub next: Option<NodeId>,
}

fn id_json(id: Option<NodeId>) -> Value {
    id.and_then(|i| serde_json::to_value(i).ok()).unwrap_or(Value::Null)
}

fn parse_id(v: Option<&Value>) -> Option<NodeId> {
    let v = v?;
    if v.is_null() { None } else { crate::params::id_of(v).ok() }
}

/// The links recorded on `node`.
pub fn read(node: &Node) -> Option<Links> {
    let v: Value = serde_json::from_str(node.plugin_data.get(KEY)?).ok()?;
    Some(Links { prev: parse_id(v.get("prev")), next: parse_id(v.get("next")) })
}

/// Record `l` on `node` (no links at all: the key goes).
pub fn write(node: &mut Node, l: &Links) {
    if l.prev.is_none() && l.next.is_none() {
        node.plugin_data.remove(KEY);
    } else {
        node.plugin_data.insert(KEY.to_string(), json!({"prev": id_json(l.prev), "next": id_json(l.next)}).to_string());
    }
}

/// Change the links of `id`.
pub fn update(doc: &mut Document, id: NodeId, f: impl FnOnce(&mut Links)) -> Result<()> {
    let node = doc.get_mut(id)?;
    let mut l = read(node).unwrap_or_default();
    f(&mut l);
    write(node, &l);
    Ok(())
}

fn is_text(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|n| n.kind.text().is_some())
}

/// The frame after `id` when both ends agree.
fn next_of(doc: &Document, id: NodeId) -> Option<NodeId> {
    let next = read(doc.node(id)?)?.next?;
    (is_text(doc, next) && read(doc.node(next)?)?.prev == Some(id)).then_some(next)
}

/// The frame before `id` when both ends agree.
fn prev_of(doc: &Document, id: NodeId) -> Option<NodeId> {
    let prev = read(doc.node(id)?)?.prev?;
    (is_text(doc, prev) && read(doc.node(prev)?)?.next == Some(id)).then_some(prev)
}

/// The frames of the chain `id` is in, first to last; just `id` when it is linked to nothing.
pub fn chain(doc: &Document, id: NodeId) -> Vec<NodeId> {
    if doc.node(id).is_none_or(|n| !n.plugin_data.contains_key(KEY)) {
        return vec![id];
    }
    let mut head = id;
    let mut seen: HashSet<NodeId> = HashSet::from([id]);
    while let Some(p) = prev_of(doc, head) {
        if !seen.insert(p) || seen.len() > MAX_FRAMES {
            break;
        }
        head = p;
    }
    let mut out = vec![head];
    while let Some(n) = next_of(doc, *out.last().unwrap_or(&head)) {
        if out.contains(&n) || out.len() >= MAX_FRAMES {
            break;
        }
        out.push(n);
    }
    out
}

/// Put `b` after `a` in the chain `a` is in (and between `a` and what followed it).
pub fn insert_after(doc: &mut Document, a: NodeId, b: NodeId) -> Result<()> {
    let old_next = next_of(doc, a);
    update(doc, a, |l| l.next = Some(b))?;
    update(doc, b, |l| *l = Links { prev: Some(a), next: old_next })?;
    if let Some(n) = old_next {
        update(doc, n, |l| l.prev = Some(b))?;
    }
    Ok(())
}

/// Cut the link between `a` and the frame after it. Returns the frame that followed.
pub fn cut_after(doc: &mut Document, a: NodeId) -> Result<Option<NodeId>> {
    let Some(n) = next_of(doc, a) else { return Ok(None) };
    update(doc, a, |l| l.next = None)?;
    update(doc, n, |l| l.prev = None)?;
    Ok(Some(n))
}

/// Take `id` out of its chain, joining its neighbours. Returns them.
pub fn take_out(doc: &mut Document, id: NodeId) -> Result<(Option<NodeId>, Option<NodeId>)> {
    let (p, n) = (prev_of(doc, id), next_of(doc, id));
    if let Some(p) = p {
        update(doc, p, |l| l.next = n)?;
    }
    if let Some(n) = n {
        update(doc, n, |l| l.prev = p)?;
    }
    update(doc, id, |l| *l = Links::default())?;
    Ok((p, n))
}
