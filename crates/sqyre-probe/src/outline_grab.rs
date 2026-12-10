//! Outline and grab overlay checks.

use crate::{timed, CapStatus, CapabilityResult, ProbeOptions};
use sqyre_ports::cap_log;
use std::collections::BTreeMap;

pub(crate) fn probe_outline_grab(
    caps: &mut BTreeMap<String, CapabilityResult>,
    opts: &ProbeOptions,
) {
    if opts.in_app {
        caps.insert(
            "outline.open".into(),
            CapabilityResult::skip("skipped (in-app probe)"),
        );
        caps.insert(
            "grab.open".into(),
            CapabilityResult::skip("skipped (in-app probe)"),
        );
        return;
    }
    caps.insert(
        "outline.open".into(),
        timed(|| match sqyre_capture::SelectionOutline::open() {
            Ok(o) => {
                cap_log("OUTLINE", "ok", "backend=x11");
                drop(o);
                CapabilityResult {
                    status: CapStatus::Ok,
                    backend: Some("x11".into()),
                    ..CapabilityResult::default()
                }
            }
            Err(e) => {
                cap_log("OUTLINE", "fail", &format!("error={e}"));
                CapabilityResult::fail(e.to_string())
            }
        }),
    );

    caps.insert(
        "grab.open".into(),
        timed(|| match sqyre_capture::SelectionGrab::open() {
            Ok(g) => {
                cap_log("GRAB", "ok", "backend=x11");
                drop(g);
                CapabilityResult {
                    status: CapStatus::Ok,
                    backend: Some("x11".into()),
                    ..CapabilityResult::default()
                }
            }
            Err(e) => {
                cap_log("GRAB", "fail", &format!("error={e}"));
                CapabilityResult::fail(e.to_string())
            }
        }),
    );

    #[cfg(target_os = "linux")]
    {
        caps.insert(
            "outline.wayland_impl".into(),
            match sqyre_capture::linux::wayland::layer_outline_available() {
                Ok(()) => CapabilityResult::ok(),
                Err(e) => CapabilityResult::pending(e.to_string()),
            },
        );
        caps.insert(
            "grab.wayland_impl".into(),
            match sqyre_capture::linux::wayland::layer_grab_available() {
                Ok(()) => CapabilityResult::ok(),
                Err(e) => CapabilityResult::pending(e.to_string()),
            },
        );
        caps.insert(
            "overlay.wayland_impl".into(),
            match sqyre_capture::linux::wayland::layer_overlay_available() {
                Ok(()) => CapabilityResult::ok(),
                Err(e) => CapabilityResult::pending(e.to_string()),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn in_app_skips_outline_grab() {
        let mut caps = BTreeMap::new();
        let opts = ProbeOptions {
            in_app: true,
            ..ProbeOptions::default()
        };
        probe_outline_grab(&mut caps, &opts);
        assert_eq!(
            caps.get("outline.open").map(|c| &c.status),
            Some(&CapStatus::Skip)
        );
        assert_eq!(
            caps.get("grab.open").map(|c| &c.status),
            Some(&CapStatus::Skip)
        );
    }
}
