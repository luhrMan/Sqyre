//! Tests of the overlay buttons' wiring: placing, launching, navigation.

use super::*;
use sqyre_domain::MacroMeta;
use sqyre_ports::test_support::{FixedMonitors, SolidCapturer};
use sqyre_ports::{DesktopRect, MonitorLayout};
use sqyre_ui::{App, Command, Intent};

use crate::data::draft::DataDraft;
use crate::data::DataEdits;
use crate::test_support::{
    app_with_macro, commit_program, fixture_app, macros_view, settings_view,
};
use crate::SqyreApp;

/// Pick `action` in the hub's fan.
fn pick_satellite(app: &mut SqyreApp, action: HubAction) {
    let asked = app.overlay.satellite(action);
    app.carry_out(asked);
}

#[test]
fn a_button_whose_points_monitor_is_missing_keeps_its_own_position() {
    let library = Library::from_yaml(
        "programs:\n  Game:\n    coordinates:\n      1920x1080:\n        points:\n          Spot: { monitor: 2, x: 10.4, y: 19.7 }\n",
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
    assert_eq!(at(vec![first]), (7, 7), "its stored position");
}

#[test]
fn a_click_drained_on_a_frame_launches_through_the_one_path() {
    let (mut app, _dir) = fixture_app();
    let scope = Path::root();
    assert!(app.core.commit(
        vec![Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new("Farm"),
            MacroMeta::default(),
        )],
        &scope,
    ));
    app.refresh_derived();
    let click = OverlayClick::Macro(EntityName::new("Farm"));
    let asked = app.overlay.clicked(click);
    app.carry_out(asked);
    assert_eq!(
        app.run
            .view(&app.core.platform.prompts)
            .running_macro
            .as_deref(),
        Some("Farm"),
        "the click launched Farm as a run"
    );
}

#[test]
fn a_settings_change_pushes_detection_exactly_once() {
    let (mut app, _dir) = fixture_app();
    // load pushed the initial value once.
    assert_eq!(
        app.overlay.detection_pushed,
        Some(app.core.settings.value.overlay.buttons_in_detection)
    );
    app.core.settings.value.overlay.buttons_in_detection = false;
    app.overlay.follow_settings(&app.core);
    app.overlay.follow_settings(&app.core);
    assert_eq!(app.overlay.detection_pushed, Some(false));
}

#[test]
fn appear_in_detection_reaches_the_capturer_once_per_change() {
    let (mut app, _dir) = fixture_app();
    let capturer = Arc::new(SolidCapturer::new(
        DesktopRect::new(0, 0, 100, 100),
        [0, 0, 0],
    ));
    app.core.platform.adapters.capturer = capturer.clone();
    app.core.settings.value.overlay.buttons_in_detection = false;
    app.overlay.follow_settings(&app.core);
    app.overlay.follow_settings(&app.core);
    app.core.settings.value.overlay.buttons_in_detection = true;
    app.overlay.follow_settings(&app.core);
    assert_eq!(capturer.buttons_in_detection(), [false, true]);
}

#[test]
fn frames_without_a_commit_do_not_rebuild_the_snapshot() {
    let (mut app, _dir) = fixture_app();
    app.sync_overlay();
    let gen = app.overlay.built;
    assert!(gen >= 1, "first frame built the snapshot");
    app.sync_overlay();
    app.sync_overlay();
    assert_eq!(app.overlay.built, gen, "no commit, no rebuild");
    app.refresh_derived();
    app.sync_overlay();
    assert_eq!(app.overlay.built, gen + 1, "a commit rebuilds once");
}

