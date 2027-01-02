//! Tests of the selected macro's settings: their draft and its save.

use sqyre_domain::{MacroMeta, TagName};
use sqyre_ui::{App, Command, Intent, Path};

use crate::macros::MacroEdits;
use crate::test_support::{
    app_with_macro, assert_refused_save_keeps_edits, fixture_app, tagged_macro,
};
use crate::view::macros::TreePopup;
use crate::SqyreApp;

/// The meta form edits a MacroMeta draft and saves it as one commit.
#[test]
fn macro_meta_saves_as_one_commit() {
    let (mut app, _dir, macro_id, _action_id) = app_with_macro();
    app.sync_forms();
    {
        let draft = app.macros.meta.open.draft.get_mut().expect("meta draft");
        draft.value.global_delay = 42;
    }
    app.macros.meta.open.draft.measure();
    assert!(app.macros.meta.open.draft.is_dirty());
    let path = Path::macro_(macro_id);
    assert!(
        app.command_enabled(&path, Command::Save),
        "dirty meta saves"
    );
    app.apply(vec![Intent::Run(path, Command::Save)]);
    let (_, macro_) = app
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(macro_id)
        .expect("macro");
    assert_eq!(macro_.meta.global_delay, 42);
    assert!(!app.macros.meta.open.draft.is_dirty(), "clean after save");
}

/// The lowest `label`: the toolbar's, whatever the form above it names so.
fn in_foot(harness: &sqyre_ui::test::Harness<SqyreApp>, label: &str) -> [f32; 4] {
    let rects = harness.label_rects(label).into_iter();
    rects.max_by(|a, b| a[1].total_cmp(&b[1])).expect(label)
}

/// The tree's toolbar reads Record at its left end, and Delays, Hotkey and
/// Tags at its right (`shell.md`); Add action ends the search over the tree. In a panel too narrow for
/// them all it stays one row, whose end scrolls into view.
#[test]
fn the_tree_toolbar_has_its_buttons_in_order() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    let order = ["Record", "Delays", "Hotkey", "Tags"];
    let rects = order.map(|label| in_foot(&harness, label));
    for pair in rects.windows(2) {
        assert!(pair[0][2] <= pair[1][0], "in order: {rects:?}");
        assert!((pair[0][1] - pair[1][1]).abs() < 1.0, "one row: {rects:?}");
    }
    let gap = rects[1][0] - rects[0][2];
    assert!(gap > 100.0, "the settings stand apart: {rects:?}");
    let search = harness.label_rect("Search actions").expect("the search");
    let add = harness.label_rect("Add action").expect("Add action");
    assert!(search[2] <= add[0] && (search[1] - add[1]).abs() < 8.0);
    assert!(add[3] < rects[0][1] - 300.0, "over the tree: {add:?}");
    crate::test_support::show_right(&mut harness);
    let form = harness.label_rect("Save action").expect("the form");
    assert!(
        form[0] > 600.0,
        "the form stands over the middle, at the right: {form:?}"
    );
    assert!(!harness.has_label("Paste"), "Paste is in the tree's menus");

    let (app, _dir, _, _) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1346.0, 640.0]);
    harness.set_pixels_per_point(1.25);
    harness.run_steps(6);
    crate::test_support::use_middle(&mut harness);
    let rects = order.map(|label| in_foot(&harness, label));
    let gap = rects[1][0] - rects[0][2];
    assert!(gap > 100.0, "the settings still stand apart: {rects:?}");
    let first = rects[0];
    let toolbar_bars: Vec<_> = harness
        .sideways_scrollbar_rects()
        .into_iter()
        .filter(|bar| bar[1] < first[3] && first[1] < bar[3])
        .collect();
    assert!(
        toolbar_bars.is_empty(),
        "a fitting toolbar shows no horizontal bar: {toolbar_bars:?}"
    );
    harness.audit_shot("tree-toolbar-fitting-ppp125");

    let (app, _dir, _, _) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [100.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    let rects = order.map(|label| in_foot(&harness, label));
    for pair in rects.windows(2) {
        assert!(pair[0][2] <= pair[1][0], "none on another: {rects:?}");
        assert!((pair[0][1] - pair[1][1]).abs() < 1.0, "one row: {rects:?}");
    }
    let first = rects[0];
    let toolbar_bars: Vec<_> = harness
        .sideways_scrollbar_rects()
        .into_iter()
        .filter(|bar| bar[1] >= first[1])
        .collect();
    assert!(
        !toolbar_bars.is_empty(),
        "a toolbar too narrow for its buttons still scrolls: {rects:?}"
    );
    for bar in &toolbar_bars {
        let gap = 800.0 - bar[3];
        assert!(
            (0.0..=1.5).contains(&gap),
            "the toolbar's bar stands on the window bottom: {bar:?}"
        );
    }
}

