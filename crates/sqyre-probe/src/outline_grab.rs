//! Outline and grab overlay checks.

use crate::{timed, CapStatus, Capability, CapabilityResult, ProbeOptions};
use sqyre_ports::diag::cap_log;
use std::collections::BTreeMap;
use std::fmt::Display;

pub(crate) fn probe_outline_grab(
    caps: &mut BTreeMap<Capability, CapabilityResult>,
    opts: &ProbeOptions,
) {
    if opts.in_app {
        caps.insert(
            Capability::OutlineOpen,
            CapabilityResult::skip("skipped (in-app probe)"),
        );
        caps.insert(
            Capability::GrabOpen,
            CapabilityResult::skip("skipped (in-app probe)"),
        );
        return;
    }
    caps.insert(
        Capability::OutlineOpen,
        opened("OUTLINE", || sqyre_capture::OsMarkSurface::open(4)),
    );
    caps.insert(
        Capability::GrabOpen,
        opened("GRAB", sqyre_capture::SelectionGrab::open),
    );

    #[cfg(target_os = "linux")]
    {
        caps.insert(
            Capability::OutlineWaylandImpl,
            match sqyre_capture::linux::wayland::layer_outline_available() {
                Ok(()) => CapabilityResult::ok(),
                Err(e) => CapabilityResult::pending(e.to_string()),
            },
        );
        caps.insert(
            Capability::GrabWaylandImpl,
            match sqyre_capture::linux::wayland::layer_grab_available() {
                Ok(()) => CapabilityResult::ok(),
                Err(e) => CapabilityResult::pending(e.to_string()),
            },
        );
        caps.insert(
            Capability::OverlayWaylandImpl,
            match sqyre_capture::linux::wayland::layer_overlay_available() {
                Ok(()) => CapabilityResult::ok(),
                Err(e) => CapabilityResult::pending(e.to_string()),
            },
        );
    }
}

/// Opens and drops one X11 window, logged as `what`.
fn opened<T, E: Display>(what: &str, open: impl FnOnce() -> Result<T, E>) -> CapabilityResult {
    timed(|| match open() {
        Ok(_) => {
            cap_log(what, "ok", "backend=x11");
            CapabilityResult {
                status: CapStatus::Ok,
                backend: Some("x11".into()),
                ..CapabilityResult::default()
            }
        }
        Err(e) => {
            cap_log(what, "fail", &format!("error={e}"));
            CapabilityResult::fail(e.to_string())
        }
    })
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
            caps.get(&Capability::OutlineOpen).map(|c| &c.status),
            Some(&CapStatus::Skip)
        );
        assert_eq!(
            caps.get(&Capability::GrabOpen).map(|c| &c.status),
            Some(&CapStatus::Skip)
        );
    }
}
