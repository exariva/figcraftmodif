//! Flowing a story across the frames of a chain: cut it where each frame is full. Each frame holds
//! its own part of the text as an ordinary text layer (so it renders, exports and undoes like any
//! other); the frames end to end are the story. [`reflow`] merges what the frames hold, lays the
//! story out frame by frame (each at its own width and height) and writes back only what changed.

use std::collections::BTreeSet;
use std::collections::HashSet;

use figcraft_doc::{Document, NodeId, TextAutoResize, TextData};

use super::chain::{self, KEY};
use super::story::{self, Piece};

/// A line counts as fitting when it is at most this far past the bottom of the frame (px).
const EPS: f64 = 0.5;

fn piece_of(t: &TextData) -> Piece {
    Piece { characters: t.characters.clone(), runs: t.runs.clone(), paragraphs: t.paragraphs.clone() }
}

/// `t` (its style, alignment …) holding `p`.
fn with_piece(t: &TextData, p: &Piece) -> TextData {
    let mut td = t.clone();
    td.characters = p.characters.clone();
    td.runs = p.runs.clone();
    td.paragraphs = p.paragraphs.clone();
    // Sizes and line breaks saved from a file describe the text that was in it.
    td.saved_breaks = None;
    td.saved_size = None;
    td
}

/// A first guess at how many characters a frame of this size holds: generous, so one layout of that
/// much text usually finds the end of the frame. A bad guess costs another round, not a wrong cut.
fn estimate(t: &TextData, w: f64, h: f64) -> usize {
    let size = t.style.font_size.max(1.0);
    let lines = (h / size).ceil().max(1.0) + 2.0;
    let per_line = (w / (size * 0.25)).ceil().max(1.0) + 10.0;
    let n = lines * per_line;
    if n.is_finite() { (n as usize).clamp(256, 200_000) } else { 256 }
}

/// Where the frame `id` ends when the story is laid into it from `from`: the character index of the
/// first line that no longer fits (or `total` when everything left fits).
fn fit(doc: &Document, id: NodeId, story: &Piece, from: usize, total: usize) -> usize {
    let Some(node) = doc.node(id) else { return from };
    let Some(t) = node.kind.text() else { return from };
    let (w, h) = (node.width, node.height);
    let mut want = estimate(t, w, h);
    loop {
        let to = from.saturating_add(want).min(total);
        let part = story::slice(story, from, to);
        let lay = figcraft_text::layout(&with_piece(t, &part), Some(w), None);
        let whole = to >= total;
        // The last line of a text cut short may be cut in the middle: it is never counted.
        let usable = if whole { lay.lines.len() } else { lay.lines.len().saturating_sub(1) };
        let top = lay.lines.first().map_or(0.0, |l| l.top);
        let fitting = lay.lines.iter().take(usable).take_while(|l| l.top + l.height - top <= h + EPS).count();
        if whole || fitting < usable {
            return from + lay.lines.get(fitting).map_or(part.len(), |l| l.char_start);
        }
        // Every line looked at fits and there is more text: look further.
        want = want.saturating_mul(2);
    }
}

/// The `(from, to)` character range of the story each frame holds. The last frame takes the rest.
fn distribute(doc: &Document, frames: &[NodeId], story: &Piece) -> Vec<(usize, usize)> {
    let total = story.len();
    let mut at = 0;
    let mut out = Vec::with_capacity(frames.len());
    for (i, id) in frames.iter().enumerate() {
        if i + 1 == frames.len() {
            out.push((at, total));
            break;
        }
        let end = fit(doc, *id, story, at, total).clamp(at, total);
        out.push((at, end));
        at = end;
    }
    out
}

/// The story the frames hold, end to end.
pub fn story_of(doc: &Document, frames: &[NodeId]) -> Piece {
    let parts: Vec<Piece> = frames.iter().filter_map(|id| doc.node(*id)?.kind.text().map(piece_of)).collect();
    story::merge(&parts)
}

/// Lay `story` into `frames` (in order). Returns whether any frame changed.
pub fn flow_into(doc: &mut Document, frames: &[NodeId], story: &Piece) -> bool {
    if frames.is_empty() {
        return false;
    }
    let cuts = distribute(doc, frames, story);
    let mut changed = false;
    for (id, (a, b)) in frames.iter().zip(&cuts) {
        let part = story::slice(story, *a, *b);
        if doc.node(*id).and_then(|n| n.kind.text()).is_some_and(|t| piece_of(t) == part) {
            continue;
        }
        if let Some(t) = doc.node_mut(*id).and_then(|n| n.kind.text_mut()) {
            t.characters = part.characters;
            t.runs = part.runs;
            t.paragraphs = part.paragraphs;
            t.saved_breaks = None;
            t.saved_size = None;
            changed = true;
        }
    }
    // Frames are boxes of a fixed size. The last one hides what does not fit (shown with an ellipsis)
    // while the story overflows it, and shows everything otherwise.
    let last = frames.last().copied();
    for id in frames {
        let want = if Some(*id) == last && overflows(doc, *id) { TextAutoResize::Truncate } else { TextAutoResize::None };
        if let Some(t) = doc.node_mut(*id).and_then(|n| n.kind.text_mut())
            && t.auto_resize != want
        {
            t.auto_resize = want;
            changed = true;
        }
    }
    changed
}

/// Flow what `frames` hold across them again (after an edit or a resize). Returns whether anything
/// changed.
pub fn reflow(doc: &mut Document, frames: &[NodeId]) -> bool {
    if frames.len() < 2 {
        return false;
    }
    let story = story_of(doc, frames);
    flow_into(doc, frames, &story)
}

/// Whether the text of a frame is longer than the frame: for the last frame of a chain, the story
/// overflows.
pub fn overflows(doc: &Document, id: NodeId) -> bool {
    let Some(n) = doc.node(id) else { return false };
    let Some(t) = n.kind.text() else { return false };
    // Measured without truncation: the layout of a frame set to truncate would cut itself to fit.
    let mut open = t.clone();
    open.auto_resize = TextAutoResize::None;
    figcraft_text::layout_cached(&open, Some(n.width), None).height > n.height + EPS
}

/// The chains among the touched frames, reflowed: what `normalize` calls after an edit. Only a frame
/// whose text, size or links changed since `before` starts a reflow, so moving a frame costs nothing.
/// Returns whether any layer changed.
pub fn refresh_live(doc: &mut Document, before: &Document, touched: &BTreeSet<NodeId>) -> bool {
    let mut done: HashSet<NodeId> = HashSet::new();
    let mut any = false;
    for id in touched.iter().copied() {
        let Some(n) = doc.node(id) else { continue };
        if n.plugin_data.is_empty() || !n.plugin_data.contains_key(KEY) || n.kind.text().is_none() || done.contains(&id) {
            continue;
        }
        let same_as_before = before.node(id).is_some_and(|b| {
            b.kind.text() == n.kind.text() && b.width == n.width && b.height == n.height && b.plugin_data.get(KEY) == n.plugin_data.get(KEY)
        });
        if same_as_before {
            continue;
        }
        let frames = chain::chain(doc, id);
        done.extend(frames.iter().copied());
        any |= reflow(doc, &frames);
    }
    any
}
