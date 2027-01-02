//! Tests of programs and program entities as command targets: new, duplicate and

use sqyre_domain::{
    kind, EntityKind, EntityName, Item, MacroMeta, NameKey, OpKind, ProgramEntityKind,
};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::test::{Harness, TestKey};
use sqyre_ui::{App, Command, Intent, Path};

use crate::data::draft::DataDraft;
use crate::data::entities::{commit_new_entity, create_in, new_entity, DataTarget};
use crate::data::DataEdits;
use crate::test_support::{
    answer, commit_atlas_game, commit_bound_program, commit_item, commit_mask, commit_program,
    commit_variant, data_view, edit_data, find_file, fixture_app, open_data_editor, program_named,
    tagged_macro, ONE_PIXEL_PNG,
};
use crate::view::data::{program_path, DataFormBody, DataSelection, DataTab};
use crate::view::{name_entered, PageKind};
use crate::SqyreApp;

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
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Items");
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Bag"),
        "the seeded item lists on the Items tab"
    );
    // New in the centre list's search row: a blank item, selected.
    harness.click_label("New items");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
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

/// The Data Editor on Bag's form, which has the icons Original, Gold and
/// Silver, with their variants as targets.
fn bag_with_three_icons() -> (Harness<SqyreApp>, [DataTarget; 3], tempfile::TempDir) {
    let (mut app, dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    let bag = commit_item(&mut app, game, "Bag");
    let names = ["Original", "Gold", "Silver"];
    for name in names {
        commit_variant(&mut app, bag, name, &ONE_PIXEL_PNG);
    }
    let library = app.core.library.handle.library();
    let held = library.variants(bag).expect("Bag's icons");
    let targets = names.map(|name| {
        let id = held.id(&NameKey::of(name)).expect("committed");
        DataTarget::Variant(game, bag, id)
    });
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    for label in ["Data Editor", "Game"] {
        harness.click_label(label);
        harness.run_steps(2);
    }
    crate::test_support::show_left(&mut harness);
    for label in ["Items", "Bag"] {
        harness.click_label(label);
        harness.run_steps(2);
    }
    crate::test_support::show_right(&mut harness);
    (harness, targets, dir)
}

fn shown_variant(harness: &mut Harness<SqyreApp>) -> (Option<DataTarget>, String) {
    let app = harness.state_mut();
    let text = data_view(app).form.variant_name.text.clone();
    (app.data.variant(), text)
}

/// Each icon variant is a cell named for it; a click or an arrow key selects
/// one, and the field under the grid has its name (`lists.md`,
/// `entities.md`).
#[test]
fn an_items_icon_variants_are_a_grid_with_the_selected_ones_name_under_it() {
    let (mut harness, [original, gold, silver], _dir) = bag_with_three_icons();
    let cells = ["Original", "Gold", "Silver"].map(|name| {
        let cell = harness.label_rect(name).expect("a cell");
        assert_eq!(cell[2] - cell[0], cell[3] - cell[1], "{name} is square");
        cell
    });
    let [original_cell, gold_cell, _] = cells;
    assert_eq!(
        original_cell[1], gold_cell[1],
        "they share a row: {cells:?}"
    );
    // They stand in the order of their names, so Gold is the first.
    let named = (Some(gold), "Gold".to_string());
    assert_eq!(shown_variant(&mut harness), named, "as the item opens");
    harness.click_label("Original");
    harness.run_steps(2);
    let named = (Some(original), "Original".to_string());
    assert_eq!(shown_variant(&mut harness), named);
    assert_eq!(
        harness.label_rects("Original").len(),
        1,
        "its cell is all that shows it"
    );
    harness.audit_shot("item-variants");
    harness.click_label("Gold");
    harness.run_steps(2);
    let named = (Some(gold), "Gold".to_string());
    assert_eq!(shown_variant(&mut harness), named);
    let [_, _, _, below] = harness.label_rect("Gold").expect("a cell");
    let field = harness.text_box_rect("Variant name");
    assert!(field[1] >= below, "the name is under the grid");

    harness.focus_label("Gold");
    for (key, onto) in [
        (TestKey::ArrowRight, original),
        (TestKey::ArrowRight, silver),
        (TestKey::ArrowLeft, original),
    ] {
        harness.press_test_key(key);
        harness.run_steps(2);
        assert_eq!(shown_variant(&mut harness).0, Some(onto));
    }
}

/// Empty space of the variant grid unselects the variant; the item stays
/// (`data-editor-forms.md`).
#[test]
fn a_click_on_empty_space_unselects_the_icon_variant() {
    let (mut harness, [_original, gold, _silver], _dir) = bag_with_three_icons();
    harness.click_label("Gold");
    harness.run_steps(2);
    assert_eq!(shown_variant(&mut harness).0, Some(gold));
    let [_, top, right, bottom] = harness.label_rect("Silver").expect("Silver");
    harness.click_at([right + 24.0, (top + bottom) / 2.0]);
    harness.run_steps(2);
    assert_eq!(shown_variant(&mut harness).0, None);
    assert!(
        harness.state().data.entity().is_some(),
        "Bag stays selected"
    );
    assert!(
        harness.label_rect("Variant name").is_none(),
        "the name field goes"
    );
}

fn library(harness: &Harness<SqyreApp>) -> &sqyre_persist::Library {
    harness.state().core.library.handle.library()
}

/// Rename in a variant's menu selects it and puts the keyboard in the name
/// field, all of the name selected; Enter there renames it, and its file
/// follows (`entities.md`).
#[test]
fn a_variants_menu_rename_goes_to_its_name_field() {
    let (mut harness, [_, gold, _], dir) = bag_with_three_icons();
    let icons = dir.path().join("data/images/icons/Game");
    assert!(icons.join("Bag~Gold.png").is_file(), "written");
    harness.secondary_click_label("Gold");
    harness.run_steps(3);
    harness.click_button_label("Rename");
    harness.run_steps(3);
    let named = (Some(gold), "Gold".to_string());
    assert_eq!(shown_variant(&mut harness), named);
    // The whole name is selected, so what is typed takes its place.
    harness.type_text("Shiny");
    harness.run_steps(2);
    let typed = (Some(gold), "Shiny".to_string());
    assert_eq!(shown_variant(&mut harness), typed);
    assert_eq!(gold.name(library(&harness)).as_deref(), Some("Gold"));
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(2);
    assert_eq!(gold.name(library(&harness)).as_deref(), Some("Shiny"));
    assert!(!icons.join("Bag~Gold.png").is_file(), "the old file left");
    assert!(icons.join("Bag~Shiny.png").is_file(), "its file followed");
    assert!(!harness.state().any_unsaved());

    // Enter in the item's own name renames the item, with a variant shown.
    data_view(harness.state_mut()).form.name.text.clear();
    harness.type_into_text_box("Name", "Sack");
    harness.run_steps(1);
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(2);
    let app = harness.state();
    let item = app.data.entity().expect("still selected");
    let name = crate::data::entities::selection_name(library(&harness), item);
    assert_eq!(name.as_deref(), Some("Sack"));
}

/// Original keeps its name: neither its menu nor Enter in the field renames
/// it (`entities.md`).
#[test]
fn an_original_icon_keeps_its_name() {
    let (mut harness, [original, gold, _], _dir) = bag_with_three_icons();
    harness.click_label("Original");
    harness.run_steps(2);
    harness.type_into_text_box("Variant name", "Other");
    harness.run_steps(1);
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(2);
    assert_ne!(shown_variant(&mut harness).1, "Original", "it was typed");
    assert_eq!(
        original.name(library(&harness)).as_deref(),
        Some("Original")
    );
    let app = harness.state_mut();
    assert!(!app.command_enabled(&original.path(), Command::Rename));
    app.data.drop_edits(&app.core, DataEdits::VariantName);
    app.apply(vec![
        Intent::Select(gold.path()),
        Intent::Run(original.path(), Command::Rename),
    ]);
    let shown = (Some(gold), "Gold".to_string());
    assert_eq!(shown_variant(&mut harness), shown, "nothing was asked for");
}

/// A name typed for one icon variant is asked about before another is
/// selected, by a click or by Rename in its menu (`fields.md`); a taken one
/// asks which to keep.
#[test]
fn an_icon_variants_typed_name_is_asked_about() {
    use crate::unsaved::Answer;
    let (mut harness, [original, gold, silver], _dir) = bag_with_three_icons();
    let app = harness.state_mut();
    app.apply(vec![Intent::Select(gold.path())]);
    let kept = |app: &mut SqyreApp| data_view(app).form.variant_name.text.clone();
    *data_view(app).form.variant_name.text = "Shiny".into();
    app.apply(vec![Intent::Select(original.path())]);
    assert!(app.leaving.is_some() && app.data.variant() == Some(gold));
    answer(app, Answer::Cancel);
    assert_eq!(kept(app), "Shiny");

    app.apply(vec![Intent::Run(silver.path(), Command::Rename)]);
    assert!(app.leaving.is_some() && app.data.variant() == Some(gold));
    answer(app, Answer::Save);
    app.refresh_derived();
    let held = app.core.library.handle.library();
    assert_eq!(gold.name(held).as_deref(), Some("Shiny"));
    assert_eq!(app.data.variant(), Some(silver), "then on to the other");
    let shown = data_view(app).form.variant_name;
    assert_eq!((shown.text.as_str(), *shown.asked_for), ("Silver", true));

    *data_view(app).form.variant_name.text = "shiny".into();
    app.apply(vec![name_entered(&silver.path())]);
    assert!(app.pending_replace.is_some(), "the name is taken");
}

/// Program Game with one entry of every kind the Data Editor renames, each
/// with the tab it is listed on. The program comes last: its form is on a
/// tab of its own.
fn one_of_each(app: &mut SqyreApp) -> [(DataTarget, DataTab); 8] {
    let (game, _, close, tiny) = commit_atlas_game(app);
    let bag = commit_item(app, game, "Bag");
    commit_variant(app, bag, "Original", &ONE_PIXEL_PNG);
    commit_variant(app, bag, "Gold", &ONE_PIXEL_PNG);
    let round = commit_mask(app, game, "Round", sqyre_domain::Mask::default());
    let path = new_entity(
        &mut app.core,
        &Path::root(),
        game,
        ProgramEntityKind::MousePath,
        "Route",
    );
    app.refresh_derived();
    let library = app.core.library.handle.library();
    let gold = library.variants(bag).expect("Bag's icons");
    let gold = gold.id(&NameKey::of("Gold")).expect("Gold");
    let (_, program) = library.programs().by_id(game).expect("Game");
    let grid = program.atlases.id(&NameKey::of("Grid")).expect("Grid");
    let entity = |of: DataSelection| (DataTarget::Entity(game, of), of.tab());
    [
        entity(DataSelection::Item(bag)),
        entity(DataSelection::Point(close)),
        entity(DataSelection::SearchArea(tiny)),
        entity(path.expect("Route")),
        entity(DataSelection::Mask(round)),
        entity(DataSelection::Atlas(grid)),
        (DataTarget::Variant(game, bag, gold), DataTab::Items),
        (DataTarget::Program(game), DataTab::Items),
    ]
}

/// The name typed for `target`.
fn typed_for(app: &mut SqyreApp, target: DataTarget) -> &mut String {
    let form = data_view(app).form;
    match target {
        DataTarget::Variant(_, _, _) => form.variant_name.text,
        DataTarget::Program(_) | DataTarget::Entity(_, _) => form.name.text,
    }
}

fn rename_in_menu(harness: &mut Harness<SqyreApp>, name: &str) {
    harness.secondary_click_largest_label_containing(name);
    harness.run_steps(3);
    harness.click_button_label("Rename");
    harness.run_steps(6);
}

/// Rename in the menu of every kind of entry shows its form, in a right
/// panel that was closed too, and puts the keyboard in its name with all of
/// it selected; Enter there renames it (`entities.md`).
#[test]
fn rename_in_any_menu_goes_to_the_name_field() {
    let (mut app, _dir) = fixture_app();
    let entries = one_of_each(&mut app);
    // Every kind that can be renamed, but those of the Macros page.
    let of_macros = [EntityKind::Macro, EntityKind::Variable];
    let mut kinds: Vec<EntityKind> = EntityKind::ALL.to_vec();
    kinds.retain(|kind| kind.ops().contains(&OpKind::Rename) && !of_macros.contains(kind));
    let mut tried: Vec<EntityKind> = entries.map(|(target, _)| target.kind()).to_vec();
    kinds.sort_by_key(|kind| kind.spec().noun);
    tried.sort_by_key(|kind| kind.spec().noun);
    assert_eq!(tried, kinds);

    let mut harness = open_data_editor(app);
    for (target, tab) in entries {
        let DataTarget::Program(game) = entries[7].0 else {
            panic!("the program is last");
        };
        let app = harness.state_mut();
        app.apply(vec![
            Intent::Select(program_path(game)),
            Intent::Select(tab.path()),
        ]);
        if let DataTarget::Variant(program, item, _) = target {
            // Its grid is in the item's form.
            let item = DataSelection::Item(item).path(program);
            app.apply(vec![Intent::Select(item)]);
        } else if app.core.settings.value.ui.right_panel_open {
            app.apply(vec![sqyre_ui::SidePanel::Right.toggle()]);
        }
        harness.run_steps(6);
        if matches!(target, DataTarget::Program(_)) {
            crate::test_support::show_left(&mut harness);
            crate::test_support::hide_right(&mut harness);
        } else if matches!(target, DataTarget::Variant(_, _, _)) {
            crate::test_support::hide_left(&mut harness);
            crate::test_support::show_right(&mut harness);
        } else {
            crate::test_support::use_middle(&mut harness);
        }
        let old = target.name(library(&harness)).expect("listed");
        rename_in_menu(&mut harness, &old);
        let app = harness.state_mut();
        assert_eq!(*typed_for(app, target), old);
        let in_panel = !matches!(target, DataTarget::Program(_));
        assert_eq!(app.core.settings.value.ui.right_panel_open, in_panel);
        harness.type_text("Half");
        harness.run_steps(2);
        assert_eq!(typed_for(harness.state_mut(), target), "Half", "{old}");

        // Asked for again, what is typed stays, all of it selected.
        harness
            .state_mut()
            .apply(vec![Intent::Run(target.path(), Command::Rename)]);
        harness.run_steps(6);
        assert!(harness.state().leaving.is_none(), "{old}: nothing is left");
        assert_eq!(typed_for(harness.state_mut(), target), "Half", "{old}");
        assert_eq!(target.name(library(&harness)), Some(old.clone()));
        harness.type_text("Fresh");
        harness.run_steps(2);
        assert_eq!(typed_for(harness.state_mut(), target), "Fresh", "{old}");
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(2);
        let name = target.name(library(&harness));
        assert_eq!(name.as_deref(), Some("Fresh"), "{old}");
        assert!(!harness.state().any_unsaved(), "{old}");
    }
}

/// A double click on an item's cell selects it and puts the keyboard in
/// its name, all of the name selected; Enter there renames it (`lists.md`).
#[test]
fn a_double_click_renames_an_item_in_its_form() {
    let (mut app, _dir) = fixture_app();
    let (item, _) = one_of_each(&mut app)[0];
    app.apply(vec![
        Intent::Select(PageKind::Data.path()),
        Intent::Select(item.path()),
        Intent::Select(DataTab::Items.path()),
    ]);
    let mut harness = open_data_editor(app);
    harness.run_steps(4);
    crate::test_support::hide_left(&mut harness);
    let cell = harness.label_rect("Bag").expect("Bag's cell");
    let middle = [(cell[0] + cell[2]) / 2.0, (cell[1] + cell[3]) / 2.0];
    harness.double_click_at(middle);
    harness.run_steps(4);
    harness.type_text("Sack");
    harness.run_steps(2);
    assert_eq!(typed_for(harness.state_mut(), item), "Sack");
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(2);
    assert_eq!(item.name(library(&harness)).as_deref(), Some("Sack"));
}

/// Rename of another entry asks about unsaved edits first, then goes on to
/// its name; Cancel stays (`fields.md`).
#[test]
fn rename_asks_about_the_edits_it_would_hide() {
    use crate::unsaved::Answer;
    let (mut app, _dir) = fixture_app();
    let entries = one_of_each(&mut app);
    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    let edited = entries[0].0;
    for (target, _) in entries.into_iter().skip(1) {
        if matches!(target, DataTarget::Variant(_, _, _)) {
            // It shows in the edited item's own form.
            continue;
        }
        app.apply(vec![Intent::Select(edited.path())]);
        *typed_for(&mut app, edited) = "Half".into();
        let rename = Intent::Run(target.path(), Command::Rename);
        app.apply(vec![rename.clone()]);
        assert!(app.leaving.is_some(), "{target:?} asks");
        answer(&mut app, Answer::Cancel);
        assert_eq!(typed_for(&mut app, edited), "Half", "{target:?}");
        app.apply(vec![rename]);
        answer(&mut app, Answer::Discard);
        let saved = target.name(app.core.library.handle.library());
        let name = data_view(&mut app).form.name;
        assert_eq!((Some(name.text.clone()), *name.asked_for), (saved, true));
        assert!(app.leaving.is_none(), "{target:?} is asked once");
    }
}

/// Match Check lists the items without changing them: Rename there does
/// nothing (`data-editor-forms.md`).
#[test]
fn rename_in_match_check_does_nothing() {
    let (mut app, _dir) = fixture_app();
    let (item, _) = one_of_each(&mut app)[0];
    app.apply(vec![
        Intent::Select(PageKind::Data.path()),
        Intent::Select(item.path()),
        Intent::Select(DataTab::MatchCheck.path()),
        Intent::Run(item.path(), Command::Rename),
    ]);
    assert_eq!(app.data.tab(), DataTab::MatchCheck);
    assert!(!app.command_enabled(&item.path(), Command::Rename));
    assert!(!*data_view(&mut app).form.name.asked_for);
}

/// What keeps its name, and anything while a macro runs, is not even
/// selected by Rename.
#[test]
fn rename_does_nothing_where_a_name_is_kept() {
    let (mut app, _dir) = fixture_app();
    let entries = one_of_each(&mut app);
    app.apply(vec![
        Intent::Select(PageKind::Data.path()),
        Intent::Select(entries[1].0.path()),
    ]);
    let before = app.place();
    let general = program_path(program_named(&app, "General"));
    app.apply(vec![Intent::Run(general, Command::Rename)]);
    assert_eq!(app.place(), before, "General");
    crate::test_support::pretend_run(&mut app);
    for (target, _) in entries {
        app.apply(vec![Intent::Run(target.path(), Command::Rename)]);
        assert_eq!(app.place(), before, "{target:?} during a run");
    }
    assert!(!*data_view(&mut app).form.name.asked_for);
}

/// On a phone held upright Rename leads to the panel with the name: the
/// middle for a program in the list, the right one for an entry in the
/// middle. A question it asks stays up (`layout.md`).
#[test]
fn rename_on_an_upright_phone_shows_the_panel_with_the_name() {
    use crate::unsaved::Answer;
    let (mut app, _dir) = fixture_app();
    let entries = one_of_each(&mut app);
    let other = commit_program(&mut app, "Other");
    let (item, game) = (entries[0].0, entries[7].0);
    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    app.core.settings.value.ui.left_panel_open = true;
    crate::settings::show_panels(&mut app.core.cx, &app.core.settings.value.ui);
    let mut harness = Harness::on_phone(app);
    let open = |harness: &Harness<SqyreApp>| {
        let ui = &harness.state().core.settings.value.ui;
        (ui.left_panel_open, ui.right_panel_open)
    };
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, false), "the list, to begin with");
    rename_in_menu(&mut harness, "Game");
    assert_eq!(open(&harness), (false, false), "the program's form");
    harness.type_text("Half");
    harness.run_steps(2);
    assert_eq!(typed_for(harness.state_mut(), game), "Half");

    crate::test_support::show_left(&mut harness);
    harness.run_steps(4);
    rename_in_menu(&mut harness, "Other");
    assert!(
        harness.state().leaving.is_some(),
        "Game's name is asked about"
    );
    answer(harness.state_mut(), Answer::Discard);
    harness.run_steps(6);
    assert_eq!(open(&harness), (false, false));
    harness.type_text("Fresh");
    harness.run_steps(2);
    let other = DataTarget::Program(other);
    assert_eq!(typed_for(harness.state_mut(), other), "Fresh");
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(2);

    let app = harness.state_mut();
    app.apply(vec![
        Intent::Select(game.path()),
        Intent::Select(DataTab::Items.path()),
    ]);
    harness.run_steps(6);
    assert_eq!(open(&harness), (false, false), "the items");
    rename_in_menu(&mut harness, "Bag");
    assert_eq!(open(&harness), (false, true), "the item's form");
    harness.type_text("Sack");
    harness.run_steps(2);
    assert_eq!(typed_for(harness.state_mut(), item), "Sack");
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
    crate::test_support::use_middle(&mut harness);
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
    crate::test_support::use_middle(&mut harness);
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
    crate::test_support::show_right(&mut harness);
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
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    for _ in ["Bake", "Farm"] {
        harness.click_label("New overlay buttons");
        harness.run_steps(2);
    }
    crate::test_support::show_right(&mut harness);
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

/// A mouse path's form counts the steps of its file, or says why there are
/// none (`data-editor-forms.md`).
#[test]
fn a_mouse_paths_form_counts_its_steps_or_says_why_it_has_none() {
    use sqyre_domain::{MousePath, PathStep, TrackError};
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    let step = PathStep {
        ms: 8,
        dx: 3,
        dy: 1,
    };
    let tracks = [
        ("Open", Ok([step, step].into()), "2 steps, 0.0 s"),
        (
            "Gone",
            Err(TrackError::Missing),
            "the mouse path's file is missing",
        ),
    ];
    let mut made = Vec::new();
    for (name, track, shown) in tracks {
        let program = app.core.library.handle.library().target(game);
        let op = create_in(program.expect("Game"), (), name, MousePath { track });
        let kind = ProgramEntityKind::MousePath;
        let path = commit_new_entity(&mut app.core, op, &Path::root(), game, kind);
        made.push((path.expect(name).path(game), shown));
    }
    app.refresh_derived();
    let mut harness = open_data_editor(app);
    for (path, shown) in made {
        harness.state_mut().apply(vec![Intent::Select(path)]);
        harness.run_steps(3);
        assert!(harness.has_label(shown), "{shown}");
    }
}
