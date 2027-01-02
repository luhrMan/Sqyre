//! Tests of the preview outline: what it goes around, and when there is none.

use sqyre_ports::DesktopRect;
use sqyre_ui::Path;

use crate::data::draft::DataDraft;
use crate::test_support::{
    app_with_macro, commit_program, data_draft, data_view, open_data_editor, program_named,
    select_program,
};
use crate::view::data::{DataSelection, DataTab};
use crate::view::PageKind;
use crate::SqyreApp;

fn row(app: &mut SqyreApp, name: &str) -> Path {
    let row = data_view(app)
        .lists
        .entities
        .iter()
        .find(|row| row.label == name);
    row.expect("listed").path.clone()
}

/// The one place outlined.
fn only(app: &SqyreApp) -> DesktopRect {
    let places = app.previewed_places();
    assert_eq!(places.len(), 1, "{places:?}");
    places[0]
}

/// The Data Editor on General's `tab`, with the outline on, as it is at first.
fn on_tab(app: SqyreApp, tab: DataTab) -> sqyre_ui::test::Harness<SqyreApp> {
    let mut harness = open_data_editor(app);
    let state = harness.state_mut();
    select_program(state, program_named(state, "General"));
    state.refresh_derived();
    state.select(&tab.path());
    harness.run_steps(2);
    crate::test_support::hide_left(&mut harness);
    harness
}

#[test]
fn the_edited_place_is_outlined_and_the_one_under_the_pointer_first() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = on_tab(app, DataTab::SearchAreas);
    assert_eq!(harness.state().previewed_places(), [], "nothing selected");
    let (edited, other) = ("Monitor 1 Center Square", "Monitor 1");
    let path = row(harness.state_mut(), edited);
    harness.state_mut().select(&path);
    harness.run_steps(2);
    let saved = only(harness.state());
    // An edit moves the outline before it is saved.
    crate::test_support::show_right(&mut harness);
    let DataDraft::SearchArea(open) = data_draft(harness.state_mut()) else {
        panic!("the area's draft");
    };
    let left = open.draft.value.left_x.as_literal_i32().expect("a number");
    open.draft.value.left_x = sqyre_domain::ScalarValue::Int(i64::from(left) + 10);
    let moved = only(harness.state());
    assert_eq!((moved.x, moved.w), (saved.x + 10, saved.w - 10));

    harness.hover_label(other);
    harness.run_steps(2);
    assert_ne!(only(harness.state()), moved, "the hovered one");

    let state = harness.state_mut();
    state.core.settings.value.ui.preview_desktop_outline = false;
    assert_eq!(state.previewed_places(), [], "the setting is off");
}

#[test]
fn a_point_is_outlined_and_nothing_is_while_it_would_be_in_the_way() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = on_tab(app, DataTab::Points);
    let state = harness.state_mut();
    let variable = row(state, "Cell Coordinates");
    state.select(&variable);
    assert_eq!(state.previewed_places(), [], "a variable is no place yet");
    let path = row(state, "Monitor 1 Center");
    state.select(&path);
    harness.run_steps(2);
    let state = harness.state_mut();
    let square = only(state);
    assert_eq!((square.w, square.h), (12, 12));
    state.tray_hidden = true;
    assert_eq!(state.previewed_places(), [], "Sqyre is hidden");
    state.tray_hidden = false;
    state.page = PageKind::Settings;
    assert_eq!(state.previewed_places(), [], "another page shows");
    state.page = PageKind::Data;
    // Screen Cap takes a picture of the area it selects.
    let state = harness.state_mut();
    state.select(&DataTab::SearchAreas.path());
    let area = row(state, "Monitor 1");
    state.select(&area);
    state.select(&DataTab::ScreenCap.path());
    assert!(matches!(
        state.data.entity(),
        Some(DataSelection::SearchArea(_))
    ));
    assert_eq!(state.previewed_places(), [], "Screen Cap");
}

#[test]
fn a_pickers_option_under_the_pointer_is_outlined() {
    let (mut app, _dir, _, _) = app_with_macro();
    let _game = commit_program(&mut app, "Game");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Add action");
    harness.run_steps(1);
    harness.click_label("Mouse Move");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert_eq!(harness.state().previewed_places(), [], "no menu is open");
    harness.open_picker("Point");
    harness.run_steps(2);
    harness.hover_label("General~Monitor 1 Center");
    harness.run_steps(3);
    let place = only(harness.state());
    assert_eq!((place.w, place.h), (12, 12));
    harness.hover_label("Save action");
    harness.run_steps(3);
    assert_eq!(harness.state().previewed_places(), [], "the pointer left");
}

#[test]
fn match_checks_area_under_the_pointer_is_outlined() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = on_tab(app, DataTab::MatchCheck);
    crate::test_support::show_right(&mut harness);
    harness.open_picker("Search area");
    assert_eq!(harness.state().previewed_places(), [], "none pointed at");
    harness.hover_label("General~Monitor 1 Center Square");
    harness.run_steps(3);
    let place = only(harness.state());
    assert_eq!(place.w, place.h, "the square");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(3);
    assert_eq!(harness.state().previewed_places(), [], "it closed");
}

