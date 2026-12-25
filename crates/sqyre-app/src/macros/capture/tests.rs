//! Tests of what is captured for the selected macro: recorded keys, screen picks and

use std::num::NonZeroU32;

use sqyre_domain::{
    kind, ActionKind, ActionType, CoordRef, EntityName, ForEachCell, MonitorSlot, NameKey,
};
use sqyre_persist::{InProgram, Op};
use sqyre_ports::{DesktopRect, Monitor};
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::macros::capture::{monitor_relative, KeyRecord, KeyRecordOrigin, Review};
use crate::macros::MacroEdits;
use crate::test_support::refuse_saves;
use crate::test_support::{
    app_with_macro, commit_grid, commit_program, fixture_app, macros_view, tagged_macro,
};
use crate::view::macros::{macro_settings_path, TreePopup};
use crate::view::overlays::recorded_path;
use crate::view::settings::SettingsSection;
use crate::view::PageKind;
use crate::SqyreApp;

/// The macro hotkey's Record button opens the one recorder
/// prompt, suspended meanwhile; pressing keys shows the
/// chord, Save writes it back to the meta form and hotkeys
/// stay suspended until the chord is released; Cancel
/// afterwards changes nothing (`recording-input.md`).
#[test]
fn key_recorder_records_the_hotkey_and_resumes_on_release() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_button_label("Hotkey");
    harness.run_steps(2);
    harness.click_button_label("Record Hotkey");
    harness.run_steps(2);
    assert!(harness.state().key_record.is_some(), "the recorder opened");
    assert!(
        harness.state().core.platform.bridges.chords.is_suspended(),
        "macro hotkeys suspend while it is open"
    );
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&std::collections::HashSet::from([
                sqyre_domain::Key::Ctrl,
                sqyre_domain::Key::A,
            ]));
    }
    harness.run_steps(2);
    assert!(
        harness.has_label("ctrl + a"),
        "the prompt shows the chord last pressed"
    );
    harness.click_button_label("Save");
    harness.run_steps(2);
    assert!(
        harness.state().key_record.is_none(),
        "Save closed the recorder"
    );
    {
        let draft = macros_view(harness.state_mut()).meta.expect("meta draft");
        assert_eq!(
            draft.value.hotkey.len(),
            2,
            "the chord went back to the meta form: {:?}",
            draft.value.hotkey
        );
        assert!(draft.value.hotkey.contains(&sqyre_domain::Key::Ctrl));
        assert!(draft.value.hotkey.contains(&sqyre_domain::Key::A));
    }
    assert!(
        harness.state().core.platform.bridges.chords.is_suspended(),
        "still suspended while the saved chord is held"
    );
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&std::collections::HashSet::new());
    }
    harness.run_steps(1);
    assert!(
        !harness.state().core.platform.bridges.chords.is_suspended(),
        "releasing the chord resumes hotkeys"
    );
    // Cancel discards a second recording.
    harness.click_button_label("Record Hotkey");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&std::collections::HashSet::from([sqyre_domain::Key::F9]));
    }
    harness.run_steps(1);
    harness.click_button_label("Cancel");
    harness.run_steps(2);
    assert!(harness.state().key_record.is_none(), "Cancel closed it");
    assert!(
        !harness.state().core.platform.bridges.chords.is_suspended(),
        "Cancel resumes at once"
    );
    assert_eq!(
        macros_view(harness.state_mut())
            .meta
            .expect("meta draft")
            .value
            .hotkey
            .len(),
        2,
        "Cancel saved nothing"
    );
}

/// Save stays disabled until something was pressed
/// (recording-input.md): clicking it with an empty chord keeps
/// the recorder open; after a press it saves and closes.
#[test]
fn key_recorder_save_stays_disabled_until_a_key_is_pressed() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_button_label("Hotkey");
    harness.run_steps(2);
    harness.click_button_label("Record Hotkey");
    harness.run_steps(2);
    assert!(harness.state().key_record.is_some(), "the recorder opened");
    harness.click_button_label("Save");
    harness.run_steps(2);
    assert!(
        harness.state().key_record.is_some(),
        "Save with nothing pressed does nothing"
    );
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&std::collections::HashSet::from([
                sqyre_domain::Key::Ctrl,
                sqyre_domain::Key::A,
            ]));
    }
    harness.run_steps(2);
    harness.click_button_label("Save");
    harness.run_steps(2);
    assert!(
        harness.state().key_record.is_none(),
        "Save after a press closes the recorder"
    );
}

