//! Tests of what asks about unsaved edits besides hiding a form
//! (`forms/tests.rs`).

use sqyre_domain::{kind, EntityId, EntityName, Macro, MacroMeta, NameKey};
use sqyre_persist::DataDir;
use sqyre_ui::{App, Command, Intent, Path, Segment};

use super::Answer;
use crate::macros::MacroEdits;
use crate::test_support::{
    answer, app_with_macro, commit_item, commit_program, data_view, edit_action, edit_data,
    edit_macro_settings, edit_yaml, fixture_app, insert_action, macro_named, macros_view,
    open_rename, select_program, set_global_delay, tagged_macro, typed_name,
};
use crate::view::data::DataSelection;
use crate::view::macros::{MacroCenterKind, TreePopup};
use crate::view::overlays::stale_yaml_path;
use crate::view::PageKind;
use crate::SqyreApp;

fn disable_action(app: &mut SqyreApp) {
    edit_action(app, |action| action.flags.disabled = true);
}

/// Macro "Farm" with a Wait, selected: one its YAML can save.
fn app_with_wait() -> (SqyreApp, tempfile::TempDir, EntityId<kind::Macro>) {
    let (mut app, dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    insert_action(&mut app, sqyre_domain::ActionType::Wait);
    app.refresh_if_changed();
    app.sync_forms();
    let farm = app.macros.selected().expect("Farm");
    (app, dir, farm)
}

fn global_delay(app: &SqyreApp, name: &str) -> i32 {
    let library = app.core.library.handle.library();
    library
        .macro_(&NameKey::of(name))
        .expect(name)
        .meta
        .global_delay
}

fn question(app: &SqyreApp) -> String {
    let prompt = app.unsaved_prompt().expect("a question");
    let lines = std::iter::once(prompt.message).chain(prompt.lines);
    lines.collect::<Vec<_>>().join("\n")
}

fn show_yaml(app: &mut SqyreApp) {
    app.apply(vec![Intent::Select(MacroCenterKind::YamlBuilder.path())]);
}

/// A typed name that Enter did not save is an unsaved edit.
#[test]
fn a_typed_name_is_asked_about() {
    let (mut app, _dir, farm, _) = app_with_macro();
    app.sync_forms();
    open_rename(&mut app, farm);
    *typed_name(&mut app) = "Barn".to_string();
    let away = Intent::Select(PageKind::Data.path());
    app.apply(vec![away.clone()]);
    assert_eq!(
        question(&app),
        "Save your changes to the name of macro “Farm”?"
    );
    answer(&mut app, Answer::Save);
    assert_eq!(app.page, PageKind::Data);
    let library = app.core.library.handle.library();
    assert_eq!(library.macros().by_id(farm).expect("it").0.as_str(), "Barn");

    let game = commit_program(&mut app, "Game");
    let gem = commit_item(&mut app, game, "Gem");
    app.apply(vec![Intent::Select(DataSelection::Item(gem).path(game))]);
    *data_view(&mut app).form.name.text = "Ruby".to_string();
    app.apply(vec![Intent::Select(PageKind::Macros.path())]);
    assert_eq!(question(&app), "Save your changes to the name of “Gem”?");
    answer(&mut app, Answer::Discard);
    app.apply(vec![away]);
    assert_eq!(data_view(&mut app).form.name.text, "Gem");
}

/// A space typed after a saved name stays, for the next word to follow.
/// Alone it is no other name, so leaving does not ask about it.
#[test]
fn a_space_after_a_saved_name_stays_and_is_no_edit() {
    let (mut app, _dir, farm, _) = app_with_macro();
    let game = commit_program(&mut app, "Game");
    let gem = commit_item(&mut app, game, "Gem");
    app.sync_forms();
    open_rename(&mut app, farm);
    typed_name(&mut app).push(' ');
    app.sync_forms();
    assert_eq!(typed_name(&mut app), "Farm ");
    typed_name(&mut app).push_str("Two");
    app.sync_forms();
    assert_eq!(typed_name(&mut app), "Farm Two");
    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    answer(&mut app, Answer::Save);
    let library = app.core.library.handle.library();
    let (name, _) = library.macros().by_id(farm).expect("it");
    assert_eq!(name.as_str(), "Farm Two");

    app.apply(vec![Intent::Select(DataSelection::Item(gem).path(game))]);
    app.sync_forms();
    data_view(&mut app).form.name.text.push(' ');
    app.sync_forms();
    assert_eq!(data_view(&mut app).form.name.text, "Gem ");
    app.apply(vec![Intent::Select(PageKind::Macros.path())]);
    assert!(app.leaving.is_none(), "nothing to ask about");
    assert_eq!(app.page, PageKind::Macros);
}

/// A name that is taken asks its own question; the user stays with it.
#[test]
fn a_save_that_does_not_land_stays() {
    let (mut app, _dir, farm, _) = app_with_macro();
    tagged_macro(&mut app, "Barn", &[]);
    app.sync_forms();
    open_rename(&mut app, farm);
    *typed_name(&mut app) = "Barn".to_string();
    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    answer(&mut app, Answer::Save);
    assert_eq!(app.page, PageKind::Macros);
    assert!(app.pending_replace.is_some() && app.leaving.is_none());

    app.pending_replace = None;
    crate::test_support::pretend_run(&mut app);
    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    answer(&mut app, Answer::Save);
    assert_eq!(app.page, PageKind::Macros, "nothing saves during a run");
    assert!(app.macros.is_unsaved(MacroEdits::Name));
}

/// Leaving a page with several forms edited asks once, for all of them.
#[test]
fn several_edits_are_one_question() {
    let (mut app, _dir, _, _) = app_with_macro();
    app.sync_forms();
    app.apply(vec![Intent::Open(TreePopup::Delays.path())]);
    disable_action(&mut app);
    edit_macro_settings(&mut app, |meta| meta.global_delay = 9);
    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    let asked = question(&app);
    assert!(asked.starts_with("Save your changes?"), "{asked}");
    assert!(asked.contains("• action “"), "{asked}");
    assert!(asked.contains("• the settings of macro “Farm”"), "{asked}");
    answer(&mut app, Answer::Save);
    assert_eq!(app.page, PageKind::Data);
    assert!(!app.any_unsaved());
    assert_eq!(global_delay(&app, "Farm"), 9);
}

/// Quitting, from the tray or by closing the window, asks while anything
/// is unsaved.
#[test]
fn quitting_asks_about_unsaved_edits() {
    let (mut app, _dir, _, _) = app_with_macro();
    let _ = app.frame();
    assert!(!app.core.cx.window_closed(), "nothing to ask: it closes");
    disable_action(&mut app);
    for how in ["window", "quit"] {
        if how == "window" {
            let _ = app.frame();
            assert!(app.core.cx.window_closed(), "the window stays");
            app.poll_tray();
        } else {
            app.quit();
        }
        assert!(!app.core.cx.take_quit_request(), "{how}: asks first");
        assert!(
            app.core.cx.take_focus_request(),
            "{how}: in front of other windows"
        );
        assert!(question(&app).starts_with("Save your changes to action"));
        *app.after_quit().lock() = Some("/opt/sqyre".into());
        answer(&mut app, Answer::Cancel);
        assert!(!app.core.cx.take_quit_request() && app.macros.is_unsaved(MacroEdits::Action));
        assert!(app.after_quit().lock().is_none(), "nor does it restart");
    }
    app.quit();
    answer(&mut app, Answer::Save);
    assert!(app.core.cx.take_quit_request(), "saved, then quit");
    assert!(!app.any_unsaved());
}

/// What removes the thing being edited asks too, and a delete, which asks
/// anyway, says that its edits go.
#[test]
fn removing_what_is_edited_asks_or_says_so() {
    let (mut app, _dir, _, find) = app_with_macro();
    app.sync_forms();
    disable_action(&mut app);
    let held = |app: &SqyreApp| {
        let library = app.core.library.handle.library();
        library.target::<kind::Action>(find).is_some()
    };
    app.apply(vec![Intent::Run(Path::action(find), Command::Delete)]);
    let message = app.pending_delete.as_ref().expect("asks").message.clone();
    assert!(
        message.contains("Unsaved changes are lost: action “"),
        "{message}"
    );
    app.pending_delete = None;

    let cut = Intent::Run(Path::action(find), Command::Cut);
    app.apply(vec![cut.clone()]);
    assert!(held(&app) && app.unsaved_prompt().is_some());
    answer(&mut app, Answer::Cancel);
    assert!(held(&app) && app.macros.is_unsaved(MacroEdits::Action));
    app.apply(vec![cut]);
    answer(&mut app, Answer::Discard);
    assert!(!held(&app), "cut");

    // Undo of what made the action; saving it instead is all there is to do.
    insert_action(&mut app, sqyre_domain::ActionType::Wait);
    app.refresh_if_changed();
    app.sync_forms();
    let wait = app.macros.selected_action().expect("the new action");
    let undo = Intent::Run(Path::root(), Command::Undo);
    for (reply, left) in [(Answer::Save, true), (Answer::Discard, false)] {
        edit_action(&mut app, |action| {
            action.flags.disabled = !action.flags.disabled;
        });
        app.apply(vec![undo.clone()]);
        assert!(app.unsaved_prompt().is_some(), "{reply:?}");
        answer(&mut app, reply);
        let library = app.core.library.handle.library();
        assert_eq!(library.target::<kind::Action>(wait).is_some(), left);
        if left {
            app.apply(vec![undo.clone()]);
        }
    }
}

/// Another prompt keeps its place: the question waits behind it.
#[test]
fn the_question_waits_for_a_prompt_in_front() {
    let (mut app, _dir, farm, _) = app_with_macro();
    app.apply(vec![Intent::Open(TreePopup::Delays.path())]);
    edit_macro_settings(&mut app, |meta| meta.global_delay = 9);
    app.apply(vec![Intent::Run(Path::macro_(farm), Command::Delete)]);
    assert!(app.pending_delete.is_some() && app.leaving.is_some());
    assert!(app.unsaved_prompt().is_none(), "one at a time");
    app.apply(vec![Intent::Close(Path::macro_(farm))]);
    assert!(app.unsaved_prompt().is_some());
    answer(&mut app, Answer::Cancel);
    assert_eq!(*macros_view(&mut app).popup, Some(TreePopup::Delays));
    assert!(app.macros.is_unsaved(MacroEdits::Settings));
}

#[test]
fn leaving_the_yaml_builder_asks_and_its_text_follows_the_macro() {
    let (mut app, _dir, farm) = app_with_wait();
    show_yaml(&mut app);
    set_global_delay(&mut app, farm, 3);
    assert!(
        macros_view(&mut app).yaml.text.contains("globaldelay: 3"),
        "follows"
    );
    set_global_delay(&mut app, farm, 0);
    let tree = Intent::Select(MacroCenterKind::Tree.path());
    for (reply, delay) in [(Answer::Cancel, 0), (Answer::Discard, 0), (Answer::Save, 7)] {
        show_yaml(&mut app);
        if !app.macros.is_unsaved(MacroEdits::Yaml) {
            edit_yaml(&mut app);
        }
        app.apply(vec![tree.clone()]);
        assert_eq!(
            question(&app),
            "Save your changes to the YAML of macro “Farm”?"
        );
        answer(&mut app, reply);
        let stayed = app.macros.shows(MacroCenterKind::YamlBuilder);
        assert_eq!(stayed, reply == Answer::Cancel);
        assert_eq!(app.macros.is_unsaved(MacroEdits::Yaml), stayed);
        assert_eq!(global_delay(&app, "Farm"), delay, "{reply:?}");
        if stayed {
            app.macros.drop_edits(&app.core.report, MacroEdits::Yaml);
        }
    }
    let library = app.core.library.handle.library();
    let (name, _) = library
        .macros()
        .by_id(app.macros.selected().expect("one"))
        .expect("it");
    assert_eq!(name.as_str(), "Farm", "still the macro on show");
}

/// The macro changed under edited YAML: Save asks which to keep.
#[test]
fn yaml_over_a_changed_macro_asks_which_to_keep() {
    let save = Intent::Run(Path::root(), Command::Save);
    for (field, delay) in [("yaml-overwrite", 7), ("yaml-reload", 3)] {
        let (mut app, _dir, farm) = app_with_wait();
        show_yaml(&mut app);
        edit_yaml(&mut app);
        set_global_delay(&mut app, farm, 3);
        assert!(
            macros_view(&mut app).yaml.text.contains("globaldelay: 7"),
            "the edits stay"
        );
        app.apply(vec![save.clone()]);
        assert!(app.macros.asks_which_yaml(), "asks");
        assert_eq!(global_delay(&app, "Farm"), 3);
        let button = stale_yaml_path().child(Segment::Field(field));
        app.apply(vec![Intent::Edited(button)]);
        assert!(!app.macros.asks_which_yaml());
        assert_eq!(global_delay(&app, "Farm"), delay, "{field}");
        assert!(macros_view(&mut app)
            .yaml
            .text
            .contains(&format!("globaldelay: {delay}")));
        assert!(!app.macros.is_unsaved(MacroEdits::Yaml));
    }
}

/// Saving YAML makes the macro anew, so an action edited beside it asks.
#[test]
fn saving_yaml_asks_about_the_action_edited_beside_it() {
    let (mut app, _dir, _) = app_with_wait();
    show_yaml(&mut app);
    disable_action(&mut app);
    edit_yaml(&mut app);
    app.apply(vec![Intent::Run(Path::root(), Command::Save)]);
    assert!(question(&app).starts_with("Save your changes to action"));
    assert_eq!(global_delay(&app, "Farm"), 0);
    answer(&mut app, Answer::Discard);
    assert_eq!(global_delay(&app, "Farm"), 7);
    assert!(!app.any_unsaved());
}

/// With no macro there is a blank one to fill in and import.
#[test]
fn the_yaml_builder_offers_a_blank_macro_to_import() {
    let (mut app, _dir) = fixture_app();
    show_yaml(&mut app);
    assert!(macros_view(&mut app).yaml.text.contains("name: New Macro"));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label("Import") && !harness.has_label("Save macro"));
    let app = harness.state_mut();
    edit_yaml(app);
    harness.run_steps(1);
    harness.click_label("Import");
    harness.run_steps(2);
    assert_eq!(global_delay(harness.state(), "New Macro"), 7);
    let made = macro_named(harness.state(), "New Macro");
    assert_eq!(harness.state().macros.selected(), Some(made));
}

