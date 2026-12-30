//! Hotkeys check: start the global hook (or infer it in-app).

use crate::{timed, Capability, CapabilityResult};
use sqyre_hotkeys::{HotkeyBackend, OsHooks};
use sqyre_ports::diag::cap_log;
use sqyre_ports::diag::LogType;
use std::collections::BTreeMap;

/// The evdev hook reads `/dev/input`; say so up front when it cannot.
fn evdev_unreadable(backend: HotkeyBackend) -> Option<CapabilityResult> {
    if backend != HotkeyBackend::Evdev || crate::permissions::user_can_open_evdev() {
        return None;
    }
    cap_log(
        LogType::PermissionChecks.failed(),
        "HOTKEY",
        "fail",
        "reason=evdev_unreadable",
    );
    Some(CapabilityResult::fail(
        "cannot open /dev/input (evdev unavailable)",
    ))
}

pub(crate) fn probe_hotkeys_inferred(caps: &mut BTreeMap<Capability, CapabilityResult>) {
    caps.insert(
        Capability::HotkeysStart,
        timed(|| {
            let backend = OsHooks::backend();
            if let Some(fail) = evdev_unreadable(backend) {
                return fail;
            }
            let backend = backend.as_str();
            cap_log(
                LogType::PermissionChecks,
                "HOTKEY",
                "ok",
                &format!("backend={backend} inferred"),
            );
            CapabilityResult {
                backend: Some(backend.into()),
                reason: Some("inferred (global hooks already owned by Sqyre)".into()),
                ..CapabilityResult::ok()
            }
        }),
    );
}

/// Start and stop the hooks the app runs.
pub(crate) fn probe_hotkeys(caps: &mut BTreeMap<Capability, CapabilityResult>) {
    caps.insert(
        Capability::HotkeysStart,
        timed(|| {
            let backend = OsHooks::backend().as_str();
            match OsHooks::check() {
                Ok(()) => {
                    cap_log(
                        LogType::PermissionChecks,
                        "HOTKEY",
                        "ok",
                        &format!("backend={backend}"),
                    );
                    CapabilityResult::ok_on(backend)
                }
                Err(e) => {
                    let error = e.with_causes();
                    cap_log(
                        LogType::PermissionChecks.failed(),
                        "HOTKEY",
                        "fail",
                        &format!("backend={backend} error={error}"),
                    );
                    CapabilityResult::fail(error)
                }
            }
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CapStatus;
    use std::collections::BTreeMap;

    #[test]
    fn in_app_infers_hotkeys_without_starting_hooks() {
        let mut caps = BTreeMap::new();
        probe_hotkeys_inferred(&mut caps);
        let cap = caps.get(&Capability::HotkeysStart).expect("hotkeys cap");
        if evdev_unreadable(OsHooks::backend()).is_some() {
            assert_eq!(cap.status, CapStatus::Fail);
        } else {
            assert_eq!(cap.status, CapStatus::Ok);
            assert_eq!(cap.backend.as_deref(), Some(OsHooks::backend().as_str()));
            assert!(cap.reason.as_deref().unwrap_or("").contains("inferred"));
        }
    }
}
