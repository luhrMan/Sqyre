//! Tests of programs and program entities as command targets: new, duplicate and

use sqyre_domain::{kind, EntityName, Item, MacroMeta, NameKey};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::{App, Command, Intent, Path};

use crate::data::draft::DataDraft;
use crate::data::entities::DataTarget;
use crate::test_support::{
    commit_bound_program, commit_program, find_file, fixture_app, open_data_editor, tagged_macro,
};
use crate::view::data::{program_path, DataSelection, DataTab};
use crate::view::PageKind;

#[test]
fn data_editor_item_new_edit_save_undo_and_delete_to_trash() {
    use sqyre_domain::StackSize;
    use sqyre_persist::{InItem, VariantImage};
    let (mut app, _dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let bag = {
        let op = Op::create::<Item>(
            InProgram {
                program: program_target,
                at: (),
                name: EntityName::<kind::Item>::new("Bag"),
            },
            Item::default(),
        );
        assert!(app.core.commit(vec![op], &Path::root()));
        app.refresh_derived();
        let library = app.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let bag_id = program
            .items
            .entries()
            .find(|(_, name, _)| name.as_str() == "Bag")
            .map(|(id, _, _)| id)
            .expect("Bag made");
        bag_id
    };
    {
        let item_target = app
            .core
            .library
            .handle
            .library()
            .target::<kind::Item>(bag)
            .expect("item target");
        let op = Op::create::<VariantImage>(
            InItem {
                item: item_target,
                name: EntityName::<kind::Variant>::new("Original"),
                overwrite: false,
            },
            VariantImage::png(b"fake png bytes".as_slice()),
        );
        assert!(app.core.commit(vec![op], &Path::root()));
        app.refresh_derived();
    }
    let icon = app
        .core
        .library
        .data_dir
        .path()
        .join("images/icons/Game/Bag~Original.png");
    assert!(icon.is_file(), "variant file written by the commit");

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    harness.click_label("Items");
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Bag"),
        "the seeded item lists on the Items tab"
    );
    // New in the centre list's search row: a blank item, selected.
    harness.click_label("New items");
    harness.run_steps(2);
    let (new_item, new_path) = {
        let state = harness.state();
        let Some(DataSelection::Item(id)) = state.selected_data else {
            panic!("new item selected, got {:?}", state.selected_data);
        };
        (id, state.data_scope())
    };
    assert_ne!(new_item, bag);
    // Edit the draft and Save as one commit.
    {
        let state = harness.state_mut();
        match &mut state.data_draft {
            Some(DataDraft::Item(open)) => {
                open.draft.value.stack_max =
                    StackSize::new(std::num::NonZeroU32::new(3).expect("3"));
            }
            _other => panic!("item draft open"),
        }
        state.measure_data();
        assert!(state.data_dirty(), "edit is dirty by wire bytes");
        state.apply(vec![Intent::Run(new_path.clone(), Command::Save)]);
    }
    harness.run_steps(2);
    {
        let state = harness.state();
        let library = state.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let (_, item) = program.items.by_id(new_item).expect("new item saved");
        assert_eq!(item.stack_max.get(), 3, "Save landed as one commit");
    }
    // Undo puts the edit back.
    {
        let state = harness.state_mut();
        state.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    }
    harness.run_steps(1);
    {
        let state = harness.state();
        let library = state.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let (_, item) = program.items.by_id(new_item).expect("item after undo");
        assert_eq!(item.stack_max.get(), 1, "undo restored the default");
    }
    // Delete Bag (with its variant file): asks first, files to
    // trash in the same step, undo brings them back.
    let bag_path = DataSelection::Item(bag).path(program_id);
    {
        let state = harness.state_mut();
        state.apply(vec![Intent::Run(bag_path.clone(), Command::Delete)]);
    }
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Delete item Bag?"),
        "confirm prompt previews the delete"
    );
    assert!(icon.is_file(), "nothing moved before confirming");
    {
        let state = harness.state_mut();
        state.apply(vec![Intent::Confirm(bag_path.clone())]);
    }
    harness.run_steps(2);
    {
        let state = harness.state();
        let library = state.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        assert!(
            program.items.by_id(bag).is_none(),
            "confirmed delete committed"
        );
    }
    assert!(!icon.is_file(), "the variant file left with the item");
    let trash = harness.state().core.library.data_dir.path().join("trash");
    assert!(
        find_file(&trash, "Bag~Original.png").is_some(),
        "the file went to the trash"
    );
    {
        let state = harness.state_mut();
        state.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    }
    harness.run_steps(2);
    {
        let state = harness.state();
        let library = state.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        assert!(program.items.by_id(bag).is_some(), "undo brought Bag back");
    }
    assert!(icon.is_file(), "undo brought the file back");
}

