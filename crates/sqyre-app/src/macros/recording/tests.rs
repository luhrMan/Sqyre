//! Tests of recordings and their review.

use sqyre_domain::{kind, EntityName, NameKey};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::{App, Command, Intent, Path};

use super::{temporary, Review};
use crate::test_support::{
    app_with_macro, commit_program, fixture_app, macros_view, refuse_saves, tagged_macro,
};
use crate::view::overlays::recorded_path;
use crate::SqyreApp;

/// With the setting on (its default), arming a screen pick
/// hides the window for the capture and finishing shows it
/// again; with it off the window stays (`recording-input.md`).
#[test]
fn hide_during_recording_follows_the_setting_and_the_arm() {
    use sqyre_ui::ViewCx as _;
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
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
    use sqyre_domain::MouseButton;
    let (mut app, dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let recording = app.core.platform.bridges.recording.clone();
    recording.arm();
    recording.pointer_at(100, 100);
    recording.on_button(MouseButton::Left, true);
    recording.on_button(MouseButton::Left, false);
    assert!(recording.on_escape(), "esc finished it");
    app.poll();
    (app, dir)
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
    let primary = app.primary_resolution;
    temporary::create_point(&mut app.core, primary, 5, 5).expect("a pick lands");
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
    let primary = app.primary_resolution;
    temporary::create_point(&mut app.core, primary, 5, 5).expect("a pick lands");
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
    let game = commit_program(&mut app, "Game");
    let side = |length| std::num::NonZeroU32::new(length).expect("not zero");
    for (name, x) in [("Far", 90), ("Door", 103), ("Elsewhere", 400)] {
        let place = InProgram {
            program: app
                .core
                .library
                .handle
                .library()
                .target(game)
                .expect("Game"),
            at: sqyre_domain::Resolution::new(side(1920), side(1080)),
            name: EntityName::<kind::Point>::new(name),
        };
        let point = sqyre_domain::Point {
            x: sqyre_domain::ScalarValue::Int(x),
            y: sqyre_domain::ScalarValue::Int(100),
            ..Default::default()
        };
        assert!(app
            .core
            .commit(vec![Op::create(place, point)], &Path::root()));
    }
    app.refresh_derived();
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
        app.record_request
            .store(true, std::sync::atomic::Ordering::SeqCst);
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
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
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
