//! Text files linked to layers: placing, noticing a change, updating, the Markdown switch, and what
//! goes wrong. Each test works in its own temp folder.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use figcraft_doc::NodeId;
use serde_json::json;

use super::*;
use crate::params::id_of;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("figcraft-textlink-cmd-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Save `bytes` over `path` the way editors do: a new file renamed into place.
fn save(path: &Path, bytes: &[u8]) {
    crate::file_access::write(path, bytes).unwrap();
}

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({})).unwrap();
    s
}

fn place(s: &mut Session, path: &Path) -> NodeId {
    let r = s.execute("text.importFile", &json!({"path": path.to_string_lossy()})).unwrap();
    id_of(&r["id"]).unwrap()
}

fn chars(s: &Session, id: NodeId) -> String {
    s.doc().unwrap().node(id).unwrap().kind.text().unwrap().characters.clone()
}

fn state(s: &Session, id: NodeId) -> State {
    info(s.ds().unwrap(), id).unwrap().state
}

#[test]
fn a_text_file_becomes_a_linked_layer_named_after_it() {
    let dir = folder("place");
    let p = dir.join("note.txt");
    save(&p, b"hello\r\nworld");
    let mut s = session();
    let id = place(&mut s, &p);
    assert_eq!(chars(&s, id), "hello\nworld");
    assert_eq!(s.doc().unwrap().node(id).unwrap().name, "note.txt");
    assert_eq!(state(&s, id), State::Current);
    assert_eq!(watch_paths(&s), vec![p.clone()]);
    assert_eq!(s.ds().unwrap().selection, vec![id]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_changed_file_shows_as_changed_and_the_layer_waits_for_update() {
    let dir = folder("change");
    let p = dir.join("note.txt");
    save(&p, b"one");
    let mut s = session();
    let id = place(&mut s, &p);
    let doc = s.ds().unwrap().doc.clone();

    save(&p, b"two, longer");
    let sum = refresh(&s);
    assert_eq!((sum.linked, sum.changed), (1, 1));
    assert_eq!(state(&s, id), State::Changed { edited_here: false });
    assert!(std::sync::Arc::ptr_eq(&doc, &s.ds().unwrap().doc), "noticing a change touches nothing");
    assert_eq!(chars(&s, id), "one");

    let undo = s.ds().unwrap().history.undo.len();
    let r = s.execute("text.updateFromFile", &json!({"ids": [id]})).unwrap();
    assert_eq!(r["updated"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(chars(&s, id), "two, longer");
    assert_eq!(state(&s, id), State::Current);
    assert_eq!(s.ds().unwrap().history.undo.len(), undo + 1, "one undo step");

    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(chars(&s, id), "one");
    refresh(&s);
    assert_eq!(state(&s, id), State::Changed { edited_here: false }, "after undo the file is ahead again");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_touched_file_with_the_same_bytes_is_not_a_change() {
    let dir = folder("touch");
    let p = dir.join("note.txt");
    save(&p, b"same");
    let mut s = session();
    let id = place(&mut s, &p);
    save(&p, b"same");
    assert_eq!(refresh(&s).changed, 0);
    assert_eq!(state(&s, id), State::Current);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn text_edited_in_the_design_is_flagged_before_it_is_replaced() {
    let dir = folder("edited");
    let p = dir.join("note.txt");
    save(&p, b"file v1");
    let mut s = session();
    let id = place(&mut s, &p);
    if let Some(t) = s.ds_mut().unwrap().doc_mut().get_mut(id).unwrap().kind.text_mut() {
        t.characters = "my own words".into();
    }
    save(&p, b"file v2");
    refresh(&s);
    assert_eq!(state(&s, id), State::Changed { edited_here: true });
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn markdown_is_formatted_by_default_and_the_switch_shows_its_source() {
    let dir = folder("markdown");
    let p = dir.join("readme.md");
    save(&p, b"# Title\n\n- one\n- **two**");
    let mut s = session();
    let id = place(&mut s, &p);
    let text = |s: &Session| s.doc().unwrap().node(id).unwrap().kind.text().unwrap().clone();
    assert_eq!(text(&s).characters, "Title\none\ntwo");
    assert!(!text(&s).runs.is_empty());
    assert_eq!(text(&s).paragraphs.len(), 3);
    assert_eq!(info(s.ds().unwrap(), id).unwrap().link.mode, Mode::Formatted);

    s.execute("text.linkMode", &json!({"ids": [id], "mode": "source"})).unwrap();
    assert_eq!(text(&s).characters, "# Title\n\n- one\n- **two**");
    assert!(text(&s).runs.is_empty() && text(&s).paragraphs.is_empty());
    s.execute("text.linkMode", &json!({"ids": [id], "mode": "formatted"})).unwrap();
    assert_eq!(text(&s).characters, "Title\none\ntwo");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_layers_own_style_survives_an_update() {
    let dir = folder("style");
    let p = dir.join("note.txt");
    save(&p, b"one");
    let mut s = session();
    let id = place(&mut s, &p);
    if let Some(t) = s.ds_mut().unwrap().doc_mut().get_mut(id).unwrap().kind.text_mut() {
        t.style.font_size = 31.0;
    }
    let at = s.doc().unwrap().node(id).unwrap().transform.translation();
    save(&p, b"two");
    s.execute("text.updateFromFile", &json!({})).unwrap();
    let doc = s.doc().unwrap();
    let n = doc.node(id).unwrap();
    assert_eq!(n.kind.text().unwrap().style.font_size, 31.0);
    assert_eq!(n.transform.translation(), at, "it stays where it was");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_missing_file_is_named_and_keeps_its_text_and_unlink_lets_go() {
    let dir = folder("missing");
    let p = dir.join("note.txt");
    save(&p, b"keep me");
    let mut s = session();
    let id = place(&mut s, &p);
    std::fs::remove_file(&p).unwrap();
    assert_eq!(refresh(&s).missing, 1);
    assert_eq!(state(&s, id), State::Missing);
    assert!(s.execute("text.updateFromFile", &json!({"ids": [id]})).is_err());
    assert_eq!(chars(&s, id), "keep me");

    s.execute("text.unlinkFile", &json!({"ids": [id]})).unwrap();
    assert!(info(s.ds().unwrap(), id).is_none());
    assert!(watch_paths(&s).is_empty());
    assert_eq!(chars(&s, id), "keep me");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn relinking_points_the_layer_at_another_file_and_takes_its_text() {
    let dir = folder("relink");
    let (a, b) = (dir.join("a.txt"), dir.join("b.txt"));
    save(&a, b"from a");
    save(&b, b"from b");
    let mut s = session();
    let id = place(&mut s, &a);
    s.execute("text.relinkFile", &json!({"ids": [id], "path": b.to_string_lossy()})).unwrap();
    assert_eq!(chars(&s, id), "from b");
    assert_eq!(watch_paths(&s), vec![b.clone()]);
    assert_eq!(state(&s, id), State::Current);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_binary_file_is_refused_and_makes_no_layer() {
    let dir = folder("binary");
    let p = dir.join("blob.txt");
    save(&p, b"a\0b\0c");
    let mut s = session();
    let layers = s.doc().unwrap().nodes().count();
    assert!(s.execute("text.importFile", &json!({"path": p.to_string_lossy()})).is_err());
    assert_eq!(s.doc().unwrap().nodes().count(), layers);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_over_the_size_cap_is_refused() {
    let dir = folder("big");
    let p = dir.join("big.txt");
    save(&p, &vec![b'a'; usize::try_from(MAX_BYTES).unwrap() + 1]);
    let mut s = session();
    assert!(s.execute("text.importFile", &json!({"path": p.to_string_lossy()})).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn text_from_a_browser_is_placed_without_a_link() {
    let mut s = session();
    let data = base64::engine::general_purpose::STANDARD.encode("# Hi\n\nthere");
    let r = s.execute("text.importFile", &json!({"data": data, "name": "x.md"})).unwrap();
    assert_eq!(r["linked"], false);
    let id = id_of(&r["id"]).unwrap();
    assert_eq!(chars(&s, id), "Hi\nthere");
    assert!(info(s.ds().unwrap(), id).is_none());
    assert!(watch_paths(&s).is_empty());
}

#[test]
fn status_lists_each_linked_layer_with_its_state() {
    let dir = folder("status");
    let p = dir.join("note.txt");
    save(&p, b"one");
    let mut s = session();
    let id = place(&mut s, &p);
    save(&p, b"two");
    let r = s.execute("textlink.status", &json!({})).unwrap();
    let row = &r.as_array().unwrap()[0];
    assert_eq!(row["state"], "changed", "{r}");
    assert_eq!(row["id"], json!(id));
    assert_eq!(row["markdown"], false);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_session_with_no_links_has_nothing_to_watch_or_refresh() {
    let s = session();
    assert!(watch_paths(&s).is_empty());
    assert_eq!(refresh(&s), Summary::default());
}

#[test]
fn a_text_box_takes_a_file_and_keeps_its_size() {
    let dir = folder("box");
    let p = dir.join("note.md");
    save(&p, b"# Hi");
    let mut s = session();
    let made = s.execute("text.create", &json!({"text": "", "x": 10, "y": 20, "width": 200})).unwrap();
    let id = id_of(&made["id"]).unwrap();
    s.ds_mut().unwrap().doc_mut().get_mut(id).unwrap().plugin_data.insert(BOX_KEY.into(), "1".into());
    assert!(is_text_box(s.doc().unwrap(), id));
    let r = s.execute("text.importFile", &json!({"path": p.to_string_lossy(), "target": id})).unwrap();
    assert_eq!(id_of(&r["id"]).unwrap(), id, "the box itself takes the file, no new layer");
    assert_eq!(chars(&s, id), "Hi");
    assert_eq!(state(&s, id), State::Current);
    assert_eq!(s.doc().unwrap().node(id).unwrap().width, 200.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_target_that_is_not_text_is_refused() {
    let dir = folder("target");
    let p = dir.join("note.txt");
    save(&p, b"x");
    let mut s = session();
    let r = s.execute("rect.create", &json!({"x": 0, "y": 0, "width": 10, "height": 10}));
    if let Ok(r) = r {
        let id = id_of(&r["id"]).unwrap();
        assert!(s.execute("text.importFile", &json!({"path": p.to_string_lossy(), "target": id})).is_err());
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn many_linked_layers_are_checked_quickly_when_nothing_changed() {
    let dir = folder("many");
    let p = dir.join("note.txt");
    save(&p, b"x");
    let mut s = session();
    for _ in 0..200 {
        place(&mut s, &p);
    }
    refresh(&s);
    let t = std::time::Instant::now();
    for _ in 0..50 {
        refresh(&s);
        let _ = watch_paths(&s);
    }
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    let _ = std::fs::remove_dir_all(dir);
}
