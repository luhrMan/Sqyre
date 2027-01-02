//! Tests of the action defaults in Settings.

use sqyre_domain::{Action, ActionCategory, ActionKind, ActionType};
use sqyre_ui::test::TestKey;
use sqyre_ui::{App, Intent, Segment};

use super::form_path;
use crate::test_support::{
    app_with_macro, fixture_app, form_action, insert_action, problems_at, tagged_macro,
};
use crate::view::settings::SettingsSection;
use crate::view::PageKind;
use crate::SqyreApp;

/// Show `action_type`'s default in Settings.
fn open(app: &mut SqyreApp, action_type: ActionType) {
    let section = SettingsSection::ActionDefaults.path();
    let row = section.child(Segment::Named(action_type.label()));
    app.apply(vec![
        Intent::Select(PageKind::Settings.path()),
        Intent::Select(section),
        Intent::Select(row),
    ]);
    app.sync_forms();
    let form = app.settings.defaults.form.as_ref().expect("the form");
    assert_eq!(form.action_type(), action_type);
}

fn edited(field: &'static str) -> Intent {
    Intent::Edited(form_path().child(Segment::Field(field)))
}

fn changed(app: &SqyreApp) -> Vec<&'static str> {
    let rows = app.settings.defaults.rows(&app.core.settings.value);
    let changed = rows.iter().filter(|row| row.changed);
    changed.map(|row| row.action_type.label()).collect()
}

fn tolerance(action: &mut Action) -> &mut f64 {
    match &mut action.kind {
        ActionKind::ImageSearch(search) => &mut search.tolerance,
        other => panic!("expected ImageSearch, got {other:?}"),
    }
}

/// Add an Image Search to the macro and give back its form's action.
fn added(app: &mut SqyreApp) -> Action {
    app.apply(vec![Intent::Select(PageKind::Macros.path())]);
    insert_action(app, ActionType::ImageSearch);
    app.sync_forms();
    form_action(app).clone()
}

#[test]
fn a_new_action_starts_as_the_default_of_its_type() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    open(&mut app, ActionType::ImageSearch);
    let usual = *tolerance(app.settings.defaults.form.as_mut().expect("the form"));
    *tolerance(app.settings.defaults.form.as_mut().expect("the form")) = 0.5;
    app.apply(vec![edited("tolerance")]);
    assert_eq!(changed(&app), ["Image Search"]);
    let mut made = added(&mut app);
    assert_ne!(made.id, action_id);
    assert_eq!(*tolerance(&mut made), 0.5);

    open(&mut app, ActionType::ImageSearch);
    let form = app.settings.defaults.form.as_mut().expect("the form");
    assert_eq!(*tolerance(form), 0.5, "the form opens as it was left");
    app.apply(vec![edited("default-reset")]);
    assert!(changed(&app).is_empty());
    let form = app.settings.defaults.form.as_mut().expect("the form");
    assert_eq!(*tolerance(form), usual, "and shows blank at once");
    assert_eq!(*tolerance(&mut added(&mut app)), usual, "blank again");
}

/// A form's Advanced counts against the type's default, for actions made
/// before it was set too; the default's own form counts against blank.
#[test]
fn advanced_counts_against_the_default_of_the_type() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    open(&mut app, ActionType::ImageSearch);
    match &mut app.settings.defaults.form.as_mut().expect("the form").kind {
        ActionKind::ImageSearch(search) => search.blur = 9,
        other => panic!("expected ImageSearch, got {other:?}"),
    }
    app.apply(vec![edited("blur")]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    crate::test_support::show_right(&mut harness);
    assert!(harness.has_label("Advanced (1 changed)"), "not blank");

    added(harness.state_mut());
    harness.run_steps(3);
    crate::test_support::show_right(&mut harness);
    assert!(harness.has_label("Advanced"), "a new one is as the default");

    open(harness.state_mut(), ActionType::ImageSearch);
    harness.state_mut().apply(vec![edited("default-reset")]);
    harness
        .state_mut()
        .apply(vec![Intent::Select(PageKind::Macros.path())]);
    harness.run_steps(3);
    crate::test_support::show_right(&mut harness);
    assert!(
        harness.has_label("Advanced (1 changed)"),
        "the one made before now differs"
    );
}

/// Setting a field back by hand is as good as Reset to blank.
#[test]
fn a_default_like_the_blank_one_is_not_kept() {
    let (mut app, _dir) = fixture_app();
    open(&mut app, ActionType::ImageSearch);
    let usual = *tolerance(app.settings.defaults.form.as_mut().expect("the form"));
    for (value, kept) in [(0.5, true), (usual, false)] {
        *tolerance(app.settings.defaults.form.as_mut().expect("the form")) = value;
        app.apply(vec![edited("tolerance")]);
        assert_eq!(!changed(&app).is_empty(), kept, "at {value}");
    }
}

/// Every type with a default opens, and an edit that changes nothing
/// keeps nothing and reports nothing.
#[test]
fn every_types_blank_default_opens_and_is_blank() {
    let (mut app, _dir) = fixture_app();
    for meta in sqyre_domain::action_type_table() {
        if !app
            .settings
            .defaults
            .rows(&app.core.settings.value)
            .iter()
            .any(|row| row.action_type == meta.action_type)
        {
            continue;
        }
        open(&mut app, meta.action_type);
        app.apply(vec![edited("anything")]);
        assert!(changed(&app).is_empty(), "{}", meta.label);
        assert!(problems_at(&app, &form_path()).is_empty(), "{}", meta.label);
    }
}

