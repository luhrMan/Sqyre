//! Tests of the looks at the screen that search areas are drawn over.

use std::time::{Duration, Instant};

use sqyre_domain::{MonitorSlot, Point, ScalarValue, SearchArea};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::test::Harness;
use sqyre_ui::{Path, ViewCx as _};

use super::*;
use crate::data::images::same_place;
use crate::test_support::{
    commit_program, fixture_app, open_data_editor, program_named, record_clicks, select_program,
};
use crate::view::data::program_path;
use crate::SqyreApp;

/// Game's search area Zone, selected in the Data Editor.
fn with_an_area() -> (Harness<SqyreApp>, tempfile::TempDir) {
    with_an_area_on(MonitorSlot::FIRST)
}

fn with_an_area_on(monitor: MonitorSlot) -> (Harness<SqyreApp>, tempfile::TempDir) {
    let (mut app, dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    select_program(&mut app, game);
    let target = app.core.library.handle.library().target(game);
    let made = Op::create::<SearchArea>(
        InProgram {
            program: target.expect("the program"),
            at: app.core.library.primary.expect("a monitor"),
            name: sqyre_domain::EntityName::new("Zone"),
        },
        SearchArea {
            monitor,
            left_x: ScalarValue::Int(100),
            top_y: ScalarValue::Int(100),
            right_x: ScalarValue::Int(300),
            bottom_y: ScalarValue::Int(200),
            ..SearchArea::default()
        },
    );
    assert!(app.core.commit(vec![made], &Path::root()));
    app.refresh_derived();
    let library = app.core.library.handle.library();
    let (_, program) = library.programs().by_id(game).expect("the program");
    let coordinates = program.coordinates.values().next().expect("its places");
    let (zone, _, _) = coordinates.search_areas.entries().next().expect("Zone");
    let mut harness = open_data_editor(app);
    let app = harness.state_mut();
    app.select(&DataSelection::SearchArea(zone).path(game));
    harness.run_steps(1);
    (harness, dir)
}

fn look(harness: &Harness<SqyreApp>) -> Option<MonitorLook> {
    harness.state().core.cx.monitor_look(MonitorSlot::FIRST)
}

/// Draw frames until a picture other than `last` is shown.
fn next_picture(harness: &mut Harness<SqyreApp>, last: Option<u64>) -> MonitorPicture {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let picture = look(harness).and_then(|look| look.picture);
        if let Some(picture) = picture.filter(|picture| Some(picture.id) != last) {
            return picture;
        }
        assert!(Instant::now() < deadline, "the picture never came");
        std::thread::sleep(Duration::from_millis(1));
        harness.run_steps(1);
    }
}

#[test]
fn an_opened_area_shows_its_whole_monitor_and_looks_again_when_asked() {
    let (mut harness, _dir) = with_an_area();
    let first = next_picture(&mut harness, None);
    assert_eq!(
        (first.image.width(), first.image.height()),
        (1920, 1080),
        "all of the monitor, not only the area"
    );
    harness.run_steps(3);
    let still = next_picture(&mut harness, None);
    assert_eq!(still.id, first.id, "one look is enough");
    harness.click_button_label("Look at the screen again");
    harness.run_steps(1);
    next_picture(&mut harness, Some(first.id));
}

#[test]
fn an_opened_point_shows_its_monitor() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    select_program(&mut app, game);
    let target = app.core.library.handle.library().target(game);
    let made = Op::create::<Point>(
        InProgram {
            program: target.expect("the program"),
            at: app.core.library.primary.expect("a monitor"),
            name: sqyre_domain::EntityName::new("Spot"),
        },
        Point::default(),
    );
    assert!(app.core.commit(vec![made], &Path::root()));
    app.refresh_derived();
    let library = app.core.library.handle.library();
    let (_, program) = library.programs().by_id(game).expect("the program");
    let coordinates = program.coordinates.values().next().expect("its places");
    let (spot, _, _) = coordinates.points.entries().next().expect("Spot");
    let mut harness = open_data_editor(app);
    let app = harness.state_mut();
    app.select(&DataSelection::Point(spot).path(game));
    harness.run_steps(1);
    let picture = next_picture(&mut harness, None);
    assert_eq!(
        (picture.image.width(), picture.image.height()),
        (1920, 1080)
    );
}

