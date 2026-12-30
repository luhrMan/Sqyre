//! Window checks: list and active window.

use crate::{timed, Capability, CapabilityResult, ProbeOptions};
use sqyre_ports::diag::cap_log;
use sqyre_ports::diag::LogType;
use std::collections::BTreeMap;

pub(crate) fn probe_windows(
    caps: &mut BTreeMap<Capability, CapabilityResult>,
    opts: &ProbeOptions,
) {
    if opts.in_app {
        for key in [Capability::WindowsList, Capability::WindowsActive] {
            caps.insert(key, CapabilityResult::skip("skipped (in-app probe)"));
        }
        return;
    }
    caps.insert(
        Capability::WindowsList,
        timed(|| match sqyre_capture::list_open_windows() {
            Ok(wins) => {
                cap_log(
                    LogType::PermissionChecks,
                    "FOCUS",
                    "ok",
                    &format!("list count={}", wins.len()),
                );
                CapabilityResult {
                    count: Some(wins.len()),
                    ..CapabilityResult::ok()
                }
            }
            Err(e) => CapabilityResult::fail(e.to_string()),
        }),
    );

    caps.insert(
        Capability::WindowsActive,
        timed(|| match sqyre_capture::get_active_window() {
            Ok(Some(w)) => CapabilityResult {
                size: Some(w.title),
                ..CapabilityResult::ok()
            },
            Ok(None) => CapabilityResult::skip("no active window"),
            Err(e) => CapabilityResult::fail(e.to_string()),
        }),
    );

    #[cfg(target_os = "linux")]
    caps.insert(
        Capability::WindowsWaylandImpl,
        match sqyre_capture::linux::wayland::toplevel_focus_available() {
            Ok(()) => CapabilityResult::ok(),
            Err(e) => CapabilityResult::pending(e.to_string()),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CapStatus;
    use std::collections::BTreeMap;

    #[test]
    fn in_app_skips_window_enumeration() {
        let mut caps = BTreeMap::new();
        let opts = ProbeOptions {
            in_app: true,
            ..ProbeOptions::default()
        };
        probe_windows(&mut caps, &opts);
        for key in [Capability::WindowsList, Capability::WindowsActive] {
            assert_eq!(caps.get(&key).map(|c| &c.status), Some(&CapStatus::Skip));
        }
    }
}
