//! Each kept type, and each old type a kept crate speaks, as its new one.
//!
//! Enums that are the same list in both trees map by an exhaustive match,
//! written once per enum, so a variant added on the new side does not
//! compile until it is mapped (the mapping tests hold the lists the same
//! length, by wire name).

use sqyre_next_ports::BackendCause;
use std::sync::Arc;

/// Both ways, for an enum production reads in both directions (the hook
/// feed reads old keys and buttons). `from_old` exists only where that
/// feed or a test runs.
macro_rules! both_ways_enum {
    ($module:ident: $new:path, $old:path { $($variant:ident),+ $(,)? }) => {
        pub(crate) mod $module {
            use $new as New;
            use $old as Old;

            #[cfg(test)]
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

/// A kept crate's error, as a port error's source.
pub(crate) fn cause(e: impl std::error::Error + Send + Sync + 'static) -> BackendCause {
    Arc::new(e)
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
