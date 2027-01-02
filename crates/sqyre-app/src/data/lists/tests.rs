//! Tests of the Data Editor lists: program and entity rows, and what is selected.

use sqyre_domain::{
    kind, ActionKind, CoordRef, EntityKind, EntityName, Item, ItemRef, NameKey, ProgramEntityKind,
    TagFilter, TagName,
};
use sqyre_persist::{DataDir, InProgram, Op, Retained};
use sqyre_ui::{App, Intent, Path, Segment};

use crate::test_support::{
    app_with_macro, commit_atlas_game, commit_bound_program, commit_item, commit_program,
    commit_variant, data_view, edit_action, edit_data, fixture_app, form_action, macros_view,
    open_data_editor, problems_at, program_named, refuse_saves, saved_settings, search_palette,
    select_program, settings_view,
};
use crate::view::data::{program_path, DataSelection, DataTab, ProgramListRow};
use crate::view::PageKind;
use crate::SqyreApp;

#[test]
fn data_editor_new_program_and_tabs_render() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    assert_eq!(harness.state().page, PageKind::Data);
    for label in [
        "Search programs",
        "New programs",
        "Programs",
        "Items",
        "Points",
        "Search Areas",
        "Masks",
        "Atlases",
        "Overlay Buttons",
        "General",
    ] {
        assert!(
            harness.has_label(label) || harness.has_label_contains(label),
            "label {label} renders"
        );
    }
    // General was seeded and refresh selects the first program:
    // the Programs tab centre is its form.
    assert!(
        harness.has_label("Pick window"),
        "the running-program row leads the program form"
    );
    assert_eq!(
        harness.value_of_label("Pick window").as_deref(),
        Some("(none)"),
        "an unbound program names no running window"
    );
    harness.click_label("New programs");
    harness.run_steps(2);
    let state = harness.state();
    let programs = state.core.library.handle.library().programs();
    assert!(
        programs.contains(&NameKey::of("New Program")),
        "New in the search row made a program"
    );
    let name = data_view(harness.state_mut()).form.name.text;
    assert_eq!(
        *name, "New Program",
        "the new program is selected, its name in the row"
    );
}

/// An item's own icon stands for it in its picker option, its
/// palette jump and its Image Search row (`fields.md`): the
/// Original, not the first by name; a target naming a variant
/// shows that one.
#[test]
fn an_items_own_icon_leads_its_option_jump_and_target_row() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let bag = commit_item(&mut app, game, "Bag");
    commit_variant(&mut app, bag, "Original", b"original");
    commit_variant(&mut app, bag, "Gold", b"gold");
    let original = Some(&b"original"[..]);

    let items = app
        .core
        .cx
        .ref_options(EntityKind::Of(ProgramEntityKind::Item));
    assert_eq!(items[0].saved_icon.as_deref(), original);

    let rows = search_palette(&mut app, "Bag");
    let mut rows = rows.iter();
    let row = rows.find(|row| row.label == "Bag").expect("Bag's jump");
    assert_eq!(row.saved_icon.as_deref(), original);

    app.apply(vec![Intent::Select(Path::action(action_id))]);
    app.sync_forms();
    edit_action(&mut app, |action| match &mut action.kind {
        ActionKind::ImageSearch(search) => {
            search.targets = ["Game~Bag", "Game~Bag~Gold"].map(ItemRef::parse).to_vec();
        }
        other => panic!("expected Image Search, got {other:?}"),
    });
    app.sync_fields();
    let groups = app.core.cx.target_groups();
    let icons = groups[0].cells.iter().map(|(_, cell)| cell.variants.len());
    assert_eq!(
        icons.collect::<Vec<_>>(),
        [2, 1],
        "both icons, then the one"
    );
    let gold = &groups[0].cells[1].1;
    assert_eq!(gold.name, "Bag~Gold");
    assert_eq!(&*gold.variants[0], b"gold");
}

/// An items field's picker (`fields.md`): a click on a cell picks its
/// item, another drops it, and the grid stays open.
#[test]
fn the_items_picker_is_a_grid_that_toggles_and_stays_open() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    commit_item(&mut app, game, "Bag");
    commit_item(&mut app, game, "Rope");
    app.apply(vec![Intent::Select(Path::action(action_id))]);
    app.sync_forms();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    harness.click_nth_label("Items", 1);
    harness.run_steps(2);
    for (cell, picked) in [
        ("Game~Bag", &["Game~Bag"][..]),
        ("Game~Rope", &["Game~Bag", "Game~Rope"]),
        ("Game~Bag", &["Game~Rope"]),
    ] {
        harness.pointer_click_largest_label_containing(cell);
        harness.run_steps(2);
        let ActionKind::ImageSearch(search) = &form_action(harness.state_mut()).kind else {
            panic!("expected Image Search");
        };
        let picked: Vec<_> = picked.iter().map(|wire| ItemRef::parse(wire)).collect();
        assert_eq!(search.targets, picked, "after {cell}");
    }
}