/// Single-key record shows only the newest key, and releasing
/// keys keeps it (recording-input.md).
#[test]
fn key_record_single_key_keeps_only_the_newest() {
    use sqyre_domain::Key;
    let (mut app, _dir) = fixture_app();
    app.key_record = Some(KeyRecord {
        origin: KeyRecordOrigin::Meta(vec![Segment::Field("hotkey")]),
        single: true,
        chord: Vec::new(),
        prev_pressed: Vec::new(),
    });
    let press = |app: &mut SqyreApp, keys: &[Key]| {
        app.core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&keys.iter().copied().collect());
        app.poll_key_record();
    };
    press(&mut app, &[Key::A]);
    assert_eq!(
        app.key_record.as_ref().expect("recording").chord,
        vec![Key::A]
    );
    press(&mut app, &[Key::A, Key::B]);
    assert_eq!(
        app.key_record.as_ref().expect("recording").chord,
        vec![Key::B],
        "only the newest key shows"
    );
    press(&mut app, &[]);
    assert_eq!(
        app.key_record.as_ref().expect("recording").chord,
        vec![Key::B],
        "releasing keeps it shown"
    );
}

/// Every key is recordable, Esc and Enter included, and
/// releasing keys keeps the chord shown (recording-input.md).
#[test]
fn key_record_records_esc_and_enter_and_keeps_the_chord_on_release() {
    use sqyre_domain::Key;
    let (mut app, _dir) = fixture_app();
    app.key_record = Some(KeyRecord {
        origin: KeyRecordOrigin::Meta(vec![Segment::Field("hotkey")]),
        single: false,
        chord: Vec::new(),
        prev_pressed: Vec::new(),
    });
    let press = |app: &mut SqyreApp, keys: &[Key]| {
        app.core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&keys.iter().copied().collect());
        app.poll_key_record();
    };
    press(&mut app, &[Key::Esc]);
    assert_eq!(
        app.key_record.as_ref().expect("recording").chord,
        vec![Key::Esc],
        "Esc records like any key"
    );
    press(&mut app, &[Key::Esc, Key::Enter]);
    let chord = &app.key_record.as_ref().expect("recording").chord;
    assert_eq!(
        chord.len(),
        2,
        "the chord is the keys down together: {chord:?}"
    );
    assert!(chord.contains(&Key::Esc) && chord.contains(&Key::Enter));
    press(&mut app, &[]);
    let chord = &app.key_record.as_ref().expect("recording").chord;
    assert_eq!(chord.len(), 2, "releasing keeps the chord shown: {chord:?}");
}

/// When two forms start a recording, the later one gets the
/// chord and the other stops waiting (recording-input.md):
/// the macro hotkey recorder's pressed chord is dropped when
/// the action's continue-key recorder opens, and saving lands
/// only the second chord, in the second form.
#[test]
fn a_later_key_recorder_takes_the_chord_from_the_first() {
    use sqyre_domain::Key;
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    app.sync_forms();
    {
        let draft = app.draft.get_mut().expect("action draft");
        draft.value.kind = ActionKind::Wait(sqyre_domain::Wait::default());
    }
    let press = |app: &mut SqyreApp, keys: &[Key]| {
        app.core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&keys.iter().copied().collect());
        app.poll_key_record();
    };
    let meta_record = macro_settings_path()
        .child(Segment::Named("Trigger"))
        .child(Segment::Field("hotkey"))
        .child(Segment::Field("record"));
    app.open_key_record(&meta_record);
    assert!(
        app.core.platform.bridges.chords.is_suspended(),
        "the first recorder suspends hotkeys"
    );
    press(&mut app, &[Key::Ctrl, Key::A]);
    assert_eq!(
        app.key_record.as_ref().expect("first recording").chord,
        vec![Key::Ctrl, Key::A],
        "the first recorder holds its chord"
    );

    app.select(&Path::action(action_id));
    let action_record = Path::root()
        .child(Segment::Named("page"))
        .child(Segment::Named("form"))
        .child(Segment::Field("continuekey"))
        .child(Segment::Field("record"));
    app.open_key_record(&action_record);
    let record = app.key_record.as_ref().expect("second recorder");
    assert!(
        matches!(record.origin, KeyRecordOrigin::Action(_)),
        "the later recorder is the one waiting"
    );
    assert!(
        record.chord.is_empty(),
        "the first recorder's chord is dropped"
    );
    assert!(
        app.core.platform.bridges.chords.is_suspended(),
        "hotkeys stay suspended under the second recorder"
    );

    press(&mut app, &[Key::B]);
    app.save_key_record();
    let draft = app.draft.get().expect("action draft");
    match &draft.value.kind {
        ActionKind::Wait(wait) => assert_eq!(
            wait.continue_key,
            vec![Key::B],
            "the later form got its chord"
        ),
        other => panic!("expected Wait, got {other:?}"),
    }
    let meta = macros_view(&mut app).meta.expect("meta draft");
    assert!(
        meta.value.hotkey.is_empty(),
        "the first form got nothing: {:?}",
        meta.value.hotkey
    );
}

