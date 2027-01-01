//! Tests of the key recorder.

use sqyre_domain::ActionKind;
use sqyre_ui::{App, Intent, Path, Segment};

use super::{KeyField, KeyForm};
use crate::macros::MacroEdits;
use crate::test_support::{app_with_macro, edit_action, fixture_app, form_action, macros_view};
use crate::view::macros::{macro_settings_path, TreePopup};
use crate::SqyreApp;

/// Click the record circle in the Hotkey popup's picker of keys.
fn record_hotkey(harness: &mut sqyre_ui::test::Harness<SqyreApp>) {
    harness.open_picker("Hotkey");
    harness.pointer_click_largest_label_containing("Record Hotkey");
    harness.run_steps(3);
}

/// The macro hotkey's record circle opens the one recorder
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
    record_hotkey(&mut harness);
    harness.run_steps(2);
    assert!(harness.state().macros.records_key(), "the recorder opened");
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
        !harness.state().macros.records_key(),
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
    record_hotkey(&mut harness);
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
    assert!(!harness.state().macros.records_key(), "Cancel closed it");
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
    record_hotkey(&mut harness);
    harness.run_steps(2);
    assert!(harness.state().macros.records_key(), "the recorder opened");
    harness.click_button_label("Save");
    harness.run_steps(2);
    assert!(
        harness.state().macros.records_key(),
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
        !harness.state().macros.records_key(),
        "Save after a press closes the recorder"
    );
}

