//! Blur FX commands (task T30): the settings of the dedicated Blur tool, kept per object in its
//! plugin data (`figcraft.blurFx`, see `figcraft_doc::blur_fx`). Nothing here touches the Layer blur
//! or Background blur effects of an object.
//!
//! Both commands take `ids` (default: the selection) and are one undo step each. The panel and the
//! tool's handles call `blurFx.set` with only the settings that changed: it merges them into what
//! the object has (or the defaults) and makes the result safe, so a half-typed or hostile value
//! can never reach the renderer.

use figcraft_doc::blur_fx::{BlurFx, PLUGIN_KEY};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::req_targets;
use crate::tools::ToolId;
use crate::{Result, Session, bad, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "blurFx.set",
            "Set blur",
            "{ids?, kind?, mode? (layer | background), visible?, radius?, amount?, distance?, angle?, center? [x, y], ramp?, startRadius?, start? [x, y], end? [x, y], ease?, focus?, width?, height?, boost?, pins? [{x, y, radius}]} gives the objects a Blur FX or changes the one they have; points are in the object's unit box",
            true,
            blur_set
        ),
        spec!("blurFx.clear", "Remove blur", "{ids?} takes the Blur FX away from the objects", true, blur_clear),
        // The toolbar's Blur tool. Kept here, next to the commands it uses, not in `view.rs` with the other tools.
        spec!("tool.blur", "Blur", "{}", false, |s, _| super::view::tool(s, ToolId::Blur)),
    ]
}

/// `base` with the settings in `p` laid over it (`ids` and `id` are not settings), made safe.
/// `None` when a setting has the wrong type.
pub(crate) fn merged(base: &BlurFx, p: &Value) -> Option<BlurFx> {
    let Ok(Value::Object(mut settings)) = serde_json::to_value(base) else { return None };
    if let Value::Object(given) = p {
        for (key, value) in given {
            if key != "ids" && key != "id" {
                settings.insert(key.clone(), value.clone());
            }
        }
    }
    serde_json::from_value::<BlurFx>(Value::Object(settings)).ok().map(|b| b.sanitized())
}

fn blur_set(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = req_targets("blurFx.set", s, p)?;
    // Work out every object's new settings first, so a bad value changes none of them.
    let mut next = Vec::with_capacity(ids.len());
    for id in &ids {
        let base = s.doc()?.get(*id)?.blur_fx().unwrap_or_default();
        let Some(b) = merged(&base, p) else { return Err(bad("blurFx.set", "a setting has the wrong type")) };
        next.push((*id, b.to_json()));
    }
    for (id, text) in next {
        s.doc_mut()?.get_mut(id)?.plugin_data.insert(PLUGIN_KEY.into(), text);
    }
    Ok(json!({"ids": ids}))
}

fn blur_clear(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = req_targets("blurFx.clear", s, p)?;
    for id in &ids {
        if s.doc()?.get(*id)?.plugin_data.contains_key(PLUGIN_KEY) {
            s.doc_mut()?.get_mut(*id)?.plugin_data.remove(PLUGIN_KEY);
        }
    }
    Ok(json!({"ids": ids}))
}

/// The settings of `id`, for the panel and the tool's handles.
pub fn settings_of(doc: &figcraft_doc::Document, id: figcraft_doc::NodeId) -> Option<BlurFx> {
    doc.node(id)?.blur_fx()
}

#[cfg(test)]
#[path = "blur_fx_tests.rs"]
mod tests;
