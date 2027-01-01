//! The names in the middle of the window's top row.

use sqyre_persist::Replace;
use sqyre_ui::test::{Harness, TestKey};
use sqyre_ui::{App, Intent, Path, Segment};

use super::TitleOf;
use crate::data::entities::DataTarget;
use crate::test_support::{
    answer, app_with_macro, commit_item, commit_program, fixture_app, macro_named, macro_names,
    pretend_run, program_named, tagged_macro,
};
use crate::unsaved::Answer;
use crate::view::data::{program_path, DataSelection, DataTab};
use crate::view::PageKind;
use crate::SqyreApp;

const FIELD: &str = "New name";
const WINDOW: [f32; 2] = [1200.0, 800.0];

fn names(app: &SqyreApp) -> Vec<String> {
    let parts = app.title_parts().into_iter();
    parts.map(|part| part.name).collect()
}

fn double_click(harness: &mut Harness<SqyreApp>, label: &str) {
    let [x0, y0, x1, y1] = harness.label_rect(label).expect(label);
    harness.double_click_at([(x0 + x1) / 2.0, (y0 + y1) / 2.0]);
    harness.run_steps(3);
}

fn asked_in_title(app: &mut SqyreApp, path: &Path) {
    let ask = path.child(Segment::Field("title-rename"));
    app.apply(vec![Intent::Edited(ask)]);
}

