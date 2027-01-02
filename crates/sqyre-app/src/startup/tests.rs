//! Tests of how Sqyre starts and closes.

use std::rc::Rc;
use std::sync::Arc;

use sqyre_ports::test_support::{FakeTray, RecordingLoginItem};
use sqyre_ui::App;

use crate::test_support::{fixture_app, macro_named, tagged_macro};
use crate::SqyreApp;

#[test]
fn closing_the_window_goes_to_the_tray_only_when_wanted_and_there_is_one() {
    let (mut app, _dir) = fixture_app();
    app.core.settings.value.data.close_to_tray = true;
    app.apply(vec![]);
    assert!(!app.core.cx.window_closed(), "no tray: Sqyre ends");
    app.tray = Some(Rc::new(FakeTray::new(true)));
    app.apply(vec![]);
    assert!(app.core.cx.window_closed());
    app.poll_tray();
    assert!(app.tray_hidden);
    app.core.settings.value.data.close_to_tray = false;
    app.apply(vec![]);
    assert!(!app.core.cx.window_closed());
}

#[test]
fn a_window_never_hides_behind_an_icon_that_cannot_bring_it_back() {
    let (mut app, _dir) = fixture_app();
    app.tray = Some(Rc::new(FakeTray::new(false)));
    app.startup.finish_intro(&mut app.core.settings.value);
    app.core.settings.value.data.close_to_tray = true;
    app.core.settings.value.data.start_minimized = true;
    app.start();
    assert!(!app.tray_hidden, "started shown");
    app.apply(vec![]);
    assert!(!app.core.cx.window_closed(), "closing ends Sqyre");
}

#[test]
fn the_stop_button_is_saved_where_it_was_dropped() {
    let (mut app, _dir) = fixture_app();
    let place = sqyre_overlay::run_controls::StopPlace { x: 0.25, y: 0.75 };
    app.shell_events.request_stop_place(place);
    app.poll();
    let overlay = &app.core.settings.value.overlay;
    assert_eq!((overlay.stop_button_x, overlay.stop_button_y), (0.25, 0.75));
    assert!(app.shell_events.take_stop_place().is_none());
}

#[test]
fn sqyre_starts_hidden_when_wanted_but_not_before_its_first_prompt() {
    let (mut app, _dir) = fixture_app();
    app.tray = Some(Rc::new(FakeTray::new(true)));
    app.core.settings.value.data.start_minimized = true;
    app.start();
    assert!(!app.tray_hidden);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label("Before you start"));
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    assert!(
        harness.has_label("Before you start"),
        "only Continue ends it"
    );
    harness.click_label("Continue");
    harness.run_steps(2);
    assert!(!harness.has_label("Before you start"));
    let app = harness.state_mut();
    assert!(app.core.settings.value.runtime.permissions_intro_done);
    app.start();
    assert!(app.startup.intro.is_none(), "asked once");
    assert!(app.tray_hidden);
}

#[test]
fn starting_at_login_follows_the_setting_and_a_failure_turns_it_back() {
    let (mut app, _dir) = fixture_app();
    let item = Arc::new(RecordingLoginItem::default());
    app.core.platform.adapters.login_item = item.clone();
    app.apply(vec![]);
    assert!(item.set_to().is_empty(), "off already");
    app.core.settings.value.data.launch_on_login = true;
    app.apply(vec![]);
    app.apply(vec![]);
    assert_eq!(item.set_to(), [true]);
    item.fail();
    app.core.settings.value.data.launch_on_login = false;
    app.apply(vec![]);
    app.apply(vec![]);
    assert_eq!(item.set_to(), [true, false]);
    assert!(app.core.settings.value.data.launch_on_login);
    let problems = app.core.report.problems.lock();
    assert!(problems.iter().any(|p| p
        .message
        .starts_with("Sqyre could not stop starting at login")));
}

#[test]
fn the_macro_selected_last_is_selected_again_unless_that_is_off() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Ash", &[]);
    tagged_macro(&mut app, "Barn", &[]);
    let barn = macro_named(&app, "Barn");
    app.macros.select_macro(&app.core, barn);
    app.apply(vec![]);
    assert_eq!(app.core.settings.value.runtime.last_selected_macro, "Barn");
    let data = app.core.library.data_dir.clone();
    app.exit();
    let again = SqyreApp::load_headless(&data).expect("loads");
    let selected = |app: &SqyreApp| {
        let macros = app.core.library.handle.library().macros();
        let found = app.macros.selected().and_then(|id| macros.by_id(id));
        found.map(|(name, _)| name.as_str().to_string())
    };
    assert_eq!(selected(&again).as_deref(), Some("Barn"));
    app.core.settings.value.runtime.restore_last_macro = false;
    app.apply(vec![]);
    app.exit();
    let again = SqyreApp::load_headless(&data).expect("loads");
    assert_eq!(selected(&again).as_deref(), Some("Ash"));
}
