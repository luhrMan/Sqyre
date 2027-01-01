//! Tests of which forms hold edits, and what asks about them.

use sqyre_domain::ActionKind;
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::data::draft::DataDraft;
use crate::data::DataEdits;
use crate::macros::MacroEdits;
use crate::test_support::{
    answer, app_with_macro, commit_item, commit_program, commit_variable, edit_action, edit_data,
    edit_macro_settings, fixture_app, form_action, macro_named, macros_view, problems_at,
    tagged_macro,
};
use crate::unsaved::Answer;
use crate::view::data::{program_path, DataSelection, DataTab};
use crate::view::macros::{variable_path, MacroCenterKind, TreePopup};
use crate::view::PageKind;
use crate::SqyreApp;

fn right_panel_toggle() -> Intent {
    Intent::Edited(Path::root().child(Segment::Field("right-panel-toggle")))
}

/// Edit with `edit`, hide with each of `hides`, then come back with
/// `back`. Hiding the form asks first: Cancel stays on it with the edits
/// and their problem at `scope`, Discard goes and drops both, Save goes
/// with the edits saved.
fn assert_hiding_asks(
    app: &mut SqyreApp,
    scope: &Path,
    edit: impl Fn(&mut SqyreApp),
    dirty: impl Fn(&SqyreApp) -> bool,
    hides: Vec<Vec<Intent>>,
    back: &[Intent],
) {
    app.sync_forms();
    let again = |app: &mut SqyreApp| {
        app.apply(back.to_vec());
        if !app.core.settings.value.ui.right_panel_open {
            app.apply(vec![right_panel_toggle()]);
        }
        assert!(app.leaving.is_none(), "nothing left to ask");
    };
    for hide in hides {
        let undo = app.gate().undo;
        edit(app);
        app.core.report.error(scope.clone(), "wrong".to_string());
        app.sync_forms();
        assert!(dirty(app), "kept while it shows, before {hide:?}");
        let here = app.place();

        app.apply(hide.clone());
        assert!(app.unsaved_prompt().is_some(), "asked for {hide:?}");
        assert!(app.place() == here, "still there while asked, {hide:?}");
        answer(app, Answer::Cancel);
        assert!(app.place() == here && dirty(app), "Cancel stays, {hide:?}");
        assert!(!problems_at(app, scope).is_empty());

        app.apply(hide.clone());
        answer(app, Answer::Discard);
        assert!(app.place() != here, "Discard goes, {hide:?}");
        assert!(problems_at(app, scope).is_empty(), "problem after {hide:?}");
        again(app);
        assert!(!dirty(app), "edits after {hide:?}");
        assert_eq!(app.gate().undo, undo, "nothing was saved");

        edit(app);
        app.apply(hide.clone());
        answer(app, Answer::Save);
        assert!(app.place() != here, "Save goes, {hide:?}");
        assert!(app.gate().undo.undo.is_some(), "saved for {hide:?}");
        app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
        again(app);
        assert!(!dirty(app), "undone for the next, {hide:?}");
    }
}

fn blur(app: &SqyreApp) -> i32 {
    match &form_action(app).kind {
        ActionKind::ImageSearch(search) => search.blur,
        other => panic!("expected ImageSearch, got {other:?}"),
    }
}

fn blur_action(app: &mut SqyreApp) {
    edit_action(app, |action| match &mut action.kind {
        ActionKind::ImageSearch(search) => search.blur = 42,
        other => panic!("expected ImageSearch, got {other:?}"),
    });
}

#[test]
fn hiding_an_actions_form_asks_about_its_edits() {
    let (mut app, _dir, farm, action) = app_with_macro();
    tagged_macro(&mut app, "Barn", &[]);
    let barn = macro_named(&app, "Barn");
    let hides = vec![
        vec![Intent::Select(PageKind::Data.path())],
        vec![Intent::Select(PageKind::Settings.path())],
        vec![Intent::Select(MacroCenterKind::Variables.path())],
        vec![Intent::Select(Path::macro_(barn))],
        vec![right_panel_toggle()],
    ];
    let back = [
        Intent::Select(PageKind::Macros.path()),
        Intent::Select(MacroCenterKind::Tree.path()),
        Intent::Select(Path::macro_(farm)),
        Intent::Select(Path::action(action)),
    ];
    let dirty = |app: &SqyreApp| app.macros.is_unsaved(MacroEdits::Action);
    assert_hiding_asks(
        &mut app,
        &Path::action(action),
        blur_action,
        dirty,
        hides,
        &back,
    );
}

