//! Text files (.txt, .md) linked to text layers (T28).
//!
//! `text.importFile` places a file as a text layer and, when it has a path, links the layer to it. The
//! file is never written. When it changes on disk the layer is not touched: its state turns to
//! "changed" and the person presses Update (`text.updateFromFile`, one undo step). Markdown files can
//! be shown formatted (headings, bold, lists, links …) or as their source (`text.linkMode`).
//!
//! The pieces, each in its own file and testable alone:
//! - `decode`: bytes to text (byte order marks, UTF-16, binary refused, size cap), and the fingerprint
//!   that tells a changed file from a touched one;
//! - `markdown`: a Markdown subset to characters, runs and list paragraphs;
//! - `model`: the link record kept in the layer's `plugin_data`;
//! - `disk`: what the files look like now, per path; the only code that touches files;
//! - `state`: record + disk + characters to a [`State`];
//! - `index`: which layers are linked, found by one scan per document revision.
//!
//! What the apps use: [`watch_paths`] (files to watch), [`refresh`] (look at them), [`info`] and
//! [`on_page`] (what to show), and the commands below. No other part of the engine knows of this.

mod decode;
mod disk;
mod index;
mod markdown;
mod model;
mod state;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use figcraft_doc::{Document, NodeId, TextStyle};
use serde_json::{Value, json};

use super::{CommandSpec, find_command};
use crate::file_access::{self, Access};
use crate::params::{get, num, num_or, opt_id, req_targets, string};
use crate::{DocState, Result, Session, bad, spec};

pub use decode::MAX_BYTES;
pub use index::Entry;
pub use model::{Link, Mode};
pub use state::State;

/// The width a placed text file takes (a fixed width: the text wraps and the height follows).
pub const PLACED_WIDTH: f64 = 320.0;

/// The `plugin_data` key that marks a text box of the Universal text box tool (T32): such a box stays
/// when it is empty, waiting for the file, and shows its "Import file" bar.
pub const BOX_KEY: &str = "figcraft.textbox";

/// Whether layer `id` is a text box of the Universal text box tool.
pub fn is_text_box(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|n| n.plugin_data.contains_key(BOX_KEY))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "text.importFile",
            "Place text file",
            "{path | data (base64) | text, name? (with data or text: the file's name, which decides Markdown), target? (a text layer that is already there: it takes the file and keeps its size and place), x?, y?, width? (default 320), parent?, link? (default true with a path), mode? (formatted|source; formatted only for Markdown, which is its default), select? (default true)} → {id, name, linked, mode, lossy}",
            true,
            import_file
        ),
        spec!(
            "text.updateFromFile",
            "Update text from file",
            "{ids? (linked text layers or what holds them; default: the selection, or every linked layer when nothing is selected)} → {updated: [id], errors: [{id, error}]}",
            true,
            update_from_file
        ),
        spec!("text.relinkFile", "Relink text file", "{ids?, path} (points the layers at another file and takes its text)", true, relink_file),
        spec!("text.unlinkFile", "Unlink text file", "{ids?} (the layers keep their text)", true, unlink_file),
        spec!(
            "text.linkMode",
            "Show linked text as",
            "{ids?, mode? (formatted|source; default: the other one)} (Markdown: styled text or its source)",
            true,
            link_mode
        ),
        spec!(
            "textlink.status",
            "Linked text files",
            "{ids?, look? (default true: look at the files now)} → [{id, name, path, state (unknown|current|changed|missing|unreadable), editedHere?, reason?, mode, markdown}]",
            false,
            status_cmd
        ),
        spec!("textlink.refresh", "Check linked text files", "{} → {linked, changed, missing}", false, refresh_cmd),
        // The app opens a file picker for this one (`menus::invoke`); here it only says so.
        spec!("file.placeText", "Place text file", "{}", false, place_text_ui_only),
    ]
}

// ---------------------------------------------------------------------------------------------
// What the apps use
// ---------------------------------------------------------------------------------------------

/// A linked layer, as the panel and the badge show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub link: Link,
    pub state: State,
    /// The file's name.
    pub name: String,
}