/// The macro's own variables stand below the items of an items
/// field's picker: a click picks one, another drops it (`fields.md`).
#[test]
fn the_items_picker_offers_the_known_variables() {
    let (mut app, _dir, macro_id, action_id) = app_with_macro();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    for item in ["Bag", "Rope", "Sword", "Torch", "Gem", "Bow"] {
        commit_item(&mut app, game, item);
    }
    app.apply(vec![Intent::Select(Path::action(action_id))]);
    app.sync_forms();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    for name in ["loot", "count"] {
        crate::test_support::commit_variable(harness.state_mut(), macro_id, name);
    }
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    harness.open_picker("Items");
    harness.pointer_click_largest_label_containing("Game~Rope");
    harness.run_steps(2);
    harness.audit_shot("picker-items-variables");
    harness.type_into_label("Search Items", "loot");
    harness.run_steps(2);
    for held in [&["Game~Rope", "{loot}"][..], &["Game~Rope"]] {
        harness.pointer_click_largest_label_containing("{loot}");
        harness.run_steps(3);
        if held.len() == 2 {
            harness.audit_shot("picker-items-variable-found");
        }
        let ActionKind::ImageSearch(search) = &form_action(harness.state()).kind else {
            panic!("expected Image Search");
        };
        let wires: Vec<_> = search.targets.iter().map(ItemRef::to_wire).collect();
        assert_eq!(wires, held);
        assert!(harness.has_label("Search Items"), "the picker stays");
    }
}

/// A place is picked from its whole value, its picker having the macro's
/// variables below the places and "Not set" to empty it; a name that is
/// not there shows until another is picked (`fields.md`).
#[test]
fn a_place_is_picked_from_its_whole_value() {
    let (mut app, _dir, macro_id, action_id) = app_with_macro();
    crate::test_support::commit_variable(&mut app, macro_id, "spot");
    app.apply(vec![Intent::Select(Path::action(action_id))]);
    app.sync_forms();
    edit_action(&mut app, |action| {
        let ActionKind::ImageSearch(search) = &mut action.kind else {
            panic!("expected Image Search");
        };
        search.detection.search_area = CoordRef::parse("Game~Gone");
    });
    app.sync_fields();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert!(harness.draws_text("Game~Gone"), "what is not there shows");
    let area = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        let ActionKind::ImageSearch(search) = &form_action(harness.state()).kind else {
            panic!("expected Image Search");
        };
        search.detection.search_area.to_wire()
    };
    for (pick, wire) in [
        ("{spot}", "{spot}"),
        (
            "General~Monitor 1 Center Square",
            "General~Monitor 1 Center Square",
        ),
        ("Not set", ""),
    ] {
        harness.open_picker("Search area");
        // The list's tab of that name stands at its foot.
        let sections = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
            harness.label_rects("Variables").len() - 1
        };
        assert_eq!(sections(&harness), 1, "their own section");
        assert!(!harness.has_label("{foundX}"), "a number names no place");
        harness.audit_shot(&format!("picker-place-{pick}"));
        harness.click_label(pick);
        harness.run_steps(3);
        assert_eq!(area(&harness), wire);
        assert_eq!(sections(&harness), 0, "{pick}: it closed");
        let shown = if wire.is_empty() { "Not set" } else { wire };
        // Cut short where it does not fit.
        let value = |drawn: &str| {
            let start = drawn.trim_end_matches('\u{2026}');
            !start.is_empty() && shown.starts_with(start)
        };
        assert!(harness.draws_text_where(value), "{pick}: the value");
    }

    // With cells chosen it still opens on their search area.
    edit_action(harness.state_mut(), |action| {
        let ActionKind::ImageSearch(search) = &mut action.kind else {
            panic!("expected Image Search");
        };
        search.detection.search_area = CoordRef::parse("General~Monitor 1@1,1-1,1");
    });
    harness.state_mut().sync_fields();
    harness.run_steps(2);
    harness.open_picker("Search area");
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(3);
    assert_eq!(area(&harness), "General~Monitor 1");
}

/// What Sqyre sets while a macro runs is not in an items field's picker;
/// held, it is a chip that its menu removes (`fields.md`).
#[test]
fn the_items_picker_leaves_out_what_sqyre_sets() {
    let (mut app, _dir, macro_id, action_id) = app_with_macro();
    app.apply(vec![Intent::Select(Path::action(action_id))]);
    app.sync_forms();
    edit_action(&mut app, |action| {
        let ActionKind::ImageSearch(search) = &mut action.kind else {
            panic!("expected Image Search");
        };
        search.targets = vec![ItemRef::parse("{Cols}")];
    });
    app.sync_fields();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    harness.secondary_click_label("{Cols}");
    harness.run_steps(2);
    harness.click_label("Remove");
    harness.run_steps(2);
    let ActionKind::ImageSearch(search) = &form_action(harness.state()).kind else {
        panic!("expected Image Search");
    };
    assert!(search.targets.is_empty(), "its menu removed it");
    let offered = |harness: &sqyre_ui::test::Harness<_>| {
        ["{foundX}", "{Cols}", "{gold}", "{monitor1Width}"].map(|name| harness.has_label(name))
    };
    harness.open_picker("Items");
    harness.audit_shot("picker-items-own-variables");
    assert_eq!(offered(&harness), [false; 4]);
    crate::test_support::commit_variable(harness.state_mut(), macro_id, "gold");
    harness.run_steps(2);
    assert_eq!(offered(&harness), [false, false, true, false]);
}

