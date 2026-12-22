//! What a transparency mask fades (`MaskTarget`): the whole layer by default, or only the fill, or only
//! the stroke. The choice belongs to each mask; `tool.transparencyTarget` sets it.

use figcraft_color::{Color, Gradient, GradientKind};
use figcraft_doc::{MaskTarget, NodeId};
use serde_json::json;

use crate::Session;
use crate::params::id_of;
use crate::tools::{PointerEvent, PointerKind};

fn square() -> (Session, NodeId) {
    let mut s = Session::new();
    let made = s.execute("shape.rectangle", &json!({"x": 100, "y": 100, "width": 100, "height": 100})).unwrap();
    let id = id_of(&made["id"]).unwrap();
    (s, id)
}

/// Drag the Transparency tool over the selected square: this makes its first mask.
fn drag_mask(s: &mut Session) {
    s.execute("tool.transparency", &json!({})).unwrap();
    for (kind, x) in [(PointerKind::Down, 110.0), (PointerKind::Move, 150.0), (PointerKind::Move, 190.0), (PointerKind::Up, 190.0)] {
        s.pointer(&PointerEvent::at(kind, x, 150.0, 1.0)).unwrap();
    }
}

fn masks(s: &Session, id: NodeId) -> (usize, MaskTarget) {
    let n = s.doc().unwrap().node(id).unwrap();
    (n.transparency.len(), n.mask_target(0))
}

#[test]
fn a_new_mask_fades_the_whole_layer_and_the_file_is_as_it_was() {
    let (mut s, id) = square();
    drag_mask(&mut s);
    assert_eq!(masks(&s, id), (1, MaskTarget::All));
    let saved = serde_json::to_value(s.doc().unwrap().node(id).unwrap()).unwrap();
    assert!(
        saved.get("transparencyTargets").or_else(|| saved.get("transparency_targets")).is_none(),
        "nothing extra is written for a mask that fades everything"
    );
}

#[test]
fn the_tool_can_be_set_before_the_mask_is_made() {
    let (mut s, id) = square();
    s.execute("tool.transparency", &json!({})).unwrap();
    assert_eq!(s.execute("tool.transparencyTarget", &json!({"target": "fill"})).unwrap()["target"], "fill");
    drag_mask(&mut s);
    assert_eq!(masks(&s, id), (1, MaskTarget::Fill));
    let saved = serde_json::to_value(s.doc().unwrap().node(id).unwrap()).unwrap();
    assert_eq!(saved.get("transparencyTargets").or_else(|| saved.get("transparency_targets")), Some(&json!(["fill"])));
}

#[test]
fn changing_the_target_changes_the_mask_being_edited_in_one_undo_step() {
    let (mut s, id) = square();
    drag_mask(&mut s);
    assert_eq!(s.transparency_target(), MaskTarget::All, "the mask being edited says what it fades");
    s.execute("tool.transparencyTarget", &json!({"target": "stroke"})).unwrap();
    assert_eq!(masks(&s, id), (1, MaskTarget::Stroke));
    assert_eq!(s.transparency_target(), MaskTarget::Stroke);
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(masks(&s, id), (1, MaskTarget::All), "one undo takes the choice back, not the mask");
}

#[test]
fn the_command_reports_without_a_target_takes_both_for_all_and_refuses_others() {
    let (mut s, _) = square();
    s.execute("tool.transparency", &json!({})).unwrap();
    assert_eq!(s.execute("tool.transparencyTarget", &json!({})).unwrap()["target"], "all");
    assert_eq!(s.execute("tool.transparencyTarget", &json!({"target": "outline"})).unwrap()["target"], "stroke");
    assert_eq!(s.execute("tool.transparencyTarget", &json!({"target": "both"})).unwrap()["target"], "all");
    assert!(s.execute("tool.transparencyTarget", &json!({"target": "edges"})).is_err());
}

#[test]
fn targets_stay_with_their_masks_when_one_is_removed() {
    let (mut s, id) = square();
    let n = s.doc_mut().unwrap().get_mut(id).unwrap();
    for target in [MaskTarget::Fill, MaskTarget::Stroke, MaskTarget::All] {
        n.transparency.push(Gradient::default_for(GradientKind::Linear, Color::WHITE));
        n.set_mask_target(n.transparency.len() - 1, target);
    }
    assert!(n.splits_mask());
    assert!(n.remove_mask(0).is_some());
    assert_eq!((n.mask_target(0), n.mask_target(1)), (MaskTarget::Stroke, MaskTarget::All));
    assert!(n.remove_mask(5).is_none());
    n.remove_mask(0);
    assert!(!n.splits_mask(), "what is left fades the whole layer");
    assert!(n.transparency_targets.is_empty(), "and nothing is kept for it");
}

#[test]
fn a_target_is_a_set_of_parts_and_every_part_is_the_whole_layer() {
    use figcraft_doc::MaskPart;
    let fe = MaskTarget::parse("fill+effects").unwrap();
    assert!(fe.is_part(MaskPart::Fill) && fe.is_part(MaskPart::Effects) && !fe.is_part(MaskPart::Stroke));
    assert_eq!(fe.id(), "fill+effects");
    assert_eq!(MaskTarget::parse("Stroke, Fill").unwrap().id(), "fill+stroke");
    assert_eq!(MaskTarget::parse("fill+stroke+effects"), Some(MaskTarget::All));
    assert_eq!(MaskTarget::parse("shadows"), Some(MaskTarget::Effects));
    assert!(MaskTarget::parse("edges").is_none() && MaskTarget::parse("").is_none() && MaskTarget::parse("fill+edges").is_none());
    // The chips toggle parts: from the whole layer to just that part, none left is the whole layer again.
    assert_eq!(MaskTarget::All.toggled(MaskPart::Fill), MaskTarget::Fill);
    assert_eq!(MaskTarget::Fill.toggled(MaskPart::Fill), MaskTarget::All);
    assert_eq!(fe.toggled(MaskPart::Stroke), MaskTarget::All);
    assert!(MaskTarget::All.fades(MaskPart::Effects) && !MaskTarget::Fill.fades(MaskPart::Effects));
}

#[test]
fn a_mix_is_saved_as_text_and_read_back() {
    let fe = MaskTarget::parse("fill+effects").unwrap();
    assert_eq!(serde_json::to_string(&fe).unwrap(), "\"fill+effects\"");
    assert_eq!(serde_json::from_str::<MaskTarget>("\"effects+fill\"").unwrap(), fe);
    assert_eq!(serde_json::from_str::<MaskTarget>("\"all\"").unwrap(), MaskTarget::All);
    assert!(serde_json::from_str::<MaskTarget>("\"edges\"").is_err());
}

#[test]
fn the_command_takes_a_mix_and_a_mask_for_effects_alone_does_not_split_the_layer() {
    let (mut s, id) = square();
    drag_mask(&mut s);
    let r = s.execute("tool.transparencyTarget", &json!({"target": "fill+effects"})).unwrap();
    assert_eq!(r["target"], "fill+effects");
    let n = s.doc().unwrap().node(id).unwrap();
    assert!(n.splits_mask() && n.splits_layer(), "the fill is drawn apart");
    s.execute("tool.transparencyTarget", &json!({"target": "effects"})).unwrap();
    let n = s.doc().unwrap().node(id).unwrap();
    assert!(n.splits_mask() && !n.splits_layer(), "shadows alone need no parts");
}