/// A closed panel that slides out under the pointer has the form of what is
/// selected, and stays closed (`layout.md`).
#[test]
fn a_closed_panel_slides_out_with_the_form_of_what_is_selected() {
    let (mut app, _dir, farm, action) = app_with_macro();
    commit_variable(&mut app, farm, "count");
    let count = macros_view(&mut app).variables.declared[0].id;
    let game = commit_program(&mut app, "Game");
    let gem = commit_item(&mut app, game, "Gem");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    let (macros, data) = (PageKind::Macros.path(), PageKind::Data.path());
    let variables = MacroCenterKind::Variables.path();
    for (shown, selected, field) in [
        (vec![data], DataSelection::Item(gem).path(game), "Save item"),
        (vec![macros.clone()], Path::action(action), "Save action"),
        (
            vec![macros, variables],
            variable_path(count),
            "Save variable",
        ),
    ] {
        let select = shown.into_iter().chain([selected]).map(Intent::Select);
        harness.state_mut().apply(select.collect());
        harness.run_steps(4);
        assert!(harness.has_label(field), "{field}: open");
        crate::test_support::hide_right(&mut harness);
        harness.hover_label("Undo");
        harness.run_steps(4);
        assert!(!harness.has_label(field), "{field}: closed");
        harness.hover_label("Show right panel");
        harness.run_steps(4);
        assert!(harness.has_label(field), "{field}: slid out");
        let open = harness.state().core.settings.value.ui.right_panel_open;
        assert!(!open, "{field}: still closed");
        harness.hover_label("Undo");
        harness.run_steps(4);
    }
}

/// The Builders stand in the middle, beside the form.
#[test]
fn what_leaves_the_form_on_show_keeps_its_edits() {
    let (mut app, _dir, _farm, action) = app_with_macro();
    app.sync_forms();
    blur_action(&mut app);
    for intent in [
        Intent::Select(MacroCenterKind::YamlBuilder.path()),
        Intent::Select(MacroCenterKind::Tree.path()),
        Intent::Select(Path::action(action)),
    ] {
        app.apply(vec![intent.clone()]);
        app.sync_forms();
        assert!(
            app.macros.is_unsaved(MacroEdits::Action),
            "after {intent:?}"
        );
    }
    assert_eq!(blur(&app), 42);
}

/// With no form to show it in, the row menu's Disable saves at once.
#[test]
fn a_row_menu_edit_saves_while_the_form_is_hidden() {
    let (mut app, _dir, farm, action) = app_with_macro();
    crate::test_support::open_form(&mut app);
    let disabled = |app: &SqyreApp| {
        let library = app.core.library.handle.library();
        let (_, macro_) = library.macros().by_id(farm).expect("Farm");
        let action = macro_.root.find_by_id(action).expect("the action");
        action.flags.disabled
    };
    let press = Intent::Edited(Path::action(action).child(Segment::Field("toggle-disabled")));
    app.sync_forms();
    app.apply(vec![press.clone()]);
    assert!(
        app.macros.is_unsaved(MacroEdits::Action) && !disabled(&app),
        "the form has it"
    );
    app.apply(vec![right_panel_toggle()]);
    answer(&mut app, Answer::Discard);
    assert!(!disabled(&app), "discarded with the form");
    app.apply(vec![press]);
    assert!(disabled(&app), "saved");
}

#[test]
fn closing_a_macro_settings_popup_asks_about_its_edits() {
    let (mut app, _dir, farm, _action) = app_with_macro();
    app.macros.open_popup(TreePopup::Delays);
    app.sync_forms();
    for next in [None, Some(TreePopup::Hotkey), Some(TreePopup::AddAction)] {
        edit_macro_settings(&mut app, |meta| {
            meta.tags = vec![sqyre_domain::TagName::new("night")];
        });
        let scope = Path::macro_(farm);
        app.core.report.error(scope.clone(), "wrong".to_string());
        app.sync_forms();
        assert!(
            app.macros.is_unsaved(MacroEdits::Settings),
            "kept while it is open"
        );
        app.macros.uncover_popup(next);
        app.sync_forms();
        assert!(app.unsaved_prompt().is_some(), "asked for {next:?}");
        assert_eq!(
            *macros_view(&mut app).popup,
            None,
            "covered by the question"
        );
        answer(&mut app, Answer::Cancel);
        assert_eq!(
            *macros_view(&mut app).popup,
            Some(TreePopup::Delays),
            "back in it"
        );
        assert!(
            app.macros.is_unsaved(MacroEdits::Settings),
            "with its edits"
        );
        app.macros.uncover_popup(next);
        app.sync_forms();
        answer(&mut app, Answer::Discard);
        assert_eq!(*macros_view(&mut app).popup, next);
        assert!(
            !app.macros.is_unsaved(MacroEdits::Settings),
            "dropped for {next:?}"
        );
        assert!(problems_at(&app, &scope).is_empty());
        app.macros.open_popup(TreePopup::Delays);
        app.sync_forms();
    }
}