/// An overlay button moved to another macro is a new button, so the edits
/// of the old one are asked about and saved first.
#[test]
fn moving_an_edited_overlay_button_asks_first() {
    use crate::data::draft::DataDraft;
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    tagged_macro(&mut app, "Farm", &[]);
    select_program(&mut app, game);
    app.apply(vec![
        Intent::Select(PageKind::Data.path()),
        Intent::Select(crate::view::data::DataTab::OverlayButtons.path()),
        Intent::Run(Path::named("center"), Command::New),
    ]);
    tagged_macro(&mut app, "Bake", &[]);
    edit_data(&mut app, |draft| match draft {
        DataDraft::OverlayButton(open) => open.draft.value.x = 123.0,
        other => panic!("a {}", other.noun()),
    });
    *data_view(&mut app).button_pick = Some("Bake".to_string());
    app.edited(&Path::root().child(Segment::Field("overlay-macro")));
    assert_eq!(
        question(&app),
        "Save your changes to overlay button “Farm”?"
    );
    answer(&mut app, Answer::Save);
    let library = app.core.library.handle.library();
    let (_, program) = library.programs().by_id(game).expect("Game");
    let button = program.overlay_buttons.get(&NameKey::of("Bake"));
    assert_eq!(button.expect("moved").x, 123.0, "with its edit");
}