/// The Hotkey popup's recorder writes the macro's hotkey, never
/// the open action draft, and the popup waits open under the
/// recorder's prompt, Esc and Save presses included
/// (`recording-input.md`, `shell.md`).
#[test]
fn the_hotkey_popup_records_into_the_macro_and_stays_open() {
    use sqyre_domain::Key;
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    harness.click_button_label("Hotkey");
    harness.run_steps(3);
    harness.click_button_label("Record Hotkey");
    harness.run_steps(3);
    assert!(harness.state().key_record.is_some(), "the recorder opened");
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&std::collections::HashSet::from([Key::Ctrl, Key::B]));
    }
    harness.run_steps(1);
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    harness.pointer_click_largest_label_containing("ctrl + b");
    harness.run_steps(2);
    assert_eq!(harness.state().macros.popup, Some(TreePopup::Hotkey));
    harness.click_button_label("Save");
    harness.run_steps(3);
    let state = harness.state_mut();
    assert!(state.key_record.is_none(), "Save closed the recorder");
    assert_eq!(state.macros.popup, Some(TreePopup::Hotkey));
    let meta = macros_view(state).meta.expect("meta draft");
    assert_eq!(meta.value.hotkey, vec![Key::Ctrl, Key::B]);
    assert!(
        state.macros.is_unsaved(MacroEdits::Settings),
        "the chord is there to save"
    );
    assert!(
        !state.draft.is_dirty(),
        "the action draft was never the target"
    );
}

/// A search-area field's pick button arms a screen pick;
/// two clicks write a Temporary search area into the field
/// (`recording-input.md`).
#[test]
fn screen_pick_area_writes_a_temporary_search_area() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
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
        "the pick armed"
    );
    assert!(
        harness.state().core.platform.bridges.chords.is_suspended(),
        "hotkeys suspend while armed"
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
        !harness
            .state()
            .core
            .platform
            .bridges
            .screen_click
            .is_armed(),
        "the pick disarmed"
    );
    assert!(
        !harness.state().core.platform.bridges.chords.is_suspended(),
        "hotkeys resumed"
    );
    let state = harness.state();
    let draft = state.draft.get().expect("draft");
    match &draft.value.kind {
        ActionKind::ImageSearch(search) => assert_eq!(
            search.detection.search_area.to_wire(),
            "temporary~Rec001",
            "the picked area went into the field"
        ),
        other => panic!("expected Image Search, got {other:?}"),
    }
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
    harness.run_steps(2);
    let state = harness.state();
    let saved = state
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(state.macros.selection.loaded.expect("macro"))
        .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned())
        .expect("saved action");
    match &saved.kind {
        ActionKind::ImageSearch(search) => assert_eq!(
            search.detection.search_area.to_wire(),
            "temporary~Rec001",
            "and saved"
        ),
        other => panic!("expected Image Search, got {other:?}"),
    }
}

/// A point field's pick button arms a point pick; the click
/// writes a Temporary point into the field
/// (`recording-input.md`).
#[test]
fn screen_pick_point_writes_a_temporary_point() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    tagged_macro(harness.state_mut(), "Farm", &[]);
    harness.run_steps(2);
    harness.click_label("Add action");
    harness.run_steps(1);
    harness.click_label("Mouse Move");
    harness.run_steps(2);
    harness.click_button_label("Pick Point on screen");
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .core
            .platform
            .bridges
            .screen_click
            .is_armed(),
        "the pick armed"
    );
    {
        let state = harness.state_mut();
        state.core.platform.bridges.screen_click.left_press_at(5, 6);
    }
    harness.run_steps(2);
    assert!(
        !harness
            .state()
            .core
            .platform
            .bridges
            .screen_click
            .is_armed(),
        "the pick disarmed"
    );
    let state = harness.state();
    let draft = state.draft.get().expect("draft");
    match &draft.value.kind {
        ActionKind::Move(move_) => assert_eq!(
            move_.point.to_wire(),
            "temporary~Rec001",
            "the picked point went into the field"
        ),
        other => panic!("expected Move, got {other:?}"),
    }
}

