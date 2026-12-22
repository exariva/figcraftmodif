//! The Universal text box tool (T32): a text field you draw. A press makes the text layer the Text
//! tool makes (so a drag sizes it, typing fills it) and then sets it up as a box: a fixed size even
//! if it is only clicked, and a mark in its `plugin_data` that keeps it when empty and gives it the
//! "Import file" bar (`ui-egui/src/canvas/text_box_bar.rs`), which fills the box from a .txt or .md
//! and links it (`text.importFile` with `target`, `cmd/textlink.rs`).
//!
//! Nothing else of the Text tool is copied: a press on existing text edits it exactly as before, and
//! the drag, the typing and the end of the edit are the Text tool's own.

use super::{Gesture, NodeKind, PointerEvent, Result, Session, Sizing, TextAutoResize};

/// The size a box has when it is only clicked (a drag makes it the size dragged).
const BOX_W: f64 = 240.0;
const BOX_H: f64 = 120.0;

impl Session {
    /// A press with the Universal text box tool.
    pub(super) fn universal_text_down(&mut self, ev: &PointerEvent) -> Result<()> {
        self.text_down(ev)?;
        // Only a new text layer is set up; a press on existing text just edited it.
        let id = match &self.tool.gesture {
            Gesture::TextBox { id, .. } => *id,
            _ => return Ok(()),
        };
        let n = self.ds_mut()?.doc_mut().get_mut(id)?;
        n.width = BOX_W;
        n.height = BOX_H;
        n.child_layout.sizing_h = Sizing::Fixed;
        n.child_layout.sizing_v = Sizing::Fixed;
        n.plugin_data.insert(crate::cmd::textlink::BOX_KEY.to_string(), "1".to_string());
        if let NodeKind::Text(t) = &mut n.kind {
            t.auto_resize = TextAutoResize::None;
        }
        self.ds_mut()?.revision += 1;
        Ok(())
    }
}