/// What layer `id` of `ds` shows of its link, from the last look at its file (no file is touched).
pub fn info(ds: &DocState, id: NodeId) -> Option<Info> {
    let node = ds.doc.node(id)?;
    let text = node.kind.text()?;
    let link = model::read(node)?;
    let dir = doc_dir(ds);
    let state = state::classify(&link, disk::last_seen(&link, dir.as_deref()).as_ref(), &text.characters);
    Some(Info { name: link.file_name(), link, state })
}

/// The linked layers of `ds` whose file changed on disk (all pages), for the "Update" button.
pub fn changed(ds: &DocState) -> Vec<NodeId> {
    index::links(ds).iter().filter(|e| matches!(info(ds, e.id).map(|i| i.state), Some(State::Changed { .. }))).map(|e| e.id).collect()
}

/// The linked layers on `ds`' current page with their states (for the badges drawn over the canvas).
pub fn on_page(ds: &DocState) -> Vec<(NodeId, State)> {
    let entries = index::links(ds);
    if entries.is_empty() {
        return Vec::new();
    }
    entries.iter().filter(|e| ds.doc.page_of(e.id) == Some(ds.page)).filter_map(|e| info(ds, e.id).map(|i| (e.id, i.state))).collect()
}

/// Every file the open documents' links may be at: what a file watcher should watch. Empty when
/// nothing is linked (the usual case), at the cost of one map lookup per document.
pub fn watch_paths(s: &Session) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for ds in &s.docs {
        let entries = index::links(ds);
        if entries.is_empty() {
            continue;
        }
        let dir = doc_dir(ds);
        for e in entries.iter() {
            out.extend(e.link.candidates(dir.as_deref()));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// What [`refresh`] found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub linked: usize,
    pub changed: usize,
    pub missing: usize,
    /// Layers whose file had not been looked at before this look.
    pub unknown_before: usize,
}

/// Look at the files of every linked layer of the open documents (one `stat` each, and a read only
/// where the file changed since the last look). Nothing in a document changes.
pub fn refresh(s: &Session) -> Summary {
    let mut sum = Summary::default();
    for ds in &s.docs {
        let entries = index::links(ds);
        let dir = doc_dir(ds);
        for e in entries.iter() {
            sum.linked += 1;
            if disk::last_seen(&e.link, dir.as_deref()).is_none() {
                sum.unknown_before += 1;
            }
            let _ = disk::resolve(&e.link, dir.as_deref());
            match info(ds, e.id).map(|i| i.state) {
                Some(State::Changed { .. }) => sum.changed += 1,
                Some(State::Missing | State::Unreadable(_)) => sum.missing += 1,
                _ => {}
            }
        }
    }
    sum
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

/// What a file watcher does each frame for the links: look at the files when the disk changed or when
/// some have never been looked at (a document just opened, a layer just pasted). Returns whether what
/// the layers show may have changed, so the app should repaint. Without links it is a lookup per
/// document and nothing else.
pub fn poll(s: &Session, disk_changed: bool) -> bool {
    let unseen = s.docs.iter().any(|ds| {
        let dir = doc_dir(ds);
        index::links(ds).iter().any(|e| disk::last_seen(&e.link, dir.as_deref()).is_none())
    });
    (disk_changed || unseen) && refresh(s).linked > 0
}

fn import_file(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "text.importFile";
    // The file: a path (linkable), base64 data (a browser: nothing to link) or plain text.
    let (bytes, name, path, stamp) = if let Some(path) = string(p, "path") {
        let path = PathBuf::from(path);
        let stamp = model::StampRec::of(&file_access::stamp(&path)?);
        let bytes = file_access::read_capped(&path, MAX_BYTES)?;
        let name = string(p, "name").unwrap_or_else(|| file_name(&path));
        (bytes, name, Some(path), Some(stamp))
    } else if let Some(b64) = string(p, "data") {
        use base64::Engine as _;
        let b64 = b64.split_once(',').map(|(_, d)| d.to_string()).unwrap_or(b64);
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| bad(cmd, format!("`data`: {e}")))?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(bad(cmd, format!("the file is more than {} KB, more than a text layer takes", MAX_BYTES / 1024)));
        }
        (bytes, string(p, "name").unwrap_or_else(|| "Text".into()), None, None)
    } else if let Some(text) = string(p, "text") {
        (text.into_bytes(), string(p, "name").unwrap_or_else(|| "Text".into()), None, None)
    } else {
        return Err(bad(cmd, "pass `path`, `data` (base64) or `text`"));
    };
    let decoded = decode::decode(&bytes).map_err(|r| bad(cmd, format!("{name}: {}", r.message())))?;
    let markdown = model::is_markdown(Path::new(&name));
    let mode = match string(p, "mode") {
        Some(m) => Mode::parse(&m).ok_or_else(|| bad(cmd, "mode: formatted|source"))?,
        None => Mode::Formatted,
    };
    let mode = if markdown { mode } else { Mode::Source };
    let linking = path.is_some() && crate::params::boolean(p, "link").unwrap_or(true);

    let id = if let Some(target) = opt_id(cmd, p, "target")? {
        // A text box that is already there takes the file and keeps its size and place. Ending its
        // edit first: a marked box stays when empty.
        if s.ds()?.doc.node(target).and_then(|n| n.kind.text()).is_none() {
            return Err(bad(cmd, format!("{target} is not a text layer")));
        }
        crate::textedit::end(s)?;
        target
    } else {
    // The layer, made the way `text.create` makes one (name, place, readable fill, undo, selection),
    // empty: its text comes in below, once, in its own style.
    let width = num_or(p, "width", PLACED_WIDTH);
    // Without a place: in the middle of the view (inside a parent: its corner).
    let (cx, cy) = s.ds().map(|ds| (ds.view.cx, ds.view.cy)).unwrap_or_default();
    let inside = get(p, "parent").is_some();
    let x = num(p, "x").unwrap_or(if inside { 0.0 } else { (cx - width / 2.0).round() });
    let y = num(p, "y").unwrap_or(if inside { 0.0 } else { (cy - 60.0).round() });
    let mut params = json!({"text": "", "name": name, "x": x, "y": y, "width": width});
    if let Some(o) = params.as_object_mut() {
        if let Some(v) = get(p, "parent") {
            o.insert("parent".into(), v.clone());
        }
        if let Some(v) = crate::params::boolean(p, "select") {
            o.insert("select".into(), json!(v));
        }
    }
    let create = find_command("text.create").ok_or_else(|| bad(cmd, "text.create is not available"))?;
    let made = (create.run)(s, &params)?;
    opt_id(cmd, &made, "id")?.ok_or_else(|| bad(cmd, "the text layer was not made"))?
    };

    let dir = doc_dir(s.ds()?);
    let doc = s.ds_mut()?.doc_mut();
    let base = base_style(doc, id)?;
    let local = set_content(doc, id, render(mode, decoded.text, &base))?;
    if let (true, Some(path), Some(stamp)) = (linking, path.as_ref(), stamp) {
        let link = Link {
            path: path.to_string_lossy().into_owned(),
            rel: model::relative(dir.as_deref(), path),
            stamp,
            hash: decode::fingerprint(&bytes),
            local,
            mode,
        };
        model::write(doc.get_mut(id)?, &link);
        disk::probe(path);
    }
    Ok(json!({"id": id, "name": name, "linked": linking, "mode": mode.name(), "lossy": decoded.lossy}))
}

