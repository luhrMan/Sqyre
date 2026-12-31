//! Tests of updates: when they are looked for, and what follows.

use sqyre_ports::Updates;
use std::sync::atomic::{AtomicUsize, Ordering};

use sqyre_ui::{Segment, ViewCx};

use super::*;
use crate::test_support::{fixture_app, wait_for};
use crate::SqyreApp;

const HOUR: u64 = 3600;

fn at(hours: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_000 * HOUR + hours * HOUR)
}

/// A feed with one newer release, or none, or no answer. Its release is
/// far ahead, so it stays newer than the app whatever version it is.
struct Feed {
    newer: Option<&'static str>,
    broken: bool,
    unavailable: Option<&'static str>,
    checks: AtomicUsize,
}

struct Newer(&'static str);

impl Release for Newer {
    fn version(&self) -> &str {
        self.0
    }

    fn changelog(&self) -> &str {
        "## 99.1\n\n### Added\n\n- Folders for macros\n\n## 99.0\n\n### Added\n\n- Prompt\n"
    }

    fn install(&self) -> Installed {
        Ok(PathBuf::from("/opt/sqyre"))
    }
}

impl Updates for Feed {
    fn unavailable(&self) -> Option<String> {
        self.unavailable.map(str::to_string)
    }

    fn check(&self, _prereleases: bool) -> Checked {
        self.checks.fetch_add(1, Ordering::SeqCst);
        if self.broken {
            return Err(Arc::new(std::io::Error::other("no network")));
        }
        Ok(self
            .newer
            .map(|version| Arc::new(Newer(version)) as Arc<dyn Release>))
    }
}

fn app_with(feed: Feed) -> (SqyreApp, Arc<Feed>, tempfile::TempDir) {
    let (mut app, dir) = fixture_app();
    let feed = Arc::new(feed);
    app.core.platform.adapters.updates = Some(feed.clone());
    (app, feed, dir)
}

fn quiet() -> Feed {
    Feed {
        newer: None,
        broken: false,
        unavailable: None,
        checks: AtomicUsize::new(0),
    }
}

fn button(field: &'static str) -> Path {
    Path::root().child(Segment::Field(field))
}

fn view(app: &SqyreApp) -> UpdateView {
    app.update.view(&app.core, &app.gate())
}

/// Poll at `now`, and see any job it started to its end.
fn poll(app: &mut SqyreApp, now: SystemTime) {
    app.update.poll(&mut app.core, now);
    wait_for(app, "the update job", |app| {
        app.update.finish_job(&mut app.core, now);
        !matches!(app.update.step, Step::Checking(_) | Step::Installing(..))
    });
}

#[test]
fn updates_are_looked_for_once_a_launch_or_as_often_as_the_setting_says() {
    let (mut app, feed, _dir) = app_with(quiet());
    let checks = || feed.checks.load(Ordering::SeqCst);
    app.core.settings.value.data.auto_update_check = false;
    poll(&mut app, at(0));
    assert_eq!(checks(), 0, "off");
    app.core.settings.value.data.auto_update_check = true;
    poll(&mut app, at(0));
    poll(&mut app, at(500));
    assert_eq!(checks(), 1, "once a launch");

    app.core.settings.value.data.update_check_interval_hours = 24;
    poll(&mut app, at(23));
    assert_eq!(checks(), 1, "a day has not passed");
    poll(&mut app, at(24));
    assert_eq!(checks(), 2);
    poll(&mut app, at(1));
    assert_eq!(checks(), 3, "the clock was set back");
}

#[test]
fn looking_for_updates_is_under_way_until_it_ends() {
    let (mut app, _feed, _dir) = app_with(quiet());
    app.update.poll(&mut app.core, at(0));
    assert!(view(&app).working, "looking");
    poll(&mut app, at(0));
    assert!(!view(&app).working, "looked");
}

#[test]
fn a_check_that_fails_is_quiet_and_tried_again_an_hour_later() {
    let (mut app, feed, _dir) = app_with(Feed {
        broken: true,
        ..quiet()
    });
    poll(&mut app, at(0));
    poll(&mut app, at(0) + Duration::from_secs(HOUR - 1));
    assert_eq!(feed.checks.load(Ordering::SeqCst), 1);
    assert_eq!(view(&app).status, "Could not look for updates: no network");
    assert!(app.core.report.problems.lock().is_empty());
    poll(&mut app, at(1));
    assert_eq!(feed.checks.load(Ordering::SeqCst), 2);
}

#[test]
fn an_update_is_offered_then_installed_then_started_after_quitting() {
    let (mut app, _feed, _dir) = app_with(Feed {
        newer: Some("99.1.0"),
        ..quiet()
    });
    poll(&mut app, at(0));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label("Sqyre 99.1.0 is available"));
    harness.click_label("Download and install");
    harness.run_steps(1);
    let app = harness.state_mut();
    wait_for(app, "the install", |app| {
        app.update.finish_job(&mut app.core, at(0));
        matches!(app.update.step, Step::Installed { .. })
    });
    assert!(
        !app.core.cx.take_quit_request(),
        "nothing restarts by itself"
    );

    crate::test_support::pretend_run(app);
    app.edited(&button("update-restart"));
    assert!(app.update.after_quit.lock().is_none(), "not during a run");
    crate::test_support::forget_run(app);
    app.edited(&button("update-restart"));
    assert!(app.core.cx.take_quit_request());
    assert_eq!(
        app.update.after_quit.lock().as_deref(),
        Some(std::path::Path::new("/opt/sqyre"))
    );
}

#[test]
fn a_closed_notice_stays_closed_and_a_copy_that_cannot_update_never_asks() {
    let (mut app, _feed, _dir) = app_with(Feed {
        newer: Some("99.1.0"),
        ..quiet()
    });
    poll(&mut app, at(0));
    assert!(app.update.notice().is_some());
    app.edited(&button("update-dismiss"));
    assert!(app.update.notice().is_none());
    assert!(view(&app).can_install, "Settings still offers it");

    let (mut app, feed, _dir) = app_with(Feed {
        unavailable: Some("Updates come from flatpak"),
        ..quiet()
    });
    poll(&mut app, at(0));
    app.update.check(&app.core);
    assert_eq!(feed.checks.load(Ordering::SeqCst), 0);
    assert_eq!(view(&app).status, "Updates come from flatpak");
}

#[test]
fn whats_new_is_read_before_an_update_is_installed() {
    let (app, _feed, _dir) = app_with(quiet());
    let own = view(&app).notes;
    assert_eq!(own.len(), 1, "the running version's");
    assert!(crate::VERSION.starts_with(&own[0].version));

    let (mut app, _feed, _dir) = app_with(Feed {
        newer: Some("99.1.0"),
        ..quiet()
    });
    poll(&mut app, at(0));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("What's new");
    harness.run_steps(2);
    assert!(harness.has_label("What's new in 99.1"));
    assert!(harness.has_label("• Folders for macros"));
    let app = harness.state();
    assert!(view(app).can_install, "nothing is installed yet");
    assert!(app.update.notice().is_some(), "and the offer stays");
}
