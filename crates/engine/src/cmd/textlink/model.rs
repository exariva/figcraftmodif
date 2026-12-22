//! The link a text layer keeps to its file: where the file is, what it looked like when the layer
//! last took it, and how the layer shows it. Stored on the layer in `plugin_data` (one JSON string),
//! so it is saved with the document, copied with the layer and ignored by versions that don't know it.
//! Pure: no session, no files.

use std::path::{Path, PathBuf};

use figcraft_doc::Node;
use serde_json::{Value, json};

use crate::file_access::Stamp;

/// The `plugin_data` key of the link.
pub const KEY: &str = "figcraft.textlink";
/// The record's version. A newer one is left alone, not read or rewritten.
pub const VERSION: u64 = 1;

/// How a Markdown file is shown. Other text files are always `Source`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Headings, bold, lists, links … as styled text.
    Formatted,
    /// The file's characters as they are.
    Source,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Formatted => "formatted",
            Mode::Source => "source",
        }
    }
    pub fn parse(s: &str) -> Option<Mode> {
        match s.to_ascii_lowercase().as_str() {
            "formatted" => Some(Mode::Formatted),
            "source" | "raw" => Some(Mode::Source),
            _ => None,
        }
    }
}

/// A file's generation as saved in a record (a [`Stamp`] with its time as plain numbers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StampRec {
    pub len: u64,
    /// Nanoseconds since the Unix epoch.
    pub modified: Option<u64>,
    pub identity: Option<u64>,
}

impl StampRec {
    pub fn of(s: &Stamp) -> Self {
        let modified = s.modified.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
        StampRec { len: s.len, modified, identity: s.identity }
    }
}

/// What a layer knows of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The file's path as it was linked.
    pub path: String,
    /// The path relative to the document's folder, when the file is inside it: tried when `path` is
    /// gone (the folder was moved or shared).
    pub rel: Option<String>,
    /// The file when the layer last took it.
    pub stamp: StampRec,
    /// Fingerprint of that file's bytes: a touched file with the same bytes is not a change.
    pub hash: u64,
    /// Fingerprint of the layer's characters then: tells text edited in the design since.
    pub local: u64,
    pub mode: Mode,
}

impl Link {
    pub fn to_json(&self) -> String {
        json!({
            "v": VERSION,
            "path": self.path,
            "rel": self.rel,
            "len": self.stamp.len,
            "mtime": self.stamp.modified,
            "id": self.stamp.identity,
            "hash": self.hash.to_string(),
            "local": self.local.to_string(),
            "mode": self.mode.name(),
        })
        .to_string()
    }

    /// The record in `s`; `None` for text that isn't one or is of a newer version.
    pub fn parse(s: &str) -> Option<Link> {
        let v: Value = serde_json::from_str(s).ok()?;
        if v.get("v")?.as_u64()? > VERSION {
            return None;
        }
        let num = |k: &str| v.get(k)?.as_str()?.parse::<u64>().ok();
        Some(Link {
            path: v.get("path")?.as_str()?.to_string(),
            rel: v.get("rel").and_then(Value::as_str).map(str::to_string),
            stamp: StampRec {
                len: v.get("len")?.as_u64()?,
                modified: v.get("mtime").and_then(Value::as_u64),
                identity: v.get("id").and_then(Value::as_u64),
            },
            hash: num("hash")?,
            local: num("local")?,
            mode: v.get("mode").and_then(Value::as_str).and_then(Mode::parse).unwrap_or(Mode::Source),
        })
    }

    /// Where to look for the file: the saved path, then the relative one under `doc_dir`.
    pub fn candidates(&self, doc_dir: Option<&Path>) -> Vec<PathBuf> {
        let mut out = vec![PathBuf::from(&self.path)];
        if let (Some(dir), Some(rel)) = (doc_dir, &self.rel) {
            out.push(dir.join(rel));
        }
        out
    }

    /// The file's name for the person.
    pub fn file_name(&self) -> String {
        Path::new(&self.path).file_name().map_or_else(|| self.path.clone(), |n| n.to_string_lossy().into_owned())
    }

    /// Whether the file is Markdown, by its extension.
    pub fn is_markdown(&self) -> bool {
        is_markdown(Path::new(&self.path))
    }
}

/// `.md`, `.markdown`, `.mdown` (any case).
pub fn is_markdown(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "md" | "markdown" | "mdown"))
}

/// The link on `node`, if it has a readable one.
pub fn read(node: &Node) -> Option<Link> {
    Link::parse(node.plugin_data.get(KEY)?)
}

/// Put `link` on `node`.
pub fn write(node: &mut Node, link: &Link) {
    node.plugin_data.insert(KEY.to_string(), link.to_json());
}

/// Take the link off `node`; whether it had one.
pub fn clear(node: &mut Node) -> bool {
    node.plugin_data.remove(KEY).is_some()
}

/// `file` relative to `doc_dir` when it is inside it (slashes as `/` so a shared folder works across systems).
pub fn relative(doc_dir: Option<&Path>, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(doc_dir?).ok()?;
    Some(rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> Link {
        Link {
            path: "/notes/readme.md".into(),
            rel: Some("readme.md".into()),
            stamp: StampRec { len: 12, modified: Some(1_700_000_000_000_000_000), identity: Some(u64::MAX) },
            hash: u64::MAX - 5,
            local: 7,
            mode: Mode::Formatted,
        }
    }

    #[test]
    fn a_record_round_trips_with_64_bit_numbers_intact() {
        let l = link();
        assert_eq!(Link::parse(&l.to_json()), Some(l));
    }

    #[test]
    fn a_newer_or_broken_record_is_not_read() {
        assert_eq!(Link::parse("not json"), None);
        assert_eq!(Link::parse(r#"{"v": 99, "path": "x"}"#), None);
        assert_eq!(Link::parse(r#"{"v": 1}"#), None);
    }

    #[test]
    fn candidates_try_the_path_then_the_relative_one() {
        let c = link().candidates(Some(Path::new("/proj")));
        assert_eq!(c, vec![PathBuf::from("/notes/readme.md"), PathBuf::from("/proj").join("readme.md")]);
        assert_eq!(link().candidates(None).len(), 1);
    }

    #[test]
    fn relative_paths_use_slashes_and_only_inside_the_folder() {
        assert_eq!(relative(Some(Path::new("/proj")), Path::new("/proj/a/b.md")), Some("a/b.md".to_string()));
        assert_eq!(relative(Some(Path::new("/proj")), Path::new("/other/b.md")), None);
        assert_eq!(relative(None, Path::new("/other/b.md")), None);
    }

    #[test]
    fn markdown_is_known_by_its_extension() {
        assert!(is_markdown(Path::new("a.MD")) && is_markdown(Path::new("a.markdown")));
        assert!(!is_markdown(Path::new("a.txt")) && !is_markdown(Path::new("md")));
    }
}