fn update_from_file(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "text.updateFromFile";
    let ids = targets(cmd, s, p)?;
    sync_all(cmd, s, &ids, None, None)
}

fn relink_file(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "text.relinkFile";
    let path = PathBuf::from(string(p, "path").ok_or_else(|| bad(cmd, "pass `path`"))?);
    file_access::allow(&path, Access::Read)?;
    let ids = targets(cmd, s, p)?;
    sync_all(cmd, s, &ids, Some(&path), None)
}

fn place_text_ui_only(_: &mut Session, _: &Value) -> Result<Value> {
    Err(bad("file.placeText", "opens a file picker in the app; to place a file by command use text.importFile with a `path`"))
}

fn link_mode(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "text.linkMode";
    let ids = targets(cmd, s, p)?;
    let mode = match string(p, "mode") {
        Some(m) => Mode::parse(&m).ok_or_else(|| bad(cmd, "mode: formatted|source"))?,
        // No mode asked: the other one than the first layer shows.
        None => {
            let first = ids.first().and_then(|id| s.ds().ok().and_then(|ds| info(ds, *id)));
            match first.map(|i| i.link.mode) {
                Some(Mode::Formatted) => Mode::Source,
                _ => Mode::Formatted,
            }
        }
    };
    sync_all(cmd, s, &ids, None, Some(mode))
}

