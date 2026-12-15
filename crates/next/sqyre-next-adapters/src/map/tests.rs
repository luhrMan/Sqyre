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

/// Production maps these one way only: every new variant's old spelling
/// is its own, and the lists are the same length, so the mapping is a
/// bijection.
macro_rules! to_old_by_wire {
    ($name:ident, $module:ident, $new:ty, $old:ty) => {
        #[test]
        fn $name() {
            for &v in <$new>::ALL {
                assert_eq!($module::to_old(v).as_str(), v.as_str(), "{v:?}");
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
to_old_by_wire!(
    every_flip_maps_by_name,
    flip,
    sqyre_next_domain::PlaneFlip,
    sqyre_domain::PlaneFlip
);
to_old_by_wire!(
    every_method_maps_by_name,
    method,
    sqyre_next_domain::MatchMethod,
    sqyre_domain::MatchMethod
);
to_old_by_wire!(
    every_ocr_mode_maps_by_name,
    ocr_mode,
    sqyre_next_domain::OcrMatchMode,
    sqyre_domain::OcrMatchMode
);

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

#[test]
fn scroll_up_is_up() {
    assert!(scroll_up(ScrollDirection::Up));
    assert!(!scroll_up(ScrollDirection::Down));
}

#[test]
fn a_rect_keeps_its_corner_and_size_both_ways() {
    let old = sqyre_ports::DesktopRect::new(-5, 7, 30, 40);
    let new = rect(old);
    assert_eq!(new, DesktopRect::new(-5, 7, 30, 40));
    assert_eq!(rect_to_old(new), old);
}

#[test]
fn capture_errors_keep_their_kind_and_the_rest_their_source() {
    use sqyre_ports::CaptureError as Old;
    use sqyre_ports::NotReady as OldNotReady;
    let area = DesktopRect::new(1, 2, 3, 4);
    let got = |e| capture_error("capture", e, area);
    assert!(matches!(got(Old::EmptyRect), CaptureError::EmptyArea { area: a } if a == area));
    assert!(matches!(
        got(Old::EmptySearchArea {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0
        }),
        CaptureError::EmptyArea { .. }
    ));
    assert!(
        matches!(got(Old::OutsideVirtualDesktop), CaptureError::OutsideDesktop { area: a } if a == area)
    );
    assert!(matches!(
        got(Old::UnsupportedPlatform),
        CaptureError::Unsupported
    ));
    let not_ready = [
        (
            OldNotReady::AwaitingPortalPermission,
            NotReady::AwaitingPermission,
        ),
        (
            OldNotReady::AwaitingProjection,
            NotReady::AwaitingPermission,
        ),
        (
            OldNotReady::AwaitingFirstFrame,
            NotReady::AwaitingFirstFrame,
        ),
        (OldNotReady::NoFrameYet, NotReady::NoFrameYet),
        (OldNotReady::StreamRestarting, NotReady::StreamRestarting),
    ];
    for (old, new) in not_ready {
        let e = got(Old::NotReady(old));
        assert!(
            matches!(e, CaptureError::NotReady(n) if n == new),
            "{old:?}"
        );
        assert!(e.is_retryable());
    }
    let e = got(Old::Portal("session closed".into()));
    assert!(matches!(e, CaptureError::Backend { op: "capture", .. }));
    let source = std::error::Error::source(&e).expect("the kept error is the source");
    assert_eq!(source.to_string(), "portal capture: session closed");
}

#[test]
fn input_and_focus_errors_keep_unsupported_and_not_found() {
    use sqyre_ports::AutomationError as Old;
    assert!(matches!(
        input_error("type", Old::Unsupported("type")),
        InputError::Unsupported { op: "type" }
    ));
    let e = input_error("type", Old::InvalidArg("x".into()));
    assert!(matches!(e, InputError::Backend { op: "type", .. }));
    assert!(std::error::Error::source(&e).is_some());

    let w = WindowInfo {
        title: "Inventory".into(),
        process_name: "game".into(),
        process_path: String::new(),
        icon: None,
    };
    let missing = Old::WindowNotFound {
        process_path: "game".into(),
        title: "Inventory".into(),
    };
    match focus_error(&w, missing) {
        FocusError::NotFound { binding } => {
            assert_eq!(binding.process_path, "game", "the window's process key");
            assert_eq!(binding.window_title, "Inventory");
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        focus_error(&w, Old::Unsupported("focus")),
        FocusError::Unsupported
    ));
    assert!(matches!(
        focus_error(&w, Old::InvalidArg("x".into())),
        FocusError::Backend { .. }
    ));
    assert!(matches!(
        list_error("list", sqyre_ports::CaptureError::UnsupportedPlatform),
        FocusError::Unsupported
    ));
    assert!(matches!(
        list_error("list", sqyre_ports::CaptureError::QueryPointer),
        FocusError::Backend { op: "list", .. }
    ));
}

#[test]
fn a_window_keeps_its_names_and_icon() {
    let old = sqyre_ports::WindowInfo {
        title: "T".into(),
        process_name: "n".into(),
        process_path: "/p".into(),
        icon: Some(sqyre_ports::ProcessIcon {
            width: 1,
            height: 1,
            rgba: vec![1, 2, 3, 4],
        }),
    };
    let new = window(old);
    assert_eq!(
        (
            new.title.as_str(),
            new.process_name.as_str(),
            new.process_path.as_str()
        ),
        ("T", "n", "/p")
    );
    assert_eq!(new.icon.map(|i| i.rgba), Some(vec![1, 2, 3, 4]));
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
