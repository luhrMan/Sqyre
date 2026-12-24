//! Tests of what is captured for the selected macro: recorded keys, screen picks and

use sqyre_domain::{ActionKind, NameKey};
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::macros::capture::{KeyRecord, KeyRecordOrigin};
use crate::test_support::{app_with_macro, fixture_app, tagged_macro};
use crate::view::macros::{macro_settings_path, TreePopup};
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
        let draft = harness.state().meta_draft.get().expect("meta draft");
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
        harness
            .state()
            .meta_draft
            .get()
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
    app.ensure_meta_draft();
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
    let meta = app.meta_draft.get().expect("meta draft");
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
    assert_eq!(harness.state().tree_popup, Some(TreePopup::Hotkey));
    harness.click_button_label("Save");
    harness.run_steps(3);
    let state = harness.state();
    assert!(state.key_record.is_none(), "Save closed the recorder");
    assert_eq!(state.tree_popup, Some(TreePopup::Hotkey));
    let meta = state.meta_draft.get().expect("meta draft");
    assert_eq!(meta.value.hotkey, vec![Key::Ctrl, Key::B]);
    assert!(state.meta_draft.is_dirty(), "the chord is there to save");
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
        .by_id(state.selected_macro.expect("macro"))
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

/// A finished recording inserts its actions and their Temporary
/// points as one commit — one undo step removes the lot.
#[test]
fn recording_inserts_as_one_commit() {
    use sqyre_domain::MouseButton;
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    app.core.platform.bridges.recording.arm();
    app.core.platform.bridges.recording.pointer_at(100, 100);
    app.core
        .platform
        .bridges
        .recording
        .on_button(MouseButton::Left, true);
    app.core
        .platform
        .bridges
        .recording
        .on_button(MouseButton::Left, false);
    assert!(
        app.core.platform.bridges.recording.on_escape(),
        "esc finished it"
    );
    let _frame = app.frame();
    let labels: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
    assert!(
        labels.iter().any(|l| l.contains("Move")),
        "{labels:?} problems: {:?}",
        app.core
            .report
            .problems
            .lock()
            .iter()
            .map(|p| p.message.clone())
            .collect::<Vec<_>>()
    );
    assert!(labels.iter().any(|l| l.contains("Press")), "{labels:?}");
    let temporary = app
        .core
        .library
        .handle
        .library()
        .program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
        .expect("temporary program seeded");
    let point_names: Vec<String> = temporary
        .coordinates
        .values()
        .flat_map(|bucket| {
            bucket
                .points
                .entries()
                .map(|(_, name, _)| name.as_str().to_string())
        })
        .collect();
    assert_eq!(point_names, ["Rec001"], "{point_names:?}");
    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    let labels: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        labels,
        ["Loop"],
        "one undo removes the recording: {labels:?}"
    );
}

/// Capture polling keeps running on every page (shell.md): a
/// screen pick armed on Macros finishes while Settings shows —
/// the clicks land in the asking field and hotkeys resume.
#[test]
fn capture_polling_keeps_running_on_another_page() {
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
        "the pick armed on the Macros page"
    );
    // The window is hidden while the capture is armed, so the
    // tab cannot be clicked; show the other page as it would.
    harness.state_mut().show_page(PageKind::Settings);
    harness.run_steps(2);
    assert_eq!(harness.state().page, PageKind::Settings);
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
    let draft = state.draft.get().expect("draft");
    match &draft.value.kind {
        ActionKind::ImageSearch(search) => assert_eq!(
            search.detection.search_area.to_wire(),
            "temporary~Rec001",
            "the finished pick landed in its field"
        ),
        other => panic!("expected Image Search, got {other:?}"),
    }
}