/// An Image Search's form shows its items only as icons, and what has no
/// item as a chip; a click on either leaves it, and its menu removes it
/// (`fields.md`).
#[test]
fn a_targets_menu_removes_it_and_a_click_does_not() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    commit_item(&mut app, game, "Bag");
    app.apply(vec![Intent::Select(Path::action(action_id))]);
    app.sync_forms();
    edit_action(&mut app, |action| match &mut action.kind {
        ActionKind::ImageSearch(search) => {
            search.targets = ["Game~Bag", "{loot}", "Game~Gone"]
                .map(ItemRef::parse)
                .to_vec();
        }
        other => panic!("expected Image Search, got {other:?}"),
    });
    app.sync_fields();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let held = |harness: &sqyre_ui::test::Harness<_>| -> Vec<String> {
        let ActionKind::ImageSearch(search) = &form_action(harness.state()).kind else {
            panic!("expected Image Search");
        };
        search.targets.iter().map(ItemRef::to_wire).collect()
    };
    let mut left = vec!["Game~Bag", "{loot}", "Game~Gone"];
    for target in ["Bag", "{loot}", "Game~Gone"] {
        harness.click_label(target);
        harness.run_steps(2);
        assert_eq!(held(&harness), left, "after a click on {target}");
        harness.secondary_click_label(target);
        harness.run_steps(2);
        harness.click_label("Remove");
        harness.run_steps(2);
        left.remove(0);
        assert_eq!(held(&harness), left, "after Remove on {target}");
    }
}

/// Typing a tag filter offers the tags items have; picking one adds it
/// with the sign that was typed (`fields.md`).
#[test]
fn a_tag_filter_offers_the_items_tags() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    for (name, tag) in [("Bag", "rare"), ("Rope", "Rare"), ("Sword", "holy")] {
        let library = app.core.library.handle.library();
        let into = InProgram {
            program: library.target::<kind::Program>(game).expect("Game"),
            at: (),
            name: EntityName::<kind::Item>::new(name),
        };
        let item = Item {
            tags: vec![TagName::new(tag)],
            ..Item::default()
        };
        assert!(app
            .core
            .commit(vec![Op::create::<Item>(into, item)], &Path::root()));
    }
    app.refresh_derived();
    let items = EntityKind::Of(ProgramEntityKind::Item);
    assert_eq!(app.core.cx.known_tags(items), ["holy", "Rare"]);
    app.apply(vec![Intent::Select(Path::action(action_id))]);
    app.sync_forms();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    for key in "-ra".chars() {
        harness.type_into_text_box("Tags", &key.to_string());
        harness.run_steps(2);
    }
    harness.click_label("Rare");
    harness.run_steps(2);
    let ActionKind::ImageSearch(search) = &form_action(harness.state_mut()).kind else {
        panic!("expected Image Search");
    };
    assert_eq!(search.target_tags, [TagFilter::new("-rare")]);
}

