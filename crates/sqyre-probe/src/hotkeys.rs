//! Hotkeys check: start the global hook (or infer it in-app).

use crate::{timed, CapStatus, CapabilityResult, SessionReport};
use sqyre_hotkeys::HotkeyCallbacks;
use sqyre_ports::cap_log;
use std::collections::BTreeMap;

fn hotkeys_backend_label() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "win32-llhook"
    }
    #[cfg(target_os = "linux")]
    {
        if sqyre_hotkeys::linux_uses_evdev_grab() {
            "evdev"
        } else {
            "rdev-x11"
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        "null"
    }
}

pub(crate) fn probe_hotkeys_inferred(
    session: &SessionReport,
    caps: &mut BTreeMap<String, CapabilityResult>,
) {
    #[cfg(not(target_os = "linux"))]
    let _ = session;
    caps.insert(
        "hotkeys.start".into(),
        timed(|| {
            let backend = hotkeys_backend_label();
            #[cfg(target_os = "linux")]
            if session.session_type == "wayland" && !crate::permissions::user_can_open_evdev() {
                cap_log("HOTKEY", "fail", "reason=evdev_unreadable");
                return CapabilityResult::fail("cannot open /dev/input (evdev unavailable)");
            }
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

pub(crate) fn probe_hotkeys(
    session: &SessionReport,
    caps: &mut BTreeMap<String, CapabilityResult>,
) {
    #[cfg(not(target_os = "linux"))]
    let _ = session;
    caps.insert(
        "hotkeys.start".into(),
        timed(|| {
            let backend = hotkeys_backend_label();
            #[cfg(target_os = "linux")]
            if session.session_type == "wayland" && !crate::permissions::user_can_open_evdev() {
                cap_log("HOTKEY", "fail", "reason=evdev_unreadable");
                return CapabilityResult::fail("cannot open /dev/input (evdev unavailable)");
            }
            let result = std::panic::catch_unwind(|| {
                let (mut hk, _, _, _, _) = sqyre_hotkeys::default_hotkeys();
                hk.start(HotkeyCallbacks::default()).map(|()| hk)
            });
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
        let session = SessionReport {
            session_type: "wayland".into(),
            desktop: Some("GNOME".into()),
            compositor: None,
            portal_version: None,
            display: Some(":0".into()),
            wayland_display: Some("wayland-0".into()),
            capture_backend: Some("portal+pipewire".into()),
        };
        probe_hotkeys_inferred(&session, &mut caps);
        let cap = caps.get("hotkeys.start").expect("hotkeys cap");
        #[cfg(target_os = "linux")]
        if !crate::permissions::user_can_open_evdev() {
            assert_eq!(cap.status, CapStatus::Fail);
        } else {
            assert_eq!(cap.status, CapStatus::Ok);
            assert!(cap.reason.as_deref().unwrap_or("").contains("inferred"));
        }
        #[cfg(not(target_os = "linux"))]
        assert_eq!(cap.status, CapStatus::Ok);
    }
}