/// An action added while the one it goes into is edited: saving those
/// edits keeps the new action.
#[test]
fn saving_after_adding_inside_an_edited_action_keeps_both() {
    let (mut app, _dir, farm, find) = app_with_macro();
    app.sync_forms();
    disable_action(&mut app);
    app.apply(vec![Intent::Run(
        Path::root().child(Segment::Named("Wait")),
        Command::New,
    )]);
    answer(&mut app, Answer::Save);
    let added = app.macros.selected_action().expect("the new action");
    assert_ne!(added, find, "goes on to it");
    let library = app.core.library.handle.library();
    let (_, macro_) = library.macros().by_id(farm).expect("Farm");
    let sqyre_domain::ActionKind::Loop(root) = &macro_.root.kind else {
        panic!("a loop at the root");
    };
    let found = root.subactions.iter().find(|a| a.id == find);
    let found = found.expect("still there");
    assert!(found.flags.disabled, "the edit saved");
    let inside = format!("{found:?}").contains(&format!("{added:?}"));
    assert!(inside, "the new action is in it: {found:?}");
}

/// Ash and Birch, which do not load, and Cedar. Ash is selected, its YAML
/// is repaired but not saved, then `next` is picked in the list and the
/// question that raises is answered with Save.
fn repair_ash_then_pick(next: &str) -> (sqyre_ui::test::Harness<SqyreApp>, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    let broken = "macros:\n  Ash:\n    root: { type: not_a_real_action }\n  \
                  Birch:\n    root: { type: not_a_real_action }\nprograms: {}\n";
    std::fs::write(data.db_file(), broken).expect("db");
    let mut app = SqyreApp::load_headless(&data).expect("app loads");
    tagged_macro(&mut app, "Cedar", &[]);

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Ash");
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    let yaml = macros_view(harness.state_mut()).yaml.text;
    assert!(yaml.contains("name: Ash"), "Ash as written: {yaml}");
    let ash = EntityName::<kind::Macro>::new("Ash");
    let repaired = Macro::with_meta(MacroMeta::default());
    *yaml = sqyre_serialize::encode_macro_document(&ash, &repaired).expect("encodes");
    harness.run_steps(1);
    crate::test_support::show_list(&mut harness);
    harness.click_label(next);
    harness.run_steps(2);
    assert_eq!(
        question(harness.state()),
        "Save your changes to the YAML of macro “Ash”?"
    );
    answer(harness.state_mut(), Answer::Save);
    harness.run_steps(2);
    let app = harness.state();
    assert!(app.leaving.is_none() && !app.any_unsaved(), "Ash is saved");
    let library = app.core.library.handle.library();
    assert!(library.macro_(&NameKey::of("Ash")).is_some(), "and loads");
    (harness, dir)
}