/// Single-key record shows only the newest key, and releasing
/// keys keeps it (recording-input.md).
#[test]
fn key_record_single_key_keeps_only_the_newest() {
    use sqyre_domain::Key;
    let (mut app, _dir) = fixture_app();
    app.begin_key_record(KeyField {
        form: KeyForm::Settings,
        segments: vec![Segment::Field("hotkey")],
        single: true,
    });
    let press = |app: &mut SqyreApp, keys: &[Key]| {
        app.core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&keys.iter().copied().collect());
        app.macros.poll_key_record(&app.core);
    };
    press(&mut app, &[Key::A]);
    assert_eq!(
        app.macros
            .key_recorder
            .open
            .as_ref()
            .expect("recording")
            .chord,
        vec![Key::A]
    );
    press(&mut app, &[Key::A, Key::B]);
    assert_eq!(
        app.macros
            .key_recorder
            .open
            .as_ref()
            .expect("recording")
            .chord,
        vec![Key::B],
        "only the newest key shows"
    );
    press(&mut app, &[]);
    assert_eq!(
        app.macros
            .key_recorder
            .open
            .as_ref()
            .expect("recording")
            .chord,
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
    app.begin_key_record(KeyField {
        form: KeyForm::Settings,
        segments: vec![Segment::Field("hotkey")],
        single: false,
    });
    let press = |app: &mut SqyreApp, keys: &[Key]| {
        app.core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&keys.iter().copied().collect());
        app.macros.poll_key_record(&app.core);
    };
    press(&mut app, &[Key::Esc]);
    assert_eq!(
        app.macros
            .key_recorder
            .open
            .as_ref()
            .expect("recording")
            .chord,
        vec![Key::Esc],
        "Esc records like any key"
    );
    press(&mut app, &[Key::Esc, Key::Enter]);
    let chord = &app
        .macros
        .key_recorder
        .open
        .as_ref()
        .expect("recording")
        .chord;
    assert_eq!(
        chord.len(),
        2,
        "the chord is the keys down together: {chord:?}"
    );
    assert!(chord.contains(&Key::Esc) && chord.contains(&Key::Enter));
    press(&mut app, &[]);
    let chord = &app
        .macros
        .key_recorder
        .open
        .as_ref()
        .expect("recording")
        .chord;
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
    crate::test_support::open_form(&mut app);
    app.sync_forms();
    edit_action(&mut app, |action| {
        action.kind = ActionKind::Wait(sqyre_domain::Wait::default());
    });
    let press = |app: &mut SqyreApp, keys: &[Key]| {
        app.core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&keys.iter().copied().collect());
        app.macros.poll_key_record(&app.core);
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
        app.macros
            .key_recorder
            .open
            .as_ref()
            .expect("first recording")
            .chord,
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
    let record = app
        .macros
        .key_recorder
        .open
        .as_ref()
        .expect("second recorder");
    assert!(
        record.field.form == KeyForm::Action,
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
    match &form_action(&app).kind {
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
    record_hotkey(&mut harness);
    harness.run_steps(3);
    assert!(harness.state().macros.records_key(), "the recorder opened");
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
    assert!(!state.macros.records_key(), "Save closed the recorder");
    assert_eq!(state.macros.popup, Some(TreePopup::Hotkey));
    let meta = macros_view(state).meta.expect("meta draft");
    assert_eq!(meta.value.hotkey, vec![Key::Ctrl, Key::B]);
    assert!(
        state.macros.is_unsaved(MacroEdits::Settings),
        "the chord is there to save"
    );
    assert!(
        !state.macros.is_unsaved(MacroEdits::Action),
        "the action draft was never the target"
    );
}

/// Hold down `keys` and nothing else, and let the app see it.
fn hold(harness: &mut sqyre_ui::test::Harness<SqyreApp>, keys: &[sqyre_domain::Key]) {
    let chords = &harness.state().core.platform.bridges.chords;
    chords.on_pressed_keys(&keys.iter().copied().collect());
    harness.run_steps(2);
}

/// Click the button `label` with the pointer, which a prompt in front
/// keeps from what is behind it.
fn click(harness: &mut sqyre_ui::test::Harness<SqyreApp>, label: &str) {
    harness.pointer_click_largest_label_containing(label);
    harness.run_steps(3);
}

fn hotkeys_are_off(harness: &sqyre_ui::test::Harness<SqyreApp>) -> bool {
    harness.state().core.platform.bridges.chords.is_suspended()
}

/// Farm with its Hotkey popup open.
fn hotkey_popup() -> (sqyre_ui::test::Harness<SqyreApp>, tempfile::TempDir) {
    let (app, dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_button_label("Hotkey");
    harness.run_steps(3);
    (harness, dir)
}

/// A hotkey recorded again while a key of the chord just saved is still
/// down: once every key is up the macro hotkeys are back
/// (recording-input.md).
#[test]
fn recording_again_with_the_saved_chord_held_gives_the_hotkeys_back() {
    use sqyre_domain::Key;
    let (mut harness, _dir) = hotkey_popup();
    record_hotkey(&mut harness);
    assert!(harness.state().macros.records_key(), "the recorder opened");
    hold(&mut harness, &[Key::Ctrl, Key::A]);
    click(&mut harness, "Save");
    assert!(!harness.state().macros.records_key(), "the first saved");
    hold(&mut harness, &[Key::Ctrl]);
    record_hotkey(&mut harness);
    assert!(harness.state().macros.records_key(), "it opened again");
    hold(&mut harness, &[Key::Ctrl, Key::B]);
    click(&mut harness, "Save");
    assert!(!harness.state().macros.records_key(), "the second saved");
    let meta = macros_view(harness.state_mut()).meta.expect("meta draft");
    assert_eq!(meta.value.hotkey, [Key::Ctrl, Key::B]);
    assert!(hotkeys_are_off(&harness), "off while the chord is held");
    hold(&mut harness, &[]);
    assert!(
        !hotkeys_are_off(&harness),
        "releasing every key gives the macro hotkeys back"
    );
}

/// The same with the second recording cancelled.
#[test]
fn cancelling_a_recording_with_the_saved_chord_held_gives_the_hotkeys_back() {
    use sqyre_domain::Key;
    let (mut harness, _dir) = hotkey_popup();
    record_hotkey(&mut harness);
    hold(&mut harness, &[Key::Ctrl, Key::A]);
    click(&mut harness, "Save");
    record_hotkey(&mut harness);
    assert!(harness.state().macros.records_key(), "it opened again");
    click(&mut harness, "Cancel");
    assert!(!harness.state().macros.records_key(), "cancelled");
    assert!(hotkeys_are_off(&harness), "off while the chord is held");
    hold(&mut harness, &[]);
    assert!(
        !hotkeys_are_off(&harness),
        "releasing every key gives the macro hotkeys back"
    );
}

/// recording-input.md: mouse4 is a key the hotkey recorder saves.
#[test]
fn key_recorder_records_mouse4_as_the_hotkey() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_button_label("Hotkey");
    harness.run_steps(2);
    record_hotkey(&mut harness);
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .chords
            .on_pressed_keys(&std::collections::HashSet::from([
                sqyre_domain::Key::Mouse4,
            ]));
    }
    harness.run_steps(2);
    assert!(
        harness.has_label("mouse4"),
        "the prompt shows the side button"
    );
    harness.click_button_label("Save");
    harness.run_steps(2);
    let draft = macros_view(harness.state_mut()).meta.expect("meta draft");
    assert_eq!(draft.value.hotkey, vec![sqyre_domain::Key::Mouse4]);
}

/// A double click on Record, its second click landing before the prompt
/// is in front of the button, still leaves one recording to end
/// (recording-input.md).
#[test]
fn a_quick_double_click_on_record_gives_the_hotkeys_back() {
    let (mut harness, _dir) = hotkey_popup();
    harness.open_picker("Hotkey");
    harness.pointer_click_largest_label_containing("Record Hotkey");
    harness.pointer_click_largest_label_containing("Record Hotkey");
    harness.run_steps(3);
    assert!(harness.state().macros.records_key(), "the recorder opened");
    click(&mut harness, "Cancel");
    assert!(!harness.state().macros.records_key(), "cancelled");
    assert!(
        !hotkeys_are_off(&harness),
        "Cancel gives the macro hotkeys back"
    );
}
