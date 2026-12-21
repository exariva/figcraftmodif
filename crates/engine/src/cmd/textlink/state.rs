//! A link's state: what the layer should say about its file. Pure: the record, what was last seen on
//! disk and the layer's characters in, one [`State`] out.

use super::decode::fingerprint;
use super::disk::Disk;
use super::model::Link;

/// What a linked layer shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The file has not been looked at yet (nothing is claimed).
    Unknown,
    /// The layer has what the file holds.
    Current,
    /// The file changed on disk. `edited_here`: the layer's text was edited in the design since it
    /// took the file, and an update replaces those edits.
    Changed { edited_here: bool },
    /// The file is not where it was.
    Missing,
    /// The file is there but can't be read now; the reason.
    Unreadable(String),
}

impl State {
    /// The state's name in command results.
    pub fn name(&self) -> &'static str {
        match self {
            State::Unknown => "unknown",
            State::Current => "current",
            State::Changed { .. } => "changed",
            State::Missing => "missing",
            State::Unreadable(_) => "unreadable",
        }
    }
}

/// The state of `link` given what was last seen of its file and the layer's current `characters`.
pub fn classify(link: &Link, disk: Option<&Disk>, characters: &str) -> State {
    match disk {
        None => State::Unknown,
        Some(Disk::Missing) => State::Missing,
        Some(Disk::Unreadable(why)) => State::Unreadable(why.clone()),
        // The same bytes under another time or identity (a touch, a save that changed nothing) is no change.
        Some(Disk::File { hash, .. }) if *hash == link.hash => State::Current,
        Some(Disk::File { .. }) => State::Changed { edited_here: fingerprint(characters.as_bytes()) != link.local },
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::{Mode, StampRec};
    use super::*;

    fn link() -> Link {
        Link {
            path: "a.md".into(),
            rel: None,
            stamp: StampRec { len: 1, modified: None, identity: None },
            hash: 10,
            local: fingerprint(b"mine"),
            mode: Mode::Source,
        }
    }

    fn file(hash: u64) -> Disk {
        Disk::File { stamp: StampRec { len: 2, modified: Some(5), identity: None }, hash }
    }

    #[test]
    fn each_disk_answer_has_its_state() {
        let l = link();
        assert_eq!(classify(&l, None, "mine"), State::Unknown);
        assert_eq!(classify(&l, Some(&Disk::Missing), "mine"), State::Missing);
        assert_eq!(classify(&l, Some(&Disk::Unreadable("locked".into())), "mine"), State::Unreadable("locked".into()));
        assert_eq!(classify(&l, Some(&file(10)), "mine"), State::Current, "same bytes, new stamp: a touch");
        assert_eq!(classify(&l, Some(&file(11)), "mine"), State::Changed { edited_here: false });
    }

    #[test]
    fn text_edited_in_the_design_is_flagged() {
        assert_eq!(classify(&link(), Some(&file(11)), "mine, edited"), State::Changed { edited_here: true });
    }
}