/// Each of the tree toolbar's buttons opens its own popup, one at
/// a time, over the action's form, and Save in one saves the
/// macro's settings (`shell.md`).
#[test]
fn the_tree_toolbar_opens_one_popup_at_a_time_and_saves() {
    let (app, _dir, macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    crate::test_support::show_right(&mut harness);
    for (button, inside) in [
        ("Add action", "Mouse Move"),
        ("Hotkey", "Save macro"),
        ("Tags", "Save macro"),
        ("Delays", "Increase Global delay"),
    ] {
        assert!(!harness.has_label(inside), "{button} is closed");
        harness.click_button_label(button);
        harness.run_steps(3);
        assert!(harness.has_label(inside), "{button} opened");
        assert!(harness.has_label("Save action"), "the form still shows");
        let popup = harness.label_rect(inside).expect("popup content");
        let foot = harness.label_rect("Record").expect("the toolbar");
        assert!(popup[3] <= foot[1], "{button} opens over the tree");
        if let Some(save) = harness.label_rect("Save macro") {
            assert!(save[3] <= foot[1], "{button} shows its whole Save");
        }
        harness.audit_shot(&format!("tree-popup-{button}"));
        if button != "Delays" {
            harness.click_button_label(button);
            harness.run_steps(2);
            assert!(!harness.has_label(inside), "{button} closed again");
        }
    }
    let before = MacroMeta::default().global_delay;
    harness.click_label("Increase Global delay");
    harness.run_steps(2);
    assert!(
        harness.state().macros.meta.open.draft.is_dirty(),
        "the edit marks the settings"
    );
    harness.click_label("Save macro");
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(state.macros.popup, Some(TreePopup::Delays), "Save keeps it");
    let (_, macro_) = state
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(macro_id)
        .unwrap();
    assert!(macro_.meta.global_delay > before, "the edited delay saved");

    harness.click_button_label("Hotkey");
    harness.run_steps(3);
    assert_eq!(harness.state().macros.popup, Some(TreePopup::Hotkey));
    assert!(
        !harness.has_label("Increase Global delay"),
        "Delays gave way"
    );
}

/// Closing a popup, by Esc or a press outside, asks about its unsaved
/// edits; a
/// choice made in a list the popup opened does not close it, and
/// Esc closes that list first (`shell.md`, `surfaces.md`).
#[test]
fn a_tree_popup_outlives_its_own_choices_and_asks_when_closed() {
    use sqyre_domain::HotkeyTrigger;
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    app.macros.select_rows(Vec::new());
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    // The press outside the popup lands on the tree.
    crate::test_support::use_middle(&mut harness);
    harness.click_button_label("Hotkey");
    harness.run_steps(3);
    harness.pointer_click_largest_label_containing("Hotkey trigger");
    harness.run_steps(3);
    assert!(harness.has_label("On release"), "the choices opened");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(3);
    assert!(!harness.has_label("On release"), "Esc closed the choices");
    assert_eq!(harness.state().macros.popup, Some(TreePopup::Hotkey));
    harness.pointer_click_largest_label_containing("Hotkey trigger");
    harness.run_steps(3);
    harness.pointer_click_largest_label_containing("On release");
    harness.run_steps(3);
    assert_eq!(harness.state().macros.popup, Some(TreePopup::Hotkey));
    let trigger = |h: &sqyre_ui::test::Harness<SqyreApp>| {
        h.state()
            .macros
            .meta
            .open
            .draft
            .get()
            .unwrap()
            .value
            .hotkey_trigger
    };
    assert_eq!(trigger(&harness), HotkeyTrigger::Release);
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(3);
    assert!(harness.has_label("Discard"), "Esc closes it by asking");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(3);
    assert_eq!(harness.state().macros.popup, Some(TreePopup::Hotkey));
    assert_eq!(trigger(&harness), HotkeyTrigger::Release, "Esc cancels");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(3);
    harness.click_label("Discard");
    harness.run_steps(3);
    assert_eq!(
        harness.state().macros.popup,
        None,
        "Discard closed the popup"
    );
    assert_eq!(trigger(&harness), HotkeyTrigger::default());

    harness.click_button_label("Tags");
    harness.run_steps(3);
    harness.type_into_text_box("Tags", "farm");
    harness.run_steps(2);
    harness.pointer_click_largest_label_containing("Find");
    harness.run_steps(3);
    harness.click_label("Discard");
    harness.run_steps(3);
    let state = harness.state();
    assert_eq!(state.macros.popup, None, "a press outside closed it");
    let meta = &state.macros.meta.open.draft.get().unwrap().value;
    assert!(meta.tags.is_empty(), "the tag went with it");
    assert!(!state.macros.meta.open.draft.is_dirty());

    // A form that grows while open grows its popup.
    let state = harness.state_mut();
    state.macros.select_rows(Vec::new());
    harness.run_steps(2);
    harness.click_button_label("Tags");
    harness.run_steps(3);
    for n in 0..12 {
        harness.type_into_text_box("Tags", &format!("a long tag {n},"));
        harness.run_steps(3);
    }
    let save = harness.label_rect("Save macro").expect("the strip");
    let foot = harness.label_rect("Record").expect("the toolbar");
    assert!(save[3] <= foot[1], "the strip stays in view: {save:?}");
}

/// Delete and Ctrl/Cmd+A wait while a toolbar popup is open, and
/// Enter saves in the popup, not the form under it
/// (`surfaces.md`).
#[test]
fn a_tree_popup_takes_the_shortcuts_and_enter() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    harness.click_label("Increase Tolerance");
    harness.run_steps(2);
    harness.click_button_label("Delays");
    harness.run_steps(3);
    harness.click_label("Increase Global delay");
    harness.run_steps(2);
    let macros = &harness.state().macros;
    assert!(macros.is_unsaved(MacroEdits::Action) && macros.meta.open.draft.is_dirty());
    harness.press_test_key(sqyre_ui::test::TestKey::Delete);
    harness.run_steps(2);
    assert!(harness.state().pending_delete.is_none(), "Delete waits");
    harness.press_command_test_key(sqyre_ui::test::TestKey::A);
    harness.run_steps(2);
    assert_eq!(harness.state().macros.popup, Some(TreePopup::Delays));
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert!(
        !harness.state().macros.meta.open.draft.is_dirty(),
        "Enter saved the popup"
    );
    assert!(
        harness.state().macros.is_unsaved(MacroEdits::Action),
        "and not the form under it"
    );
}

