//! Tests of the overlay buttons' wiring: placing, launching, navigation.

use super::*;
use sqyre_domain::MacroMeta;
use sqyre_persist::DataDir;
use sqyre_ports::test_support::{FixedMonitors, SolidCapturer};
use sqyre_ports::{DesktopRect, MonitorLayout};
use std::sync::Arc;

fn app() -> (SqyreApp, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    (SqyreApp::load_headless(&data).expect("app loads"), dir)
}

#[test]
fn a_button_whose_points_monitor_is_missing_is_placed_from_0_0() {
    let library = Library::from_yaml(
        "programs:\n  Game:\n    coordinates:\n      1920x1080:\n        points:\n          Spot: { monitor: 2, x: 10, y: 20 }\n",
    )
    .expect("the library loads");
    let button = OverlayButton {
        point: CoordRef::parse("Game~Spot"),
        x: 7.0,
        y: 7.0,
        ..Default::default()
    };
    let first = DesktopRect::new(0, 0, 1920, 1080);
    let second = DesktopRect::new(1920, 0, 1920, 1080);
    let at = |rects: Vec<DesktopRect>| {
        let ctx = PlaceCtx {
            monitors: FixedMonitors::new(rects).monitors(),
            primary: None,
            live_scale: 2.0,
            ui_scale: 1.0,
        };
        resolve_xy(&library, &button, &ctx)
    };
    assert_eq!(at(vec![first, second]), (1940, 40));
    assert_eq!(at(vec![first]), (20, 40));
}

#[test]
fn a_click_drained_on_a_frame_launches_through_the_one_path() {
    let (mut app, _dir) = app();
    let scope = Path::root();
    assert!(app.core.commit(
        vec![Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new("Farm"),
            MacroMeta::default(),
        )],
        &scope,
    ));
    app.refresh_derived();
    app.handle_overlay_clicks(vec![OverlayClick::Macro(EntityName::new("Farm"))]);
    assert_eq!(
        app.running_macro.as_ref().map(|n| n.as_str()),
        Some("Farm"),
        "the click launched Farm as a run"
    );
    assert_eq!(
        app.overlay_running.lock().as_ref().map(|n| n.as_str()),
        Some("Farm"),
        "the run-session mark follows the launch"
    );
}

#[test]
fn a_settings_change_pushes_detection_exactly_once() {
    let (mut app, _dir) = app();
    // load pushed the initial value once.
    assert_eq!(
        app.detection_pushed,
        Some(app.core.settings.value.overlay.buttons_in_detection)
    );
    app.core.settings.value.overlay.buttons_in_detection = false;
    app.push_detection_setting();
    app.push_detection_setting();
    assert_eq!(app.detection_pushed, Some(false));
}

#[test]
fn appear_in_detection_reaches_the_capturer_once_per_change() {
    let (mut app, _dir) = app();
    let capturer = Arc::new(SolidCapturer::new(
        DesktopRect::new(0, 0, 100, 100),
        [0, 0, 0],
    ));
    app.core.platform.adapters.capturer = capturer.clone();
    app.core.settings.value.overlay.buttons_in_detection = false;
    app.push_detection_setting();
    app.push_detection_setting();
    app.core.settings.value.overlay.buttons_in_detection = true;
    app.push_detection_setting();
    assert_eq!(capturer.buttons_in_detection(), [false, true]);
}

#[test]
fn frames_without_a_commit_do_not_rebuild_the_snapshot() {
    let (mut app, _dir) = app();
    app.sync_overlay_frame();
    let gen = app.overlay_gen;
    assert!(gen >= 1, "first frame built the snapshot");
    app.sync_overlay_frame();
    app.sync_overlay_frame();
    assert_eq!(app.overlay_gen, gen, "no commit, no rebuild");
    app.refresh_derived();
    app.sync_overlay_frame();
    assert_eq!(app.overlay_gen, gen + 1, "a commit rebuilds once");
}

/// The hub's and a button's own navigation leaves a page as its
/// tabs do: what was open over it closes, and the Data Editor
/// lists the tab it lands on.
#[test]
fn overlay_navigation_leaves_the_page_as_its_tabs_do() {
    use crate::test_support::{app_with_macro, commit_program};
    use crate::view::macros::TreePopup;
    use sqyre_overlay::OverlayButtonContextAction;

    let over_the_tree = || {
        let (mut app, dir, _, action) = app_with_macro();
        app.selected_program = Some(commit_program(&mut app, "Game"));
        app.tree_popup = Some(TreePopup::Delays);
        app.logs.open(action);
        (app, dir, action)
    };
    for (action, tab, name) in [
        (HubAction::NewPoint, DataTab::Points, "Spot"),
        (HubAction::NewSearchArea, DataTab::SearchAreas, "Zone"),
        (HubAction::ScreenCap, DataTab::ScreenCap, "Zone"),
    ] {
        let (mut app, _dir, find) = over_the_tree();
        app.data_tab = match tab {
            DataTab::ScreenCap => DataTab::SearchAreas,
            tab => tab,
        };
        app.new_data_entity(&Path::root());
        app.data_tab = DataTab::Items;
        app.recompute_data_rows();
        app.page = PageKind::Macros;
        app.tree_popup = Some(TreePopup::Delays);
        app.logs.open(find);
        app.hub_satellite(action);
        assert_eq!(app.page, PageKind::Data);
        assert_eq!(app.data_tab, tab);
        assert_eq!(app.tree_popup, None, "{name}: the popup closed");
        assert!(app.logs.view().is_none(), "{name}: Logs closed");
        assert_eq!(app.data_rows.len(), 1, "{name}: its tab's rows");
    }
    let (mut app, _dir, _) = over_the_tree();
    app.hub_satellite(HubAction::ToggleWindow);
    assert!(app.tray_hidden, "hidden");
    app.hub_satellite(HubAction::ToggleWindow);
    assert!(!app.tray_hidden, "and shown again");
    app.handle_overlay_context(OverlayButtonContextAction::OpenSettings {
        button_id: "Game~Farm".to_string(),
    });
    assert_eq!(app.page, PageKind::Settings);
    assert_eq!(app.selected_section, SettingsSection::Overlay);
    assert_eq!(app.tree_popup, None, "Open Settings closed the popup");
    assert!(app.logs.view().is_none(), "Open Settings closed Logs");
}

/// A key recorder is the page's surface too: leaving cancels it
/// and gives the hotkeys back.
#[test]
fn overlay_navigation_cancels_an_open_key_recorder() {
    let (mut app, _dir, _, _) = crate::test_support::app_with_macro();
    app.ensure_meta_draft();
    let record = crate::view::macros::macro_settings_path()
        .child(sqyre_ui::Segment::Named("Hotkey"))
        .child(sqyre_ui::Segment::Field("hotkey"))
        .child(sqyre_ui::Segment::Field("record"));
    app.open_key_record(&record);
    assert!(app.key_record.is_some(), "the recorder opened");
    assert!(app.core.platform.bridges.chords.is_suspended());
    app.hub_satellite(HubAction::NewPoint);
    assert!(app.key_record.is_none(), "leaving cancelled it");
    assert!(
        !app.core.platform.bridges.chords.is_suspended(),
        "hotkeys are back"
    );
}
