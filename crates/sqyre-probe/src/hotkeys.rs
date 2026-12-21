//! Hotkeys check: start the global hook (or infer it in-app).

use crate::{timed, CapStatus, Capability, CapabilityResult};
use sqyre_hotkeys::{HotkeyBackend, HotkeyCallbacks, HotkeyService};
use sqyre_next_ports::diag::cap_log;
use std::collections::BTreeMap;

/// The hook the app's [`sqyre_hotkeys::default_hotkeys`] would start.
fn default_service() -> Box<dyn HotkeyService> {
    sqyre_hotkeys::default_hotkeys().0
}

/// The evdev hook reads `/dev/input`; say so up front when it cannot.
fn evdev_unreadable(backend: HotkeyBackend) -> Option<CapabilityResult> {
    if backend != HotkeyBackend::Evdev || crate::permissions::user_can_open_evdev() {
        return None;
    }
    cap_log("HOTKEY", "fail", "reason=evdev_unreadable");
    Some(CapabilityResult::fail(
        "cannot open /dev/input (evdev unavailable)",
    ))
}

pub(crate) fn probe_hotkeys_inferred(caps: &mut BTreeMap<Capability, CapabilityResult>) {
    caps.insert(
        Capability::HotkeysStart,
        timed(|| {
            let backend = default_service().backend();
            if let Some(fail) = evdev_unreadable(backend) {
                return fail;
            }
            let backend = backend.as_str();
            cap_log("HOTKEY", "ok", &format!("backend={backend} inferred"));
            CapabilityResult {
                status: CapStatus::Ok,
                backend: Some(backend.into()),
                reason: Some("inferred (global hooks already owned by Sqyre)".into()),
                ..CapabilityResult::default()
            }
        }),
    );
}

pub(crate) fn probe_hotkeys(caps: &mut BTreeMap<Capability, CapabilityResult>) {
    caps.insert(
        Capability::HotkeysStart,
        timed(|| {
            let mut hk = default_service();
            let backend = hk.backend();
            if let Some(fail) = evdev_unreadable(backend) {
                return fail;
            }
            let backend = backend.as_str();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                hk.start(HotkeyCallbacks::default()).map(|()| hk)
            }));
            match result {
                Ok(Ok(mut hk)) => {
                    cap_log("HOTKEY", "ok", &format!("backend={backend}"));
                    hk.stop();
                    CapabilityResult {
                        status: CapStatus::Ok,
                        backend: Some(backend.into()),
                        ..CapabilityResult::default()
                    }
                }
                Ok(Err(e)) => {
                    cap_log("HOTKEY", "fail", &format!("error={e}"));
                    CapabilityResult::fail(e.to_string())
                }
                Err(_) => {
                    cap_log("HOTKEY", "fail", "reason=backend_panicked");
                    CapabilityResult::fail(
                        "hotkey backend panicked (no display / headless environment?)",
                    )
                }
            }
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn in_app_infers_hotkeys_without_starting_hooks() {
        let mut caps = BTreeMap::new();
        probe_hotkeys_inferred(&mut caps);
        let cap = caps.get(&Capability::HotkeysStart).expect("hotkeys cap");
        if evdev_unreadable(default_service().backend()).is_some() {
            assert_eq!(cap.status, CapStatus::Fail);
        } else {
            assert_eq!(cap.status, CapStatus::Ok);
            assert_eq!(
                cap.backend.as_deref(),
                Some(default_service().backend().as_str())
            );
            assert!(cap.reason.as_deref().unwrap_or("").contains("inferred"));
        }
    }
}
