//! Tests of the Permissions section: the desktop probe and its rows.

use std::path::PathBuf;

use sqyre_ui::{App, Intent};

use crate::env;
use crate::permissions::mark_portal_revoked;
use crate::test_support::fixture_app;
use crate::view::settings::SettingsSection;
use crate::view::PageKind;

/// Permissions default to not-running and not-all-granted
/// until the probes say otherwise (settings-preferences.md).
#[test]
fn permissions_default_to_nothing_granted_until_probed() {
    let (mut app, _dir) = fixture_app();
    app.apply(vec![
        Intent::Select(PageKind::Settings.path()),
        Intent::Select(SettingsSection::Permissions.path()),
    ]);
    // Drop the probe the visit started: nothing has reported yet.
    app.permissions_job = None;
    app.permissions_probing = false;
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    assert!(
        harness.has_label("No permission data yet"),
        "no probe has spoken yet"
    );
    assert!(
        !harness.has_label_contains("Granted"),
        "nothing is shown granted by default"
    );
}

/// Revoking the portal grants marks the portal rows needed
/// again (settings-preferences.md).
#[test]
fn revoke_marks_portal_rows_needed() {
    let mut rows = vec![
        sqyre_probe::PermissionRow {
            id: "screen_recording".into(),
            section: sqyre_probe::PermissionSection::Screen,
            title: "Screen recording".into(),
            summary: String::new(),
            status: sqyre_probe::PermStatus::Granted,
            detail: None,
            setup_steps: vec!["step".into()],
            copy_command: None,
            fix: None,
        },
        sqyre_probe::PermissionRow {
            id: "global_hotkeys".into(),
            section: sqyre_probe::PermissionSection::Hotkeys,
            title: "Global hotkeys".into(),
            summary: String::new(),
            status: sqyre_probe::PermStatus::Granted,
            detail: None,
            setup_steps: Vec::new(),
            copy_command: None,
            fix: None,
        },
    ];
    mark_portal_revoked(&mut rows);
    assert_eq!(rows[0].status, sqyre_probe::PermStatus::Needed);
    assert_eq!(
        rows[1].status,
        sqyre_probe::PermStatus::Granted,
        "non-portal rows are untouched"
    );
}

/// The Permissions section shows the probe's rows, warns in
/// the nav while one is needed, and "Only needed" filters to
/// the rows still requiring action (settings-preferences.md).
#[test]
fn permissions_section_rows_and_only_needed() {
    let (mut app, _dir) = fixture_app();
    app.apply(vec![
        Intent::Select(PageKind::Settings.path()),
        Intent::Select(SettingsSection::Permissions.path()),
    ]);
    // The visit started a real probe; drop its job so this
    // test's injected rows are the ones that show.
    app.permissions_job = None;
    app.permissions_probing = false;
    app.permission_rows = vec![
        sqyre_probe::PermissionRow {
            id: "screen_recording".into(),
            section: sqyre_probe::PermissionSection::Screen,
            title: "Screen recording".into(),
            summary: "Capture the desktop.".into(),
            status: sqyre_probe::PermStatus::Granted,
            detail: None,
            setup_steps: Vec::new(),
            copy_command: None,
            fix: None,
        },
        sqyre_probe::PermissionRow {
            id: "automation_input".into(),
            section: sqyre_probe::PermissionSection::Control,
            title: "Desktop automation".into(),
            summary: "Move the mouse.".into(),
            status: sqyre_probe::PermStatus::Needed,
            detail: Some("Allow Remote Interaction.".into()),
            setup_steps: Vec::new(),
            copy_command: None,
            fix: None,
        },
    ];
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    assert!(
        harness.has_label("Screen recording — Granted"),
        "the granted row shows"
    );
    assert!(
        harness.has_label("Desktop automation — Needed"),
        "the needed row shows"
    );
    assert!(
        harness.has_label("Warning: Sqyre is missing a permission it needs"),
        "the nav row warns while one is needed"
    );
    if env::audit_requested() {
        let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        harness
            .screenshot(&kept.join("settings-permissions.png"))
            .expect("page renders to a screenshot");
    }
    harness.click_label("Only needed");
    harness.run_steps(2);
    assert!(
        !harness.has_label("Screen recording — Granted"),
        "Only needed hid the granted row"
    );
    assert!(
        harness.has_label("Desktop automation — Needed"),
        "the needed row stayed"
    );
}

/// Permissions group by what they allow; a group with no row
/// to show has no title (settings-preferences.md).
#[test]
fn permissions_group_by_purpose() {
    use sqyre_probe::{PermStatus, PermissionSection};
    let (mut app, _dir) = fixture_app();
    app.apply(vec![
        Intent::Select(PageKind::Settings.path()),
        Intent::Select(SettingsSection::Permissions.path()),
    ]);
    app.permissions_job = None;
    app.permissions_probing = false;
    let row = |id: &str, section, status| sqyre_probe::PermissionRow {
        id: id.into(),
        section,
        title: id.into(),
        summary: String::new(),
        status,
        detail: None,
        setup_steps: Vec::new(),
        copy_command: None,
        fix: None,
    };
    app.permission_rows = vec![
        row("typing", PermissionSection::Control, PermStatus::Needed),
        row("capture", PermissionSection::Screen, PermStatus::Granted),
    ];
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    assert!(harness.has_label("See the screen"));
    assert!(harness.has_label("Control the device"));
    assert!(!harness.has_label("Hotkeys and recording"), "no such row");
    assert!(!harness.has_label("Run controls"), "no such row");
    harness.click_label("Only needed");
    harness.run_steps(2);
    assert!(!harness.has_label("See the screen"), "its row is hidden");
    assert!(harness.has_label("Control the device"));
}

/// A row's button opens the page that grants it; a page that
/// cannot open says so (settings-preferences.md).
#[test]
fn permission_fix_button_reports_a_page_that_cannot_open() {
    use sqyre_probe::{PermStatus, PermissionFix, PermissionSection};
    let (mut app, _dir) = fixture_app();
    app.apply(vec![
        Intent::Select(PageKind::Settings.path()),
        Intent::Select(SettingsSection::Permissions.path()),
    ]);
    app.permissions_job = None;
    app.permissions_probing = false;
    app.permission_rows = vec![sqyre_probe::PermissionRow {
        id: "notifications".into(),
        section: PermissionSection::RunControls,
        title: "Notifications".into(),
        summary: String::new(),
        status: PermStatus::Needed,
        detail: None,
        setup_steps: Vec::new(),
        copy_command: None,
        fix: Some(PermissionFix::NotificationSettings),
    }];
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    assert!(harness.has_label("Run controls"));
    harness.click_label("Open notification settings");
    harness.run_steps(2);
    // No desktop has this page, so the click must report that.
    assert!(harness.has_label("this system has no such settings page"));
}