/// An icon variant is renamed from its row menu (entities.md):
/// the menu's Rename opens the inline editor, its Rename commits,
/// and the variant's file follows.
#[test]
fn data_editor_variant_renames_from_its_row_menu() {
    use sqyre_persist::{InItem, VariantImage};
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    assert!(app.core.commit(
        vec![Op::create::<Item>(
            InProgram {
                program: program_target,
                at: (),
                name: EntityName::<kind::Item>::new("Bag"),
            },
            Item::default(),
        )],
        &Path::root()
    ));
    app.refresh_derived();
    let (bag_id, bag_target) = {
        let library = app.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let (id, _, _) = program
            .items
            .entries()
            .find(|(_, name, _)| name.as_str() == "Bag")
            .expect("Bag made");
        (id, library.target::<kind::Item>(id).expect("item target"))
    };
    for (name, bytes) in [
        ("Original", b"one".as_slice()),
        ("Gold", b"gold".as_slice()),
    ] {
        assert!(app.core.commit(
            vec![Op::create::<VariantImage>(
                InItem {
                    item: bag_target,
                    name: EntityName::<kind::Variant>::new(name),
                    overwrite: false,
                },
                VariantImage::png(bytes.to_vec()),
            )],
            &Path::root()
        ));
    }
    app.refresh_derived();
    let gold_id = app
        .core
        .library
        .handle
        .library()
        .variants(bag_id)
        .and_then(|variants| {
            variants
                .entries()
                .find(|(_, name, _)| name.as_str() == "Gold")
        })
        .map(|(id, _, ())| id)
        .expect("Gold variant");
    let variant_path = DataTarget::Variant(program_id, bag_id, gold_id).path();
    let gold_file = dir.path().join("data/images/icons/Game/Bag~Gold.png");
    assert!(gold_file.is_file(), "Gold's file written by the commits");

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    harness.click_label("Items");
    harness.run_steps(2);
    harness.click_label("Bag");
    harness.run_steps(2);
    assert!(
        harness.has_label("Icon variants"),
        "the item form shows variants"
    );
    harness.secondary_click_largest_label_containing("Gold");
    harness.run_steps(2);
    assert!(harness.has_label("Rename"), "the row menu offers Rename");

    // The menu's Rename only opens the inline editor; Enter in it
    // commits.
    {
        let state = harness.state_mut();
        state.apply(vec![Intent::Run(variant_path.clone(), Command::Rename)]);
    }
    harness.run_steps(2);
    assert!(
        harness.has_label("Variant name"),
        "the inline rename editor opened"
    );
    harness.state_mut().variant_rename_text.clear();
    harness.run_steps(1);
    harness.type_into_text_box("Variant name", "Shiny");
    harness.run_steps(1);
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    let state = harness.state();
    let variants = state
        .core
        .library
        .handle
        .library()
        .variants(bag_id)
        .expect("variants");
    let names: Vec<String> = variants
        .iter()
        .map(|(name, ())| name.as_str().to_string())
        .collect();
    assert!(
        names.iter().any(|n| n == "Shiny") && !names.iter().any(|n| n == "Gold"),
        "Gold renamed to Shiny: {names:?}"
    );
    assert!(!gold_file.is_file(), "the old file left");
    assert!(
        dir.path()
            .join("data/images/icons/Game/Bag~Shiny.png")
            .is_file(),
        "the file followed the rename"
    );

    // The item's own name field renames on Enter too.
    harness.state_mut().data_rename_text.clear();
    harness.run_steps(1);
    harness.type_into_text_box("Name", "Sack");
    harness.run_steps(1);
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    let library = harness.state().core.library.handle.library();
    assert_eq!(
        crate::data::entities::selection_name(
            library,
            crate::view::data::DataSelection::Item(bag_id)
        )
        .as_deref(),
        Some("Sack"),
        "Enter in the name field renamed the item"
    );
}