/// The item grid (`lists.md`): a cell per item, whether or not
/// it has icons, and a click selects it.
#[test]
fn the_item_grid_shows_every_item_and_selects_by_click() {
    let (mut app, dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let icons = dir.path().join("data/images/icons/Game");
    std::fs::create_dir_all(&icons).expect("icons folder");
    for variant in ["Gold", "Original"] {
        std::fs::write(icons.join(format!("Bag~{variant}.png")), variant).expect("icon");
    }
    commit_item(&mut app, game, "Bag");
    commit_item(&mut app, game, "Rope");
    drop(app);
    let data = DataDir::at(dir.path().join("data"));
    let mut app = SqyreApp::load_headless(&data).expect("reloads");
    app.refresh_derived();
    let variants: Vec<Vec<&[u8]>> = app
        .core
        .library
        .images
        .iter()
        .filter(|(at, variants)| matches!(at, Segment::Item(_)) && !variants.is_empty())
        .map(|(_, variants)| variants.iter().map(|bytes| &bytes[..]).collect())
        .collect();
    assert_eq!(variants, [[&b"Gold"[..], &b"Original"[..]]]);
    let game = program_named(&app, "Game");
    select_program(&mut app, game);
    app.data.tab = DataTab::Items;
    app.refresh_derived();
    let mut harness = open_data_editor(app);
    assert!(harness.has_label("Bag"));
    harness.click_label("Rope");
    harness.run_steps(2);
    let state = harness.state();
    let Some(DataSelection::Item(id)) = state.data.selection.entity else {
        panic!("an item is selected");
    };
    let library = state.core.library.handle.library();
    let (_, program) = library.programs().by_id(game).expect("Game");
    assert_eq!(program.items.by_id(id).expect("item").0.as_str(), "Rope");
}

/// The closed form's strip has the selected item's saved image, or the
/// Items tab's icon when it has none (`layout.md`).
#[test]
fn the_forms_strip_has_the_selected_items_image() {
    use sqyre_ui::{SideView, StripPicture};

    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let bag = commit_item(&mut app, game, "Bag");
    let rope = commit_item(&mut app, game, "Rope");
    let image: std::sync::Arc<[u8]> = std::sync::Arc::from(&b"Bag"[..]);
    let mut harness = open_data_editor(app);
    let mut picture = |id| {
        let app = harness.state_mut();
        let item = DataSelection::Item(id).path(game);
        app.apply(vec![
            Intent::Select(DataTab::Items.path()),
            Intent::Select(item),
        ]);
        harness.run_steps(2);
        let app = harness.state_mut();
        let images = [(Segment::Item(bag), [image.clone()].into_iter().collect())].into();
        let gate = app.gate();
        let page = app.data.page_view(&app.core, &images, &gate, None);
        page.form.strip()
    };
    assert_eq!(picture(bag), StripPicture::Saved(image.clone()));
    assert_eq!(picture(rope), StripPicture::Icon(DataTab::Items.icon()));
}

/// Empty space of the item grid unselects the item; the program stays
/// (`lists.md`).
#[test]
fn a_click_on_empty_space_unselects_the_item() {
    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    commit_item(&mut app, game, "Bag");
    select_program(&mut app, game);
    app.data.tab = DataTab::Items;
    app.refresh_derived();
    let mut harness = open_data_editor(app);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Items");
    harness.run_steps(2);
    harness.click_label("Bag");
    harness.run_steps(2);
    assert!(harness.state().data.entity().is_some());
    crate::test_support::use_middle(&mut harness);
    let [left, _, right, bottom] = harness.label_rect("Bag").expect("Bag");
    harness.click_at([(left + right) / 2.0, bottom + 48.0]);
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(state.data.entity(), None);
    assert_eq!(state.data.selection.program, Some(game));
}

#[test]
fn the_saved_program_icon_reaches_the_program_list_row() {
    let (mut app, dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let icons = dir.path().join("data/images/process");
    std::fs::create_dir_all(&icons).expect("icons folder");
    std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
    app.refresh_derived();
    let mut harness = open_data_editor(app);
    let state = harness.state();
    assert_eq!(
        state.core.cx.program_icon(&NameKey::of("game")).as_deref(),
        Some(&b"icon-bytes"[..]),
        "the list row's icon lookup answers by key"
    );
    assert!(
        harness.has_label("Game"),
        "the row keeps its accessible name"
    );
    harness.click_label("Game");
    harness.run_steps(2);
    assert_eq!(harness.state().data.selection.program, Some(game));
}

/// The search offers every order the items have, and the settings hold the
/// one choice (`lists.md`).
#[test]
fn the_items_sort_every_way_and_share_the_settings_choice() {
    use sqyre_domain::CatalogItemSort;
    let (mut app, _dir) = fixture_app();
    let program = commit_program(&mut app, "Game");
    commit_item(&mut app, program, "Apple");
    let library = app.core.library.handle.library();
    let at = InProgram {
        program: library
            .target::<kind::Program>(program)
            .expect("the program"),
        at: (),
        name: EntityName::<kind::Item>::new("Bag"),
    };
    let bag = Item {
        rows: sqyre_domain::GridSize::new(std::num::NonZeroU32::MIN.saturating_add(2)),
        ..Item::default()
    };
    assert!(app
        .core
        .commit(vec![Op::create::<Item>(at, bag)], &Path::root()));
    app.data.selection.program = Some(program);
    app.refresh_derived();
    let mut harness = open_data_editor(app);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Items");
    harness.run_steps(2);
    let labels = |app: &mut crate::SqyreApp| -> Vec<String> {
        let rows = data_view(app).lists.entities.iter();
        rows.map(|row| row.label.clone()).collect()
    };
    assert_eq!(labels(harness.state_mut()), ["Apple", "Bag"]);
    harness.click_label("Sort items: Name A→Z");
    harness.run_steps(3);
    for sort in CatalogItemSort::ALL {
        assert!(harness.has_label(sort.label()), "{sort:?}");
    }
    harness.audit_shot("sort-items");
    harness.click_label("Larger footprint");
    harness.run_steps(3);
    assert_eq!(labels(harness.state_mut()), ["Bag", "Apple"]);
    let saved = saved_settings(harness.state()).ui.data_editor_items_sort;
    assert_eq!(saved.effective(), CatalogItemSort::FootprintLarge);

    let settings = &mut harness.state_mut().core.settings.value;
    settings.ui.data_editor_items_sort = Retained::Known(CatalogItemSort::Tags);
    harness.state_mut().apply(vec![]);
    harness.run_steps(2);
    assert!(harness.has_label("Sort items: Tags"));
    assert_eq!(labels(harness.state_mut()), ["Apple", "Bag"]);
}

#[test]
fn items_that_tie_in_the_chosen_order_are_in_name_order_whatever_their_case() {
    use sqyre_domain::CatalogItemSort::{FootprintLarge, FootprintSmall, NameAsc, NameDesc, Tags};
    let (mut app, _dir) = fixture_app();
    let program = commit_program(&mut app, "Game");
    for name in ["Zebra", "apple", "Mango"] {
        commit_item(&mut app, program, name);
    }
    app.data.selection.program = Some(program);
    app.data.tab = DataTab::Items;
    for (sort, expected) in [
        (NameAsc, ["apple", "Mango", "Zebra"]),
        (NameDesc, ["Zebra", "Mango", "apple"]),
        (FootprintLarge, ["apple", "Mango", "Zebra"]),
        (FootprintSmall, ["apple", "Mango", "Zebra"]),
        (Tags, ["apple", "Mango", "Zebra"]),
    ] {
        app.core.settings.value.ui.data_editor_items_sort = Retained::Known(sort);
        app.data.follow_settings(&app.core);
        app.data.rebuild_entities(&app.core);
        let shown: Vec<&str> = app
            .data
            .lists
            .open
            .entities
            .iter()
            .map(|row| row.label.as_str())
            .collect();
        assert_eq!(shown, expected, "{sort}");
    }
}

/// A line stands after Programs, after Masks and before Screen Cap, and
/// between no other two editor tabs (`shell.md`).
#[test]
fn separators_part_the_editor_tabs_by_group() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    // All of them fit in a panel this wide, in one row.
    harness.drag(false, [200.0, 400.0], [420.0, 400.0]);
    harness.run_steps(2);
    // The tabs stand at the foot, below anything else of their name.
    let tab_rect = |tab: &DataTab| {
        let rects = harness.label_rects(tab.label()).into_iter();
        rects
            .max_by(|a, b| a[1].total_cmp(&b[1]))
            .expect("the tab renders")
    };
    // A separator stands one gap under its tab.
    let gap = sqyre_theme::Theme::brand().space(sqyre_theme::Space::Sm);
    let parted: Vec<(DataTab, DataTab)> = DataTab::ALL
        .windows(2)
        .filter(|pair| {
            let before = tab_rect(&pair[0]);
            let lines = harness.lines_along(before);
            lines.iter().any(|y| (y - before[3] - gap).abs() <= 1.0)
        })
        .map(|pair| (pair[0], pair[1]))
        .collect();
    assert_eq!(
        parted,
        [
            (DataTab::Programs, DataTab::Items),
            (DataTab::Masks, DataTab::Points),
            (DataTab::OverlayButtons, DataTab::ScreenCap),
        ]
    );
}

/// The Data Editor in a window too low for all its tabs, which then scroll in
/// half of the left bar.
fn low_data_editor() -> (sqyre_ui::test::Harness<SqyreApp>, tempfile::TempDir) {
    let (app, dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 320.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(30);
    (harness, dir)
}

/// The editor tabs stand one under the other at the left bar's foot alone,
/// the program's Save in the middle's. One opens its tab (`shell.md`).
#[test]
fn the_editor_tabs_stand_in_the_bars_foot() {
    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    harness.run_steps(6);
    harness.audit_shot("data-editor-bar");
    let save = harness.label_rect("Save program").expect("Save");
    let tabs: Vec<[f32; 4]> = DataTab::ALL
        .iter()
        .map(|tab| {
            let rects = harness.label_rects(tab.label());
            assert_eq!(rects.len(), 1, "{tab:?} is in one foot: {rects:?}");
            rects[0]
        })
        .collect();
    assert!(tabs.is_sorted_by(|a, b| a[3] <= b[1]), "{tabs:?}");
    assert!(tabs.iter().all(|tab| tab[2] < save[0]), "{tabs:?}");
    let last = tabs.last().expect("tabs");
    assert!(last[3] > 780.0, "at the window's bottom: {last:?}");
    harness.click_label(DataTab::Masks.label());
    harness.run_steps(2);
    assert_eq!(harness.state().data.tab, DataTab::Masks);
}

/// Every program's icon is on the bar and selects it; the magnifier opens
/// the list of them by name, whose search finds one. A pick closes it and
/// ends the search (`layout.md`).
#[test]
fn programs_are_picked_by_icon_or_by_name() {
    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let mine = commit_bound_program(&mut app, "Mine", "/games/mine", "Mine");
    let mut harness = open_data_editor(app);
    let selected =
        |harness: &sqyre_ui::test::Harness<SqyreApp>| harness.state().data.scope().program_id();
    harness.click_label("Game");
    harness.run_steps(3);
    assert_eq!(selected(&harness), Some(game));
    assert!(!harness.draws_text("Mine"), "icons alone");

    harness.click_label("All programs");
    harness.run_steps(4);
    harness.audit_shot("data-editor-submenu");
    assert!(harness.draws_text("Mine"), "by name");
    harness.type_text("mine");
    harness.run_steps(3);
    crate::test_support::click_listed(&mut harness, "Mine");
    harness.run_steps(4);
    assert_eq!(selected(&harness), Some(mine));
    assert_eq!(harness.state().submenu, None);
    assert!(harness.has_label("Game"), "the search ended");
}

/// The mouse wheel over the editor tabs brings the last one into a bar too
/// low for all (`shell.md`).
#[test]
fn the_editor_tabs_scroll_in_a_low_bar() {
    let (mut harness, _dir) = low_data_editor();
    let last = harness.label_rect("Match Check").expect("the tab renders");
    assert!(last[3] > 320.0, "{last:?} is under the window");
    harness.wheel_largest_label_containing("Items", -400.0);
    let last = harness.label_rect("Match Check").expect("the tab renders");
    assert!(last[3] <= 320.0, "{last:?} is in view");
    harness.audit_shot("data-editor-tabs-scrolled");
    harness.click_label("Match Check");
    harness.run_steps(2);
    assert_eq!(harness.state().data.tab, DataTab::MatchCheck);
}

/// Dragging with the mouse scrolls whatever scrolls, a form and a row of
/// tabs too (layout.md).
#[test]
fn the_mouse_drags_a_form_and_the_tabs() {
    let (app, _dir, _macro_id, _find) = crate::test_support::app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 420.0]);
    harness.run_steps(3);
    crate::test_support::show_right(&mut harness);
    // Long enough to scroll.
    harness.open_advanced();
    let [_, top, right, _] = harness.label_rect("Area").expect("a section");
    harness.drag(false, [right + 40.0, top], [right + 40.0, top - 100.0]);
    let [_, now, _, _] = harness.label_rect("Area").expect("a section");
    assert!((80.0..=100.0).contains(&(top - now)), "from {top} to {now}");

    // Low enough that the tabs do not all fit.
    let (mut harness, _dir) = low_data_editor();
    let [left, top, right, bottom] = harness.label_rect("Items").expect("a tab");
    let from = [(left + right) / 2.0, (top + bottom) / 2.0];
    let tab = harness.state().data.tab;
    harness.drag(false, from, [from[0], from[1] - 20.0]);
    let [_, now, _, _] = harness.label_rect("Items").expect("a tab");
    assert!((10.0..=30.0).contains(&(top - now)), "from {top} to {now}");
    assert_eq!(harness.state().data.tab, tab, "a drag opens no tab");
}