/// The action in the open form, and any the pointer is on in the tree,
/// outlines each place it names; so does an action's default.
#[test]
fn an_actions_places_are_outlined_while_it_is_edited_or_pointed_at() {
    use crate::test_support::{edit_action, insert_action, macros_view};
    use sqyre_domain::{ActionKind, ActionType, CoordRef};

    let (mut app, _dir, _, _) = app_with_macro();
    assert_eq!(app.previewed_places(), [], "the Image Search names none");
    edit_action(&mut app, |action| {
        if let ActionKind::ImageSearch(search) = &mut action.kind {
            search.detection.search_area = CoordRef::parse("General~Monitor 1 Center Square");
        }
    });
    let area = only(&app);
    let saved = &macros_view(&mut app).rows[1].places;
    let unset = sqyre_ui::PlaceRef::Area(CoordRef::Unset);
    assert_eq!(*saved, [unset], "outlined before it is saved");

    let (mut app, _dir, _, _) = app_with_macro();
    insert_action(&mut app, ActionType::Move);
    app.refresh_derived();
    app.sync_forms();
    edit_action(&mut app, |action| {
        if let ActionKind::Move(to) = &mut action.kind {
            to.point = CoordRef::parse("General~Monitor 1 Center");
        }
    });
    app.refresh_derived();
    let square = only(&app);
    assert_eq!((square.w, square.h), (12, 12));
    assert!(area.w > square.w);

    app.page = PageKind::Settings;
    assert_eq!(app.previewed_places(), [], "another page shows");
    app.page = PageKind::Macros;
    use sqyre_domain::ProgramEntityKind::{Point, SearchArea};
    for (kind, wire) in [
        (Point, "General~Monitor 1 Center"),
        (SearchArea, "General~Monitor 1 Center Square"),
    ] {
        let place = sqyre_ui::PlaceRef::parse(kind, wire);
        app.hovered_places.extend(place);
    }
    assert_eq!(app.previewed_places(), [square, area], "both it names");
}

/// An atlas is where its members are, in its form and in its list.
#[test]
fn an_atlases_members_are_outlined_together() {
    use crate::test_support::{commit_atlas_game, edit_data};
    use sqyre_domain::{AtlasMember, AtlasTarget, EntityName};

    let (mut app, _dir, _, _) = app_with_macro();
    let _ = commit_atlas_game(&mut app);
    let mut harness = open_data_editor(app);
    let state = harness.state_mut();
    select_program(state, program_named(state, "Game"));
    state.refresh_derived();
    state.select(&DataTab::Atlases.path());
    harness.run_steps(2);
    crate::test_support::hide_left(&mut harness);
    harness.hover_label("Grid");
    harness.run_steps(2);
    let close = only(harness.state());
    assert_eq!((close.w, close.h), (12, 12), "pointed at");

    let path = row(harness.state_mut(), "Grid");
    harness.state_mut().select(&path);
    harness.run_steps(2);
    edit_data(harness.state_mut(), |draft| {
        if let DataDraft::Atlas(open) = draft {
            open.draft.value.members.push(AtlasMember {
                target: AtlasTarget::SearchArea(EntityName::new("Tiny")),
                enabled: false,
            });
        }
    });
    let both = harness.state().previewed_places();
    assert_eq!(
        both,
        [close, DesktopRect::new(0, 0, 1, 1)],
        "as its form has it"
    );
}

/// A button pointed at is outlined where it is drawn; the one being edited
/// is on the desktop itself.
#[test]
fn an_overlay_button_is_outlined_when_pointed_at() {
    let (mut app, _dir, _, _) = app_with_macro();
    let game = commit_program(&mut app, "Game");
    crate::test_support::commit_overlay_button(&mut app, game, "Farm");
    let mut harness = open_data_editor(app);
    let state = harness.state_mut();
    select_program(state, game);
    state.refresh_derived();
    state.select(&DataTab::OverlayButtons.path());
    harness.run_steps(2);
    crate::test_support::hide_left(&mut harness);
    assert_eq!(harness.state().previewed_places(), [], "none pointed at");
    harness.hover_label("Farm");
    harness.run_steps(2);
    let button = only(harness.state());
    assert_eq!((button.x, button.y), (0, 0));
    assert!(button.w > 0 && button.w == button.h);

    let path = row(harness.state_mut(), "Farm");
    harness.state_mut().select(&path);
    harness.hover_label("Search overlay buttons");
    harness.run_steps(2);
    assert_eq!(harness.state().previewed_places(), [], "it is drawn itself");
}

/// A list row beside the open form is outlined, and beside the left panel too.
#[test]
fn a_list_row_beside_the_open_form_is_outlined() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = on_tab(app, DataTab::SearchAreas);
    let path = row(harness.state_mut(), "Monitor 1 Center Square");
    harness.state_mut().select(&path);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    let edited = only(harness.state());
    harness.hover_label("Monitor 1");
    harness.run_steps(2);
    let pointed = only(harness.state());
    assert_ne!(pointed, edited, "the row beside the form");

    crate::test_support::show_left(&mut harness);
    harness.run_steps(2);
    harness.hover_label("Monitor 1");
    harness.run_steps(2);
    assert_eq!(
        harness.state().previewed_places(),
        [pointed],
        "the left panel moves the row, and covers none of it"
    );
}