#[test]
fn data_editor_overlay_button_names_first_free_macro() {
    let (mut app, _dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    for macro_name in ["Farm", "Bake"] {
        let op = Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new(macro_name),
            MacroMeta::default(),
        );
        assert!(app.core.commit(vec![op], &Path::root()));
    }
    app.refresh_derived();

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    harness.click_label("New overlay buttons");
    harness.run_steps(2);
    {
        let state = harness.state();
        let library = state.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        assert!(
            program.overlay_buttons.contains(&NameKey::of("Bake")),
            "the button is named after the first macro (name order) without one"
        );
    }
    // Give the button a distinctive field, so the rename below
    // must carry it over to be provable.
    {
        let state = harness.state_mut();
        let library = state.core.library.handle.library().clone();
        let button_id = library
            .program(&NameKey::of("Game"))
            .unwrap()
            .overlay_buttons
            .id(&NameKey::of("Bake"))
            .unwrap();
        let target = library.target(button_id).unwrap();
        let mut draft = library
            .draft::<sqyre_domain::OverlayButton>(target)
            .unwrap();
        draft.value.x = 42.0;
        assert!(state.core.commit(vec![Op::update(draft)], &Path::root()));
        state.refresh_derived();
    }
    harness.run_steps(2);
    // Choosing another macro in its form points the button at it:
    // delete + create in one commit, fields carried over.
    {
        let state = harness.state_mut();
        state.page = PageKind::Data;
        state.data_tab = DataTab::OverlayButtons;
        state.overlay_macro_pick = Some("Farm".to_string());
        let path = Path::root()
            .child(sqyre_ui::Segment::Named("form"))
            .child(sqyre_ui::Segment::Field("overlay-macro"));
        state.edited(&path);
    }
    harness.run_steps(2);
    {
        let state = harness.state();
        let library = state.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        assert!(
            !program.overlay_buttons.contains(&NameKey::of("Bake")),
            "the old button is gone"
        );
        assert!(
            program.overlay_buttons.contains(&NameKey::of("Farm")),
            "the button follows the picked macro"
        );
        let farm_button = program
            .overlay_buttons
            .get(&NameKey::of("Farm"))
            .expect("Farm's button");
        assert_eq!(farm_button.x, 42.0, "its fields carried over");
    }
    // Bake is free again after the rename: New gives it a button.
    harness.click_label("New overlay buttons");
    harness.run_steps(2);
    {
        let state = harness.state();
        let library = state.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        assert!(
            program.overlay_buttons.contains(&NameKey::of("Bake")),
            "New named the now-free macro"
        );
    }
    // Every macro has one now: New creates nothing and says so.
    harness.click_label("New overlay buttons");
    harness.run_steps(2);
    let state = harness.state();
    let problems = state.core.report.problems.lock();
    assert!(
        problems.iter().any(|p| p
            .message
            .contains("Every macro already has an overlay button")),
        "the refusal is reported"
    );
}

/// Choosing a macro that already has a button in the program
/// is a rename onto a taken name (data-editor-forms.md): the
/// Overwrite/Clear prompt asks first, and Cancel keeps both
/// buttons.
#[test]
fn overlay_button_pick_onto_a_taken_macro_asks_first() {
    let (mut app, _dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    for macro_name in ["Farm", "Bake"] {
        let op = Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new(macro_name),
            MacroMeta::default(),
        );
        assert!(app.core.commit(vec![op], &Path::root()));
    }
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    harness.click_label("New overlay buttons");
    harness.run_steps(2);
    harness.click_label("New overlay buttons");
    harness.run_steps(2);
    harness.click_label("Farm");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        state.overlay_macro_pick = Some("Bake".to_string());
        let path = Path::root()
            .child(sqyre_ui::Segment::Named("form"))
            .child(sqyre_ui::Segment::Field("overlay-macro"));
        state.edited(&path);
    }
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        state.pending_replace.is_some(),
        "the taken name asks before anything changes"
    );
    assert!(
        state
            .pending_replace
            .as_ref()
            .expect("pending replace")
            .message
            .contains("already exists"),
        "the prompt names the taken name: {}",
        state.pending_replace.as_ref().expect("pending").message
    );
    harness.click_label("Cancel");
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        state.pending_replace.is_none(),
        "Cancel dismissed the prompt"
    );
    let library = state.core.library.handle.library().clone();
    let (_, program) = library.programs().by_id(program_id).expect("Game");
    assert!(
        program.overlay_buttons.contains(&NameKey::of("Farm")),
        "Farm's button stays"
    );
    assert!(
        program.overlay_buttons.contains(&NameKey::of("Bake")),
        "Bake's button stays"
    );
}

