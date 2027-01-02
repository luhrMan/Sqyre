//! Tests of recordings and their review.

use std::sync::Arc;

use sqyre_domain::{kind, EntityName, MonitorSlot, NameKey};
use sqyre_persist::{InProgram, Op};
use sqyre_ports::outline_geometry::marker_rect;
use sqyre_ports::test_support::{FixedMonitors, SolidCapturer};
use sqyre_ports::DesktopRect;
use sqyre_ui::test::Harness;
use sqyre_ui::{App, Command, Intent, Path};

use super::{temporary, Review};
use crate::test_support::{
    app_with_macro, commit_program, fixture_app, macros_view, record_clicks, refuse_saves,
    tagged_macro,
};
use crate::view::overlays::recorded_path;
use crate::view::PageKind;
use crate::SqyreApp;

/// With the setting on (its default), arming a screen pick
/// hides the window for the capture and finishing shows it
/// again; with it off the window stays (`recording-input.md`).
#[test]
fn hide_during_recording_follows_the_setting_and_the_arm() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .core
            .settings
            .value
            .ui
            .hide_app_during_recording,
        "the setting defaults on"
    );
    harness.open_picker("Search area");
    harness.run_steps(3);
    harness.click_button_label("Pick Search area on screen");
    harness.run_steps(2);
    assert!(
        harness.state().core.cx.hidden_for_recording(),
        "armed with the setting on hides the window"
    );
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .screen_click
            .left_press_at(10, 20);
        state
            .core
            .platform
            .bridges
            .screen_click
            .left_press_at(110, 70);
    }
    harness.run_steps(2);
    assert!(
        !harness.state().core.cx.hidden_for_recording(),
        "finished shows it again"
    );
    harness
        .state_mut()
        .core
        .settings
        .value
        .ui
        .hide_app_during_recording = false;
    harness.open_picker("Search area");
    harness.run_steps(3);
    harness.click_button_label("Pick Search area on screen");
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .core
            .platform
            .bridges
            .screen_click
            .is_armed(),
        "armed again"
    );
    assert!(
        !harness.state().core.cx.hidden_for_recording(),
        "with the setting off the window stays"
    );
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .screen_click
            .left_press_at(10, 20);
        state
            .core
            .platform
            .bridges
            .screen_click
            .left_press_at(110, 70);
    }
    harness.run_steps(2);
    assert!(
        !harness.state().macros.picks_on_screen(),
        "a pick finishes in a visible window too"
    );
}

