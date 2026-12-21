//! Which text layers of a document carry a link. Found by one scan of the document, kept per document
//! and rebuilt only when the document changes (its revision moves or its content is another one, as
//! after an undo), so asking for the links of an unchanged document, once a frame, costs a map
//! lookup. During a gesture or a text edit the links can't change (a pointer drag moves layers,
//! typing changes characters), so the last scan stands and nothing is scanned per frame.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use figcraft_doc::NodeId;

use super::model::{self, Link};
use crate::DocState;

/// A linked layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: NodeId,
    pub link: Link,
}

struct Cached {
    revision: u64,
    /// Where the scanned document was: another one is another content, whatever its revision says.
    doc: usize,
    entries: Rc<Vec<Entry>>,
}

thread_local! {
    static INDEX: RefCell<HashMap<u64, Cached>> = RefCell::new(HashMap::new());
}

/// The linked text layers of `ds`' document.
pub fn links(ds: &DocState) -> Rc<Vec<Entry>> {
    let doc = Arc::as_ptr(&ds.doc) as usize;
    let cached = INDEX.with(|m| m.borrow().get(&ds.uid).map(|c| (c.revision, c.doc, Rc::clone(&c.entries))));
    if let Some((revision, scanned, entries)) = cached
        && ((revision == ds.revision && scanned == doc) || ds.interaction.is_some() || ds.text_edit.is_some())
    {
        return entries;
    }
    let mut found = Vec::new();
    for n in ds.doc.nodes() {
        // Most layers carry no data at all: one emptiness check each.
        if n.plugin_data.is_empty() || n.kind.text().is_none() {
            continue;
        }
        if let Some(link) = model::read(n) {
            found.push(Entry { id: n.id, link });
        }
    }
    let entries = Rc::new(found);
    INDEX.with(|m| m.borrow_mut().insert(ds.uid, Cached { revision: ds.revision, doc, entries: Rc::clone(&entries) }));
    entries
}
