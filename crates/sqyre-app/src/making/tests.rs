//! Tests of what a picker's `+` makes for its field.

use sqyre_domain::{kind, ActionKind, ActionType, EntityName};
use sqyre_ui::test::{Harness, TestKey};
use sqyre_ui::{App as _, Command, Intent, Path};

use crate::data::draft::DataDraft;
use crate::test_support::{
    commit_item, commit_program, data_draft, edit_action, first_macro, fixture_app, form_action,
    insert_action, macro_names, open_data_editor, pretend_long_run, select_program, tagged_macro,
};
use crate::view::data::DataSelection;
use crate::view::CHANGE_BLOCKED;
use crate::SqyreApp;

/// The Macros page with the form of a new action of `kind` in macro Farm,
/// tagged `tags`, and programs Game and Farmland beside General.
fn form_of(kind: ActionType, tags: &[&str]) -> (Harness<SqyreApp>, tempfile::TempDir) {
    let (mut app, dir) = fixture_app();
    commit_program(&mut app, "Game");
    commit_program(&mut app, "Farmland");
    tagged_macro(&mut app, "Farm", tags);
    let farm = first_macro(&app);
    app.macros.select_macro(&app.core, farm);
    insert_action(&mut app, kind);
    app.refresh_derived();
    let mut harness = Harness::with_size(app, [1200.0, 900.0]);
    harness.run_steps(3);
    crate::test_support::show_right(&mut harness);
    (harness, dir)
}

/// The names of the items of program Game.
fn items_of_game(app: &SqyreApp) -> Vec<String> {
    let library = app.core.library.handle.library();
    let mut programs = library.programs().iter();
    let game = programs.find(|(name, _)| name.as_str() == "Game");
    let (_, game) = game.expect("the program");
    let items = game.items.entries();
    items
        .map(|(_, name, _)| name.as_str().to_string())
        .collect()
}

fn blur(app: &SqyreApp) -> i32 {
    let ActionKind::ImageSearch(search) = &form_action(app).kind else {
        panic!("expected Image Search");
    };
    search.blur
}

fn picked_items(app: &SqyreApp) -> Vec<String> {
    let ActionKind::ImageSearch(search) = &form_action(app).kind else {
        panic!("expected Image Search");
    };
    search.targets.iter().map(|item| item.to_wire()).collect()
}

#[test]
fn a_pickers_plus_makes_an_item_and_picks_it() {
    let (mut harness, _dir) = form_of(ActionType::ImageSearch, &["Game/raid"]);
    edit_action(harness.state_mut(), |action| match &mut action.kind {
        ActionKind::ImageSearch(search) => search.blur = 42,
        other => panic!("expected Image Search, got {other:?}"),
    });
    harness.run_steps(2);
    harness.click_nth_label("Items", 1);
    harness.run_steps(3);
    harness.type_into_label("Search Items", "Rope");
    harness.run_steps(2);
    harness.hover_label("New item");
    harness.run_steps(40);
    assert!(harness.has_label("New item in Game"), "its tip says where");
    harness.audit_shot("picker-plus-items");
    harness.click_label("New item");
    harness.run_steps(4);
    assert_eq!(items_of_game(harness.state()), ["Rope"]);
    assert_eq!(picked_items(harness.state()), ["Game~Rope"]);
    assert!(harness.has_label("Search Items"), "the grid stays");
    assert_eq!(blur(harness.state()), 42, "the unsaved edit stays");
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    assert!(items_of_game(harness.state()).is_empty(), "one undo step");
    assert_eq!(blur(harness.state()), 42, "the unsaved edit stays");
}

#[test]
fn a_pickers_plus_names_what_it_makes_as_new_does() {
    let (mut harness, _dir) = form_of(ActionType::RunMacro, &[]);
    let field = |app: &SqyreApp| match &form_action(app).kind {
        ActionKind::RunMacro(run) => run.macro_name.as_str().to_string(),
        other => panic!("expected Run Macro, got {other:?}"),
    };
    for (typed, made) in [("", "New Macro"), ("New Macro", "New Macro 2")] {
        harness.click_button_label("Macro");
        harness.run_steps(3);
        if !typed.is_empty() {
            harness.type_into_label("Search Macro", typed);
            harness.run_steps(2);
        }
        harness.audit_shot("picker-plus-macro");
        harness.click_label("New macro");
        harness.run_steps(4);
        assert_eq!(field(harness.state()), made);
        assert!(!harness.has_label("Search Macro"), "the picker closed");
        assert!(macro_names(harness.state()).iter().any(|name| name == made));
    }
    let farm = first_macro(harness.state());
    let selected = harness.state().macros.selected();
    assert_eq!(selected, Some(farm), "the user stays in the form");
}