/// A tab opened from elsewhere scrolls into view once; the tabs then
/// stay where the mouse wheel turns them (`shell.md`).
#[test]
fn the_open_editor_tab_scrolls_into_view_once() {
    let (mut harness, _dir) = low_data_editor();
    let start = harness.label_rect("Items").expect("renders")[1];
    harness.state_mut().data.tab = DataTab::MatchCheck;
    harness.run_steps(30);
    let last = harness.label_rect("Match Check").expect("the tab renders");
    assert!(last[3] <= 320.0, "{last:?} is in view");
    harness.wheel_largest_label_containing("Overlay Buttons", 400.0);
    harness.run_steps(30);
    let turned = harness.label_rect("Items").expect("renders")[1];
    assert_eq!(turned, start, "they stay turned back to their start");
}

/// The Data Editor audit scene: an entity list over
/// the tabs centre, an entity form right.
#[test]
fn audit_scene_data_editor_screenshot() {
    let (app, _dir) = fixture_app();
    let mut harness = open_data_editor(app);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Search Areas");
    harness.run_steps(2);
    assert!(harness.has_label("Data Editor"), "the page tab renders");
    assert!(
        harness.has_label_contains("Monitor 1 Center Square"),
        "General's seeded search area lists"
    );
    crate::test_support::show_right(&mut harness);
    assert!(
        !harness.rects_containing("Select a search area").is_empty()
            || harness.has_label_contains("Select a search area"),
        "the right panel prompts for a selection"
    );
    harness.audit_shot("data-editor");
}

