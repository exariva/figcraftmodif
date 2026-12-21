//! Tests of the dockers: the registry, the saved layout and the arithmetic of the sliding tab column.

use egui::Context;

use super::registry::{DEFAULT_OPEN, registry};
use super::saved::Saved;
use super::slide;

#[test]
fn every_docker_a_tool_panel_names_exists_and_the_ids_are_unique() {
    use super::super::tool_panels::PANELS;
    let defs = registry();
    for (i, p) in PANELS.iter().enumerate() {
        assert!(PANELS.iter().skip(i + 1).all(|o| o.id != p.id), "duplicate tool panel id {}", p.id);
        if let Some(d) = p.docker {
            assert!(defs.iter().any(|x| x.id == d), "tool panel {} names the docker {d}, which is not registered", p.id);
        }
    }
}

#[test]
fn docker_ids_are_unique_and_the_defaults_exist() {
    let defs = registry();
    for (i, d) in defs.iter().enumerate() {
        assert!(!d.label.is_empty());
        assert!(defs.iter().skip(i + 1).all(|o| o.id != d.id), "duplicate docker id {}", d.id);
    }
    for id in DEFAULT_OPEN {
        assert!(defs.iter().any(|d| d.id == id), "default docker {id} is not registered");
    }
}

#[test]
fn the_layout_survives_a_save_and_load() {
    let ctx = Context::default();
    let first = Saved::load(&ctx);
    assert_eq!(first.open.len(), DEFAULT_OPEN.len());
    let s = Saved { open: vec!["fill".into(), "export".into()], front: "export".into() };
    s.save(&ctx);
    assert_eq!(Saved::load(&ctx), s);
}

#[test]
fn a_layout_that_does_not_fit_is_mended() {
    let defs = registry();
    let mut s = Saved { open: vec!["fill".into(), "gone".into(), "fill".into()], front: "nowhere".into() };
    s.normalize(&defs);
    assert_eq!((s.open.as_slice(), s.front.as_str()), (["fill".to_string()].as_slice(), "fill"));
    let mut empty = Saved::default();
    empty.normalize(&defs);
    assert_eq!(empty.open, vec![defs[0].id.to_string()]);
    assert_eq!(empty.front, defs[0].id);
}

#[test]
fn show_opens_and_fronts_and_close_keeps_the_last_one() {
    let mut s = Saved { open: vec!["fill".into(), "stroke".into()], front: "fill".into() };
    s.show("export");
    assert_eq!((s.open.len(), s.front.as_str()), (3, "export"));
    s.show("stroke");
    assert_eq!((s.open.len(), s.front.as_str()), (3, "stroke"), "already open: only fronted");
    s.close("stroke");
    assert_eq!((s.open.clone(), s.front.as_str()), (vec!["fill".to_string(), "export".to_string()], "fill"));
    s.close("fill");
    s.close("export");
    assert_eq!(s.open.len(), 1, "the last one stays");
    assert_eq!(Saved::defaults().open.len(), DEFAULT_OPEN.len());
}

#[test]
fn tabs_are_laid_out_with_a_gap() {
    let (items, content) = slide::layout(&[50.0, 30.0, 40.0]);
    assert_eq!(items, vec![(0.0, 50.0), (52.0, 82.0), (84.0, 124.0)]);
    assert_eq!(content, 124.0);
    assert_eq!(slide::layout(&[]).1, 0.0);
}

#[test]
fn the_column_slides_only_as_far_as_it_has_to() {
    assert_eq!(slide::max_offset(124.0, 100.0), 24.0);
    assert_eq!(slide::max_offset(80.0, 100.0), 0.0, "fits: no slide");
    assert_eq!(slide::clamp(-5.0, 124.0, 100.0), 0.0);
    assert_eq!(slide::clamp(99.0, 124.0, 100.0), 24.0);
    assert_eq!(slide::clamp(f32::NAN, 124.0, 100.0), 0.0);
}

#[test]
fn a_tab_is_brought_into_view_with_the_least_slide() {
    let items = [(0.0, 50.0), (52.0, 82.0), (84.0, 124.0)];
    assert_eq!(slide::reveal(0.0, items[2], 100.0), 24.0, "cut off at the end: its bottom at the end of the room");
    assert_eq!(slide::reveal(24.0, items[0], 100.0), 0.0, "cut off at the start: its top at the start");
    assert_eq!(slide::reveal(10.0, items[1], 100.0), 10.0, "already in view: no slide");
    assert_eq!(slide::reveal(0.0, (0.0, 300.0), 100.0), 0.0, "taller than the room: its top");
    assert_eq!(slide::reveal(50.0, (20.0, 300.0), 100.0), 20.0);
}

#[test]
fn an_arrow_steps_one_tab() {
    let items = [(0.0, 50.0), (52.0, 82.0), (84.0, 124.0)];
    // Room for 100: the last tab is cut off; one step forward shows it whole.
    assert_eq!(slide::step(&items, 0.0, 100.0, true), 24.0);
    assert_eq!(slide::step(&items, 24.0, 100.0, true), 24.0, "nothing left to bring in");
    // Back: the first tab is cut off at the start.
    assert_eq!(slide::step(&items, 24.0, 100.0, false), 0.0);
    assert_eq!(slide::step(&items, 0.0, 100.0, false), 0.0);
}