/// The names of the selected macro that loads and of the selected one that
/// does not: at most one of them is there.
fn selected_names(app: &SqyreApp) -> (Option<&str>, Option<&str>) {
    let macros = app.core.library.handle.library().macros();
    let loaded = app.macros.selected().and_then(|id| macros.by_id(id));
    let broken = app.macros.selected_broken();
    (
        loaded.map(|(name, _)| name.as_str()),
        broken.map(EntityName::as_str),
    )
}

/// Saving a repair because another macro was picked goes on to that one,
/// whether or not it loads, and selects only it (`shell.md`).
#[test]
fn saving_a_repair_goes_on_to_the_picked_macro() {
    for (next, selected) in [
        ("Cedar", (Some("Cedar"), None)),
        ("Birch", (None, Some("Birch"))),
    ] {
        let (harness, _dir) = repair_ash_then_pick(next);
        assert_eq!(selected_names(harness.state()), selected);
    }
}

/// A program's name typed in other capitals is asked about on leaving, and
/// Save saves it and goes on (`fields.md`).
#[test]
fn saving_a_program_name_in_other_capitals_goes_on() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    select_program(&mut app, game);
    let mut harness = crate::test_support::open_data_editor(app);
    data_view(harness.state_mut()).form.name.text.clear();
    harness.run_steps(1);
    harness.type_into_text_box("Name", "GAME");
    harness.run_steps(1);
    harness.click_label("Macros");
    harness.run_steps(2);
    assert_eq!(
        question(harness.state()),
        "Save your changes to the name of “Game”?"
    );
    harness.click_button_label("Save");
    harness.run_steps(2);
    let app = harness.state();
    let library = app.core.library.handle.library();
    let (name, _) = library.programs().by_id(game).expect("Game");
    assert_eq!((name.as_str(), app.page), ("GAME", PageKind::Macros));
}