#[test]
fn palette_and_ref_options_carry_the_saved_program_icon() {
    let (mut app, dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let _item = commit_item(&mut app, game, "Bag");
    let icons = dir.path().join("data/images/process");
    std::fs::create_dir_all(&icons).expect("icons folder");
    std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
    app.refresh_derived();
    let programs = app.core.cx.ref_options(EntityKind::Program);
    let game_option = programs
        .iter()
        .find(|option| option.wire == "Game")
        .expect("Game's program option");
    assert_eq!(
        game_option.saved_icon.as_deref(),
        Some(&b"icon-bytes"[..]),
        "the program option carries Game's icon"
    );
    let items = app
        .core
        .cx
        .ref_options(EntityKind::Of(ProgramEntityKind::Item));
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].wire, "Game~Bag");
    assert_eq!(
        items[0].saved_icon.as_deref(),
        Some(&b"icon-bytes"[..]),
        "the item option carries its program's icon"
    );
    assert_eq!(items[0].images.len(), 1);
    assert_eq!(
        items[0].images[0].as_ref(),
        &b"icon-bytes"[..],
        "the item option's images are that icon too"
    );
    let row = search_palette(&mut app, "Game")
        .into_iter()
        .find(|row| row.label == "Game")
        .expect("the program jump row");
    assert_eq!(
        row.saved_icon.as_deref(),
        Some(&b"icon-bytes"[..]),
        "the palette's program row carries the icon"
    );
    assert!(
        row.icon_only,
        "the palette's program jump is that icon alone"
    );
    select_program(&mut app, game);
    app.data.tab = DataTab::Items;
    app.refresh_derived();
    let bag = app
        .data
        .lists
        .open
        .entity_suggestions
        .iter()
        .find(|option| option.wire == "Bag")
        .expect("Bag's search suggestion");
    assert_eq!(
        bag.saved_icon.as_deref(),
        Some(&b"icon-bytes"[..]),
        "the item suggestion carries its program's icon"
    );
    assert_eq!(bag.images.len(), 1);
    assert_eq!(
        bag.images[0].as_ref(),
        &b"icon-bytes"[..],
        "the item suggestion's images are that icon too"
    );
    assert!(bag.icon_only, "the item suggestion is that icon alone");
}

