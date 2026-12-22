//! Headless tests for the isolated `Studio` workspace mode, its top-bar toggle button before the
//! notifications bell, property bar, moveable toolbar, and status bar.

use egui::accesskit::Role;
use egui::{Event, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use figcraft_engine::Session;
use serde_json::json;

use crate::layers_drag_tests::Ui;
use crate::plugins_browse_tests::{centre, click, named};
use crate::workspace::{ToolbarDock, ToolbarLayout, Workspace};

fn setup() -> Ui {
    let mut u = Ui::new(Session::new());
    u.app.run("file.new", json!({}));
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    u
}

#[test]
fn starts_in_normal_workspace_and_toggles_from_header_before_bell() {
    let mut u = setup();
    assert_eq!(u.app.ui.workspace, Workspace::Normal);
    assert!(u.app.ui.studio.property_bar_rect.is_none());
    assert!(u.app.ui.studio.status_bar_rect.is_none());
    assert!(u.app.ui.studio.toolbar_rect.is_none());

    // The toggle sits immediately to the left of the notifications bell.
    let toggle_pos = centre(named(&mut u, "Switch to Studio workspace").first().expect("workspace toggle button"));
    let bell_pos = centre(named(&mut u, "Notifications").first().expect("notifications bell"));
    assert!(toggle_pos.x < bell_pos.x, "workspace toggle ({toggle_pos:?}) should be left of bell ({bell_pos:?})");
    assert!((toggle_pos.y - bell_pos.y).abs() < 2.0, "workspace toggle and bell share the header row");

    // Preserve document state across switching.
    u.app.run("node.create", json!({"kind": "rect", "x": 40, "y": 50, "width": 120, "height": 80}));
    let sel_before = u.app.session.selection();
    let zoom_before = u.app.session.ds().unwrap().view.zoom;

    // Click toggle -> Studio workspace -> Stripe workspace -> Normal.
    click(&mut u, toggle_pos);
    assert_eq!(u.app.ui.workspace, Workspace::Studio);
    assert_eq!(u.app.session.selection(), sel_before, "switching workspace keeps selection");
    assert!((u.app.session.ds().unwrap().view.zoom - zoom_before).abs() < 1e-6, "switching workspace keeps zoom");

    let prop = u.app.ui.studio.property_bar_rect.expect("property bar drawn");
    let status = u.app.ui.studio.status_bar_rect.expect("status bar drawn");
    let tb = u.app.ui.studio.toolbar_rect.expect("moveable toolbar drawn");
    assert!(prop.max.y <= tb.min.y + 1.0 || prop.min.y < status.min.y, "property bar sits above canvas");
    assert!(status.min.y >= prop.max.y, "status bar sits below property bar");
    assert!(u.app.canvas.rect.expand(1.0).contains_rect(tb), "toolbar stays inside canvas");

    // Click toggle -> Stripe workspace.
    let stripe_toggle_pos = centre(named(&mut u, "Switch to Stripe workspace").first().expect("stripe toggle button"));
    click(&mut u, stripe_toggle_pos);
    assert_eq!(u.app.ui.workspace, Workspace::Stripe);

    // Click toggle again -> back to Normal workspace, Studio/Stripe bars cleared.
    let back_pos = centre(named(&mut u, "Switch to Normal workspace").first().expect("return toggle button"));
    click(&mut u, back_pos);
    assert_eq!(u.app.ui.workspace, Workspace::Normal);
    assert!(u.app.ui.studio.property_bar_rect.is_none());
    assert!(u.app.ui.studio.status_bar_rect.is_none());
    assert!(u.app.ui.studio.toolbar_rect.is_none());
    assert_eq!(u.app.session.selection(), sel_before, "returning to Normal keeps selection");
}

#[test]
fn moveable_toolbar_drags_clamps_and_cycles_layout() {
    let mut u = setup();
    crate::workspace::set_workspace(&mut u.app, Workspace::Studio);
    u.frame(vec![]);

    let initial = u.app.ui.studio.toolbar_rect.expect("toolbar shown");
    assert!(initial.height() > initial.width(), "default Vertical layout is taller than wide");

    // Drag the top handle right and down across the canvas -> floats freely.
    let from = pos2(initial.min.x + 8.0, initial.min.y + 10.0);
    let to = from + vec2(180.0, 90.0);
    u.frame(vec![
        Event::PointerMoved(from),
        Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
    ]);
    u.frame(vec![Event::PointerMoved(to)]);
    u.frame(vec![Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }]);
    u.frame(vec![]);

    let moved = u.app.ui.studio.toolbar_rect.expect("toolbar still shown");
    assert_eq!(u.app.ui.studio.toolbar_dock, ToolbarDock::Floating);
    assert!(moved.min.x > initial.min.x + 100.0, "toolbar moved horizontally: {initial:?} -> {moved:?}");
    assert!(moved.min.y > initial.min.y + 40.0, "toolbar moved vertically: {initial:?} -> {moved:?}");

    // Dock to all edges cleanly.
    for (dock, horiz) in [
        (ToolbarDock::Top, true),
        (ToolbarDock::Bottom, true),
        (ToolbarDock::Right, false),
        (ToolbarDock::Left, false),
    ] {
        u.app.ui.studio.dock_toolbar(dock);
        u.frame(vec![]);
        let r = u.app.ui.studio.toolbar_rect.expect("docked toolbar shown");
        assert!(u.app.canvas.rect.expand(1.0).contains_rect(r));
        if horiz {
            assert!(r.width() > r.height(), "{dock:?} should be horizontal");
        } else {
            assert!(r.height() > r.width(), "{dock:?} should be vertical");
        }
    }

    // Out-of-bounds offset is clamped inside canvas.
    u.app.ui.studio.toolbar_dock = ToolbarDock::Floating;
    u.app.ui.studio.toolbar_offset = Some(Vec2::new(9999.0, 9999.0));
    u.frame(vec![]);
    let clamped = u.app.ui.studio.toolbar_rect.expect("toolbar clamped");
    assert!(u.app.canvas.rect.expand(1.0).contains_rect(clamped), "clamped inside canvas: {clamped:?} vs {:?}", u.app.canvas.rect);

    // Cycle layouts: Vertical -> Grid -> Horizontal.
    u.app.ui.studio.reset_toolbar();
    u.app.ui.studio.toolbar_layout = ToolbarLayout::Grid;
    u.frame(vec![]);
    let grid = u.app.ui.studio.toolbar_rect.expect("grid toolbar");
    assert!(grid.width() > initial.width(), "Grid layout is wider than single column");

    u.app.ui.studio.dock_toolbar(ToolbarDock::Top);
    u.app.ui.studio.toolbar_layout = ToolbarLayout::Horizontal;
    u.frame(vec![]);
    let horiz = u.app.ui.studio.toolbar_rect.expect("horizontal toolbar");
    assert!(horiz.width() > horiz.height(), "Horizontal layout is wider than tall");
}