/// The hub's and a button's own navigation leaves a page as its
/// tabs do: what was open over it closes, and the Data Editor
/// lists the tab it lands on.
#[test]
fn overlay_navigation_leaves_the_page_as_its_tabs_do() {
    use crate::test_support::{commit_program, data_view, select_program};
    use crate::view::macros::TreePopup;

    let over_the_tree = || {
        let (mut app, dir, _, action) = app_with_macro();
        let game = commit_program(&mut app, "Game");
        select_program(&mut app, game);
        app.macros.open_popup(TreePopup::Delays);
        app.logs.open(action);
        (app, dir, action)
    };
    for (action, tab, name) in [
        (HubAction::NewPoint, DataTab::Points, "Spot"),
        (HubAction::NewSearchArea, DataTab::SearchAreas, "Zone"),
        (HubAction::ScreenCap, DataTab::ScreenCap, "Zone"),
    ] {
        let (mut app, _dir, find) = over_the_tree();
        let made_on = match tab {
            DataTab::ScreenCap => DataTab::SearchAreas,
            tab => tab,
        };
        app.data.show_tab(&app.core, made_on);
        app.data.new_entity(&mut app.core, &Path::root());
        app.data.show_tab(&app.core, DataTab::Items);
        app.page = PageKind::Macros;
        app.macros.open_popup(TreePopup::Delays);
        app.logs.open(find);
        pick_satellite(&mut app, action);
        assert_eq!(app.page, PageKind::Data);
        assert_eq!(app.data.tab(), tab);
        assert!(
            macros_view(&mut app).popup.is_none(),
            "{name}: the popup closed"
        );
        assert!(app.logs.view().is_none(), "{name}: Logs closed");
        let rows = data_view(&mut app).lists.entities;
        assert_eq!(rows.len(), 1, "{name}: its tab's rows");
    }
    let (mut app, _dir, _) = over_the_tree();
    pick_satellite(&mut app, HubAction::ToggleWindow);
    assert!(app.tray_hidden, "hidden");
    pick_satellite(&mut app, HubAction::ToggleWindow);
    assert!(!app.tray_hidden, "and shown again");
    let pick = OverlayButtonContextAction::OpenSettings {
        button_id: "Game~Farm".to_string(),
    };
    let asked = menu_picked(&mut app.core, pick);
    app.carry_out(asked);
    assert_eq!(app.page, PageKind::Settings);
    assert_eq!(settings_view(&mut app).selected, SettingsSection::Overlay);
    assert!(
        macros_view(&mut app).popup.is_none(),
        "Open Settings closed the popup"
    );
    assert!(app.logs.view().is_none(), "Open Settings closed Logs");
}

/// A key recorder is the page's surface too: leaving cancels it
/// and gives the hotkeys back.
#[test]
fn overlay_navigation_cancels_an_open_key_recorder() {
    let (mut app, _dir, _, _) = app_with_macro();
    app.sync_forms();
    let record = crate::view::macros::macro_settings_path()
        .child(sqyre_ui::Segment::Named("Hotkey"))
        .child(sqyre_ui::Segment::Field("hotkey"))
        .child(sqyre_ui::Segment::Field("record"));
    app.open_key_record(&record);
    assert!(app.macros.records_key(), "the recorder opened");
    assert!(app.core.platform.bridges.chords.is_suspended());
    pick_satellite(&mut app, HubAction::NewPoint);
    assert!(!app.macros.records_key(), "leaving cancelled it");
    assert!(
        !app.core.platform.bridges.chords.is_suspended(),
        "hotkeys are back"
    );
}

/// While macro recording captures, the hub fan snaps shut
/// (recording-input.md); the buttons themselves clear through
/// the empty snapshot sync (overlay crate test).
#[test]
fn capturing_snaps_the_hub_fan_shut() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let state = harness.state_mut();
    state.overlay.hub_fan_expanded = true;
    state.core.platform.bridges.recording.arm();
    assert!(
        state.core.platform.bridges.recording.is_armed(),
        "recording is armed"
    );
    harness.run_steps(2);
    assert!(
        !harness.state().overlay.hub_fan_expanded,
        "the fan snapped shut while capturing"
    );
    assert!(
        harness.state().core.platform.bridges.recording.is_armed(),
        "the frame did not consume the recording"
    );
}

/// The Quick Access Hub can be disabled; with it off, the
/// overlay snapshot carries no hub (data-editor-forms.md).
#[test]
fn hub_button_can_be_disabled() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    crate::test_support::show_left(&mut harness);
    harness.click_label("General");
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    harness.click_label("Quick Access Hub");
    harness.run_steps(2);
    harness.click_checkbox_label("Enabled");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        match state.data.edited() {
            Some(DataDraft::OverlayButton(open)) => {
                assert!(!open.draft.value.enabled, "the hub draft is disabled");
            }
            _other => panic!("hub draft open"),
        }
        let path = state.data.scope();
        state.apply(vec![Intent::Run(path, Command::Save)]);
    }
    harness.run_steps(2);
    let state = harness.state();
    let snapshot = state
        .overlay
        .snapshot
        .as_ref()
        .expect("the overlay snapshot is built");
    assert!(snapshot.hub.is_empty(), "no hub reaches the overlay");
    let library = state.core.library.handle.library().clone();
    let general = library.program(&NameKey::of("General")).expect("General");
    let (_, _, hub) = general
        .overlay_buttons
        .entries()
        .find(|(_, name, _)| name.as_str() == "Quick Access Hub")
        .expect("the hub button");
    assert!(!hub.enabled, "Save landed the disable");
}

