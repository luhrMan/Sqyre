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

/// The Data Editor on General's `tab`, with the outline on.
fn on_tab(app: SqyreApp, tab: DataTab) -> sqyre_ui::test::Harness<SqyreApp> {
    let mut harness = open_data_editor(app);
    let state = harness.state_mut();
    state.core.settings.value.ui.preview_desktop_outline = true;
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
    assert_eq!(harness.state().previewed_place(), None, "nothing selected");
    let (edited, other) = ("Monitor 1 Center Square", "Monitor 1");
    let path = row(harness.state_mut(), edited);
    harness.state_mut().select(&path);
    harness.run_steps(2);
    let saved = harness.state().previewed_place().expect("outlined");
    // An edit moves the outline before it is saved.
    crate::test_support::show_right(&mut harness);
    let DataDraft::SearchArea(open) = data_draft(harness.state_mut()) else {
        panic!("the area's draft");
    };
    let left = open.draft.value.left_x.as_literal_i32().expect("a number");
    open.draft.value.left_x = sqyre_domain::ScalarValue::Int(i64::from(left) + 10);
    let moved = harness.state().previewed_place().expect("outlined");
    assert_eq!((moved.x, moved.w), (saved.x + 10, saved.w - 10));

    crate::test_support::hide_right(&mut harness);
    harness.hover_label(other);
    harness.run_steps(2);
    let hovered = data_view(harness.state_mut()).lists.hovered.clone();
    assert_eq!(hovered, Some(row(harness.state_mut(), other)));
    let over = harness.state().previewed_place();
    assert!(over.is_some() && over != Some(moved), "the hovered one");

    let state = harness.state_mut();
    state.core.settings.value.ui.preview_desktop_outline = false;
    assert_eq!(state.previewed_place(), None, "the setting is off");
}

#[test]
fn a_point_is_outlined_and_nothing_is_while_it_would_be_in_the_way() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = on_tab(app, DataTab::Points);
    let state = harness.state_mut();
    let variable = row(state, "Cell Coordinates");
    state.select(&variable);
    assert_eq!(state.previewed_place(), None, "a variable is no place yet");
    let path = row(state, "Monitor 1 Center");
    state.select(&path);
    harness.run_steps(2);
    let state = harness.state_mut();
    let square = state.previewed_place().expect("outlined");
    assert_eq!((square.w, square.h), (12, 12));
    state.tray_hidden = true;
    assert_eq!(state.previewed_place(), None, "Sqyre is hidden");
    state.tray_hidden = false;
    state.page = PageKind::Settings;
    assert_eq!(state.previewed_place(), None, "another page shows");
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
    assert_eq!(state.previewed_place(), None, "Screen Cap");
}

#[test]
fn a_pickers_option_under_the_pointer_is_outlined() {
    let (mut app, _dir, _, _) = app_with_macro();
    let _game = commit_program(&mut app, "Game");
    app.core.settings.value.ui.preview_desktop_outline = true;
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Add action");
    harness.run_steps(1);
    harness.click_label("Mouse Move");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert_eq!(harness.state().previewed_place(), None, "no menu is open");
    harness.click_nth_label("Point", 2);
    harness.run_steps(2);
    harness.hover_label("General~Monitor 1 Center");
    harness.run_steps(3);
    let place: Option<DesktopRect> = harness.state().previewed_place();
    assert_eq!(place.map(|rect| (rect.w, rect.h)), Some((12, 12)));
    harness.hover_label("Save action");
    harness.run_steps(3);
    assert_eq!(harness.state().previewed_place(), None, "the pointer left");
}

#[test]
fn match_checks_area_under_the_pointer_is_outlined() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = on_tab(app, DataTab::MatchCheck);
    crate::test_support::show_right(&mut harness);
    harness.open_picker("Search area");
    assert_eq!(harness.state().previewed_place(), None, "none pointed at");
    harness.hover_label("General~Monitor 1 Center Square");
    harness.run_steps(3);
    let place = harness.state().previewed_place().expect("outlined");
    assert_eq!(place.w, place.h, "the square");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(3);
    assert_eq!(harness.state().previewed_place(), None, "it closed");
}