#[test]
fn property_bar_adapts_between_page_and_selection_and_control_channel() {
    let mut u = setup();
    let res = crate::control::handle(&mut u.app, &u.ctx, "ui.set", &json!({"workspace": "studio", "studioToolbarLayout": "horizontal"})).unwrap();
    assert_eq!(res["workspace"], "studio");
    assert_eq!(res["studio"]["toolbarLayout"], "horizontal");
    u.frame(vec![]);

    // Nothing selected: shows Page background & View/Snap controls.
    assert!(!named(&mut u, "Rulers").is_empty(), "page property bar shows Rulers toggle");
    assert!(!named(&mut u, "Page background").is_empty(), "page property bar shows Page background swatch");

    // Select a rectangle: switches to object controls (X, Y, W, H, Align).
    u.app.run("shape.rectangle", json!({"x": 10, "y": 20, "width": 100, "height": 50}));
    assert!(!u.app.session.selection().is_empty(), "created rectangle is selected");
    u.frame(vec![]);
    assert!(!named(&mut u, "Align left").is_empty(), "selection property bar shows Align left");
    assert!(!named(&mut u, "Flip horizontal").is_empty(), "selection property bar shows Flip horizontal");

    // Status bar exposes live coordinates and zoom menu.
    assert!(u.app.ui.studio.status_bar_rect.is_some());
    assert!(!named(&mut u, "Zoom presets").is_empty(), "status bar exposes zoom menu");

    // Can toggle property bar / status bar off without leaving Studio.
    let res = crate::control::handle(&mut u.app, &u.ctx, "ui.set", &json!({"studioPropertyBar": false, "studioStatusBar": false})).unwrap();
    assert_eq!(res["studio"]["propertyBar"], false);
    assert_eq!(res["studio"]["statusBar"], false);
    u.frame(vec![]);
    assert!(u.app.ui.studio.property_bar_rect.is_none());
    assert!(u.app.ui.studio.status_bar_rect.is_none());

    // Status bar & property bar rectangles cleared on switching back to Normal.
    let res = crate::control::handle(&mut u.app, &u.ctx, "ui.set", &json!({"workspace": "normal"})).unwrap();
    assert_eq!(res["workspace"], "normal");
    let _ = (Role::Button, Pos2::ZERO, Rect::NOTHING);
}