/// Farm with one click recorded and Esc pressed, a frame later.
fn click_recorded() -> (SqyreApp, tempfile::TempDir) {
    let (mut app, dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    record_clicks(&mut app, &[(100, 100)]);
    (app, dir)
}

/// A new program Game with a point at each x, 100 down.
fn game_with_points(app: &mut SqyreApp, points: &[(&str, i64)]) {
    let game = commit_program(app, "Game");
    let side = |length| std::num::NonZeroU32::new(length).expect("not zero");
    for (name, x) in points {
        let library = app.core.library.handle.library();
        let place = InProgram {
            program: library.target(game).expect("Game"),
            at: sqyre_domain::Resolution::new(side(1920), side(1080)),
            name: EntityName::<kind::Point>::new(*name),
        };
        let point = sqyre_domain::Point {
            x: sqyre_domain::ScalarValue::Int(*x),
            y: sqyre_domain::ScalarValue::Int(100),
            ..Default::default()
        };
        assert!(app
            .core
            .commit(vec![Op::create(place, point)], &Path::root()));
    }
    app.refresh_derived();
}

fn tree_labels(app: &mut SqyreApp) -> Vec<String> {
    let rows = macros_view(app).rows;
    rows.iter().map(|row| row.label.clone()).collect()
}

/// The names of the Temporary program's points.
fn temporary_points(app: &SqyreApp) -> Vec<String> {
    let library = app.core.library.handle.library();
    library
        .program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
        .expect("temporary program seeded")
        .coordinates
        .values()
        .flat_map(|bucket| bucket.points.entries())
        .map(|(_, name, _)| name.as_str().to_string())
        .collect()
}

#[test]
fn a_recording_is_added_as_one_commit_when_asked() {
    let (mut app, _dir) = click_recorded();
    let review = &app.macros.recorded.pending.as_ref().expect("asks").review;
    let labels = review.actions.iter().map(|action| action.label.as_str());
    let asked = labels.collect::<Vec<_>>().join("\n");
    let (moved, pressed) = (asked.find("Move"), asked.find("Press"));
    assert!(moved.is_some() && moved < pressed, "in order: {asked}");
    assert_eq!(tree_labels(&mut app), ["Loop"], "not added yet");

    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(!app.macros.asks_about_recording());
    let labels = tree_labels(&mut app);
    assert_eq!(labels.len(), 3, "{labels:?}");
    assert!(labels[1].contains("Move") && labels[2].contains("Press"));
    assert_eq!(temporary_points(&app), ["Rec001"]);
    let selected = app.macros.selected_action().map(sqyre_ui::TreeNode::Action);
    assert_eq!(
        selected,
        Some(macros_view(&mut app).rows[1].node),
        "the first is selected"
    );

    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    assert_eq!(tree_labels(&mut app), ["Loop"], "one undo removes it all");
    assert!(temporary_points(&app).is_empty());
}

#[test]
fn a_cancelled_recording_leaves_nothing_behind() {
    for end in [
        Intent::Close(recorded_path()),
        Intent::Open(crate::view::overlays::palette_path()),
    ] {
        let (mut app, _dir) = click_recorded();
        app.apply(vec![end]);
        assert!(!app.macros.asks_about_recording());
        app.apply(vec![Intent::Confirm(recorded_path())]);
        assert_eq!(tree_labels(&mut app), ["Loop"]);
        assert!(temporary_points(&app).is_empty());
    }
}

#[test]
fn a_recording_names_its_points_when_it_is_added() {
    let (mut app, _dir) = click_recorded();
    temporary::create_point(&mut app.core, 5, 5).expect("a pick lands");
    assert_eq!(temporary_points(&app), ["Rec001"]);

    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert_eq!(temporary_points(&app), ["Rec001", "Rec002"]);
    let labels = tree_labels(&mut app);
    assert!(labels[1].contains("Rec002"), "its own point: {labels:?}");
}

/// Its review, to choose in.
fn review(app: &mut SqyreApp) -> &mut Review {
    &mut app.macros.recorded.pending.as_mut().expect("asks").review
}

#[test]
fn only_the_checked_actions_of_a_recording_are_added() {
    let (mut app, _dir) = click_recorded();
    review(&mut app).actions[0].keep = false;
    app.apply(vec![Intent::Confirm(recorded_path())]);
    let labels = tree_labels(&mut app);
    assert_eq!(labels.len(), 2, "{labels:?}");
    assert!(labels[1].contains("Press"));
    assert!(temporary_points(&app).is_empty(), "no Move, no point");

    let (mut app, _dir) = click_recorded();
    for action in &mut review(&mut app).actions {
        action.keep = false;
    }
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(
        app.macros.asks_about_recording(),
        "nothing to add: it says so"
    );
}

#[test]
fn a_recorded_point_takes_the_name_typed_for_it() {
    let (mut app, _dir) = click_recorded();
    temporary::create_point(&mut app.core, 5, 5).expect("a pick lands");
    review(&mut app).points[0].name = "rec001".into();
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(app.macros.asks_about_recording(), "the name is taken");

    review(&mut app).points[0].name = "Chest".into();
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert_eq!(temporary_points(&app), ["Chest", "Rec001"]);
    assert!(tree_labels(&mut app)[1].contains("Chest"));
}

#[test]
fn a_recorded_move_can_go_to_a_saved_point_nearby() {
    let (app, _dir) = click_recorded();
    let events = {
        let pending = app.macros.recorded.pending.as_ref().expect("asks");
        (pending.started, pending.events.clone())
    };
    let mut app = app;
    game_with_points(&mut app, &[("Far", 90), ("Door", 103), ("Elsewhere", 400)]);
    app.ask_recorded(events.0, events.1.clone());
    let near = review(&mut app).points[0]
        .near
        .as_mut()
        .expect("one is near");
    assert_eq!(near.label, "Use Door in Game (3 px away)");
    assert!(!near.used, "only when asked");
    near.used = true;
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(temporary_points(&app).is_empty(), "no new point");
    assert!(tree_labels(&mut app)[1].contains("Door"));

    app.core.settings.value.runtime.record_snap_point_px = 0;
    app.ask_recorded(events.0, events.1);
    assert!(review(&mut app).points[0].near.is_none(), "0 px: none");
}

#[test]
fn a_recording_waits_for_a_run_to_end() {
    let (mut app, _dir) = click_recorded();
    app.launch_selected();
    assert!(app.run.is_running());
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(app.macros.asks_about_recording(), "still there to add");
    assert_eq!(tree_labels(&mut app), ["Loop"]);

    crate::test_support::forget_run(&mut app);
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert_eq!(tree_labels(&mut app).len(), 3);
}

#[test]
fn the_record_shortcut_is_refused_where_a_recording_has_nowhere_to_go() {
    let press = |app: &mut SqyreApp| {
        app.hooks.record_sink()();
        app.poll();
    };
    let says = |app: &SqyreApp, text: &str| {
        let problems = app.core.report.problems.lock();
        let said = problems.iter().any(|p| p.message.contains(text));
        drop(problems);
        said
    };

    let (mut app, _dir) = click_recorded();
    press(&mut app);
    assert!(app.macros.asks_about_recording(), "the last one is kept");
    assert!(says(&app, "Add or cancel the last recording first"));

    app.apply(vec![Intent::Close(recorded_path())]);
    // A run job parked until released below, so the run is still going
    // in the frame that takes the press.
    let (released_tx, released_rx) = std::sync::mpsc::channel::<()>();
    let job = app.core.platform.jobs.spawn(move || {
        let _ = released_rx.recv();
    });
    app.run.started(EntityName::new("Farm"), None, job);
    press(&mut app);
    assert!(says(&app, "Stop the run to record"));

    crate::test_support::forget_run(&mut app);
    drop(released_tx);
    app.macros.selection.loaded = None;
    press(&mut app);
    assert!(says(&app, "Select a macro to record into"));
    assert!(!app.core.platform.bridges.recording.is_armed());
}

#[test]
fn an_empty_recording_asks_nothing() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    app.core.platform.bridges.recording.arm();
    app.core.platform.bridges.recording.on_escape();
    app.poll();
    assert!(!app.macros.asks_about_recording());
}