fn unlink_file(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "text.unlinkFile";
    let ids = targets(cmd, s, p)?;
    let doc = s.ds_mut()?.doc_mut();
    let mut unlinked = Vec::new();
    for id in ids {
        if model::clear(doc.get_mut(id)?) {
            unlinked.push(id);
        }
    }
    Ok(json!({"unlinked": unlinked}))
}

fn status_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = targets("textlink.status", s, p).unwrap_or_default();
    let look = crate::params::boolean(p, "look").unwrap_or(true);
    let ds = s.ds()?;
    let dir = doc_dir(ds);
    let mut out = Vec::new();
    for id in ids {
        let Some(i) = info(ds, id) else { continue };
        if look {
            let _ = disk::resolve(&i.link, dir.as_deref());
        }
        // Looked at above: ask again for the state it gives now.
        let Some(i) = info(ds, id) else { continue };
        let mut row = json!({"id": id, "name": i.name, "path": i.link.path, "state": i.state.name(), "mode": i.link.mode.name(), "markdown": i.link.is_markdown()});
        match (&i.state, row.as_object_mut()) {
            (State::Changed { edited_here }, Some(o)) => {
                o.insert("editedHere".into(), json!(edited_here));
            }
            (State::Unreadable(why), Some(o)) => {
                o.insert("reason".into(), json!(why));
            }
            _ => {}
        }
        out.push(row);
    }
    Ok(Value::Array(out))
}

fn refresh_cmd(s: &mut Session, _: &Value) -> Result<Value> {
    let sum = refresh(s);
    Ok(json!({"linked": sum.linked, "changed": sum.changed, "missing": sum.missing}))
}

// ---------------------------------------------------------------------------------------------
// Behind the commands
// ---------------------------------------------------------------------------------------------

/// Update, relink or re-mode each of `ids`, in one undo step. A layer that can't (its file is gone,
/// binary, too big) stays as it is and is named in `errors`; if none could, the command fails.
fn sync_all(cmd: &str, s: &mut Session, ids: &[NodeId], path: Option<&Path>, mode: Option<Mode>) -> Result<Value> {
    if s.ds()?.text_edit.is_some() {
        return Err(bad(cmd, "finish editing the text first"));
    }
    let dir = doc_dir(s.ds()?);
    let doc = s.ds_mut()?.doc_mut();
    let (mut updated, mut errors, mut lossy) = (Vec::new(), Vec::new(), false);
    for id in ids {
        match sync_one(cmd, doc, *id, dir.as_deref(), path, mode) {
            Ok(l) => {
                updated.push(*id);
                lossy |= l;
            }
            Err(e) => errors.push(json!({"id": id, "error": e.to_string()})),
        }
    }
    if updated.is_empty()
        && let Some(first) = errors.first()
    {
        return Err(bad(cmd, first["error"].as_str().unwrap_or("the file could not be read").to_string()));
    }
    Ok(json!({"updated": updated, "errors": errors, "lossy": lossy}))
}

