//! The saved layout of the dockers: which are open (top to bottom of the strip) and which is in
//! front. Kept in egui's persisted memory as `open=<id>` lines and one `front=<id>` line; the format
//! has not changed since the first version, so an old layout still loads.

use egui::{Context, Id};

use super::registry::{DEFAULT_OPEN, Docker};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Saved {
    pub open: Vec<String>,
    pub front: String,
}

fn saved_id() -> Id {
    Id::unique("figcraft.dockers")
}

impl Saved {
    /// The layout of a new install (and of "Reset panel layout").
    pub(super) fn defaults() -> Saved {
        let open: Vec<String> = DEFAULT_OPEN.iter().map(|s| s.to_string()).collect();
        Saved { front: open[0].clone(), open }
    }

    pub(super) fn load(ctx: &Context) -> Saved {
        let lines: Option<Vec<String>> = ctx.data_mut(|d| d.get_persisted::<Vec<String>>(saved_id()));
        let Some(lines) = lines else { return Saved::defaults() };
        let mut s = Saved::default();
        for line in lines {
            match line.split_once('=') {
                Some(("open", v)) => s.open.push(v.to_string()),
                Some(("front", v)) => s.front = v.to_string(),
                _ => {}
            }
        }
        s
    }

    pub(super) fn save(&self, ctx: &Context) {
        let mut lines: Vec<String> = self.open.iter().map(|o| format!("open={o}")).collect();
        lines.push(format!("front={}", self.front));
        ctx.data_mut(|d| d.insert_persisted(saved_id(), lines));
    }

    /// Fix a layout that no longer fits the dockers there are: unknown and repeated ones drop out, at
    /// least one stays open, and the one in front is open.
    pub(super) fn normalize(&mut self, defs: &[Docker]) {
        let mut seen: Vec<String> = Vec::new();
        self.open.retain(|o| {
            let keep = defs.iter().any(|d| d.id == o) && !seen.contains(o);
            if keep {
                seen.push(o.clone());
            }
            keep
        });
        if self.open.is_empty()
            && let Some(first) = defs.first()
        {
            self.open.push(first.id.to_string());
        }
        if !self.open.contains(&self.front) {
            self.front = self.open.first().cloned().unwrap_or_default();
        }
    }

    pub(super) fn is_open(&self, id: &str) -> bool {
        self.open.iter().any(|o| o == id)
    }

    /// Open docker `id` if it is not, and bring it to the front.
    pub(super) fn show(&mut self, id: &str) {
        if !self.is_open(id) {
            self.open.push(id.to_string());
        }
        self.front = id.to_string();
    }

    /// Close docker `id`; the last one stays. The one in front moves to the first that is left.
    pub(super) fn close(&mut self, id: &str) {
        if self.open.len() <= 1 {
            return;
        }
        self.open.retain(|o| o != id);
        if self.front == id {
            self.front = self.open.first().cloned().unwrap_or_default();
        }
    }
}
