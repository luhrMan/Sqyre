//! One table per mapping: every variant of each side, by its wire name.

use super::*;

/// Every new variant maps to the old one spelled the same, and back.
macro_rules! same_by_wire {
    ($name:ident, $module:ident, $new:ty, $old:ty) => {
        #[test]
        fn $name() {
            for &v in <$new>::ALL {
                let old = $module::to_old(v);
                assert_eq!(old.as_str(), v.as_str(), "{v:?}");
                assert_eq!($module::from_old(old), v);
            }
            assert_eq!(<$new>::ALL.len(), <$old>::ALL.len(), "the same list");
        }
    };
}

same_by_wire!(
    every_key_maps_by_name,
    key,
    sqyre_next_domain::Key,
    sqyre_domain::Key
);
same_by_wire!(
    every_button_maps_by_name,
    button,
    sqyre_next_domain::MouseButton,
    sqyre_domain::MouseButton
);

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

#[cfg(any(target_os = "linux", target_os = "windows"))]
#[test]
fn hook_events_keep_their_key_button_and_place() {
    use sqyre_hotkeys::HookEvent as Old;
    use sqyre_next_bridges::HookEvent as New;
    assert_eq!(
        hook_event(Old::Key {
            key: sqyre_domain::Key::RCtrl,
            pressed: true
        }),
        New::Key {
            key: sqyre_next_domain::Key::RCtrl,
            pressed: true
        }
    );
    assert_eq!(
        hook_event(Old::Button {
            button: sqyre_domain::MouseButton::Middle,
            pressed: false,
            at: Some((1, 2))
        }),
        New::Button {
            button: sqyre_next_domain::MouseButton::Middle,
            pressed: false,
            at: Some((1, 2))
        }
    );
    assert_eq!(
        hook_event(Old::Move { x: 5, y: -6 }),
        New::Move { x: 5, y: -6 }
    );
}