#[test]
fn a_recording_whose_save_fails_can_be_added_again() {
    let (mut app, _dir) = click_recorded();
    let refused = refuse_saves(&app);
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(app.macros.asks_about_recording(), "still there to add");
    assert_eq!(tree_labels(&mut app), ["Loop"]);
    drop(refused);
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert_eq!(tree_labels(&mut app).len(), 3);
}

/// The prompt itself: Esc leaves it, and its Add button adds.
#[test]
fn the_recording_prompt_shows_and_adds() {
    let (app, _dir) = click_recorded();
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label_contains("Add 2 recorded actions?"));
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    assert!(harness.has_label_contains("Add 2 recorded actions?"));
    assert!(harness.has_label_contains("Point 1"));
    assert!(harness.has_label("Point name"));
    harness.click_label("Add");
    harness.run_steps(2);
    assert_eq!(tree_labels(harness.state_mut()).len(), 3);
    assert!(!harness.has_label_contains("recorded actions?"));
}

/// Point at the widget `label` names in the prompt: what is outlined on the
/// desktop then, and whether its tooltip says `at`.
fn pointed_at(harness: &mut Harness<SqyreApp>, label: &str, at: &str) -> (Vec<DesktopRect>, bool) {
    // Away first, so that nothing is left of another row's.
    harness.hover_label("Cancel");
    harness.run_steps(4);
    assert_eq!(harness.state().previewed_places(), [], "the pointer left");
    assert!(!harness.has_label(at), "no tooltip before {label}");
    harness.hover_label(label);
    harness.run_steps(4);
    (harness.state().previewed_places(), harness.has_label(at))
}

