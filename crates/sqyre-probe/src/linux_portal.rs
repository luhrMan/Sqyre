//! XDG Desktop Portal probes (ScreenCast, GlobalShortcuts).

use crate::{CapStatus, Capability, CapabilityResult, ProbeOptions, SessionReport};
use sqyre_ports::diag::cap_log;
use sqyre_ports::diag::LogType;
use std::collections::BTreeMap;
use std::time::Duration;

/// Best-effort portal version string from `busctl` (no hard dependency on portal running).
pub fn portal_version() -> Option<String> {
    let out = std::process::Command::new("busctl")
        .args([
            "--user",
            "get-property",
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Introspectable",
            "version",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let ver = text.trim().trim_matches('"').trim();
    if ver.is_empty() {
        None
    } else {
        Some(ver.to_string())
    }
}

pub fn probe_portal(
    session: &SessionReport,
    caps: &mut BTreeMap<Capability, CapabilityResult>,
    opts: &ProbeOptions,
) {
    caps.insert(
        Capability::PortalVersion,
        match session.portal_version.clone() {
            Some(v) => CapabilityResult {
                size: Some(v),
                ..CapabilityResult::ok()
            },
            None => CapabilityResult::skip("portal version unavailable (busctl)"),
        },
    );

    caps.insert(
        Capability::PortalScreencast,
        probe_screencast(session, caps, opts),
    );
    caps.insert(
        Capability::PortalGlobalShortcuts,
        probe_global_shortcuts(session),
    );
    caps.insert(
        Capability::CaptureWaylandPortal,
        match sqyre_capture::linux::wayland::portal_capture_available() {
            Ok(()) => CapabilityResult::ok(),
            Err(e) => CapabilityResult::pending(e.to_string()),
        },
    );
}

fn probe_screencast(
    session: &SessionReport,
    caps: &BTreeMap<Capability, CapabilityResult>,
    opts: &ProbeOptions,
) -> CapabilityResult {
    if !session.kind.is_wayland() {
        return CapabilityResult::skip("X11/XWayland session — portal screencast optional");
    }

    // capture.open already negotiated ScreenCast + PipeWire — do not open a second session.
    if screencast_verified_via_capture(caps) {
        cap_log(
            LogType::PermissionChecks,
            "PORTAL",
            "ok",
            "interface=ScreenCast via=capture.open",
        );
        return CapabilityResult::ok_on("portal");
    }

    if matches!(
        caps.get(&Capability::CaptureOpen).map(|c| &c.status),
        Some(CapStatus::Pending)
    ) {
        return CapabilityResult::pending("waiting for portal ScreenCast permission");
    }

    if matches!(
        caps.get(&Capability::CaptureOpen).map(|c| &c.status),
        Some(CapStatus::Fail)
    ) {
        return CapabilityResult {
            status: CapStatus::Fail,
            error: caps
                .get(&Capability::CaptureOpen)
                .and_then(|c| c.error.clone().or_else(|| c.reason.clone())),
            ..CapabilityResult::default()
        };
    }

    if opts.in_app {
        return CapabilityResult::pending("skipped live ScreenCast session (in-app probe)");
    }

    use ashpd::desktop::screencast::Screencast;

    let result = match block_on_timeout(Duration::from_secs(4), || {
        pollster::block_on(async {
            let proxy = Screencast::new().await?;
            let _session = proxy
                .create_session(ashpd::desktop::CreateSessionOptions::default())
                .await?;
            Ok::<(), ashpd::Error>(())
        })
    }) {
        Ok(inner) => inner,
        Err(e) => {
            return CapabilityResult::fail(e.to_string());
        }
    };

    match result {
        Ok(()) => {
            cap_log(
                LogType::PermissionChecks,
                "PORTAL",
                "ok",
                "interface=ScreenCast",
            );
            CapabilityResult::ok_on("portal")
        }
        Err(ashpd::Error::Portal(_)) | Err(ashpd::Error::Response(_)) => {
            cap_log(
                LogType::PermissionChecks.failed(),
                "PORTAL",
                "denied",
                "interface=ScreenCast",
            );
            CapabilityResult::fail("portal ScreenCast denied or unavailable")
        }
        Err(e) => CapabilityResult::fail(e.to_string()),
    }
}

/// True when [`capture.open`] already proved portal ScreenCast on this run.
pub fn screencast_verified_via_capture(caps: &BTreeMap<Capability, CapabilityResult>) -> bool {
    matches!(
        caps.get(&Capability::CaptureOpen)
            .map(|c| (&c.status, c.backend.as_deref())),
        Some((CapStatus::Ok, Some("portal+pipewire")))
    )
}

fn probe_global_shortcuts(session: &SessionReport) -> CapabilityResult {
    if !session.kind.is_wayland() {
        return CapabilityResult::skip("X11 session — X11 RECORD hotkeys preferred");
    }

    use ashpd::desktop::global_shortcuts::GlobalShortcuts;

    let result = match block_on_timeout(Duration::from_secs(4), || {
        pollster::block_on(async { GlobalShortcuts::new().await })
    }) {
        Ok(inner) => inner,
        Err(e) => {
            return CapabilityResult::fail(e.to_string());
        }
    };

    match result {
        Ok(_proxy) => {
            cap_log(
                LogType::PermissionChecks,
                "PORTAL",
                "ok",
                "interface=GlobalShortcuts",
            );
            CapabilityResult::ok_on("portal")
        }
        Err(e) => CapabilityResult::fail(format!("GlobalShortcuts: {e}")),
    }
}

/// Portal call exceeded its time budget.
#[derive(Debug)]
struct PortalTimeout(u64);

impl std::fmt::Display for PortalTimeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "portal call timed out after {}s", self.0)
    }
}

fn block_on_timeout<T: Send + 'static>(
    timeout: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, PortalTimeout> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(timeout)
        .map_err(|_| PortalTimeout(timeout.as_secs().max(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screencast_dedupe_when_capture_open_ok() {
        let mut caps = BTreeMap::new();
        caps.insert(
            Capability::CaptureOpen,
            CapabilityResult::ok_on("portal+pipewire"),
        );
        assert!(screencast_verified_via_capture(&caps));
    }

    #[test]
    fn screencast_no_dedupe_when_xwayland_capture() {
        let mut caps = BTreeMap::new();
        caps.insert(Capability::CaptureOpen, CapabilityResult::ok_on("xwayland"));
        assert!(!screencast_verified_via_capture(&caps));
    }
}