#[test]
fn a_look_ends_with_the_selection() {
    let (mut harness, _dir) = with_an_area();
    next_picture(&mut harness, None);
    let app = harness.state_mut();
    app.select(&program_path(program_named(app, "General")));
    harness.run_steps(1);
    assert!(look(&harness).is_none(), "nothing is drawn over it now");
}

/// The screen has changed while it was recorded.
#[test]
fn a_look_ends_with_the_prompt_about_a_recording() {
    let (mut harness, _dir) = with_an_area();
    let before = next_picture(&mut harness, None);
    record_clicks(harness.state_mut(), &[(100, 100)]);
    assert!(harness.state().macros.asks_about_recording());
    harness.run_steps(1);
    let kept = look(&harness).and_then(|look| look.picture);
    assert!(
        kept.is_none_or(|kept| kept.id != before.id),
        "not the screen from before"
    );
}

/// A look that fails says why, and is not tried again by itself: the
/// desktop may ask for permission each time.
#[test]
fn a_failed_look_says_why_and_waits_to_be_asked() {
    let (mut harness, _dir) = with_an_area();
    next_picture(&mut harness, None);
    let app = harness.state_mut();
    let off = sqyre_ports::DesktopRect::new(5000, 5000, 10, 10);
    app.core.platform.adapters.capturer = std::sync::Arc::new(
        sqyre_ports::test_support::SolidCapturer::new(off, [0, 0, 0]),
    );
    harness.click_button_label("Look at the screen again");
    let deadline = Instant::now() + Duration::from_secs(10);
    let failed = loop {
        harness.run_steps(1);
        if let Some(failed) = look(&harness).filter(|look| look.error.is_some()) {
            break failed;
        }
        assert!(Instant::now() < deadline, "the look never failed");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert!(failed.picture.is_some(), "the last picture stays");
    harness.run_steps(2);
    let error = failed.error.expect("why");
    assert!(harness.has_label(&error), "it is said: {error}");
    assert!(harness.state().monitor_looks.taking.is_empty());
}

/// The screen of another monitor is not the place's: with its own not
/// connected there is no picture, until it is connected and asked for.
#[test]
fn a_place_on_a_missing_monitor_shows_no_screen_and_says_so() {
    use sqyre_ports::test_support::FixedMonitors;
    use sqyre_ports::DesktopRect;
    let second = MonitorSlot::new(std::num::NonZeroU32::new(2).expect("from 1"));
    let (mut harness, _dir) = with_an_area_on(second);
    harness.run_steps(3);
    let missing = harness.state().core.cx.monitor_look(second).expect("asked");
    assert!(missing.picture.is_none(), "not another monitor's screen");
    assert_eq!(missing.error.as_deref(), Some("monitor 2 is not connected"));
    assert!(harness.has_label("monitor 2 is not connected"));
    assert!(harness.draws_text("Monitor 2 (not connected)"));
    let screen = DesktopRect::new(0, 0, 1920, 1080);
    let app = harness.state_mut();
    app.core.platform.adapters.monitors =
        std::sync::Arc::new(FixedMonitors::new(vec![screen, screen]));
    harness.click_button_label("Look at the screen again");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        harness.run_steps(1);
        let look = harness.state().core.cx.monitor_look(second);
        if look.is_some_and(|look| look.picture.is_some() && look.error.is_none()) {
            break;
        }
        assert!(Instant::now() < deadline, "the picture never came");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The saved picture is of the saved place: moving the box shows the
/// screen under it, and moving it back the picture again.
#[test]
fn the_saved_place_is_told_from_a_moved_one() {
    let saved = SearchArea::default();
    let mut moved = saved.clone();
    assert!(same_place(&saved, &moved));
    moved.left_x = ScalarValue::Int(7);
    assert!(!same_place(&saved, &moved));
}
