//! Tests of the Data Editor tools: Screen Cap and Match Check.

use std::sync::Arc;

use sqyre_domain::NameKey;
use sqyre_ports::test_support::ScriptedSearch;
use sqyre_ports::{Hit, TemplateSearch};
use sqyre_ui::test::Harness;
use sqyre_ui::{Path, Segment};

use super::*;
use crate::test_support::{
    commit_item, commit_mask, commit_program, commit_variant, fixture_app, open_data_editor,
    program_named, select_program, settle, wait_for, ONE_PIXEL_PNG,
};
use crate::view::PageKind;
use crate::SqyreApp;

/// Screen Cap with a 100 x 50 area picked on the screen and taken.
fn with_a_shot() -> (Harness<SqyreApp>, tempfile::TempDir) {
    let (mut app, dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Screen Cap");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    harness.click_button_label("Pick two corners on the screen");
    harness.run_steps(2);
    let click = &harness.state().core.platform.bridges.screen_click;
    assert!(click.is_armed(), "the pick is armed");
    click.left_press_at(10, 20);
    click.left_press_at(110, 70);
    harness.run_steps(2);
    settle(&mut harness, "the picture", |app| {
        app.data.tools.cap.shot.is_some()
    });
    (harness, dir)
}

fn item_count(app: &SqyreApp) -> usize {
    let library = app.core.library.handle.library();
    let programs = library.programs().iter();
    programs.map(|(_, program)| program.items.len()).sum()
}

#[test]
fn a_picked_area_is_selected_and_its_picture_shown() {
    let (harness, _dir) = with_a_shot();
    assert!(harness.has_label("Picture name"), "its name can be typed");
    let app = harness.state();
    assert_eq!(app.data.tab, DataTab::ScreenCap, "the tab stays");
    assert_eq!(app.data.tools.cap.name, "Rec001");
    let shot = app.data.tools.cap.shot.as_ref().expect("a picture");
    let image = image::load_from_memory(&shot.png).expect("a PNG");
    assert_eq!((image.width(), image.height()), (100, 50));
    assert!(app.data.edited().is_none(), "a tool edits no search area");
    assert!(harness.has_label("Search area picture"));
}

/// Take again is over the picture's top right corner while there is one,
/// and in the panel's foot while there is none (`data-editor-forms.md`).
#[test]
fn take_again_lies_over_the_picture_and_stays_without_one() {
    let (mut harness, _dir) = with_a_shot();
    harness.run_steps(2);
    let picture = harness.label_rect("Search area picture").expect("shown");
    // One button, and it is over the picture.
    let button = harness.label_rect("Take again").expect("one button");
    assert!(button[0] > (picture[0] + picture[2]) / 2.0, "{button:?}");
    assert!(button[2] <= picture[2] && button[1] >= picture[1]);
    harness.audit_shot("screen-cap-picture");
    harness.click_button_label("Take again");
    harness.run_steps(1);
    settle(&mut harness, "another picture", |app| {
        app.data.tools.cap.working().is_none()
    });

    // A take that failed leaves no picture, and the foot's button.
    let cap = &mut harness.state_mut().data.tools.cap;
    cap.shot = None;
    cap.said = "Taking the picture failed".into();
    harness.run_steps(2);
    assert!(!harness.has_label("Search area picture"));
    harness.click_button_label("Take again");
    harness.run_steps(1);
    settle(&mut harness, "the retry", |app| {
        app.data.tools.cap.shot.is_some()
    });
}

#[test]
fn a_picture_is_saved_beside_the_data() {
    let (mut harness, _dir) = with_a_shot();
    harness.click_button_label("Save picture");
    harness.run_steps(1);
    settle(&mut harness, "the save", |app| {
        !app.data.tools.cap.said.is_empty()
    });
    let app = harness.state();
    let folder = app.core.library.data_dir.screen_caps();
    let files: Vec<_> = std::fs::read_dir(folder).expect("the folder").collect();
    let [Ok(file)] = files.as_slice() else {
        panic!("one picture, got {files:?}");
    };
    assert!(file.file_name().to_string_lossy().ends_with("_Rec001.png"));
    assert!(app.data.tools.cap.said.starts_with("Saved "));
}

#[test]
fn an_item_made_of_a_picture_is_one_undo_step() {
    let (mut harness, _dir) = with_a_shot();
    let before = item_count(harness.state());
    harness.click_button_label("New item from picture");
    harness.run_steps(2);
    let app = harness.state();
    assert_eq!(item_count(app), before + 1);
    assert_eq!(app.data.tools.cap.said, "Made the item Rec001");
    let library = app.core.library.handle.library();
    let (_, program) = library
        .programs()
        .by_id(program_named(app, "Game"))
        .expect("the program selected before the pick");
    let id = program
        .items
        .id(&NameKey::of("Rec001"))
        .expect("the new item");
    let variants = library.variants(id).expect("its icons");
    let names: Vec<_> = variants
        .entries()
        .map(|(_, name, ())| name.as_str())
        .collect();
    assert_eq!(names, ["Original"]);
    harness.state_mut().core.undo();
    harness.run_steps(1);
    assert_eq!(
        item_count(harness.state()),
        before,
        "one undo takes it back"
    );
}

/// The Temporary program the picked area is in is not listed, so nothing
/// new goes there (`data-editor-forms.md`).
#[test]
fn a_new_entity_after_a_pick_goes_in_the_program_selected_before() {
    let (mut harness, _dir) = with_a_shot();
    let app = harness.state_mut();
    let game = program_named(app, "Game");
    app.data.show_tab(&app.core, DataTab::SearchAreas);
    assert!(app.data.selection.entity.is_some(), "the area stays");
    app.data.new_entity(&mut app.core, &Path::root());
    assert_eq!(app.data.selection.program, Some(game), "a search area");

    let (mut harness, _dir) = with_a_shot();
    let app = harness.state_mut();
    let game = program_named(app, "Game");
    app.data.show_tab(&app.core, DataTab::Items);
    assert_eq!(app.data.selection.program, Some(game), "another tab");

    let (mut harness, _dir) = with_a_shot();
    let game = program_named(harness.state(), "Game");
    harness.state_mut().core.undo();
    harness.run_steps(1);
    let selected = &harness.state().data.selection;
    assert_eq!((selected.program, selected.entity), (Some(game), None));
}

#[test]
fn a_tool_lists_without_new_or_row_changes() {
    let (mut harness, _dir) = with_a_shot();
    assert!(!harness.has_label("New Search Area"));
    let app = harness.state_mut();
    let path = app
        .data
        .selection
        .entity
        .zip(app.data.selection.program)
        .map(|(selection, program)| selection.path(program))
        .expect("a selection");
    assert!(!app.command_enabled(&path, sqyre_ui::Command::Delete));
    assert!(!app.command_enabled(&path, sqyre_ui::Command::Rename));
}

/// Match Check on item Ore of Game, with `answers` to its searches, and a
/// search area to look in.
fn matching(
    answers: Vec<Result<SearchOutput, SearchError>>,
) -> (SqyreApp, Arc<ScriptedSearch>, tempfile::TempDir) {
    let (mut app, dir) = fixture_app();
    let game = commit_program(&mut app, "Mine");
    let ore = commit_item(&mut app, game, "Ore");
    commit_variant(&mut app, ore, "Original", &ONE_PIXEL_PNG);
    let px = |edge| sqyre_domain::ScalarValue::Int(edge);
    let side = |length| std::num::NonZeroU32::new(length).expect("not zero");
    let vein = sqyre_domain::SearchArea {
        left_x: px(10),
        top_y: px(20),
        right_x: px(110),
        bottom_y: px(70),
        ..Default::default()
    };
    let place = InProgram {
        program: app
            .core
            .library
            .handle
            .library()
            .target(game)
            .expect("Mine"),
        at: sqyre_domain::Resolution::new(side(1920), side(1080)),
        name: EntityName::<kind::SearchArea>::new("Vein"),
    };
    assert!(app
        .core
        .commit(vec![Op::create(place, vein)], &Path::root()));
    let search = Arc::new(ScriptedSearch::new(answers));
    app.core.platform.adapters.templates = search.clone() as Arc<dyn TemplateSearch>;
    app.show_page(PageKind::Data);
    select_program(&mut app, game);
    app.select(&DataTab::MatchCheck.path());
    app.select(&DataSelection::Item(ore).path(game));
    app.refresh_derived();
    app.data.tools.check.area = "Mine~Vein".into();
    (app, search, dir)
}

/// Let the tool on show look, as a frame does.
fn run_tools(app: &mut SqyreApp) {
    let (gate, showing) = (app.gate(), app.showing(PageKind::Data));
    app.data.run_tools(&app.core, &gate, showing);
}

/// Let the tools run until a check has come to something.
fn check(app: &mut SqyreApp) {
    run_tools(app);
    wait_for(app, "a check", |app| {
        app.data.tools.poll(&app.core, &app.data.selection);
        app.data.tools.check.running.is_none()
    });
}

fn one_hit() -> SearchOutput {
    SearchOutput {
        hits: vec![Hit {
            x: 3,
            y: 4,
            score: 0.99,
        }],
        ..ScriptedSearch::nothing()
    }
}

#[test]
fn match_check_looks_again_and_again_until_held() {
    let (mut app, search, _dir) = matching(vec![Ok(one_hit()), Ok(ScriptedSearch::nothing())]);
    assert_eq!(app.data.tab, DataTab::MatchCheck, "an item keeps the tab");
    check(&mut app);
    let checked = app.data.tools.check.checked.as_ref().expect("a result");
    assert_eq!(checked.output.hits.len(), 1);
    assert_eq!(checked.region.width(), 100);
    check(&mut app);
    assert_eq!(search.asked().len(), 2, "looked again");

    app.data.tools.check.paused = true;
    run_tools(&mut app);
    assert!(
        app.data.tools.check.running.is_none(),
        "held: nothing to look at"
    );
    app.data.tools.check.settings.blur = 2;
    check(&mut app);
    assert_eq!(
        search.asked().len(),
        3,
        "a new setting, on the held picture"
    );
}

#[test]
fn match_check_says_only_of_its_first_look_that_it_is_under_way() {
    let (mut app, _search, _dir) = matching(vec![Ok(one_hit()); 2]);
    run_tools(&mut app);
    assert!(app.data.tools.check.first_look());
    check(&mut app);
    run_tools(&mut app);
    assert!(app.data.tools.check.running.is_some(), "looks again");
    assert!(!app.data.tools.check.first_look());
}

#[test]
fn screen_cap_says_what_is_under_way() {
    let (mut harness, _dir) = with_a_shot();
    let app = harness.state_mut();
    assert_eq!(app.data.tools.cap.working(), None);
    app.edited(&screen_cap_path().child(Segment::Field("save")));
    let saving = app.data.tools.cap.working();
    assert_eq!(saving, Some("Saving the picture…"));
    app.edited(&screen_cap_path().child(Segment::Field("take")));
    let taking = app.data.tools.cap.working();
    assert_eq!(taking, Some("Taking the picture…"));
}

#[test]
fn match_check_shows_its_fields_and_settings() {
    let (app, _search, _dir) = matching(vec![Ok(one_hit()); 8]);
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    for field in [
        "Search area",
        "Icon variant",
        "Tolerance",
        "Hold the picture",
    ] {
        assert!(harness.has_label(field), "{field} shows");
    }
}

#[test]
fn match_check_looks_through_the_items_mask() {
    let nothing_left = SearchError::MaskLeavesNothing {
        path: "ore.png".into(),
    };
    let (mut app, search, _dir) = matching(vec![Ok(one_hit()), Err(nothing_left)]);
    let round = sqyre_domain::Mask {
        shape: sqyre_domain::MaskShape::Circle,
        ..Default::default()
    };
    let game = app.data.selection.program.expect("Mine");
    commit_mask(&mut app, game, "Round", round.clone());
    let Some(DataSelection::Item(ore)) = app.data.selection.entity else {
        panic!("an item is selected");
    };
    let library = app.core.library.handle.library();
    let ore = library.target(ore).expect("Ore");
    let mut item = library.draft::<sqyre_domain::Item>(ore).expect("Ore");
    item.value.mask = EntityName::new("Round");
    assert!(app.core.commit(vec![Op::update(item)], &Path::root()));
    app.refresh_derived();
    check(&mut app);
    assert_eq!(search.masks(), [Some(round)]);
    app.data.tools.check.resume();
    check(&mut app);
    let error = app.data.tools.check.error.as_deref();
    assert_eq!(
        error,
        Some("the item's mask leaves nothing of the icon ore.png to look for")
    );
}

#[test]
fn a_failed_match_check_waits_to_be_asked_again() {
    let failed = SearchError::Template {
        path: "ore.png".into(),
        source: Arc::new(std::io::Error::other("gone")),
    };
    let (mut app, search, _dir) = matching(vec![Err(failed)]);
    check(&mut app);
    assert!(app.data.tools.check.error.is_some(), "the reason is shown");
    run_tools(&mut app);
    assert!(
        app.data.tools.check.running.is_none(),
        "not again by itself"
    );
    app.data.tools.check.resume();
    check(&mut app);
    assert!(app.data.tools.check.error.is_none());
    assert_eq!(search.asked().len(), 2);
}

#[test]
fn no_tool_looks_at_the_screen_unshown_or_during_a_run() {
    let (mut app, search, _dir) = matching(vec![]);
    crate::test_support::pretend_run(&mut app);
    run_tools(&mut app);
    assert!(app.data.tools.check.running.is_none(), "a macro runs");
    crate::test_support::forget_run(&mut app);
    app.show_page(PageKind::Macros);
    run_tools(&mut app);
    assert!(app.data.tools.check.running.is_none(), "another page shows");
    assert!(search.asked().is_empty());
    assert_eq!(match_check_path(), Path::named("match-check"));
}

/// Load the library again as Settings' button does, and come back.
fn reload_and_come_back(harness: &mut Harness<SqyreApp>) {
    harness.click_label("Settings");
    harness.run_steps(2);
    crate::test_support::show_left(harness);
    harness.click_label("Data");
    harness.run_steps(2);
    let before = harness.state().core.library.generation;
    harness.click_button_label("Reload library");
    harness.run_steps(2);
    let app = harness.state();
    assert_ne!(app.core.library.generation, before, "loaded again");
    harness.click_label("Data Editor");
    harness.run_steps(3);
    crate::test_support::hide_left(harness);
    assert_eq!(harness.state().data.selection.entity, None);
}

/// A library that is loaded again starts with nothing selected, so Screen
/// Cap has no picture of a selected search area to show, save or use.
#[test]
fn loading_the_library_again_drops_screen_caps_picture() {
    let (mut harness, _dir) = with_a_shot();
    assert!(harness.has_label("Search area picture"));
    reload_and_come_back(&mut harness);
    assert!(
        harness.has_label("Select a search area, or pick two corners on the screen"),
        "it asks for a search area"
    );
    assert!(
        !harness.has_label("Search area picture"),
        "and shows no picture of the last one"
    );
}

/// The same for why Match Check's last look failed.
#[test]
fn loading_the_library_again_drops_match_checks_failure() {
    let failed = SearchError::Template {
        path: "ore.png".into(),
        source: Arc::new(std::io::Error::other("gone")),
    };
    let (app, _search, _dir) = matching(vec![Err(failed)]);
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    crate::test_support::hide_left(&mut harness);
    crate::test_support::show_right(&mut harness);
    settle(&mut harness, "the failure", |app| {
        app.data.tools.check.error.is_some()
    });
    harness.run_steps(1);
    let why = harness.state().data.tools.check.error.clone();
    let why = why.expect("the reason");
    assert!(harness.has_label(&why), "{why} shows");
    reload_and_come_back(&mut harness);
    assert!(harness.has_label("Select an item with an icon"));
    assert!(!harness.has_label(&why), "{why} was of the last item");
}

/// Match Check's Icon variant is the variant's icon; the name is not drawn
/// (`data-editor-forms.md`).
#[test]
fn match_check_shows_the_icon_variant_as_its_icon() {
    let (app, _search, _dir) = matching(vec![Ok(one_hit()); 2]);
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert!(harness.has_label("Icon variant"));
    assert!(!harness.draws_text("Original"), "the name is not drawn");
    harness.open_picker("Icon variant");
    harness.run_steps(2);
    assert!(
        harness.has_label("Original"),
        "the picker cell keeps the name"
    );
    assert!(!harness.draws_text("Original"), "the cell draws no name");
}
