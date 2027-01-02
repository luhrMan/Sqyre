//! Tests of changes that ask first: deletes, and renames onto a taken name.

use sqyre_domain::{
    kind, Action, ActionKind, EntityName, ImageSearch, NameKey, OverlayButton, Point, SearchArea,
};
use sqyre_persist::Op;
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::test_support::{
    app_with_macro, commit_item, commit_program, commit_variant, data_view, first_macro,
    fixture_app, macro_named, macros_view, open_rename, tagged_macro, typed_name,
};
use crate::view::data::{program_path, DataSelection};
use crate::view::overlays::replace_path;
use crate::view::{name_entered, PageKind};

#[test]
fn rename_keeps_selection() {
    let (app, _dir, macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    open_rename(harness.state_mut(), macro_id);
    harness.run_steps(2);
    harness.type_into_text_box("Macro name", "2");
    harness.run();
    let name_of = |app: &crate::SqyreApp| {
        let library = app.core.library.handle.library();
        let (name, _) = library.macros().by_id(macro_id).expect("macro still there");
        name.as_str().to_string()
    };
    assert_eq!(name_of(harness.state()), "Farm", "typing renames nothing");
    assert!(!harness.has_label("Rename"), "no Rename button");
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run();
    let app = harness.state();
    assert_eq!(
        app.macros.selected(),
        Some(macro_id),
        "selection survives rename"
    );
    let (name, _) = app
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(macro_id)
        .expect("macro still there");
    assert_ne!(name.as_str(), "Farm", "rename committed: {name}");
}

#[test]
fn a_run_refuses_the_answer_to_a_waiting_delete_or_rename() {
    let (mut app, _dir, macro_id, _action_id) = app_with_macro();
    let path = Path::macro_(macro_id);
    let names = |app: &crate::SqyreApp| -> Vec<String> {
        let macros = app.core.library.handle.library().macros();
        macros
            .entries()
            .map(|(_, name, _)| name.as_str().to_string())
            .collect()
    };
    tagged_macro(&mut app, "Bake", &[]);
    let before = names(&app);

    app.apply(vec![Intent::Run(path.clone(), Command::Delete)]);
    app.launch_selected();
    assert!(app.run.is_running());
    app.apply(vec![Intent::Confirm(path.clone())]);
    assert!(app.pending_delete.is_some(), "still asking");
    assert_eq!(names(&app), before);

    app.request_replace(
        crate::confirms::PendingRename::Macro {
            id: macro_id,
            to: EntityName::new("Bake"),
        },
        path,
    );
    app.confirm_replace(sqyre_persist::Replace::Overwrite);
    assert!(app.pending_replace.is_some(), "still asking");
    assert_eq!(names(&app), before);

    crate::test_support::forget_run(&mut app);
    app.confirm_replace(sqyre_persist::Replace::Overwrite);
    assert!(app.pending_replace.is_none());
    assert_eq!(names(&app).len(), before.len() - 1);
}

/// Delete asks first: the prompt shows the preview, Confirm commits
/// as one step, Cancel commits nothing.
#[test]
fn delete_asks_before_it_commits() {
    let (mut app, _dir, macro_id, _action_id) = app_with_macro();
    let macro_path = Path::macro_(macro_id);
    app.apply(vec![Intent::Run(macro_path.clone(), Command::Delete)]);
    assert!(app.pending_delete.is_some(), "pending after Delete");
    assert!(
        app.core
            .library
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .is_some(),
        "nothing committed yet"
    );
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Delete macro Farm?"),
        "confirm prompt shows the preview"
    );
    harness.click_label("Cancel");
    harness.run_steps(2);
    let state = harness.state();
    assert!(state.pending_delete.is_none(), "cancel clears the pending");
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .is_some(),
        "cancel commits nothing"
    );
}

