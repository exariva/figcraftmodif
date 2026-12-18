//! `tool.extendMode`: how the Extend tools (the Extend path tool, and Extend in vector edit mode)
//! carry an open end on. The headless side of the E key.

use serde_json::json;

use super::CommandSpec;
use crate::params::string;
use crate::vectoredit::extend_path::ExtendMode;
use crate::{bad, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "tool.extendMode",
        "Extend mode",
        "{mode? (straight|bezier|arc; without it the next one in turn)} chooses how Extend carries an end on: in a straight line, by stretching the last curve, or along an arc → {mode}",
        false,
        |s, p| {
            let mode = match string(p, "mode") {
                Some(m) => Some(ExtendMode::parse(m.trim()).ok_or_else(|| bad("tool.extendMode", "mode must be straight, bezier or arc"))?),
                None => None,
            };
            s.extend_mode_set(mode);
            Ok(json!({"mode": s.tool.extend_mode.id()}))
        }
    )]
}
