//! View ▸ Curvature comb: a View toggle that starts off, shows in the menu and does not outlive
//! its file.

use serde_json::json;

use crate::Session;

#[test]
fn the_curvature_comb_starts_off_and_toggles() {
    let mut s = Session::new();
    assert_eq!(crate::cmd::view::checked(&s, "view.curvatureComb"), Some(false));
    s.execute("view.curvatureComb", &json!({})).unwrap();
    assert!(s.ds().unwrap().view.show_curvature);
    assert_eq!(crate::cmd::view::checked(&s, "view.curvatureComb"), Some(true));
    s.execute("view.curvatureComb", &json!({"on": false})).unwrap();
    assert!(!s.ds().unwrap().view.show_curvature);
}

#[test]
fn a_new_file_does_not_open_with_the_comb_on() {
    let mut s = Session::new();
    s.execute("view.curvatureComb", &json!({"on": true})).unwrap();
    s.execute("file.new", &json!({})).unwrap();
    assert!(!s.ds().unwrap().view.show_curvature);
}

#[test]
fn the_menu_lists_it() {
    assert!(crate::catalog::MENU.iter().any(|m| m.id == "view.curvatureComb"));
}