#[test]
fn programs_with_nothing_on_the_tab_are_listed_or_not_as_the_setting_says() {
    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "", "");
    let _item = commit_item(&mut app, game, "Bag");
    let _quest = commit_bound_program(&mut app, "Quest", "", "");
    let listed = |app: &SqyreApp| -> Vec<String> {
        let names = app.data.lists.open.programs.iter().map(|row| match row {
            ProgramListRow::Loaded { name, .. } | ProgramListRow::Broken { name, .. } => {
                name.clone()
            }
        });
        names
            .filter(|name| name == "Game" || name == "Quest")
            .collect()
    };
    app.page = PageKind::Data;
    app.select(&program_path(game));
    app.select(&DataTab::Items.path());
    assert_eq!(listed(&app), ["Game"], "Quest is not, to begin with");
    app.core.settings.value.ui.show_empty_program_headers = true;
    app.apply(Vec::new());
    assert_eq!(listed(&app), ["Game", "Quest"]);
    app.core.settings.value.ui.show_empty_program_headers = false;
    app.apply(Vec::new());
    app.data.lists.program_query = "que".to_string();
    app.data.rebuild_programs(&app.core);
    assert_eq!(listed(&app), ["Quest"], "a search finds it");
    app.data.lists.program_query.clear();
    app.select(&DataTab::Masks.path());
    assert_eq!(listed(&app), ["Game"], "the selected one stays");
    app.select(&DataTab::Programs.path());
    assert_eq!(listed(&app), ["Game", "Quest"]);
}

/// The Temporary program is no program of the user's, so the Data Editor
/// never lists it (`recording-input.md`).
#[test]
fn the_temporary_program_is_not_listed() {
    let (mut app, _dir) = fixture_app();
    app.core.settings.value.ui.show_empty_program_headers = true;
    let _temporary = program_named(&app, sqyre_domain::TEMPORARY_PROGRAM);
    for query in ["", "temp"] {
        app.data.lists.program_query = query.to_string();
        app.data.rebuild_programs(&app.core);
        let mut rows = app.data.lists.open.programs.iter();
        assert!(
            !rows.any(
                |row| matches!(row, ProgramListRow::Loaded { name, .. } if name == "temporary")
            ),
            "searching for {query:?}"
        );
        let suggested = &app.data.lists.open.program_names;
        assert!(!suggested.iter().any(|name| name == "temporary"));
    }
}

#[test]
fn a_program_row_shows_how_much_of_the_tab_it_holds() {
    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "", "");
    let _bag = commit_item(&mut app, game, "Bag");
    let _rope = commit_item(&mut app, game, "Rope");
    select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    assert!(harness.has_label("Game"), "no count on Programs");
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Items");
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    assert!(harness.has_label("Game (2)"));
    harness.state_mut().data.lists.entity_queries[0] = "bag".to_string();
    harness.state_mut().apply(Vec::new());
    harness.run_steps(2);
    assert!(harness.has_label("Game (2)"), "a search does not change it");
    let _lamp = commit_item(harness.state_mut(), game, "Lamp");
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    assert!(harness.has_label("Game (3)"), "a new item does");
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Masks");
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    assert!(harness.has_label("Game (0)"));
}

/// Programs has how many programs it lists, and each entity tab how much
/// of the selected program, whichever tab is open and whatever is searched.
/// The tools have none (`shell.md`).
#[test]
fn the_editor_tabs_count_what_the_selected_program_has() {
    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "", "");
    for name in ["Bag", "Rope", "Lamp"] {
        let _item = commit_item(&mut app, game, name);
    }
    let counts = |app: &SqyreApp| app.data.lists.open.tab_counts.clone();
    let of = |items| {
        [
            (DataTab::Programs, 2),
            (DataTab::Items, items),
            (DataTab::Masks, 0),
            (DataTab::Points, 0),
            (DataTab::SearchAreas, 0),
            (DataTab::MousePaths, 0),
            (DataTab::Atlases, 0),
            (DataTab::OverlayButtons, 0),
        ]
    };
    select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    assert_eq!(counts(harness.state()), of(3), "on Programs too");
    assert!(harness.draws_text("2"), "Programs in its bubble");
    assert!(harness.draws_text("3"), "Items in its bubble");
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Items");
    harness.state_mut().data.lists.entity_queries[0] = "bag".to_string();
    harness.state_mut().apply(Vec::new());
    harness.run_steps(2);
    assert_eq!(counts(harness.state()), of(3), "a search changes none");
    let _flask = commit_item(harness.state_mut(), game, "Flask");
    harness.run_steps(2);
    assert_eq!(counts(harness.state()), of(4), "a new item does");
    harness.audit_shot("data-editor-tab-counts");
}