#[test]
fn delete_confirm_commits_one_step() {
    let (mut app, _dir, macro_id, _action_id) = app_with_macro();
    let macro_path = Path::macro_(macro_id);
    app.apply(vec![Intent::Run(macro_path.clone(), Command::Delete)]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Delete");
    harness.run_steps(2);
    {
        let state = harness.state();
        assert!(state.pending_delete.is_none());
        assert!(
            state
                .core
                .library
                .handle
                .library()
                .macros()
                .by_id(macro_id)
                .is_none(),
            "confirmed delete committed"
        );
    }
    assert!(
        harness.state().gate().undo.undo.is_some(),
        "the delete is one undo step"
    );
}

/// Renaming a macro onto a taken name asks first
/// (entities.md): the prompt lists the references Clear
/// clears (a Run Macro naming the holder, unmarked — Overwrite
/// keeps it), Enter chooses Overwrite, and the taker-over
/// keeps its own identity under the taken name.
#[test]
fn renaming_a_macro_onto_a_taken_name_asks_and_enter_overwrites() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    tagged_macro(&mut app, "Bake", &[]);
    tagged_macro(&mut app, "Caller", &[]);
    app.refresh_derived();
    let farm_id = macro_named(&app, "Farm");
    let bake_id = macro_named(&app, "Bake");
    let caller_id = macro_named(&app, "Caller");
    let caller_root = app
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(caller_id)
        .expect("Caller macro")
        .1
        .root
        .id;
    let run = Action::new(ActionKind::RunMacro(sqyre_domain::RunMacro {
        macro_name: EntityName::<kind::Macro>::new("Bake"),
    }));
    let insert = Op::create::<Action>(
        sqyre_persist::InTree {
            parent: sqyre_domain::TreeNodeRef::Action(caller_root),
            slot: sqyre_domain::InsertSlot::Last,
        },
        run,
    );
    assert!(app.core.commit(vec![insert], &Path::root()));
    app.refresh_derived();

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        state.macros.select_macro(&state.core, farm_id);
        open_rename(state, farm_id);
    }
    harness.run_steps(2);
    *typed_name(harness.state_mut()) = "bake".to_string();
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    let state = harness.state();
    let pending = state.pending_replace.as_ref().expect("the prompt opens");
    assert!(
        pending.message.contains("Macro “bake” already exists"),
        "the question: {}",
        pending.message
    );
    assert!(
        pending
            .lines
            .iter()
            .any(|line| line.contains("Caller") && !line.contains("Overwrite clears")),
        "the kept reference is listed unmarked: {:?}",
        pending.lines
    );
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .macros()
            .by_id(bake_id)
            .is_some(),
        "nothing changed yet"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    let state = harness.state();
    assert!(state.pending_replace.is_none(), "Enter answered");
    let library = state.core.library.handle.library();
    assert_eq!(
        library.macros().id(&NameKey::of("bake")),
        Some(farm_id),
        "the taker-over keeps its identity under the taken name"
    );
    assert!(
        library.macros().by_id(bake_id).is_none(),
        "the replaced macro is gone"
    );
    let caller = library
        .macro_(&NameKey::of("Caller"))
        .expect("Caller stays");
    let kept = caller.root.children()[0].kind.clone();
    match kept {
        ActionKind::RunMacro(run) => assert_eq!(
            run.macro_name.key(),
            &NameKey::of("bake"),
            "the reference now names the taker-over"
        ),
        other => panic!("expected Run Macro, got {other:?}"),
    }
}

/// Renaming a program onto a taken name marks the references
/// Overwrite would clear (entities.md): a Move to a point the
/// survivor also has is kept unmarked; a search to an area it
/// lacks is marked "(Overwrite clears it too)".
#[test]
fn renaming_a_program_onto_a_taken_name_marks_what_overwrite_clears() {
    use sqyre_domain::Resolution;
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    app.refresh_derived();
    let game_id = commit_program(&mut app, "Game");
    let other_id = commit_program(&mut app, "Other");
    let resolution = Resolution::new(
        std::num::NonZeroU32::new(800).expect("800"),
        std::num::NonZeroU32::new(600).expect("600"),
    );
    let game_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(game_id)
        .expect("Game target");
    let other_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(other_id)
        .expect("Other target");
    let ops = vec![
        Op::create::<Point>(
            sqyre_persist::InProgram {
                program: game_target,
                at: resolution,
                name: EntityName::<kind::Point>::new("Close"),
            },
            Point::default(),
        ),
        Op::create::<SearchArea>(
            sqyre_persist::InProgram {
                program: game_target,
                at: resolution,
                name: EntityName::<kind::SearchArea>::new("Inv"),
            },
            SearchArea::default(),
        ),
        Op::create::<Point>(
            sqyre_persist::InProgram {
                program: other_target,
                at: resolution,
                name: EntityName::<kind::Point>::new("Close"),
            },
            Point::default(),
        ),
    ];
    assert!(app.core.commit(ops, &Path::root()));
    let farm_id = first_macro(&app);
    let farm_root = app
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(farm_id)
        .expect("Farm")
        .1
        .root
        .id;
    let move_close = Action::new(ActionKind::Move(sqyre_domain::Move {
        point: sqyre_domain::CoordRef::parse("Game~Close"),
        ..sqyre_domain::Move::default()
    }));
    let search_inv = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
        detection: sqyre_domain::DetectionBranch {
            search_area: sqyre_domain::CoordRef::parse("Game~Inv"),
            ..sqyre_domain::DetectionBranch::default()
        },
        ..ImageSearch::default()
    })));
    let inserts = vec![
        Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(farm_root),
                slot: sqyre_domain::InsertSlot::Last,
            },
            move_close,
        ),
        Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(farm_root),
                slot: sqyre_domain::InsertSlot::Last,
            },
            search_inv,
        ),
    ];
    assert!(app.core.commit(inserts, &Path::root()));
    app.refresh_derived();

    app.page = PageKind::Data;
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        state.apply(vec![Intent::Run(program_path(other_id), Command::Rename)]);
        *data_view(state).form.name.text = "game".to_string();
        state.apply(vec![name_entered(&program_path(other_id))]);
    }
    harness.run_steps(2);
    let state = harness.state();
    let pending = state.pending_replace.as_ref().expect("the prompt opens");
    assert!(
        pending.message.contains("Program “game” already exists"),
        "the question: {}",
        pending.message
    );
    assert!(
        pending.lines.iter().any(|line| line.contains("Mouse Move")
            && line.contains("Point")
            && !line.contains("Overwrite clears")),
        "the kept point reference is unmarked: {:?}",
        pending.lines
    );
    assert!(
        pending
            .lines
            .iter()
            .any(|line| line.contains("Image Search") && line.contains("Overwrite clears it too")),
        "the cleared area reference is marked: {:?}",
        pending.lines
    );
    for title in ["Overwrite", "Clear", "References it changes", "2"] {
        assert!(harness.draws_text(title), "{title} heads its points");
    }
    assert!(harness.draws_text("• Replaces it\n• Clears every reference to it"));
    harness.run_steps(20);
    harness.audit_shot("prompt-replace");
    harness.click_label("Cancel");
    harness.run_steps(2);
    let state = harness.state();
    assert!(state.pending_replace.is_none(), "Cancel dismissed it");
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .programs()
            .by_id(game_id)
            .is_some(),
        "Cancel changed nothing"
    );
}