/// Program Game with item Bag, which is selected on the Items tab.
fn bag_selected() -> (SqyreApp, tempfile::TempDir, DataTarget) {
    let (mut app, dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    let bag = DataSelection::Item(commit_item(&mut app, game, "Bag"));
    app.refresh_derived();
    app.apply(vec![
        Intent::Select(PageKind::Data.path()),
        Intent::Select(bag.path(game)),
    ]);
    (app, dir, DataTarget::Entity(game, bag))
}

#[test]
fn a_macros_name_stands_in_the_middle_and_a_double_click_renames_it() {
    let (app, _dir, id, _) = app_with_macro();
    let mut harness = Harness::with_size(app, WINDOW);
    harness.run_steps(2);
    let title = harness.label_rect("Macro Farm").expect("the title");
    let shield = harness.label_rect("Sqyre").expect("the shield");
    let tabs = harness.label_rect("Macros").expect("the page tabs");
    let middle = (title[0] + title[2]) / 2.0;
    assert!((middle - WINDOW[0] / 2.0).abs() < 2.0, "{title:?}");
    let across = |rect: [f32; 4]| (rect[1] + rect[3]) / 2.0;
    assert!((across(title) - across(shield)).abs() < 2.0, "{title:?}");
    harness.audit_shot("title-macro");

    double_click(&mut harness, "Macro Farm");
    assert!(harness.label_is_focused(FIELD));
    assert_eq!(harness.label_rect("Macros"), Some(tabs), "nothing moves");
    harness.audit_shot("title-macro-renamed");
    harness.type_text("Silo");
    harness.run_steps(1);
    assert_eq!(macro_names(harness.state()), ["Farm"], "not yet");
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(2);
    let app = harness.state();
    assert_eq!(macro_names(app), ["Silo"]);
    assert_eq!(app.macros.selected(), Some(id));
    assert!(harness.has_label("Macro Silo") && !harness.has_label(FIELD));

    double_click(&mut harness, "Macro Silo");
    harness.type_text("Barn");
    harness.press_test_key(TestKey::Escape);
    harness.run_steps(2);
    assert!(harness.has_label("Macro Silo") && !harness.has_label(FIELD));
    assert!(harness.state().leaving.is_none(), "Esc asks nothing");
}

#[test]
fn the_data_editors_title_renames_the_program_and_what_is_selected_of_it() {
    let (app, _dir, bag) = bag_selected();
    let mut harness = Harness::with_size(app, WINDOW);
    harness.run_steps(2);
    // Only the title says the names.
    crate::test_support::use_middle(&mut harness);
    let program = harness.label_rect("Program Game").expect("the program");
    let item = harness.label_rect("Item Bag").expect("the item");
    assert!(program[2] < item[0], "{program:?} {item:?}");
    let middle = (program[0] + item[2]) / 2.0;
    assert!((middle - WINDOW[0] / 2.0).abs() < 2.0, "{middle}");
    assert!(!harness.draws_text("Game") && !harness.draws_text("Bag"));
    assert!(
        harness.draws_text(sqyre_ui::glyph::APP_WINDOW),
        "Game has no icon, so the title is the Programs glyph"
    );
    harness.audit_shot("title-item");
    for (label, typed, after) in [
        ("Program Game", "Quest", ["Quest", "Bag"]),
        ("Item Bag", "Sack", ["Quest", "Sack"]),
    ] {
        double_click(&mut harness, label);
        assert!(harness.label_is_focused(FIELD), "{label}");
        harness.type_text(typed);
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(2);
        assert_eq!(names(harness.state()), after);
        assert!(!harness.has_label(FIELD), "{label}");
    }
    let library = harness.state().core.library.handle.library();
    assert_eq!(bag.name(library).as_deref(), Some("Sack"));
}

#[test]
fn the_title_names_what_the_page_shows() {
    let (mut app, _dir, _) = bag_selected();
    app.apply(vec![Intent::Select(DataTab::Programs.path())]);
    assert_eq!(names(&app), ["Game"]);
    app.apply(vec![Intent::Select(PageKind::Settings.path())]);
    assert!(names(&app).is_empty());
    app.apply(vec![Intent::Select(PageKind::Macros.path())]);
    assert!(names(&app).is_empty(), "no macro");
}

#[test]
fn a_name_that_is_kept_is_no_field_in_the_title() {
    let (mut app, _dir, _) = bag_selected();
    let game = program_path(program_named(&app, "Game"));
    let general = program_path(program_named(&app, "General"));
    app.apply(vec![Intent::Select(DataTab::MatchCheck.path())]);
    asked_in_title(&mut app, &game);
    assert_eq!(app.title.of(), None, "Match Check");
    app.apply(vec![
        Intent::Select(DataTab::Programs.path()),
        Intent::Select(general.clone()),
    ]);
    asked_in_title(&mut app, &general);
    assert_eq!(app.title.of(), None, "General");
    app.apply(vec![Intent::Select(game.clone())]);
    pretend_run(&mut app);
    asked_in_title(&mut app, &game);
    assert_eq!(app.title.of(), None, "during a run");
    assert!(app.title_parts().iter().all(|part| !part.editable));
}

#[test]
fn a_name_half_typed_in_the_title_is_asked_about() {
    let (mut app, _dir, bag) = bag_selected();
    let game = program_path(program_named(&app, "Game"));
    asked_in_title(&mut app, &game);
    app.title.text = "Quest".into();
    // The other name of the title.
    asked_in_title(&mut app, &bag.path());
    assert!(app.leaving.is_some(), "asked about");
    answer(&mut app, Answer::Save);
    assert_eq!(names(&app), ["Quest", "Bag"]);
    assert_eq!(app.title.of(), Some(TitleOf::Data(bag)), "and goes on");
    // Another page.
    app.title.text = "Sack".into();
    app.apply(vec![Intent::Select(PageKind::Settings.path())]);
    assert!(app.leaving.is_some());
    assert_eq!(app.page, PageKind::Data, "it stays meanwhile");
    answer(&mut app, Answer::Discard);
    assert_eq!((app.page, app.title.of()), (PageKind::Settings, None));
    assert_eq!(bag.name(app.core.library.handle.library()).unwrap(), "Bag");
}

#[test]
fn a_taken_name_typed_in_the_title_asks_first() {
    let (mut app, _dir) = fixture_app();
    for name in ["Barn", "Farm"] {
        tagged_macro(&mut app, name, &[]);
    }
    app.refresh_derived();
    let farm = Path::macro_(macro_named(&app, "Farm"));
    app.apply(vec![Intent::Select(farm.clone())]);
    asked_in_title(&mut app, &farm);
    app.title.text = "Barn".into();
    let enter = farm.child(Segment::Field("title-enter"));
    app.apply(vec![Intent::Edited(enter)]);
    assert_eq!(macro_names(&app), ["Barn", "Farm"], "it asks");
    assert!(app.pending_replace.is_some());
    app.confirm_replace(Replace::Overwrite);
    app.refresh_if_changed();
    assert_eq!(macro_names(&app), ["Barn"]);
    assert_eq!(app.title.of(), None);
}

/// Names too long for the row leave the shield and the window's own buttons
/// free, a short one whole beside a long one, and what is typed too.
#[test]
fn long_names_stay_between_the_shield_and_the_windows_buttons() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    let long = "Bag of many things ".repeat(20);
    let long = long.trim();
    let bag = DataSelection::Item(commit_item(&mut app, game, long));
    app.refresh_derived();
    app.core.settings.value.ui.window_decorations = false;
    app.apply(vec![
        Intent::Select(PageKind::Data.path()),
        Intent::Select(bag.path(game)),
    ]);
    let mut harness = Harness::with_size(app, [500.0, 800.0]);
    harness.run_steps(3);
    let label = format!("Item {long}");
    let between = |harness: &Harness<SqyreApp>, of: &str| {
        let rect = |label: &str| harness.label_rect(label).expect(label);
        let name = rect(of);
        assert!(rect("Sqyre")[2] <= name[0], "{of}: {name:?}");
        assert!(name[2] <= rect("Minimize")[0], "{of}: {name:?}");
    };
    between(&harness, "Program Game");
    between(&harness, &label);
    assert!(!harness.draws_text("Game"), "the program is its icon");
    harness.audit_shot("title-long");
    double_click(&mut harness, &label);
    between(&harness, FIELD);
    between(&harness, "Cancel rename");
}