/// A button made as Settings has new ones counts nothing as changed, until
/// Settings changes (layout.md).
#[test]
fn a_new_buttons_advanced_counts_against_the_settings_look() {
    use crate::test_support::{commit_program, open_data_editor, select_program, tagged_macro};

    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    tagged_macro(&mut app, "Farm", &[]);
    select_program(&mut app, game);
    let overlay = &mut app.core.settings.value.overlay;
    overlay.default_corner_radius = 20.0;
    overlay.default_gate_interval_ms = 900;
    app.apply(vec![]);
    let mut harness = open_data_editor(app);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    harness.click_label("New overlay buttons");
    harness.run_steps(3);
    crate::test_support::show_right(&mut harness);
    harness.click_checkbox_label("Show when found");
    harness.run_steps(3);
    assert!(
        !harness.has_label_contains("changed)"),
        "neither its look nor Show when found's interval"
    );
    harness
        .state_mut()
        .core
        .settings
        .value
        .overlay
        .default_corner_radius = 30.0;
    harness.state_mut().apply(vec![]);
    harness.run_steps(2);
    assert!(
        harness.has_label("Advanced (1 changed)"),
        "a new look since"
    );
}

/// The button being edited shows on the desktop as its form has it,
/// unsaved edits included (`OverlaySnapshot::preview`).
#[test]
fn the_previewed_button_follows_its_form() {
    use crate::test_support::{commit_program, open_data_editor, select_program, tagged_macro};
    type Harness = sqyre_ui::test::Harness<SqyreApp>;

    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    tagged_macro(&mut app, "Farm", &[]);
    select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    harness.click_label("New overlay buttons");
    harness.run_steps(3);
    crate::test_support::show_right(&mut harness);
    let in_form = |harness: &Harness| match harness.state().data.edited() {
        Some(DataDraft::OverlayButton(open)) => open.draft.value.clone(),
        _other => panic!("the button's form is open"),
    };
    let previewed = |harness: &Harness| {
        let snapshot = harness.state().overlay.snapshot.as_ref();
        let preview = snapshot.and_then(|snapshot| snapshot.preview.as_ref());
        preview.expect("the button is previewed").button.clone()
    };
    assert_eq!(previewed(&harness), in_form(&harness), "as it was made");

    let before = in_form(&harness);
    harness.open_advanced();
    for field in ["X", "Size", "Corner radius"] {
        harness.click_button_label(&format!("Increase {field}"));
        harness.run_steps(3);
    }
    let edited = in_form(&harness);
    assert!(edited.x > before.x, "the form took the new place");
    assert!(edited.size > before.size, "and the new size");
    assert!(
        harness.state().data.is_unsaved(DataEdits::Form),
        "none of it is saved"
    );
    assert_eq!(
        previewed(&harness),
        edited,
        "the button on the desktop is as the form has it"
    );
}

/// The hub being edited is on the desktop once, as its form has it.
#[test]
fn the_edited_hub_shows_once_as_its_form_has_it() {
    use crate::test_support::{open_data_editor, show_left, show_right, use_middle};

    let (app, _dir) = fixture_app();
    let mut harness = open_data_editor(app);
    show_left(&mut harness);
    harness.click_label("General");
    harness.run_steps(2);
    use_middle(&mut harness);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    harness.click_label("Quick Access Hub");
    harness.run_steps(3);
    show_right(&mut harness);
    harness.open_advanced();
    harness.click_button_label("Increase Size");
    harness.run_steps(3);
    let state = harness.state();
    assert!(state.data.is_unsaved(DataEdits::Form), "nothing is saved");
    let Some(DataDraft::OverlayButton(open)) = state.data.edited() else {
        panic!("the hub's form is open");
    };
    let snapshot = state.overlay.snapshot.as_ref().expect("a snapshot");
    assert!(snapshot.preview.is_none(), "no second hub");
    let [face] = snapshot.hub.as_slice() else {
        panic!("only the hub's face shows while it is placed");
    };
    // The face is laid out in `f32`.
    assert_eq!(face.button.size as f32, open.draft.value.size as f32);
}

#[test]
fn a_phones_density_enlarges_the_buttons_and_moves_none() {
    use sqyre_persist::InProgram;
    let (mut app, _dir) = fixture_app();
    let program = commit_program(&mut app, "Game");
    let library = app.core.library.handle.library();
    let target = library.target::<kind::Program>(program).expect("target");
    let farm = OverlayButton {
        x: 200.0,
        y: 300.0,
        enabled: true,
        ..OverlayButton::default()
    };
    assert!(app.core.commit(
        vec![
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Farm"), MacroMeta::default(),),
            Op::create::<OverlayButton>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::new("Farm"),
                },
                farm,
            ),
        ],
        &Path::root(),
    ));
    let editing = Editing {
        tab_shows: false,
        selected: None,
        draft: None,
    };
    let plain = build_snapshot(&app.core, &editing, 1.0);
    let dense = build_snapshot(&app.core, &editing, 2.5);
    let place = |of: &OverlaySnapshot| (of.buttons[0].x, of.buttons[0].y);
    assert_eq!(place(&dense), place(&plain));
    assert_eq!(dense.ui_scale, plain.ui_scale * 2.5);
}