/// Deleting a macro lists its overlay buttons with the
/// references it clears (entities.md).
#[test]
fn deleting_a_macro_lists_its_overlay_buttons() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    tagged_macro(&mut app, "Caller", &[]);
    app.refresh_derived();
    let farm_id = macro_named(&app, "Farm");
    let caller_id = macro_named(&app, "Caller");
    let program_id = commit_program(&mut app, "Game");
    let caller_root = app
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(caller_id)
        .expect("Caller macro")
        .1
        .root
        .id;
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let run = Action::new(ActionKind::RunMacro(sqyre_domain::RunMacro {
        macro_name: EntityName::<kind::Macro>::new("Farm"),
    }));
    let ops = vec![
        Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(caller_root),
                slot: sqyre_domain::InsertSlot::Last,
            },
            run,
        ),
        Op::create::<OverlayButton>(
            sqyre_persist::InProgram {
                program: program_target,
                at: (),
                name: EntityName::<kind::OverlayButton>::new("Farm"),
            },
            OverlayButton::default(),
        ),
    ];
    assert!(app.core.commit(ops, &Path::root()));
    app.refresh_derived();

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::macro_(farm_id), Command::Delete)]);
    harness.run_steps(2);
    let state = harness.state();
    let pending = state.pending_delete.as_ref().expect("delete asks");
    assert!(
        pending.message.contains("overlay button “Farm”"),
        "the button is listed: {}",
        pending.message
    );
    assert!(
        pending.message.contains("Run macro: Macro"),
        "the cleared Run Macro is listed: {}",
        pending.message
    );
}

/// A YAML apply under a taken name asks first like every
/// rename (entities.md, shell.md): Overwrite lands the
/// document under the taken name in the source's place.
#[test]
fn yaml_save_onto_a_taken_name_asks_before_landing() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    tagged_macro(&mut app, "Barn", &[]);
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Farm");
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("YAML Macro Builder");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        let text = macros_view(state).yaml.text;
        *text = text.replace("name: Farm", "name: Barn");
    }
    harness.run_steps(1);
    harness.click_label("Save macro");
    harness.run_steps(2);
    let state = harness.state();
    assert!(state.pending_replace.is_some(), "the taken name asks first");
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .macro_(&NameKey::of("Farm"))
            .is_some(),
        "nothing landed yet"
    );
    harness.click_button_label("Overwrite");
    harness.run_steps(2);
    let state = harness.state();
    assert!(state.pending_replace.is_none(), "the prompt answered");
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .macro_(&NameKey::of("Barn"))
            .is_some(),
        "the document landed under Barn"
    );
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .macro_(&NameKey::of("Farm"))
            .is_none(),
        "Farm's place was taken over"
    );
}

