//! What the linked files look like on disk now, remembered per path. Only this module touches the
//! files: [`probe`] stats a file and reads it only when its stamp changed since the last look, so a
//! check of an unchanged file is one `stat`. Nothing here is saved or undoable: it is what the world
//! is, not what the document says.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::decode::{MAX_BYTES, fingerprint};
use super::model::{Link, StampRec};
use crate::file_access;

/// A file as last seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disk {
    /// Not there (moved, deleted, a drive that is gone).
    Missing,
    /// There, but not readable now (locked, no permission, too big, not a file): the reason.
    Unreadable(String),
    /// Read: its generation and its bytes' fingerprint.
    File { stamp: StampRec, hash: u64 },
}

thread_local! {
    static SEEN: RefCell<HashMap<PathBuf, Disk>> = RefCell::new(HashMap::new());
}

/// What was last seen at `path`, without looking again.
pub fn seen(path: &Path) -> Option<Disk> {
    SEEN.with(|m| m.borrow().get(path).cloned())
}

fn remember(path: &Path, d: &Disk) {
    SEEN.with(|m| m.borrow_mut().insert(path.to_path_buf(), d.clone()));
}

/// Forget everything seen (tests, and a command that wants a fresh look at every file).
#[cfg(test)]
pub fn forget_all() {
    SEEN.with(|m| m.borrow_mut().clear());
}

/// Look at `path` now. The stamp is taken before the read, so a file saved during the read shows as
/// changed again on the next look.
pub fn probe(path: &Path) -> Disk {
    let stamp = match file_access::stamp(path) {
        Ok(s) => StampRec::of(&s),
        Err(e) => {
            let d = if file_access::exists(path) { Disk::Unreadable(e.to_string()) } else { Disk::Missing };
            remember(path, &d);
            return d;
        }
    };
    if let Some(Disk::File { stamp: old, hash }) = seen(path)
        && old == stamp
    {
        return Disk::File { stamp, hash };
    }
    let d = match file_access::read_capped(path, MAX_BYTES) {
        Ok(bytes) => Disk::File { stamp, hash: fingerprint(&bytes) },
        Err(e) => Disk::Unreadable(e.to_string()),
    };
    remember(path, &d);
    d
}

/// The first of `link`'s places that has a file, looked at now (`None`: it is nowhere).
pub fn resolve(link: &Link, doc_dir: Option<&Path>) -> Option<(PathBuf, Disk)> {
    link.candidates(doc_dir).into_iter().find_map(|p| match probe(&p) {
        Disk::Missing => None,
        d => Some((p, d)),
    })
}

/// What `link`'s file looked like at its last look, without looking again: `None` when no place was
/// ever looked at, `Missing` when every place was looked at and is empty.
pub fn last_seen(link: &Link, doc_dir: Option<&Path>) -> Option<Disk> {
    let mut all_missing = true;
    for p in link.candidates(doc_dir) {
        match seen(&p) {
            Some(Disk::Missing) => {}
            Some(d) => return Some(d),
            None => all_missing = false,
        }
    }
    all_missing.then_some(Disk::Missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("figcraft-textlink-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("note.txt");
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn a_file_is_read_once_and_a_missing_one_is_missing() {
        forget_all();
        let p = temp("probe", b"hello");
        let first = probe(&p);
        assert!(matches!(first, Disk::File { hash, .. } if hash == fingerprint(b"hello")));
        assert_eq!(probe(&p), first, "an unchanged file looks the same");
        assert_eq!(seen(&p), Some(first));
        let gone = p.with_file_name("nothing.txt");
        assert_eq!(probe(&gone), Disk::Missing);
    }

    #[test]
    fn a_rewritten_file_shows_its_new_bytes() {
        forget_all();
        let p = temp("rewrite", b"one");
        let a = probe(&p);
        std::fs::write(&p, b"two!").unwrap();
        let b = probe(&p);
        assert_ne!(a, b);
        assert!(matches!(b, Disk::File { hash, .. } if hash == fingerprint(b"two!")));
    }

    #[test]
    fn a_folder_is_not_a_file() {
        forget_all();
        let dir = temp("folder", b"x").parent().map(Path::to_path_buf).unwrap();
        assert!(matches!(probe(&dir), Disk::Unreadable(_) | Disk::Missing));
    }
}
