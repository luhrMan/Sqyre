//! Tests of backups: the schedule, the buttons and the restore prompt.

use std::sync::Arc;

use sqyre_ports::test_support::ScriptedPicker;
use sqyre_ui::App;

use super::*;
use crate::test_support::{fixture_app, macro_names, tagged_macro, wait_for};
use crate::view::PageKind;
use crate::SqyreApp;

const HOUR: u64 = 3600;

fn at(hours: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_000 * HOUR + hours * HOUR)
}

fn finish(app: &mut SqyreApp, now: SystemTime) {
    wait_for(app, "the backup job", |app| {
        let showing = app.showing(PageKind::Settings);
        app.backup.finish_job(&mut app.core, showing, now);
        app.backup.job.is_none()
    });
}

fn poll(app: &mut SqyreApp, now: SystemTime) {
    let (gate, showing) = (app.gate(), app.showing(PageKind::Settings));
    app.backup.poll(&mut app.core, &gate, showing, now);
}

fn made(app: &SqyreApp) -> usize {
    backups_of(&app.core).list().expect("list").len()
}

fn problems(app: &SqyreApp) -> Vec<String> {
    let problems = app.core.report.problems.lock();
    problems
        .at(&tools_scope())
        .map(|p| p.message.clone())
        .collect()
}

#[test]
fn a_backup_is_made_when_due_and_not_before() {
    let (mut app, _dir) = fixture_app();
    poll(&mut app, at(0));
    assert!(app.backup.job.is_none(), "off, nothing is made");
    app.core.settings.value.data.backup_enabled = true;
    app.core.settings.value.data.backup_interval_hours = 24;
    poll(&mut app, at(0));
    finish(&mut app, at(0));
    assert_eq!(made(&app), 1);
    poll(&mut app, at(23));
    assert!(app.backup.job.is_none(), "a day has not passed");
    poll(&mut app, at(24));
    finish(&mut app, at(24));
    assert_eq!(made(&app), 2);
    poll(&mut app, at(1));
    assert!(app.backup.job.is_some(), "the clock was set back");
}

#[test]
fn a_failed_backup_says_so_and_waits_before_trying_again() {
    let (mut app, dir) = fixture_app();
    let blocked = dir.path().join("a-file");
    std::fs::write(&blocked, "").expect("file");
    app.core.settings.value.data.backup_enabled = true;
    set_folder(&mut app.core, &blocked.join("sub").to_string_lossy());
    poll(&mut app, at(0));
    finish(&mut app, at(0));
    assert!(problems(&app)[0].starts_with("Backup failed: "));
    poll(&mut app, at(0));
    assert!(app.backup.job.is_none(), "not again at once");
    set_folder(&mut app.core, "");
    poll(&mut app, at(2));
    finish(&mut app, at(2));
    assert_eq!(made(&app), 1);
    assert!(problems(&app).is_empty(), "a backup that works clears it");
}

#[test]
fn restoring_asks_how_and_brings_back_macros_and_settings() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 900.0]);
    let app = harness.state_mut();
    tagged_macro(app, "Farm", &[]);
    app.core.settings.value.runtime.hotkey_tag_filters = vec![];
    app.core.settings.value.data.backup_max_keep = 7;
    app.apply(vec![]);
    app.apply(vec![
        sqyre_ui::Intent::Select(PageKind::Settings.path()),
        sqyre_ui::Intent::Select(crate::view::settings::SettingsSection::Data.path()),
    ]);
    harness.run_steps(2);
    assert!(harness.has_label("No backup yet"));
    harness.click_label("Back up now");
    harness.run_steps(1);
    wait_for(harness.state_mut(), "the backup", |app| {
        app.poll();
        app.backup.job.is_none()
    });
    harness.run_steps(2);
    assert!(harness.has_label("Last backup: just now"));

    let app = harness.state_mut();
    let archive = backups_of(&app.core).list().expect("list")[0].clone();
    app.core.platform.adapters.picker =
        Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(archive))]));
    app.core.settings.value.data.backup_max_keep = 3;
    tagged_macro(app, "Later", &[]);
    app.apply(vec![]);
    harness.click_label("Restore from backup");
    harness.run_steps(1);
    wait_for(harness.state_mut(), "the archive", |app| {
        app.poll();
        app.backup.opened.is_some()
    });
    harness.run_steps(2);
    harness.click_button_label("Replace all");
    harness.run_steps(2);
    let app = harness.state();
    assert_eq!(app.core.settings.value.data.backup_max_keep, 7);
    assert!(app.core.settings.value.data.last_backup_unix > 0);
    assert_eq!(macro_names(app), ["Farm"]);
}

#[test]
fn the_last_backup_is_told_in_words() {
    for (ago, want) in [
        (59, "Last backup: just now"),
        (60, "Last backup: 1 minute ago"),
        (7_200, "Last backup: 2 hours ago"),
        (86_400, "Last backup: 1 day ago"),
    ] {
        assert_eq!(last_backup(1_000_000, 1_000_000 + ago), want);
    }
}
