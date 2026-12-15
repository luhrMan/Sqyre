//! Each kept type, and each old type a kept crate speaks, as its new one.
//!
//! Enums that are the same list in both trees map by an exhaustive match,
//! written once per enum, so a variant added on the new side does not
//! compile until it is mapped (the mapping tests hold the lists the same
//! length, by wire name).

use sqyre_next_domain::ScrollDirection;
use sqyre_next_ports::{
    BackendCause, CaptureError, DesktopRect, FocusError, InputError, NotReady, ProcessIcon,
    WindowBinding, WindowInfo,
};
use std::sync::Arc;

/// `to_old` for an enum both trees spell the same way. The match is
/// exhaustive, so a variant added on either side does not compile here
/// until it is mapped; with the same-length `ALL` tables the mapping
/// tests prove the bijection by wire name.
macro_rules! to_old_enum {
    ($module:ident: $new:path, $old:path { $($variant:ident),+ $(,)? }) => {
        pub(crate) mod $module {
            use $new as New;
            use $old as Old;

            pub(crate) fn to_old(v: New) -> Old {
                match v {
                    $(New::$variant => Old::$variant,)+
                }
            }
        }
    };
}

/// Both ways, for an enum production reads in both directions (the hook
/// feed reads old keys and buttons). `from_old` exists only where that
/// feed or a test runs.
macro_rules! both_ways_enum {
    ($module:ident: $new:path, $old:path { $($variant:ident),+ $(,)? }) => {
        pub(crate) mod $module {
            use $new as New;
            use $old as Old;

            pub(crate) fn to_old(v: New) -> Old {
                match v {
                    $(New::$variant => Old::$variant,)+
                }
            }

            #[cfg(any(test, target_os = "linux", target_os = "windows"))]
            pub(crate) fn from_old(v: Old) -> New {
                match v {
                    $(Old::$variant => New::$variant,)+
                }
            }
        }
    };
}

both_ways_enum!(key: sqyre_next_domain::Key, sqyre_domain::Key {
    Esc, Ctrl, RCtrl, Shift, RShift, Alt, RAlt, Cmd, RCmd, Space, Enter, Tab, Backspace, Delete, Up, Down, Left, Right, Home, End, PageUp, PageDown, Insert, CapsLock, NumLock, ScrollLock, PrintScreen, Pause, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z, D0, D1, D2, D3, D4, D5, D6, D7, D8, D9, Minus, Equal, LeftBracket, RightBracket, Semicolon, Quote, Grave, Backslash, IntlBackslash, Comma, Period, Slash, Num0, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9, NumEnter, NumPlus, NumMinus, NumAsterisk, NumSlash, NumPeriod
});
both_ways_enum!(button: sqyre_next_domain::MouseButton, sqyre_domain::MouseButton {
    Left, Right, Middle
});
to_old_enum!(flip: sqyre_next_domain::PlaneFlip, sqyre_domain::PlaneFlip {
    None, Horizontal, Vertical, Both
});
to_old_enum!(method: sqyre_next_domain::MatchMethod, sqyre_domain::MatchMethod {
    SqdiffNormed, CcorrNormed, CcoeffNormed
});
to_old_enum!(ocr_mode: sqyre_next_domain::OcrMatchMode, sqyre_domain::OcrMatchMode {
    Exact, Contains, Fragment, Regex
});

/// The old automation's scroll takes "up?".
pub(crate) fn scroll_up(direction: ScrollDirection) -> bool {
    match direction {
        ScrollDirection::Up => true,
        ScrollDirection::Down => false,
    }
}

pub(crate) fn rect(r: sqyre_ports::DesktopRect) -> DesktopRect {
    DesktopRect::new(r.x, r.y, r.w, r.h)
}

/// The reverse of [`rect`], which only a test reads back.
#[cfg(test)]
pub(crate) fn rect_to_old(r: DesktopRect) -> sqyre_ports::DesktopRect {
    sqyre_ports::DesktopRect::new(r.x, r.y, r.w, r.h)
}

/// A kept crate's error, as a port error's source.
pub(crate) fn cause(e: impl std::error::Error + Send + Sync + 'static) -> BackendCause {
    Arc::new(e)
}