#[test]
fn a_saved_default_that_does_not_read_is_reported_and_the_action_is_blank() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    let defaults = &mut app.core.settings.value.runtime.action_defaults;
    defaults.insert("wait".into(), "- type: press".into());
    insert_action(&mut app, ActionType::Wait);
    app.sync_forms();
    assert_eq!(form_action(&app).kind, Action::blank(ActionType::Wait).kind);
    assert_eq!(
        problems_at(&app, &SettingsSection::default_path(ActionType::Wait)).len(),
        1
    );
}

/// The section as it is used: found by an action's name, its form without
/// the action's own name, and a reference picked over it.
#[test]
fn a_default_is_edited_and_its_reference_picked_in_settings() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barn", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.type_into_label("Search settings", "image search");
    harness.run_steps(2);
    assert!(harness.state().settings.selected == SettingsSection::ActionDefaults);
    assert!(!harness.has_label("Run macro"), "other types are hidden");
    harness.click_label("Image Search");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert!(harness.label_rects("Name").is_empty(), "no name to set");
    harness.click_label("Increase Tolerance");
    harness.run_steps(2);
    assert!(harness.has_label("Image Search (changed)"));
    harness.click_label("Reset to blank");
    harness.run_steps(2);
    assert!(!harness.has_label("Image Search (changed)"));

    crate::test_support::show_list(&mut harness);
    harness.click_label("Clear search");
    harness.run_steps(2);
    harness.click_label("Run macro");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    harness.run_steps(2);
    harness.open_picker("Macro");
    harness.run_steps(2);
    assert!(harness.has_label("Search Macro"), "the picker opened");
    assert!(harness.has_label("Reset to blank"), "beside the form");
    harness.click_label("Barn");
    harness.run_steps(2);
    assert!(!harness.has_label("Search Macro"), "and closed on a pick");
    assert!(harness.has_label("Run macro (changed)"));
    let form = harness
        .state()
        .settings
        .defaults
        .form
        .as_ref()
        .expect("the form");
    match &form.kind {
        ActionKind::RunMacro(run) => assert_eq!(run.macro_name.as_str(), "Barn"),
        other => panic!("expected Run macro, got {other:?}"),
    }
}

/// The types stand as in Add action: under their categories, in order, and
/// the arrows go from one section to the next.
#[test]
fn the_types_stand_under_their_categories() {
    let (mut app, _dir) = fixture_app();
    open(&mut app, ActionType::ImageSearch);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    harness.audit_shot("settings-action-defaults");
    // The form names the selected type too, right of the list.
    let top = |label: &str| {
        let rects = harness.label_rects(label).into_iter();
        let first = rects.min_by(|a, b| a[0].total_cmp(&b[0]));
        first.expect(label)[1]
    };
    let order = [
        "Mouse & Keyboard",
        "Mouse Move",
        "Detection",
        "Image Search",
        "Variables",
        "Set",
    ];
    let tops = order.map(top);
    assert!(tops.is_sorted_by(|a, b| a < b), "{order:?} at {tops:?}");

    harness.focus_label("Press");
    for (key, reached) in [
        (TestKey::ArrowRight, ActionType::Ocr),
        (TestKey::ArrowLeft, ActionType::ImageSearch),
    ] {
        harness.press_test_key(key);
        harness.run_steps(2);
        assert_eq!(harness.state().settings.defaults.selected, Some(reached));
    }
    harness.press_test_key(TestKey::ArrowUp);
    harness.run_steps(2);
    let above = harness
        .state()
        .settings
        .defaults
        .selected
        .expect("a type")
        .meta()
        .category;
    assert_eq!(above, ActionCategory::MouseKeyboard);
}

/// Empty space of the types unselects the type; Action defaults stays
/// (`settings-preferences.md`).
#[test]
fn a_click_on_empty_space_unselects_the_action_type() {
    let (mut app, _dir) = fixture_app();
    open(&mut app, ActionType::ImageSearch);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    crate::test_support::use_middle(&mut harness);
    crate::test_support::show_right(&mut harness);
    assert_eq!(
        harness.state().settings.defaults.selected,
        Some(ActionType::ImageSearch)
    );
    crate::test_support::use_middle(&mut harness);
    harness.click_at([600.0, 720.0]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert_eq!(harness.state().settings.defaults.selected, None);
    assert!(harness.has_label("Select an action type"));
    assert_eq!(
        harness.state().settings.selected,
        SettingsSection::ActionDefaults
    );
}

/// The right panel stands over the middle, whole, in every section.
#[test]
fn the_right_panel_is_on_show_in_every_section() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    for (section, held) in [
        ("General", "Restore last macro"),
        ("Action defaults", "Reset to blank"),
        ("Permissions", "Permissions has no advanced settings."),
    ] {
        crate::test_support::show_list(&mut harness);
        harness.click_label(section);
        harness.run_steps(2);
        crate::test_support::show_right(&mut harness);
        let rects = harness.rects_containing(held);
        assert!(!rects.is_empty(), "{section} shows {held}");
        for [x0, y0, x1, y1] in rects {
            let inside = x0 > 600.0 && y0 > 60.0 && x1 <= 1200.0 && y1 <= 800.0;
            assert!(inside, "{section}: [{x0}, {y0}, {x1}, {y1}]");
        }
    }
}