/// The harness over a For Each Cell form holding `cells`, its cells pick
/// open.
fn cells_pick(cells: &str) -> (sqyre_ui::test::Harness<SqyreApp>, tempfile::TempDir) {
    let (mut app, dir, _macro_id, _action_id) = app_with_macro();
    commit_grid(&mut app);
    let draft = app.draft.get_mut().expect("draft");
    draft.value.kind = ActionKind::ForEachCell(ForEachCell {
        cells: CoordRef::parse(cells),
        ..ForEachCell::default()
    });
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_button_label("Pick cells on screen");
    harness.run_steps(2);
    (harness, dir)
}

fn form_cells(app: &SqyreApp) -> String {
    match &app.draft.get().expect("draft").value.kind {
        ActionKind::ForEachCell(each) => each.cells.to_wire(),
        other => panic!("expected For Each Cell, got {other:?}"),
    }
}

/// Drags on the desktop pick and unpick a search area's cells, straight
/// into the field, until Esc (`recording-input.md`).
#[test]
fn cells_picked_on_screen_go_into_the_field_until_esc() {
    let (mut harness, _dir) = cells_pick("Game~Grid");
    let bridges = harness.state().core.platform.bridges.clone();
    let mut drag = |from: (i32, i32), to: (i32, i32)| {
        bridges.screen_click.left_press_at(from.0, from.1);
        bridges.screen_click.left_release_at(to.0, to.1);
        harness.run_steps(1);
        form_cells(harness.state())
    };
    assert_eq!(drag((105, 105), (125, 125)), "Game~Grid@1,1-2,2");
    // Past the last cell: the drag stops at the grid's edge.
    assert_eq!(
        drag((165, 145), (900, 900)),
        "Game~Grid@1,1+1,2+2,1+2,2+3,4"
    );
    assert_eq!(drag((105, 105), (105, 105)), "Game~Grid@1,2+2,1+2,2+3,4");
    assert_eq!(drag((50, 50), (125, 125)), "Game~Grid@1,2+2,1+2,2+3,4");
    assert!(bridges.screen_click.is_armed() && bridges.chords.is_suspended());
    assert!(bridges.screen_click.on_escape());
    harness.run_steps(1);
    assert!(harness.state().screen_pick.is_none() && !bridges.chords.is_suspended());
    assert_eq!(form_cells(harness.state()), "Game~Grid@1,2+2,1+2,2+3,4");

    let (mut harness, _dir) = cells_pick("Game~Grid@1,1-1,1");
    let click = harness.state().core.platform.bridges.screen_click.clone();
    click.left_press_at(105, 105);
    click.left_release_at(105, 105);
    harness.run_steps(1);
    assert_eq!(form_cells(harness.state()), "Game~Grid", "none is left");
}

/// The outline goes around the block under the drag, else the whole
/// area, and a marker stands on each picked cell (`desktop-marks.md`).
#[test]
fn a_cells_pick_outlines_the_block_and_marks_the_picked() {
    let (harness, _dir) = cells_pick("Game~Grid@1,2-1,2");
    let app = harness.state();
    let click = &app.core.platform.bridges.screen_click;
    let picked = vec![(130, 110)];
    let whole = DesktopRect::from_corners(100, 100, 180, 160);
    assert_eq!(app.cell_pick_marks(), Some((whole, picked.clone())));
    click.left_press_at(125, 105);
    click.pointer_at(145, 105);
    let block = DesktopRect::from_corners(120, 100, 160, 120);
    assert_eq!(app.cell_pick_marks(), Some((block, picked)));
    assert!(click.on_escape());
    assert_eq!(app.cell_pick_marks(), None);
}