/// A capture failure of `area` (the area asked for, when there was one).
pub(crate) fn capture_error(
    op: &'static str,
    e: sqyre_ports::CaptureError,
    area: DesktopRect,
) -> CaptureError {
    use sqyre_ports::CaptureError as Old;
    use sqyre_ports::NotReady as OldNotReady;
    match e {
        Old::EmptyRect | Old::EmptySearchArea { .. } => CaptureError::EmptyArea { area },
        Old::OutsideVirtualDesktop => CaptureError::OutsideDesktop { area },
        Old::UnsupportedPlatform => CaptureError::Unsupported,
        Old::NotReady(n) => CaptureError::NotReady(match n {
            OldNotReady::AwaitingPortalPermission | OldNotReady::AwaitingProjection => {
                NotReady::AwaitingPermission
            }
            OldNotReady::AwaitingFirstFrame => NotReady::AwaitingFirstFrame,
            OldNotReady::NoFrameYet => NotReady::NoFrameYet,
            OldNotReady::StreamRestarting => NotReady::StreamRestarting,
        }),
        other => CaptureError::Backend {
            op,
            source: cause(other),
        },
    }
}

pub(crate) fn input_error(op: &'static str, e: sqyre_ports::AutomationError) -> InputError {
    match e {
        sqyre_ports::AutomationError::Unsupported(_) => InputError::Unsupported { op },
        other => InputError::Backend {
            op,
            source: cause(other),
        },
    }
}

/// A failure activating `window`.
pub(crate) fn focus_error(window: &WindowInfo, e: sqyre_ports::AutomationError) -> FocusError {
    match e {
        sqyre_ports::AutomationError::WindowNotFound { .. } => FocusError::NotFound {
            binding: WindowBinding {
                process_path: window.process_key().to_string(),
                window_title: window.title.clone(),
            },
        },
        sqyre_ports::AutomationError::Unsupported(_) => FocusError::Unsupported,
        other => FocusError::Backend {
            op: "activate a window",
            source: cause(other),
        },
    }
}

/// A failure listing windows.
pub(crate) fn list_error(op: &'static str, e: sqyre_ports::CaptureError) -> FocusError {
    match e {
        sqyre_ports::CaptureError::UnsupportedPlatform => FocusError::Unsupported,
        other => FocusError::Backend {
            op,
            source: cause(other),
        },
    }
}

pub(crate) fn window(w: sqyre_ports::WindowInfo) -> WindowInfo {
    WindowInfo {
        title: w.title,
        process_name: w.process_name,
        process_path: w.process_path,
        icon: w.icon.map(|i| ProcessIcon {
            width: i.width,
            height: i.height,
            rgba: i.rgba,
        }),
    }
}

/// One way only (the probe reads old rows, nothing writes them
/// back): exhaustive over the old list, held to the new list's
/// length by the mapping test.
#[cfg(any(test, target_os = "linux", target_os = "windows"))]
pub(crate) mod perm_status {
    pub(crate) fn from_old(v: sqyre_ports::PermStatus) -> crate::probe::PermStatus {
        use crate::probe::PermStatus;
        match v {
            sqyre_ports::PermStatus::Granted => PermStatus::Granted,
            sqyre_ports::PermStatus::Needed => PermStatus::Needed,
            sqyre_ports::PermStatus::Checking => PermStatus::Checking,
            sqyre_ports::PermStatus::NotRequired => PermStatus::NotRequired,
            sqyre_ports::PermStatus::Unavailable => PermStatus::Unavailable,
            sqyre_ports::PermStatus::Unknown => PermStatus::Unknown,
        }
    }
}

/// One probe permission row, in the new row type.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn permission_row(item: &sqyre_probe::PermissionItem) -> crate::probe::PermissionRow {
    crate::probe::PermissionRow {
        id: item.id.to_string(),
        title: item.title.to_string(),
        summary: item.summary.to_string(),
        status: perm_status::from_old(item.status),
        detail: item.detail.clone(),
        setup_steps: item.setup_steps.clone(),
        copy_command: item.copy_command.clone(),
    }
}

/// A kept hook's event, in the new keys and buttons.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn hook_event(e: sqyre_hotkeys::HookEvent) -> sqyre_next_bridges::HookEvent {
    use sqyre_hotkeys::HookEvent as Old;
    use sqyre_next_bridges::HookEvent as New;
    match e {
        Old::Key { key: k, pressed } => New::Key {
            key: key::from_old(k),
            pressed,
        },
        Old::Button {
            button: b,
            pressed,
            at,
        } => New::Button {
            button: button::from_old(b),
            pressed,
            at,
        },
        Old::Move { x, y } => New::Move { x, y },
    }
}

#[cfg(test)]
mod tests;