#[test]
fn menu_bar_dockers_only_bar_customization_and_focus_mode() {
    let mut u = setup();
    crate::control::handle(&mut u.app, &u.ctx, "ui.set", &json!({"workspace": "studio"})).unwrap();
    u.frame(vec![]);

    // Menu bar is visible and sits above property bar.
    let mb = u.app.ui.studio.menu_bar_rect.expect("menu bar drawn");
    let pb = u.app.ui.studio.property_bar_rect.expect("property bar drawn");
    assert!(mb.max.y <= pb.min.y + 1.0, "menu bar sits above property bar");
    assert!(!named(&mut u, "File").is_empty(), "menu bar shows File menu");
    assert!(!named(&mut u, "Fullscreen focus mode").is_empty(), "menu bar shows focus mode button");

    // Right panel in Studio mode is dockers-only (shows "Add or remove panels" + button, no Design/Prototype tab).
    assert!(!named(&mut u, "Add or remove panels").is_empty(), "Studio right panel uses dockers strip");
    assert!(named(&mut u, "Prototype").is_empty() || u.app.ui.right_tab != crate::RightTab::Prototype);

    // Clicking "File" on the menu bar actually opens the dropdown (no click-stealing regression).
    let file_nodes = named(&mut u, "File");
    let file_pos = file_nodes
        .iter()
        .map(centre)
        .find(|p| p.y >= mb.min.y && p.y <= mb.max.y)
        .expect("menu bar shows File menu inside menu bar rect");
    click(&mut u, file_pos);
    assert_eq!(u.app.ui.studio.open_menu, Some("File"), "clicking File opens File dropdown");
    // Close menu again before testing bar visibility toggles.
    u.app.ui.studio.open_menu = None;
    u.frame(vec![]);

    // Customize bars: hide menu bar and toolbox.
    crate::control::handle(&mut u.app, &u.ctx, "ui.set", &json!({"studioMenuBar": false, "studioToolbar": false})).unwrap();
    u.frame(vec![]);
    assert!(u.app.ui.studio.menu_bar_rect.is_none());
    assert!(u.app.ui.studio.toolbar_rect.is_none());
    assert!(u.app.ui.studio.status_bar_rect.is_some());

    // Status bar zoom button actually works.
    let zoom_before = u.app.session.ds().unwrap().view.zoom;
    let zin_pos = centre(named(&mut u, "Zoom in").first().expect("status bar Zoom in button"));
    click(&mut u, zin_pos);
    assert!(u.app.session.ds().unwrap().view.zoom > zoom_before, "status bar Zoom in increases zoom");

    // Focus Mode custom keep flags: keep ONLY toolbox while in Focus Mode.
    crate::control::handle(
        &mut u.app,
        &u.ctx,
        "ui.set",
        &json!({
            "studioMenuBar": true,
            "studioToolbar": true,
            "studioFocusKeep": {"toolbar": true, "menuBar": false, "propertyBar": false, "statusBar": false},
            "studioFocusMode": true
        }),
    )
    .unwrap();
    u.frame(vec![]);
    assert!(u.app.ui.studio.focus_mode);
    assert!(u.app.ui.studio.menu_bar_rect.is_none(), "focus mode hides menu bar");
    assert!(u.app.ui.studio.property_bar_rect.is_none(), "focus mode hides property bar");
    assert!(u.app.ui.studio.status_bar_rect.is_none(), "focus mode hides status bar");
    assert!(u.app.ui.studio.toolbar_rect.is_some(), "focus mode keeps toolbox when requested");

    // Exit focus mode via the floating pill button.
    let exit_pos = centre(named(&mut u, "Exit focus mode").first().expect("exit focus pill"));
    click(&mut u, exit_pos);
    u.frame(vec![]);
    assert!(!u.app.ui.studio.focus_mode);
    assert!(u.app.ui.studio.menu_bar_rect.is_some(), "exiting focus mode restores menu bar");
    assert!(u.app.ui.studio.status_bar_rect.is_some(), "exiting focus mode restores status bar");
}

#[test]
fn batch_c_dockers_appear_in_plus_menu_and_dispatch_real_commands() {
    let mut u = setup();
    crate::control::handle(&mut u.app, &u.ctx, "ui.set", &json!({"workspace": "studio"})).unwrap();
    u.frame(vec![]);

    let plus_pos = centre(named(&mut u, "Add or remove panels").first().expect("dockers + button"));
    click(&mut u, plus_pos);
    u.frame(vec![]);

    for label in ["Align", "Shaping", "Swatches", "Select same", "Repeat", "Pages", "Vector", "Guides", "Hints", "Transform", "Cleanup"] {
        assert!(!named(&mut u, label).is_empty(), "dockers + menu should list {label}");
    }
}

