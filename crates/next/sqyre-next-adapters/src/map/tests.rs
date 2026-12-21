//! The remaining old-to-new mappings.

use super::*;

#[test]
fn a_kept_error_is_the_port_errors_source() {
    let cause = cause(std::io::Error::other("kept"));
    assert_eq!(cause.to_string(), "kept");
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
#[test]
fn every_perm_status_maps_by_name() {
    use crate::probe::PermStatus;
    let pairs = [
        (PermStatus::Granted, sqyre_ports::PermStatus::Granted),
        (PermStatus::Needed, sqyre_ports::PermStatus::Needed),
        (PermStatus::Checking, sqyre_ports::PermStatus::Checking),
        (
            PermStatus::NotRequired,
            sqyre_ports::PermStatus::NotRequired,
        ),
        (
            PermStatus::Unavailable,
            sqyre_ports::PermStatus::Unavailable,
        ),
        (PermStatus::Unknown, sqyre_ports::PermStatus::Unknown),
    ];
    assert_eq!(PermStatus::ALL.len(), pairs.len(), "the same list");
    for (new, old) in pairs {
        assert_eq!(perm_status::from_old(old), new, "{old:?}");
        assert_eq!(new.label(), old.label(), "{new:?}");
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
#[test]
fn a_permission_item_maps_to_the_new_row() {
    let item = sqyre_probe::PermissionItem {
        id: "screen_recording",
        title: "Screen recording",
        summary: "Capture the desktop.",
        status: sqyre_ports::PermStatus::Needed,
        detail: Some("share the screen".into()),
        setup_steps: vec!["step one".into()],
        copy_command: Some("sudo usermod -aG input $USER".into()),
        tooltip: Some("hover".into()),
    };
    let row = permission_row(&item);
    assert_eq!(row.id, "screen_recording");
    assert_eq!(row.title, "Screen recording");
    assert_eq!(row.summary, "Capture the desktop.");
    assert_eq!(row.status, crate::probe::PermStatus::Needed);
    assert_eq!(row.detail.as_deref(), Some("share the screen"));
    assert_eq!(row.setup_steps, ["step one"]);
    assert_eq!(
        row.copy_command.as_deref(),
        Some("sudo usermod -aG input $USER")
    );
}
