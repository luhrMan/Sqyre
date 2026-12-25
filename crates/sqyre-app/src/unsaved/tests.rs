//! Tests of what asks about unsaved edits besides hiding a form
//! (`forms/tests.rs`).

use sqyre_domain::{kind, EntityId, EntityName, MacroMeta, NameKey};
use sqyre_persist::Op;
use sqyre_ui::{App, Command, Intent, Path, Segment, ViewCx as _};

use super::Answer;
use crate::test_support::{
    answer, app_with_macro, commit_item, commit_program, fixture_app, tagged_macro,
};
use crate::view::data::DataSelection;
use crate::view::macros::{MacroCenterKind, TreePopup};
use crate::view::overlays::stale_yaml_path;
use crate::view::PageKind;
use crate::SqyreApp;

fn edit_action(app: &mut SqyreApp) {
    let flags = &mut app.draft.get_mut().expect("the form").value.flags;
    flags.disabled = true;
    app.draft.measure();
}

/// Macro "Farm" with a Wait, selected: one its YAML can save.
fn app_with_wait() -> (SqyreApp, tempfile::TempDir, EntityId<kind::Macro>) {
    let (mut app, dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    app.insert_action(sqyre_domain::ActionType::Wait);
    app.refresh_if_changed();
    app.sync_forms();
    let farm = app.selected_macro.expect("Farm");
    (app, dir, farm)
}

fn edit_yaml(app: &mut SqyreApp) {
    app.yaml_text = app.yaml_text.replace("globaldelay: 0", "globaldelay: 7");
    assert!(app.yaml_dirty());
}

fn global_delay(app: &SqyreApp, name: &str) -> i32 {
    let library = app.core.library.handle.library();
    library
        .macro_(&NameKey::of(name))
        .expect(name)
        .meta
        .global_delay
}

fn set_global_delay(app: &mut SqyreApp, id: EntityId<kind::Macro>, delay: i32) {
    let library = app.core.library.handle.library();
    let target = library.target::<kind::Macro>(id).expect("the macro");
    let mut draft = library.draft::<MacroMeta>(target).expect("its settings");
    draft.value.global_delay = delay;
    assert!(app.core.commit(vec![Op::update(draft)], &Path::root()));
    app.refresh_if_changed();
    app.sync_forms();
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
    app.macro_name.text = "Barn".to_string();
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
    app.data_name.text = "Ruby".to_string();
    app.apply(vec![Intent::Select(PageKind::Macros.path())]);
    assert_eq!(question(&app), "Save your changes to the name of “Gem”?");
    answer(&mut app, Answer::Discard);
    app.apply(vec![away]);
    assert_eq!(app.data_name.text, "Gem");
}

/// A name that is taken asks its own question; the user stays with it.
#[test]
fn a_save_that_does_not_land_stays() {
    let (mut app, _dir, _, _) = app_with_macro();
    tagged_macro(&mut app, "Barn", &[]);
    app.sync_forms();
    app.macro_name.text = "Barn".to_string();
    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    answer(&mut app, Answer::Save);
    assert_eq!(app.page, PageKind::Macros);
    assert!(app.pending_replace.is_some() && app.leaving.is_none());

    app.pending_replace = None;
    app.running = Some(app.core.platform.jobs.spawn(|| ()));
    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    answer(&mut app, Answer::Save);
    assert_eq!(app.page, PageKind::Macros, "nothing saves during a run");
    assert!(app.macro_name.is_dirty());
}

/// Leaving a page with several forms edited asks once, for all of them.
#[test]
fn several_edits_are_one_question() {
    let (mut app, _dir, _, _) = app_with_macro();
    app.sync_forms();
    app.apply(vec![Intent::Open(TreePopup::Delays.path())]);
    edit_action(&mut app);
    app.meta_draft
        .get_mut()
        .expect("settings")
        .value
        .global_delay = 9;
    app.meta_draft.measure();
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
    edit_action(&mut app);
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
        *app.update.after_quit.lock() = Some("/opt/sqyre".into());
        answer(&mut app, Answer::Cancel);
        assert!(!app.core.cx.take_quit_request() && app.draft.is_dirty());
        assert!(
            app.update.after_quit.lock().is_none(),
            "nor does it restart"
        );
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
    edit_action(&mut app);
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
    assert!(held(&app) && app.draft.is_dirty());
    app.apply(vec![cut]);
    answer(&mut app, Answer::Discard);
    assert!(!held(&app), "cut");

    // Undo of what made the action; saving it instead is all there is to do.
    app.insert_action(sqyre_domain::ActionType::Wait);
    app.refresh_if_changed();
    app.sync_forms();
    let wait = app.selected_action.expect("the new action");
    let undo = Intent::Run(Path::root(), Command::Undo);
    for (reply, left) in [(Answer::Save, true), (Answer::Discard, false)] {
        let flags = &mut app.draft.get_mut().expect("the form").value.flags;
        flags.disabled = !flags.disabled;
        app.draft.measure();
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
    app.meta_draft
        .get_mut()
        .expect("settings")
        .value
        .global_delay = 9;
    app.meta_draft.measure();
    app.apply(vec![Intent::Run(Path::macro_(farm), Command::Delete)]);
    assert!(app.pending_delete.is_some() && app.leaving.is_some());
    assert!(app.unsaved_prompt().is_none(), "one at a time");
    app.apply(vec![Intent::Close(Path::macro_(farm))]);
    assert!(app.unsaved_prompt().is_some());
    answer(&mut app, Answer::Cancel);
    assert_eq!(app.tree_popup, Some(TreePopup::Delays));
    assert!(app.meta_draft.is_dirty());
}

#[test]
fn leaving_the_yaml_builder_asks_and_its_text_follows_the_macro() {
    let (mut app, _dir, farm) = app_with_wait();
    show_yaml(&mut app);
    set_global_delay(&mut app, farm, 3);
    assert!(app.yaml_text.contains("globaldelay: 3"), "follows");
    set_global_delay(&mut app, farm, 0);
    let tree = Intent::Select(MacroCenterKind::Tree.path());
    for (reply, delay) in [(Answer::Cancel, 0), (Answer::Discard, 0), (Answer::Save, 7)] {
        show_yaml(&mut app);
        if !app.yaml_dirty() {
            edit_yaml(&mut app);
        }
        app.apply(vec![tree.clone()]);
        assert_eq!(
            question(&app),
            "Save your changes to the YAML of macro “Farm”?"
        );
        answer(&mut app, reply);
        let stayed = app.macro_view == MacroCenterKind::YamlBuilder;
        assert_eq!(stayed, reply == Answer::Cancel);
        assert_eq!(app.yaml_dirty(), stayed);
        assert_eq!(global_delay(&app, "Farm"), delay, "{reply:?}");
        if stayed {
            app.close_yaml();
        }
    }
    let library = app.core.library.handle.library();
    let (name, _) = library
        .macros()
        .by_id(app.selected_macro.expect("one"))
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
        assert!(app.yaml_text.contains("globaldelay: 7"), "the edits stay");
        app.apply(vec![save.clone()]);
        assert!(app.stale_yaml, "asks");
        assert_eq!(global_delay(&app, "Farm"), 3);
        let button = stale_yaml_path().child(Segment::Field(field));
        app.apply(vec![Intent::Edited(button)]);
        assert!(!app.stale_yaml);
        assert_eq!(global_delay(&app, "Farm"), delay, "{field}");
        assert!(app.yaml_text.contains(&format!("globaldelay: {delay}")));
        assert!(!app.yaml_dirty());
    }
}

/// Saving YAML makes the macro anew, so an action edited beside it asks.
#[test]
fn saving_yaml_asks_about_the_action_edited_beside_it() {
    let (mut app, _dir, _) = app_with_wait();
    show_yaml(&mut app);
    edit_action(&mut app);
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
    assert!(app.yaml_text.contains("name: New Macro"));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label("Import") && !harness.has_label("Save macro"));
    let app = harness.state_mut();
    edit_yaml(app);
    harness.run_steps(1);
    harness.click_label("Import");
    harness.run_steps(2);
    assert_eq!(global_delay(harness.state(), "New Macro"), 7);
    let name = EntityName::<kind::Macro>::new("New Macro");
    assert_eq!(harness.state().macro_name.text, name.as_str());
}

/// An overlay button moved to another macro is a new button, so the edits
/// of the old one are asked about and saved first.
#[test]
fn moving_an_edited_overlay_button_asks_first() {
    use crate::data::draft::DataDraft;
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    tagged_macro(&mut app, "Farm", &[]);
    app.selected_program = Some(game);
    app.apply(vec![
        Intent::Select(PageKind::Data.path()),
        Intent::Select(crate::view::data::DataTab::OverlayButtons.path()),
        Intent::Run(Path::named("center"), Command::New),
    ]);
    tagged_macro(&mut app, "Bake", &[]);
    match app.data_draft.as_mut().expect("the button's form") {
        DataDraft::OverlayButton(open) => open.draft.value.x = 123.0,
        other => panic!("a {}", other.noun()),
    }
    app.measure_data();
    app.rename_overlay_button("Bake");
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
    edit_action(&mut app);
    app.apply(vec![Intent::Run(
        Path::root().child(Segment::Named("Wait")),
        Command::New,
    )]);
    answer(&mut app, Answer::Save);
    let added = app.selected_action.expect("the new action");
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
