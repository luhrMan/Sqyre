//! Window checks: list and active window.

use crate::{timed, CapStatus, CapabilityResult, ProbeOptions};
use sqyre_ports::cap_log;
use std::collections::BTreeMap;

pub(crate) fn probe_windows(caps: &mut BTreeMap<String, CapabilityResult>, opts: &ProbeOptions) {
    if opts.in_app {
        for key in ["windows.list", "windows.active"] {
            caps.insert(key.into(), CapabilityResult::skip("skipped (in-app probe)"));
        }
        return;
    }
    caps.insert(
        "windows.list".into(),
        timed(|| match sqyre_capture::list_open_windows() {
            Ok(wins) => {
                cap_log("FOCUS", "ok", &format!("list count={}", wins.len()));
                CapabilityResult {
                    status: CapStatus::Ok,
                    count: Some(wins.len()),
                    ..CapabilityResult::default()
                }
            }
            Err(e) => CapabilityResult::fail(e.to_string()),
        }),
    );

    caps.insert(
        "windows.active".into(),
        timed(|| match sqyre_capture::get_active_window() {
            Ok(Some(w)) => CapabilityResult {
                status: CapStatus::Ok,
                size: Some(w.title),
                ..CapabilityResult::default()
            },
            Ok(None) => CapabilityResult::skip("no active window"),
            Err(e) => CapabilityResult::fail(e.to_string()),
        }),
    );

    #[cfg(target_os = "linux")]
    caps.insert(
        "windows.wayland_impl".into(),
        match sqyre_capture::linux::wayland::toplevel_focus_available() {
            Ok(()) => CapabilityResult::ok(),
            Err(e) => CapabilityResult::pending(e.to_string()),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn in_app_skips_window_enumeration() {
        let mut caps = BTreeMap::new();
        let opts = ProbeOptions {
            in_app: true,
            ..ProbeOptions::default()
        };
        probe_windows(&mut caps, &opts);
        for key in ["windows.list", "windows.active"] {
            assert_eq!(caps.get(key).map(|c| &c.status), Some(&CapStatus::Skip));
        }
    }
}
