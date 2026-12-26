//! Tests of programs and program entities as command targets: new, duplicate and

use sqyre_domain::{kind, EntityName, Item, MacroMeta, NameKey};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::{App, Command, Intent, Path};

use crate::data::draft::DataDraft;
use crate::data::entities::DataTarget;
use crate::data::DataEdits;
use crate::test_support::{
    commit_bound_program, commit_program, data_view, edit_data, find_file, fixture_app,
    open_data_editor, program_named, tagged_macro,
};
use crate::view::data::{program_path, DataFormBody, DataSelection, DataTab};
use crate::view::PageKind;

#[test]
fn data_editor_item_new_edit_save_undo_and_delete_to_trash() {
    use sqyre_domain::StackSize;
    use sqyre_persist::{InItem, PngImage};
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
        let op = Op::create::<PngImage>(
            InItem {
                item: item_target,
                name: EntityName::<kind::Variant>::new("Original"),
                overwrite: false,
            },
            PngImage::png(b"fake png bytes".as_slice()),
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
        let Some(DataSelection::Item(id)) = state.data.selection.entity else {
            panic!("new item selected, got {:?}", state.data.selection.entity);
        };
        (id, state.data.scope())
    };
    assert_ne!(new_item, bag);
    // Edit the draft and Save as one commit.
    {
        let state = harness.state_mut();
        edit_data(state, |draft| match draft {
            DataDraft::Item(open) => {
                open.draft.value.stack_max =
                    StackSize::new(std::num::NonZeroU32::new(3).expect("3"));
            }
            _other => panic!("item draft open"),
        });
        assert!(
            state.data.is_unsaved(DataEdits::Form),
            "edit is dirty by wire bytes"
        );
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
    use sqyre_persist::{InItem, PngImage};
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
            vec![Op::create::<PngImage>(
                InItem {
                    item: bag_target,
                    name: EntityName::<kind::Variant>::new(name),
                    overwrite: false,
                },
                PngImage::png(bytes.to_vec()),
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
    data_view(harness.state_mut()).form.renaming.text.clear();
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
    data_view(harness.state_mut()).form.name.clear();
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
        state.data.tab = DataTab::OverlayButtons;
        *data_view(state).button_pick = Some("Farm".to_string());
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
        *data_view(state).button_pick = Some("Bake".to_string());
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

#[test]
fn data_editor_command_enablement_follows_kind_and_fixed_names() {
    use sqyre_persist::PngImage;
    let (mut app, _dir) = fixture_app();
    let general_id = program_named(&app, "General");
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
    let variant_op = Op::create::<PngImage>(
        sqyre_persist::InItem {
            item: item_target,
            name: EntityName::<kind::Variant>::new("Original"),
            overwrite: false,
        },
        PngImage::png(b"fake png bytes".as_slice()),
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
    state.data.new_entity(&mut state.core, &Path::root());
    harness.run_steps(2);
    harness.click_checkbox_label("Show when found");
    harness.run_steps(2);
    let Some(DataDraft::OverlayButton(open)) = harness.state().data.edited() else {
        panic!("the button's draft");
    };
    let gate = open.draft.value.show_when_found.as_ref().expect("on");
    assert_eq!(gate.interval, sqyre_domain::Millis(900));
}

/// The overlay button form names the macro of the button it edits.
#[test]
fn the_overlay_button_form_shows_the_selected_buttons_macro() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    tagged_macro(&mut app, "Farm", &[]);
    tagged_macro(&mut app, "Bake", &[]);
    crate::test_support::select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    for _ in ["Bake", "Farm"] {
        harness.click_label("New overlay buttons");
        harness.run_steps(2);
    }
    // Whose form it is, and what its Macro field shows.
    let shown = |harness: &mut sqyre_ui::test::Harness<crate::SqyreApp>| {
        let app = harness.state_mut();
        let edited = app.data.edited().expect("a form").edits();
        let button = edited.name(app.core.library.handle.library());
        let (icons, gate) = (&app.core.library.images, app.gate());
        let page = app.data.page_view(&app.core, icons, &gate, None);
        let DataFormBody::OverlayButton(form) = page.form.body else {
            panic!("an overlay button's form");
        };
        (button.expect("its button"), form.current_macro)
    };
    let both = |name: &str| (name.to_string(), name.to_string());
    assert_eq!(shown(&mut harness), both("Farm"), "the new button's");
    harness.click_label("Bake");
    harness.run_steps(2);
    assert_eq!(shown(&mut harness), both("Bake"), "the clicked button's");
}
