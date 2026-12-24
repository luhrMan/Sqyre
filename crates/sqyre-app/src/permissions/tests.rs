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
            title: "Screen recording".into(),
            summary: String::new(),
            status: sqyre_probe::PermStatus::Granted,
            detail: None,
            setup_steps: vec!["step".into()],
            copy_command: None,
        },
        sqyre_probe::PermissionRow {
            id: "global_hotkeys".into(),
            title: "Global hotkeys".into(),
            summary: String::new(),
            status: sqyre_probe::PermStatus::Granted,
            detail: None,
            setup_steps: Vec::new(),
            copy_command: None,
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
            title: "Screen recording".into(),
            summary: "Capture the desktop.".into(),
            status: sqyre_probe::PermStatus::Granted,
            detail: None,
            setup_steps: Vec::new(),
            copy_command: None,
        },
        sqyre_probe::PermissionRow {
            id: "automation_input".into(),
            title: "Desktop automation".into(),
            summary: "Move the mouse.".into(),
            status: sqyre_probe::PermStatus::Needed,
            detail: Some("Allow Remote Interaction.".into()),
            setup_steps: Vec::new(),
            copy_command: None,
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
