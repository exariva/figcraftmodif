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
    assert!(saved.get("transparencyTargets").or_else(|| saved.get("transparency_targets")).is_none(), "nothing extra is written for a mask that fades everything");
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
