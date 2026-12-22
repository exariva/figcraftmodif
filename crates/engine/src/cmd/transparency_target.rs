//! `tool.transparencyTarget`: what the Transparency tool's mask fades: the whole layer, only its fill, or
//! only its stroke. The headless side of the Apply to buttons on the Transparency bar.

use figcraft_doc::MaskTarget;
use serde_json::json;

use super::CommandSpec;
use crate::params::string;
use crate::{bad, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "tool.transparencyTarget",
        "Transparency applies to",
        "{target? (all|fill|stroke|effects, or several joined by +, like fill+effects; without it just reports; all is also called both)} chooses what the Transparency tool's mask fades: the whole layer, or some of its parts: the fill, the stroke, the effects (the shadows it casts). The mask being edited changes (one undo step) and new masks fade the same → {target}",
        false,
        |s, p| {
            if let Some(t) = string(p, "target") {
                let target = MaskTarget::parse(&t).ok_or_else(|| bad("tool.transparencyTarget", "target must be all, or fill, stroke, effects (joined by +)"))?;
                s.transparency_target_set(target)?;
            }
            Ok(json!({"target": s.transparency_target().id()}))
        }
    )]
}