/// Each row of the prompt that names a place pictures and outlines it, on
/// whichever monitor it is, before any of it is saved.
#[test]
fn a_recordings_places_are_pictured_and_outlined_before_they_are_saved() {
    let (mut app, _dir) = fixture_app();
    let monitors = vec![
        DesktopRect::new(0, 0, 1920, 1080),
        DesktopRect::new(1920, 0, 2560, 1440),
    ];
    let all = DesktopRect::new(0, 0, 4480, 1440);
    app.core.platform.adapters.monitors = Arc::new(FixedMonitors::new(monitors));
    app.core.platform.adapters.capturer = Arc::new(SolidCapturer::new(all, [40, 60, 80]));
    tagged_macro(&mut app, "Farm", &[]);
    game_with_points(&mut app, &[("Door", 103)]);
    record_clicks(&mut app, &[(100, 100), (2120, 300)]);
    let second = MonitorSlot::new(std::num::NonZeroU32::new(2).expect("from 1"));
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);

    let label = |harness: &mut Harness<SqyreApp>, index: usize| {
        let action = &review(harness.state_mut()).actions[index];
        format!("{}. {}", index + 1, action.label)
    };
    let door = "Use Door in Game (3 px away)";
    let first_move = label(&mut harness, 0);
    let press = label(&mut harness, 1);
    let shown = |x, y| (vec![marker_rect(x, y)], true);
    assert_eq!(
        pointed_at(&mut harness, &press, "100, 100"),
        (vec![], false),
        "a Press names no place"
    );
    for row in [&*first_move, "Point 1"] {
        let at = pointed_at(&mut harness, row, "100, 100");
        assert_eq!(at, shown(100, 100), "{row}");
    }
    assert_eq!(pointed_at(&mut harness, door, "103, 100"), shown(103, 100));
    harness.audit_shot("recorded-point-tooltip");

    let looked_at = |harness: &Harness<SqyreApp>| {
        let cx = &harness.state().core.cx;
        cx.monitor_look(second).is_some()
    };
    assert!(!looked_at(&harness), "nothing on it was pointed at");
    assert_eq!(
        pointed_at(&mut harness, "Point 2", "200, 300"),
        shown(2120, 300),
        "on the second monitor"
    );
    assert!(looked_at(&harness), "its own monitor's screen");

    // Another name is still the same place, and Door is where the Move goes
    // once it is chosen.
    let review = review(harness.state_mut());
    review.points[0].name = "Chest".into();
    review.points[0].near.as_mut().expect("Door").used = true;
    assert_eq!(
        pointed_at(&mut harness, "Point 1", "100, 100"),
        shown(100, 100)
    );
    assert_eq!(
        pointed_at(&mut harness, &first_move, "103, 100"),
        shown(103, 100)
    );
    for page in [PageKind::Data, PageKind::Settings] {
        harness.state_mut().page = page;
        let at = pointed_at(&mut harness, "Point 1", "100, 100");
        assert_eq!(at, shown(100, 100), "over {page:?}");
    }
    let state = harness.state_mut();
    state.core.settings.value.ui.preview_desktop_outline = false;
    assert_eq!(state.previewed_places(), [], "the setting is off");
    state.core.settings.value.ui.preview_desktop_outline = true;

    harness.click_label("Cancel");
    harness.run_steps(2);
    assert_eq!(harness.state().previewed_places(), []);
    assert!(temporary_points(harness.state()).is_empty(), "none is kept");
}