#[test]
fn a_refused_save_keeps_the_macro_settings_edits() {
    let (mut app, _dir, farm, _) = app_with_macro();
    app.sync_forms();
    let tag = sqyre_domain::TagName::new("night");
    app.macros
        .meta
        .open
        .draft
        .get_mut()
        .expect("draft")
        .value
        .tags = vec![tag.clone()];
    app.macros.meta.open.draft.measure();
    assert_refused_save_keeps_edits(&mut app, &Path::macro_(farm), |app| {
        let draft = app.macros.meta.open.draft.get().expect("draft");
        (
            app.macros.meta.open.draft.is_dirty(),
            draft.value.tags == [tag.clone()],
        )
    });
}

/// Typing in a macro's tags offers the tags macros have, but for those it
/// has already (`fields.md`).
#[test]
fn a_macros_tags_suggest_those_of_other_macros() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barn", &["crates"]);
    tagged_macro(&mut app, "Farm", &["crops"]);
    app.refresh_derived();
    let farm = crate::test_support::macro_named(&app, "Farm");
    app.apply(vec![Intent::Select(Path::macro_(farm))]);
    app.sync_forms();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_button_label("Tags");
    harness.run_steps(3);
    let shown = |harness: &sqyre_ui::test::Harness<SqyreApp>, tag| harness.label_rects(tag).len();
    let before = ["crates", "crops"].map(|tag| shown(&harness, tag));
    harness.type_into_text_box("Tags", "cr");
    harness.run_steps(3);
    let now = ["crates", "crops"].map(|tag| shown(&harness, tag));
    assert_eq!(now, [before[0] + 1, before[1]]);
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(3);
    let draft = harness
        .state()
        .macros
        .meta
        .open
        .draft
        .get()
        .expect("settings");
    let tags = &draft.value.tags;
    assert_eq!(*tags, ["crops", "crates"].map(TagName::new));
}

/// Tags compare as tags in the box that adds them: "farm / raid" is
/// "Farm/Raid", so there is nothing left to suggest (`fields.md`).
#[test]
fn a_whole_tag_spelled_another_way_is_not_completed() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barn", &["Farm/Raid", "Farm / Raids"]);
    tagged_macro(&mut app, "Farm", &[]);
    app.refresh_derived();
    let farm = crate::test_support::macro_named(&app, "Farm");
    app.apply(vec![Intent::Select(Path::macro_(farm))]);
    app.sync_forms();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_button_label("Tags");
    harness.run_steps(3);
    let before = harness.label_rects("Farm / Raids").len();
    harness.type_into_text_box("Tags", "farm / rai");
    harness.run_steps(3);
    assert_eq!(harness.label_rects("Farm / Raids").len(), before + 1);
    harness.type_into_text_box("Tags", "d");
    harness.run_steps(3);
    assert_eq!(harness.label_rects("Farm / Raids").len(), before);
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(3);
    let open = &harness.state().macros.meta.open;
    let draft = open.draft.get().expect("settings");
    assert_eq!(draft.value.tags, [TagName::new("Farm/Raid")]);
}