/// A color sample that fails is reported on the form that
/// asked (recording-input.md): the pick finishes, hotkeys
/// resume, the field keeps its value, and the error lands at
/// the asking field's path (at a spot no capture can read).
#[test]
fn a_failed_color_sample_is_reported_on_its_form() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    let before = {
        let draft = app.draft.get_mut().expect("draft");
        draft.value.kind = ActionKind::FindPixel(Box::default());
        match &draft.value.kind {
            ActionKind::FindPixel(find) => find.target_color.clone(),
            other => panic!("expected Find Pixel, got {other:?}"),
        }
    };
    let path = Path::root()
        .child(Segment::Named("page"))
        .child(Segment::Named("form"))
        .child(Segment::Field("targetcolor"))
        .child(Segment::Field("pick-screen"));
    app.open_screen_pick(&path);
    assert!(
        app.core.platform.bridges.screen_click.is_armed(),
        "the color pick armed"
    );
    app.core
        .platform
        .bridges
        .screen_click
        .left_press_at(2_000_000, 2_000_000);
    app.poll_screen_pick();
    assert!(app.screen_pick.is_none(), "the pick finished");
    assert!(
        !app.core.platform.bridges.chords.is_suspended(),
        "hotkeys resumed after the failure"
    );
    {
        let problems = app.core.report.problems.lock();
        let reported = problems
            .iter()
            .find(|problem| problem.message.contains("Could not sample the color"))
            .expect("the failed sample is reported");
        assert_eq!(reported.scope, path, "reported on the asking form's field");
    }
    let draft = app.draft.get().expect("draft");
    match &draft.value.kind {
        ActionKind::FindPixel(find) => {
            assert_eq!(find.target_color, before, "the field kept its color")
        }
        other => panic!("expected Find Pixel, got {other:?}"),
    }
}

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
        harness.state().screen_pick.is_none(),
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

fn tree_labels(app: &SqyreApp) -> Vec<&str> {
    app.tree_rows.iter().map(|row| row.label.as_str()).collect()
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
    let review = &app.pending_recording.as_ref().expect("asks").review;
    let labels = review.actions.iter().map(|action| action.label.as_str());
    let asked = labels.collect::<Vec<_>>().join("\n");
    let (moved, pressed) = (asked.find("Move"), asked.find("Press"));
    assert!(moved.is_some() && moved < pressed, "in order: {asked}");
    assert_eq!(tree_labels(&app), ["Loop"], "not added yet");

    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(app.pending_recording.is_none());
    let labels = tree_labels(&app);
    assert_eq!(labels.len(), 3, "{labels:?}");
    assert!(labels[1].contains("Move") && labels[2].contains("Press"));
    assert_eq!(temporary_points(&app), ["Rec001"]);
    let selected = app.selected_action.map(sqyre_ui::TreeNode::Action);
    assert_eq!(
        selected,
        Some(app.tree_rows[1].node),
        "the first is selected"
    );

    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    assert_eq!(tree_labels(&app), ["Loop"], "one undo removes it all");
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
        assert!(app.pending_recording.is_none());
        app.apply(vec![Intent::Confirm(recorded_path())]);
        assert_eq!(tree_labels(&app), ["Loop"]);
        assert!(temporary_points(&app).is_empty());
    }
}

#[test]
fn a_recording_names_its_points_when_it_is_added() {
    let (mut app, _dir) = click_recorded();
    app.create_temp_point(5, 5).expect("a pick lands");
    assert_eq!(temporary_points(&app), ["Rec001"]);

    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert_eq!(temporary_points(&app), ["Rec001", "Rec002"]);
    let labels = tree_labels(&app);
    assert!(labels[1].contains("Rec002"), "its own point: {labels:?}");
}

/// Its review, to choose in.
fn review(app: &mut SqyreApp) -> &mut Review {
    &mut app.pending_recording.as_mut().expect("asks").review
}

#[test]
fn only_the_checked_actions_of_a_recording_are_added() {
    let (mut app, _dir) = click_recorded();
    review(&mut app).actions[0].keep = false;
    app.apply(vec![Intent::Confirm(recorded_path())]);
    let labels = tree_labels(&app);
    assert_eq!(labels.len(), 2, "{labels:?}");
    assert!(labels[1].contains("Press"));
    assert!(temporary_points(&app).is_empty(), "no Move, no point");

    let (mut app, _dir) = click_recorded();
    for action in &mut review(&mut app).actions {
        action.keep = false;
    }
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(
        app.pending_recording.is_some(),
        "nothing to add: it says so"
    );
}

#[test]
fn a_recorded_point_takes_the_name_typed_for_it() {
    let (mut app, _dir) = click_recorded();
    app.create_temp_point(5, 5).expect("a pick lands");
    review(&mut app).points[0].name = "rec001".into();
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(app.pending_recording.is_some(), "the name is taken");

    review(&mut app).points[0].name = "Chest".into();
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert_eq!(temporary_points(&app), ["Chest", "Rec001"]);
    assert!(tree_labels(&app)[1].contains("Chest"));
}