#[test]
fn hiding_a_variables_form_asks_about_its_edits() {
    let (mut app, _dir, farm, _action) = app_with_macro();
    commit_variable(&mut app, farm, "count");
    commit_variable(&mut app, farm, "score");
    let declared = macros_view(&mut app).variables.declared;
    let (count, score) = (declared[0].id, declared[1].id);
    let back = [
        Intent::Select(PageKind::Macros.path()),
        Intent::Select(MacroCenterKind::Variables.path()),
        Intent::Select(variable_path(count)),
    ];
    app.apply(back.to_vec());
    let hides = vec![
        vec![Intent::Select(PageKind::Data.path())],
        vec![Intent::Select(MacroCenterKind::Tree.path())],
        vec![Intent::Select(variable_path(score))],
        vec![right_panel_toggle()],
    ];
    let edit = |app: &mut SqyreApp| {
        let form = macros_view(app).variable_form;
        let draft = form.draft.expect("the form");
        draft.value.initial_value = "5".to_string();
        assert!(app.macros.edited(&mut app.core, &variable_path(count)));
    };
    let dirty = |app: &SqyreApp| app.macros.is_unsaved(MacroEdits::Variable);
    assert_hiding_asks(&mut app, &variable_path(count), edit, dirty, hides, &back);
}

#[test]
fn hiding_a_data_editor_form_asks_about_its_edits() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    let gem = commit_item(&mut app, game, "Gem");
    let ore = commit_item(&mut app, game, "Ore");
    let item = |id| DataSelection::Item(id).path(game);
    let edit = |app: &mut SqyreApp| {
        edit_data(app, |draft| {
            let tags = match draft {
                DataDraft::Item(open) => &mut open.draft.value.tags,
                DataDraft::Program(open) => &mut open.draft.value.tags,
                other => panic!("a {}", other.noun()),
            };
            *tags = vec![sqyre_domain::TagName::new("night")];
        });
    };
    let page = Intent::Select(PageKind::Data.path());
    let away = vec![Intent::Select(PageKind::Macros.path())];
    let tab = vec![Intent::Select(DataTab::Points.path())];

    let back = [page.clone(), Intent::Select(item(gem))];
    app.apply(back.to_vec());
    let hides = vec![
        away.clone(),
        tab.clone(),
        vec![Intent::Select(item(ore))],
        vec![right_panel_toggle()],
    ];
    let dirty = |app: &SqyreApp| app.data.is_unsaved(DataEdits::Form);
    assert_hiding_asks(&mut app, &item(gem), edit, dirty, hides, &back);

    // A program's form is in the middle, so the right panel is not its.
    let back = [
        page,
        Intent::Select(DataTab::Programs.path()),
        Intent::Select(program_path(game)),
    ];
    app.apply(back.to_vec());
    let hides = vec![away, tab];
    assert_hiding_asks(&mut app, &program_path(game), edit, dirty, hides, &back);
    edit(&mut app);
    app.apply(vec![right_panel_toggle()]);
    app.sync_forms();
    assert!(dirty(&app), "still on show");
}

/// Undo under a form nobody edited shows what was undone to, with
/// nothing to save.
#[test]
fn a_form_without_edits_follows_undo() {
    let (mut app, _dir, _farm, action) = app_with_macro();
    app.sync_forms();
    let before = blur(&app);
    blur_action(&mut app);
    app.apply(vec![Intent::Run(Path::action(action), Command::Save)]);
    assert_eq!(
        (blur(&app), app.macros.is_unsaved(MacroEdits::Action)),
        (42, false)
    );
    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    app.poll();
    app.sync_forms();
    assert_eq!(
        (blur(&app), app.macros.is_unsaved(MacroEdits::Action)),
        (before, false)
    );
    assert!(problems_at(&app, &Path::action(action)).is_empty());
}