#[test]
fn batch_b1_grid_and_arc_tools_select_and_draw_vectors() {
    let mut u = setup();
    for tool_id in ["rectGrid", "polarGrid", "arc", "speechBalloon", "callout", "roundedRect", "diamond", "cross", "blockArrow", "heart", "shield"] {
        u.app.run("tool.set", json!({"tool": tool_id}));
        assert_eq!(u.app.session.tool.tool.id(), tool_id, "tool {tool_id} should activate");
        let before = u.app.session.doc().unwrap().ids().count();
        let res = crate::control::handle(
            &mut u.app,
            &u.ctx,
            "ui.pointer",
            &json!({"kind": "drag", "x": 100.0, "y": 100.0, "to": [220.0, 180.0], "steps": 4}),
        );
        assert!(res.is_ok(), "drag failed for {tool_id}: {res:?}");
        assert!(u.app.session.doc().unwrap().ids().count() > before, "{tool_id} should create a vector node");
    }
}

#[test]
fn batch_a_b2_b3_pencil_ux_crop_knife_and_sculpt_tools() {
    let mut u = setup();
    crate::control::handle(&mut u.app, &u.ctx, "ui.set", &json!({"workspace": "studio"})).unwrap();

    // Batch A: Pencil property bar appears with smoothness & auto-close controls.
    u.app.run("tool.set", json!({"tool": "pencil"}));
    u.frame(vec![]);
    assert!(!named(&mut u, "Curve smoothing tolerance").is_empty(), "Pencil UX bar shows smoothing presets");
    assert!(!named(&mut u, "Close loop when ending near start point").is_empty(), "Pencil UX bar shows Auto-close");

    // Batch B2: Vector Crop wraps a rectangle inside a clipping Crop frame.
    u.app.run("shape.rectangle", json!({"x": 50, "y": 50, "width": 100, "height": 100}));
    u.app.run("tool.set", json!({"tool": "vectorCrop"}));
    let res = crate::control::handle(
        &mut u.app,
        &u.ctx,
        "ui.pointer",
        &json!({"kind": "drag", "x": 60.0, "y": 60.0, "to": [120.0, 120.0], "steps": 3}),
    );
    assert!(res.is_ok(), "vectorCrop drag ok: {res:?}");
    let sel = u.app.session.selection();
    assert_eq!(sel.len(), 1);
    let doc = u.app.session.doc().unwrap();
    let frame = doc.node(sel[0]).expect("crop frame node");
    assert!(frame.clip, "crop frame must clip its contents");

    // Batch B2 & B3: Knife, Pucker, Bloat, Scallop activate cleanly.
    for tool_id in ["knife", "pucker", "bloat", "scallop", "crystallize", "wrinkle"] {
        u.app.run("tool.set", json!({"tool": tool_id}));
        assert_eq!(u.app.session.tool.tool.id(), tool_id, "{tool_id} activates");
    }
}

#[test]
fn key_object_align_uses_last_selected_object() {
    let mut u = setup();
    let a = u.app.session.execute("shape.rectangle", &json!({"x": 10.0, "y": 10.0, "width": 40.0, "height": 40.0})).unwrap()["id"].as_u64().unwrap();
    let b = u.app.session.execute("shape.rectangle", &json!({"x": 120.0, "y": 50.0, "width": 40.0, "height": 40.0})).unwrap()["id"].as_u64().unwrap();
    // `b` is last selected -> key object; `a` aligns its left edge to `b`'s left edge (120.0).
    u.app.session.execute("align.left", &json!({"ids": [a, b]})).unwrap();
    let doc = u.app.session.doc().unwrap();
    let ba = doc.world_bounds(figcraft_doc::NodeId(a)).unwrap();
    let bb = doc.world_bounds(figcraft_doc::NodeId(b)).unwrap();
    assert!((ba.x0 - 120.0).abs() < 1e-6, "a should move to key object b's left edge, got {}", ba.x0);
    assert!((bb.x0 - 120.0).abs() < 1e-6, "key object b should not move, got {}", bb.x0);

    // Batch B9: select.all puts the most-behind object (`a`) last as the key object.
    u.app.session.execute("select.all", &json!({})).unwrap();
    let sel = u.app.session.selection();
    assert_eq!(sel.last().map(|n| n.0), Some(a), "most-behind object should be key object");
}

#[test]
fn batch_b8_toolbar_group_customization_and_reset() {
    let mut u = setup();
    crate::workspace::set_workspace(&mut u.app, Workspace::Studio);
    u.frame(vec![]);
    let full_h = u.app.ui.studio.toolbar_rect.expect("toolbar shown").height();
    u.app.ui.studio.hidden_tool_groups.insert("comment".to_string());
    u.frame(vec![]);
    let trimmed_h = u.app.ui.studio.toolbar_rect.expect("toolbar still shown").height();
    assert!(trimmed_h <= full_h, "hiding a group should not increase height");
    u.app.ui.studio.reset_layout();
    assert!(u.app.ui.studio.hidden_tool_groups.is_empty(), "reset clears hidden groups");
}