/// The prompt renames to the name it asked about: a commit from
/// outside the window (an overlay button's Disable) leaves what was
/// typed alone, and the answer still lands.
#[test]
fn an_entity_rename_lands_after_a_commit_under_its_prompt() {
    for (answer, kept) in [("Overwrite", 1), ("Clear", 1), ("Cancel", 2)] {
        let (mut app, _dir) = fixture_app();
        let game = commit_program(&mut app, "Game");
        commit_item(&mut app, game, "Gem");
        let sword = commit_item(&mut app, game, "Sword");
        app.page = PageKind::Data;
        app.select(&DataSelection::Item(sword).path(game));
        app.sync_forms();
        *data_view(&mut app).form.name.text = "Gem".to_string();
        app.apply(vec![name_entered(&DataSelection::Item(sword).path(game))]);
        assert!(app.pending_replace.is_some(), "the taken name asks first");

        tagged_macro(&mut app, "Elsewhere", &[]);
        assert_eq!(data_view(&mut app).form.name.text, "Gem", "still as typed");

        let intent = match answer {
            "Cancel" => Intent::Close(replace_path()),
            "Clear" => Intent::Edited(replace_path().child(Segment::Field("replace-clear"))),
            _ => Intent::Edited(replace_path().child(Segment::Field("replace-overwrite"))),
        };
        app.apply(vec![intent]);
        let library = app.core.library.handle.library();
        let (_, program) = library.programs().by_id(game).expect("Game");
        assert_eq!(program.items.len(), kept, "{answer}: items left");
        let (name, _) = program.items.by_id(sword).expect("the renamed item");
        let expected = if answer == "Cancel" { "Sword" } else { "Gem" };
        assert_eq!(name.as_str(), expected, "{answer}");
    }
}

/// A name keeps the spelling it was given (`entities.md`), so typing it in
/// other capitals and pressing Enter saves that spelling, of every kind.
#[test]
fn a_name_typed_in_other_capitals_is_saved_with_them() {
    use crate::data::entities::DataTarget;
    use crate::data::DataEdits;
    use crate::macros::MacroEdits;
    let (mut app, _dir, farm, _action) = app_with_macro();
    let game = commit_program(&mut app, "Game");
    let bag = commit_item(&mut app, game, "Bag");
    commit_variant(&mut app, bag, "Original", b"one");
    commit_variant(&mut app, bag, "Gold", b"gold");
    let library = app.core.library.handle.library();
    let variants = library.variants(bag).expect("Bag's icons");
    let gold = variants.id(&NameKey::of("Gold")).expect("Gold");
    let program = DataTarget::Program(game);
    let item = DataTarget::Entity(game, DataSelection::Item(bag));
    let variant = DataTarget::Variant(game, bag, gold);

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    crate::test_support::show_list(&mut harness);
    let enter = |harness: &mut sqyre_ui::test::Harness<crate::SqyreApp>, field, name| {
        harness.run_steps(1);
        harness.type_into_text_box(field, name);
        harness.run_steps(1);
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
    };
    // Each kind's name once it was entered, and whether it is still unsaved.
    let mut entered = Vec::new();
    harness.run_steps(2);
    open_rename(harness.state_mut(), farm);
    typed_name(harness.state_mut()).clear();
    enter(&mut harness, "Macro name", "FARM");
    let app = harness.state();
    let macros = app.core.library.handle.library().macros();
    let name = macros.by_id(farm).expect("Farm").0.as_str().to_string();
    entered.push((name, app.macros.is_unsaved(MacroEdits::Name)));

    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    let name_of = |app: &crate::SqyreApp, target: DataTarget| {
        let library = app.core.library.handle.library();
        target.name(library).expect("still there")
    };
    data_view(harness.state_mut()).form.name.text.clear();
    enter(&mut harness, "Name", "GAME");
    let app = harness.state();
    entered.push((name_of(app, program), app.data.is_unsaved(DataEdits::Name)));
    // What it left unsaved would ask before the next form shows.
    let app = harness.state_mut();
    app.data.drop_edits(&app.core, DataEdits::Name);

    crate::test_support::use_middle(&mut harness);
    harness.click_label("Items");
    harness.run_steps(2);
    harness.click_label("Bag");
    harness.run_steps(2);
    data_view(harness.state_mut()).form.name.text.clear();
    enter(&mut harness, "Name", "BAG");
    let app = harness.state();
    entered.push((name_of(app, item), app.data.is_unsaved(DataEdits::Name)));

    let rename = Intent::Run(variant.path(), Command::Rename);
    harness.state_mut().apply(vec![rename]);
    harness.run_steps(2);
    data_view(harness.state_mut())
        .form
        .variant_name
        .text
        .clear();
    enter(&mut harness, "Variant name", "GOLD");
    let app = harness.state();
    let unsaved = app.data.is_unsaved(DataEdits::VariantName);
    entered.push((name_of(app, variant), unsaved));

    let entered: Vec<_> = entered.iter().map(|(n, u)| (n.as_str(), *u)).collect();
    assert_eq!(
        entered,
        [
            ("FARM", false),
            ("GAME", false),
            ("BAG", false),
            ("GOLD", false)
        ]
    );
}