/// Take the file's text into layer `id` and record what was taken. `path` and `mode` override the
/// link's own (relink, the mode switch). Returns whether some bytes were not text and were replaced.
fn sync_one(cmd: &str, doc: &mut Document, id: NodeId, dir: Option<&Path>, path: Option<&Path>, mode: Option<Mode>) -> Result<bool> {
    let old = doc.node(id).and_then(model::read).ok_or_else(|| bad(cmd, format!("{id} is not a linked text layer")))?;
    let base = base_style(doc, id)?;
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => disk::resolve(&old, dir).map(|(p, _)| p).ok_or_else(|| bad(cmd, format!("{}: file not found", old.path)))?,
    };
    // The stamp is taken before the read: a file saved during it shows as changed on the next look.
    let stamp = model::StampRec::of(&file_access::stamp(&path)?);
    let bytes = file_access::read_capped(&path, MAX_BYTES)?;
    let decoded = decode::decode(&bytes).map_err(|r| bad(cmd, format!("{}: {}", path.display(), r.message())))?;
    let mode = if model::is_markdown(&path) { mode.unwrap_or(old.mode) } else { Mode::Source };
    let local = set_content(doc, id, render(mode, decoded.text, &base))?;
    let link =
        Link { path: path.to_string_lossy().into_owned(), rel: model::relative(dir, &path), stamp, hash: decode::fingerprint(&bytes), local, mode };
    model::write(doc.get_mut(id)?, &link);
    disk::probe(&path);
    Ok(decoded.lossy)
}

/// `text` as the layer holds it in `mode`.
fn render(mode: Mode, text: String, base: &TextStyle) -> markdown::Rendered {
    match mode {
        Mode::Formatted => markdown::render(&text, base),
        Mode::Source => markdown::Rendered { characters: text, ..markdown::Rendered::default() },
    }
}

fn base_style(doc: &Document, id: NodeId) -> Result<TextStyle> {
    doc.node(id).and_then(|n| n.kind.text()).map(|t| t.style.clone()).ok_or_else(|| bad("textlink", format!("{id} is not a text layer")))
}

/// Put `r` in layer `id`'s text and return the fingerprint of its characters. The layer's own style,
/// width and place stay; its size follows its text when the command ends.
fn set_content(doc: &mut Document, id: NodeId, r: markdown::Rendered) -> Result<u64> {
    let node = doc.get_mut(id)?;
    let Some(t) = node.kind.text_mut() else {
        return Err(bad("textlink", format!("{id} is not a text layer")));
    };
    t.characters = r.characters;
    t.runs = r.runs;
    t.paragraphs = r.paragraphs;
    if r.spacing > 0.0 && t.paragraph_spacing == 0.0 {
        t.paragraph_spacing = r.spacing;
    }
    // Line breaks and sizes saved from another file describe the old text.
    t.saved_breaks = None;
    t.saved_size = None;
    let local = decode::fingerprint(t.characters.as_bytes());
    node.overrides.insert("characters".into());
    Ok(local)
}

/// The linked layers a command acts on: `ids`, or the selection, or every linked layer when there is
/// neither; a frame or group stands for the linked layers inside it.
fn targets(cmd: &str, s: &Session, p: &Value) -> Result<Vec<NodeId>> {
    let ds = s.ds()?;
    let asked: Vec<NodeId> =
        if get(p, "ids").is_some() || !ds.selection.is_empty() { req_targets(cmd, s, p)? } else { index::links(ds).iter().map(|e| e.id).collect() };
    let linked = |id: NodeId| ds.doc.node(id).is_some_and(|n| n.kind.text().is_some() && n.plugin_data.contains_key(model::KEY));
    let mut out: Vec<NodeId> = Vec::new();
    for id in asked {
        for d in ds.doc.subtree(id) {
            if linked(d) && !out.contains(&d) {
                out.push(d);
            }
        }
    }
    if out.is_empty() {
        return Err(bad(cmd, "no linked text layers (place a text file first)"));
    }
    Ok(out)
}

/// The folder of the document's file (links inside it are also kept relative to it).
fn doc_dir(ds: &DocState) -> Option<PathBuf> {
    ds.path.as_deref().map(Path::new).and_then(Path::parent).map(Path::to_path_buf)
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| "Text".to_string(), |n| n.to_string_lossy().into_owned())
}