#[test]
fn a_plus_that_cannot_tell_the_program_says_so() {
    let (mut harness, _dir) = form_of(ActionType::ImageSearch, &[]);
    harness.click_nth_label("Items", 1);
    harness.run_steps(3);
    for (typed, why) in [
        ("Rope", "Type the program first"),
        ("Nope~Rope", "There is no program Nope"),
    ] {
        harness.type_into_label("Search Items", typed);
        harness.run_steps(2);
        harness.hover_label("New item");
        harness.run_steps(40);
        assert!(harness.has_label_contains(why), "{typed}: {why}");
        harness.click_label("New item");
        harness.run_steps(3);
        assert!(picked_items(harness.state()).is_empty(), "{typed}");
        harness.click_label("Clear search");
        harness.run_steps(2);
    }
    harness.type_into_label("Search Items", "game~Rope");
    harness.run_steps(2);
    harness.click_label("New item");
    harness.run_steps(4);
    assert_eq!(picked_items(harness.state()), ["Game~Rope"]);

    // From here the field itself says which program.
    harness.click_label("Clear search");
    harness.run_steps(2);
    harness.click_label("New item");
    harness.run_steps(4);
    assert_eq!(items_of_game(harness.state()), ["New Item", "Rope"]);
}

#[test]
fn an_atlas_is_made_in_the_actions_program() {
    let (mut harness, _dir) = form_of(ActionType::NavigateSelect, &["Farmland"]);
    let name = |harness: &mut Harness<SqyreApp>, program: &str| {
        edit_action(harness.state_mut(), |action| match &mut action.kind {
            ActionKind::NavigateSelect(select) => select.program = EntityName::new(program),
            other => panic!("expected Navigate Select, got {other:?}"),
        });
        harness.run_steps(2);
        harness.click_button_label("Atlas");
        harness.run_steps(3);
        harness.hover_label("New atlas");
        harness.run_steps(40);
    };
    name(&mut harness, "Nope");
    assert!(harness.has_label("There is no program Nope"));
    harness.press_test_key(TestKey::Escape);
    harness.run_steps(3);
    name(&mut harness, "game");
    assert!(harness.has_label("New atlas in Game"));
    harness.click_label("New atlas");
    harness.run_steps(4);
    let app = harness.state();
    let ActionKind::NavigateSelect(select) = &form_action(app).kind else {
        panic!("expected Navigate Select");
    };
    assert_eq!(select.atlas.as_str(), "New Atlas");
    let programs = app.core.library.handle.library().programs();
    let holders = programs.iter().filter(|(_, program)| {
        let mut atlases = program.atlases.iter();
        atlases.any(|(name, _)| name.as_str() == "New Atlas")
    });
    let holders: Vec<&str> = holders.map(|(name, _)| name.as_str()).collect();
    assert_eq!(holders, ["Game"]);
}

#[test]
fn a_mask_is_made_from_an_items_form() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    let bag = commit_item(&mut app, game, "Bag");
    select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    let row = DataSelection::Item(bag).path(game);
    harness.state_mut().apply(vec![Intent::Select(row)]);
    harness.run_steps(3);
    harness.click_button_label("Mask");
    harness.run_steps(3);
    harness.type_into_label("Search Mask", "Ring");
    harness.run_steps(2);
    harness.audit_shot("picker-plus-mask");
    harness.click_label("New mask");
    harness.run_steps(4);
    let DataDraft::Item(open) = data_draft(harness.state_mut()) else {
        panic!("the item's form still shows");
    };
    assert_eq!(open.draft.value.mask, EntityName::<kind::Mask>::new("Ring"));
    let library = harness.state().core.library.handle.library();
    let (_, program) = library.programs().by_id(game).expect("the program");
    assert!(program
        .masks
        .iter()
        .any(|(name, _)| name.as_str() == "Ring"));
}

#[test]
fn an_overlay_buttons_macro_is_made_from_its_form() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    tagged_macro(&mut app, "Farm", &[]);
    select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    harness.click_label("New overlay buttons");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    harness.click_nth_label("Macro", 1);
    harness.run_steps(3);
    harness.type_into_label("Search Macro", "Bake");
    harness.run_steps(2);
    harness.click_label("New macro");
    harness.run_steps(4);
    let app = harness.state();
    assert_eq!(macro_names(app), ["Bake", "Farm"]);
    let library = app.core.library.handle.library();
    let (_, program) = library.programs().by_id(game).expect("the program");
    let buttons = program.overlay_buttons.iter();
    let buttons: Vec<&str> = buttons.map(|(name, _)| name.as_str()).collect();
    assert_eq!(buttons, ["Bake"], "the button is now of the new macro");
}

#[test]
fn nothing_is_made_while_a_macro_runs() {
    let (mut harness, _dir) = form_of(ActionType::ImageSearch, &["Game"]);
    harness.click_nth_label("Items", 1);
    harness.run_steps(3);
    let running = pretend_long_run(harness.state_mut());
    harness.run_steps(2);
    harness.hover_label("New item");
    harness.run_steps(40);
    harness.audit_shot("picker-plus-blocked");
    assert!(harness.has_label(CHANGE_BLOCKED));
    harness.click_label("New item");
    harness.run_steps(3);
    drop(running);
    assert!(items_of_game(harness.state()).is_empty());
}

#[test]
fn a_name_that_cannot_be_saved_is_reported() {
    let (mut harness, _dir) = form_of(ActionType::RunMacro, &[]);
    let before = macro_names(harness.state());
    harness.click_button_label("Macro");
    harness.run_steps(3);
    harness.type_into_label("Search Macro", "Farm~Barn");
    harness.run_steps(2);
    harness.click_label("New macro");
    harness.run_steps(4);
    assert_eq!(macro_names(harness.state()), before);
    let problems = harness.state().core.report.problems.lock();
    assert!(!problems.is_empty(), "the reason is reported");
}