/// The Quick Access Hub can be disabled; with it off, the
/// overlay snapshot carries no hub (data-editor-forms.md).
#[test]
fn hub_button_can_be_disabled() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("General");
    harness.run_steps(2);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    harness.click_label("Quick Access Hub");
    harness.run_steps(2);
    harness.click_checkbox_label("Enabled");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        match &state.data_draft {
            Some(DataDraft::OverlayButton(open)) => {
                assert!(!open.draft.value.enabled, "the hub draft is disabled");
            }
            _other => panic!("hub draft open"),
        }
        let path = state.data_scope();
        state.apply(vec![Intent::Run(path, Command::Save)]);
    }
    harness.run_steps(2);
    let state = harness.state();
    let snapshot = state
        .overlay_snapshot
        .as_ref()
        .expect("the overlay snapshot is built");
    assert!(snapshot.hub.is_empty(), "no hub reaches the overlay");
    let library = state.core.library.handle.library().clone();
    let general = library.program(&NameKey::of("General")).expect("General");
    let (_, _, hub) = general
        .overlay_buttons
        .entries()
        .find(|(_, name, _)| name.as_str() == "Quick Access Hub")
        .expect("the hub button");
    assert!(!hub.enabled, "Save landed the disable");
}

#[test]
fn data_editor_command_enablement_follows_kind_and_fixed_names() {
    use sqyre_persist::VariantImage;
    let (mut app, _dir) = fixture_app();
    let general_id = app
        .program_names
        .iter()
        .find(|(_, n)| n == "General")
        .map(|(id, _)| *id)
        .expect("General seeded");
    let general_path = program_path(general_id);
    assert!(
        !app.command_enabled(&general_path, Command::Rename),
        "General cannot be renamed"
    );
    assert!(
        !app.command_enabled(&general_path, Command::Delete),
        "General cannot be deleted"
    );
    assert!(
        app.command_enabled(&general_path, Command::Duplicate),
        "General can be duplicated"
    );

    let program_id = commit_program(&mut app, "Game");
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let item_op = Op::create::<Item>(
        InProgram {
            program: program_target,
            at: (),
            name: EntityName::<kind::Item>::new("Bag"),
        },
        Item::default(),
    );
    assert!(app.core.commit(vec![item_op], &Path::root()));
    app.refresh_derived();
    let (bag_id, item_target) = {
        let library = app.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let (id, _, _) = program
            .items
            .entries()
            .find(|(_, name, _)| name.as_str() == "Bag")
            .expect("Bag");
        (id, library.target::<kind::Item>(id).expect("item target"))
    };
    let variant_op = Op::create::<VariantImage>(
        sqyre_persist::InItem {
            item: item_target,
            name: EntityName::<kind::Variant>::new("Original"),
            overwrite: false,
        },
        VariantImage::png(b"fake png bytes".as_slice()),
    );
    assert!(app.core.commit(vec![variant_op], &Path::root()));
    app.refresh_derived();
    let variant_id = app
        .core
        .library
        .handle
        .library()
        .variants(bag_id)
        .and_then(|variants| variants.entries().next())
        .map(|(id, _, ())| id)
        .expect("Original variant");
    let variant_path = DataTarget::Variant(program_id, bag_id, variant_id).path();
    assert!(
        !app.command_enabled(&variant_path, Command::Rename),
        "Original cannot be renamed"
    );
    assert!(
        !app.command_enabled(&variant_path, Command::Delete),
        "an item's last variant cannot be deleted"
    );
    let bag_path = DataSelection::Item(bag_id).path(program_id);
    assert!(
        app.command_enabled(&bag_path, Command::Rename),
        "an ordinary item can be renamed"
    );
    assert!(
        app.command_enabled(&bag_path, Command::Duplicate),
        "an ordinary item can be duplicated"
    );
}

#[test]
fn a_button_newly_shown_when_found_looks_as_often_as_the_setting_says() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Bake", &[]);
    app.core.settings.value.overlay.default_gate_interval_ms = 900;
    let game = commit_bound_program(&mut app, "Game", "", "");
    let mut harness = open_data_editor(app);
    let state = harness.state_mut();
    state.select(&program_path(game));
    state.select(&DataTab::OverlayButtons.path());
    state.new_data_entity(&Path::root());
    harness.run_steps(2);
    harness.click_checkbox_label("Show when found");
    harness.run_steps(2);
    let Some(DataDraft::OverlayButton(open)) = &harness.state().data_draft else {
        panic!("the button's draft");
    };
    let gate = open.draft.value.show_when_found.as_ref().expect("on");
    assert_eq!(gate.interval, sqyre_domain::Millis(900));
}