/// A row that has a problem is marked (`lists.md`), and stays marked while
/// the list is searched or sorted.
#[test]
fn searching_a_list_keeps_the_problem_marks_of_its_rows() {
    use crate::data::draft::DataDraft;
    let (mut app, _dir) = fixture_app();
    let (game, _, close, _) = commit_atlas_game(&mut app);
    select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Points");
    harness.run_steps(2);
    harness.click_label("Close");
    harness.run_steps(2);
    edit_data(harness.state_mut(), |draft| match draft {
        DataDraft::Point(open) => open.draft.value.x = sqyre_domain::ScalarValue::Int(7),
        other => panic!("a {}", other.noun()),
    });
    let _refused = refuse_saves(harness.state());
    harness.run_steps(1);
    harness.click_button_label("Save point");
    harness.run_steps(2);
    let path = DataSelection::Point(close).path(game);
    assert_eq!(problems_at(harness.state(), &path).len(), 1);
    let on_game = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| {
        let rows = data_view(harness.state_mut()).lists.programs.programs;
        rows.iter().any(
            |row| matches!(row, ProgramListRow::Loaded { id, problem: Some(_), .. } if *id == game),
        )
    };
    // Whether a mark stands in the row of Close.
    let marked = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        let row = harness.label_rect("Close").expect("the row of Close");
        let marks = harness.rects_containing("Error: ");
        marks.iter().any(|mark| {
            let middle = (mark[1] + mark[3]) / 2.0;
            mark[0] >= row[0] && row[1] <= middle && middle <= row[3]
        })
    };
    assert!(marked(&harness), "the refused save marks the row");
    harness.type_into_text_box("Search points", "close");
    harness.run_steps(3);
    assert_eq!(
        problems_at(harness.state(), &path).len(),
        1,
        "the problem is still there"
    );
    assert!(marked(&harness), "and its row is still marked");
    assert!(on_game(&mut harness), "and so is its program's");
    harness.type_into_text_box("Search points", "nothing like it");
    harness.run_steps(3);
    assert!(on_game(&mut harness), "also when the point's row is hidden");
}

/// What each page's search suggests comes from its whole list, however it
/// is filtered (`lists.md`).
#[test]
fn each_search_suggests_the_names_of_its_whole_list() {
    use sqyre_ports::ActionLogger as _;
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    let (game, ..) = commit_atlas_game(&mut app);
    select_program(&mut app, game);
    app.apply(vec![Intent::Select(DataTab::Points.path())]);

    let list = macros_view(&mut app).list;
    *list.query = "zzz".into();
    app.macros.rebuild_list(&app.core.library);
    assert_eq!(macros_view(&mut app).list.names, ["Farm"]);

    let page = data_view(&mut app);
    *page.lists.programs.query = "zzz".into();
    *page.lists.query = "zzz".into();
    app.data.rebuild_programs(&app.core);
    app.data.rebuild_entities(&app.core);
    let page = data_view(&mut app);
    let program_names: Vec<_> = page
        .lists
        .programs
        .suggestions
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(program_names, ["Game", "General"]);
    assert!(page.lists.entities.is_empty(), "filtered out");
    let entity_names: Vec<_> = page
        .lists
        .suggestions
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(entity_names, ["Close"]);

    let settings = settings_view(&mut app).names;
    for name in ["Appearance", "Panic key", "Image Search", "Density"] {
        assert!(settings.iter().any(|held| held == name), "{name}");
    }

    for _ in 0..2 {
        let entry = sqyre_ports::LogEntry::Text("Found it".into());
        app.core.platform.shared.log.log(action_id, entry);
    }
    app.logs.open(action_id);
    app.logs.sync(&app.core);
    *app.logs.view().expect("open").1.query = "zzz".into();
    app.logs.sync(&app.core);
    assert_eq!(app.logs.view().expect("open").1.names, ["Found it"]);
}

/// An overlay button's row leads with the button as the overlay paints
/// it, at the one icon size; a row of another kind has no such icon
/// (`lists.md`).
#[test]
fn an_overlay_buttons_row_leads_with_its_face() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    crate::test_support::tagged_macro(&mut app, "Farm", &[]);
    let _farm = crate::test_support::commit_overlay_button(&mut app, game, "Farm");
    let _round = crate::test_support::commit_mask(&mut app, game, "Round", Default::default());
    select_program(&mut app, game);
    app.select(&DataTab::OverlayButtons.path());
    let side = (sqyre_theme::Size::Icon.points() * crate::placement::ui_scale(&app.core)).round();
    let rows = &app.data.lists.open.entities;
    assert_eq!(rows.len(), 1);
    let face = rows[0]
        .icon
        .as_ref()
        .expect("Farm's row leads with its face");
    assert_eq!((face.width, face.height), (side as u32, side as u32));
    let drawn = sqyre_overlay::button_icon(
        &sqyre_domain::OverlayButton::default(),
        side as u32,
        &sqyre_theme::Palette::brand().parts,
    );
    assert_eq!(*face, drawn, "as the overlay paints it");
    app.select(&DataTab::Masks.path());
    let rows = &app.data.lists.open.entities;
    assert_eq!(rows.len(), 1);
    assert!(rows[0].icon.is_none(), "a mask's row has none");
    let mut harness = open_data_editor(app);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    assert!(harness.has_label("Farm"));
    harness.audit_shot("data-editor-overlay-buttons");
}