#[test]
fn a_recorded_move_can_go_to_a_saved_point_nearby() {
    let (app, _dir) = click_recorded();
    let events = {
        let pending = app.pending_recording.as_ref().expect("asks");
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
    assert!(tree_labels(&app)[1].contains("Door"));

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
    assert!(app.pending_recording.is_some(), "still there to add");
    assert_eq!(tree_labels(&app), ["Loop"]);

    crate::test_support::forget_run(&mut app);
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert_eq!(tree_labels(&app).len(), 3);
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
    assert!(app.pending_recording.is_some(), "the last one is kept");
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
    assert!(app.pending_recording.is_none());
}

#[test]
fn a_recording_whose_save_fails_can_be_added_again() {
    let (mut app, _dir) = click_recorded();
    let refused = refuse_saves(&app);
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert!(app.pending_recording.is_some(), "still there to add");
    assert_eq!(tree_labels(&app), ["Loop"]);
    drop(refused);
    app.apply(vec![Intent::Confirm(recorded_path())]);
    assert_eq!(tree_labels(&app).len(), 3);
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
    assert_eq!(tree_labels(harness.state()).len(), 3);
    assert!(!harness.has_label_contains("recorded actions?"));
}

/// Capture polling keeps running on every page (shell.md): a
/// screen pick armed on Macros finishes while Settings shows —
/// the pick finishes, hotkeys resume, and with its form gone it
/// changes nothing.
#[test]
fn capture_polling_keeps_running_on_another_page() {
    let (app, _dir, macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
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
        "the pick armed on the Macros page"
    );
    // The window is hidden while the capture is armed, so the
    // tab cannot be clicked; show the other page as it would.
    let state = harness.state_mut();
    let section = SettingsSection::ActionDefaults.path();
    let row = section.child(Segment::Named(ActionType::ImageSearch.label()));
    for path in [section, row] {
        assert!(state.settings.select(&state.core.platform, &path));
    }
    state.show_page(PageKind::Settings);
    harness.run_steps(2);
    assert_eq!(harness.state().page, PageKind::Settings);
    let saved_kind = |state: &SqyreApp| {
        let library = state.core.library.handle.library();
        let (_, macro_) = library.macros().by_id(macro_id).expect("Farm");
        let action = macro_.root.find_by_id(action_id).expect("the action");
        action.kind.clone()
    };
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
    let state = harness.state();
    assert!(
        !state.core.platform.bridges.screen_click.is_armed(),
        "the pick finished while Settings showed"
    );
    assert!(
        !state.core.platform.bridges.chords.is_suspended(),
        "hotkeys resumed"
    );
    let default = state.settings.open_default().expect("the default's form");
    for kind in [saved_kind(state), default.kind.clone()] {
        match kind {
            ActionKind::ImageSearch(search) => assert_ne!(
                search.detection.search_area.to_wire(),
                "temporary~Rec001",
                "the pick's form is gone, and no other takes it"
            ),
            other => panic!("expected Image Search, got {other:?}"),
        }
    }
}

/// With a small monitor beside a large one, a place on neither goes
/// to the one it is next to, at that monitor's edge (`recording-input.md`).
#[test]
fn a_place_off_every_monitor_goes_to_the_nearest_one() {
    let slot = |n| MonitorSlot::new(NonZeroU32::new(n).expect("slot from 1"));
    let monitors = [
        Monitor {
            slot: slot(1),
            rect: DesktopRect::new(0, 0, 1920, 1080),
        },
        Monitor {
            slot: slot(2),
            rect: DesktopRect::new(1920, 0, 3840, 2160),
        },
    ];
    let placed = |x, y| {
        let (slot, x, y) = monitor_relative(&monitors, x, y);
        (slot.get(), x, y)
    };
    assert_eq!(placed(1919, 500), (1, 1919, 500), "held by the first");
    assert_eq!(placed(1920, 500), (2, 0, 500), "held by the second");
    assert_eq!(placed(2000, -10), (2, 80, 0), "above the second");
    assert_eq!(placed(1900, 1500), (2, 0, 1500), "left of the second");
    assert_eq!(placed(100, 1090), (1, 100, 1079), "below the first");
}