/// The name's box is part of the row, and typing in it changes no place.
#[test]
fn a_recorded_point_is_previewed_from_its_name_box() {
    let (app, _dir) = click_recorded();
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.type_into_text_box("Point name", "Chest");
    harness.run_steps(2);
    assert!(review(harness.state_mut()).points[0].name.contains("Chest"));
    // The field's icon and its box share the field's name.
    harness.hover_largest_label_containing("Point name");
    harness.run_steps(4);
    let place = harness.state().previewed_places();
    assert_eq!(place, [marker_rect(100, 100)]);
    assert!(harness.has_label("100, 100"), "and pictured");
}

/// Farm with a movement from (10, 10) to (40, 15) recorded, then a click
/// there, and the prompt open.
fn movement_recorded() -> (SqyreApp, tempfile::TempDir) {
    use sqyre_bridges::RecordEvent;
    let (mut app, dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let started = std::time::Instant::now();
    let after = |ms| started + std::time::Duration::from_millis(ms);
    let seen = |ms, x, y| RecordEvent::Move {
        x,
        y,
        at: after(ms),
    };
    let button = |ms, pressed| RecordEvent::Button {
        button: sqyre_domain::MouseButton::Left,
        pressed,
        x: 40,
        y: 15,
        at: after(ms),
    };
    let events = vec![
        seen(0, 10, 10),
        seen(8, 25, 12),
        seen(16, 40, 15),
        button(20, true),
        button(30, false),
    ];
    assert!(app.macros.recorded.ask(&app.core, started, events));
    (app, dir)
}

/// The Temporary program's mouse paths, by name.
fn temporary_paths(app: &SqyreApp) -> Vec<(String, sqyre_domain::Track)> {
    let library = app.core.library.handle.library();
    let program = library.program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM));
    let paths = &program.expect("temporary program seeded").mouse_paths;
    let named = paths.iter();
    named
        .map(|(name, path)| (name.as_str().to_string(), path.track.clone()))
        .collect()
}

#[test]
fn a_recorded_movement_is_added_as_a_path_and_its_start_point() {
    let (mut app, _dir) = movement_recorded();
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(!app.macros.asks_about_recording());
    let labels = tree_labels(&mut app);
    assert!(
        labels.len() == 3 && labels[1].contains("Follow Path"),
        "{labels:?}"
    );
    assert_eq!(temporary_points(&app), ["Rec001"]);
    let step = |dx, dy| sqyre_domain::PathStep { ms: 8, dx, dy };
    let steps = Ok([step(15, 2), step(15, 3)].into());
    assert_eq!(temporary_paths(&app), [("Rec001".into(), steps)]);

    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    assert_eq!(tree_labels(&mut app), ["Loop"], "one undo removes it all");
    assert!(temporary_points(&app).is_empty() && temporary_paths(&app).is_empty());
}

#[test]
fn a_recorded_path_and_its_start_take_the_name_typed_for_them() {
    use sqyre_domain::{ActionKind, FollowPath};
    let (mut app, _dir) = movement_recorded();
    game_with_points(&mut app, &[("Door", 13)]);
    let pending = app.macros.recorded.pending.as_mut().expect("asks");
    let point = &mut pending.review.points[0];
    assert!(point.is_path && point.near.is_none(), "no point to go to");
    point.name = "Sweep".into();
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert_eq!(temporary_points(&app), ["Sweep"]);
    assert_eq!(temporary_paths(&app)[0].0, "Sweep");
    let farm = app.macros.selection.loaded.expect("Farm");
    let library = app.core.library.handle.library();
    let (_, farm) = library.macros().by_id(farm).expect("Farm");
    let ActionKind::FollowPath(FollowPath { path, start }) = &farm.root.kind.children()[0].kind
    else {
        panic!("expected a Follow Path");
    };
    assert_eq!(
        (path.to_wire(), start.to_wire()),
        ("temporary~Sweep".into(), "temporary~Sweep".into())
    );
}
