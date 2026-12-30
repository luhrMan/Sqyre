//! Capture checks: open, rect grab, monitors, pointer.

use crate::{
    fnv1a_hex, timed, CapStatus, Capability, CapabilityResult, ProbeOptions, SessionReport,
};
use sqyre_capture::DesktopRect;
use sqyre_ports::diag::cap_log;
use sqyre_ports::diag::LogType;
use std::collections::BTreeMap;

pub(crate) fn probe_capture(
    session: &SessionReport,
    caps: &mut BTreeMap<Capability, CapabilityResult>,
    opts: &ProbeOptions,
) {
    let backend = session
        .capture_backend
        .clone()
        .unwrap_or_else(|| "unknown".into());

    caps.insert(
        Capability::CaptureOpen,
        timed(|| {
            if opts.in_app && sqyre_capture::shared_capturer_open_may_block() {
                return match sqyre_capture::shared_capturer_if_ready() {
                    Some(Ok(_)) => {
                        cap_log(
                            LogType::PermissionChecks,
                            "CAP",
                            "ok",
                            &format!("backend={backend} op=open"),
                        );
                        CapabilityResult::ok_on(backend.clone())
                    }
                    Some(Err(e)) => {
                        cap_log(
                            LogType::PermissionChecks.failed(),
                            "CAP",
                            "fail",
                            &format!("error={e} op=open"),
                        );
                        CapabilityResult {
                            backend: Some(backend.clone()),
                            ..CapabilityResult::fail(e.to_string())
                        }
                    }
                    None => CapabilityResult::pending("waiting for portal ScreenCast permission"),
                };
            }
            match sqyre_capture::shared_capturer() {
                Ok(_) => {
                    cap_log(
                        LogType::PermissionChecks,
                        "CAP",
                        "ok",
                        &format!("backend={backend} op=open"),
                    );
                    CapabilityResult::ok_on(backend.clone())
                }
                Err(e) => {
                    cap_log(
                        LogType::PermissionChecks.failed(),
                        "CAP",
                        "fail",
                        &format!("error={e} op=open"),
                    );
                    CapabilityResult {
                        backend: Some(backend.clone()),
                        ..CapabilityResult::fail(e.to_string())
                    }
                }
            }
        }),
    );

    let capture_open_pending = matches!(
        caps.get(&Capability::CaptureOpen).map(|c| &c.status),
        Some(CapStatus::Pending)
    );

    caps.insert(
        Capability::CaptureRect,
        timed(|| {
            if capture_open_pending {
                return CapabilityResult::pending("waiting for portal ScreenCast permission");
            }
            // A portal crop restarts full-desktop frame copies.
            if opts.in_app {
                return CapabilityResult::skip("skipped frame grab (in-app probe)");
            }
            let Ok(capturer) = sqyre_capture::shared_capturer() else {
                return CapabilityResult::fail("capture.open failed");
            };
            let vb = match capturer.virtual_bounds_ref() {
                Ok(v) => v,
                Err(e) => return CapabilityResult::fail(e.to_string()),
            };
            let w = vb.w.clamp(1, 128);
            let h = vb.h.clamp(1, 128);
            let rect = DesktopRect {
                x: vb.x,
                y: vb.y,
                w,
                h,
            };
            match capturer.capture_rect_ref(rect) {
                Ok(img) => {
                    let checksum = fnv1a_hex(img.as_raw());
                    let size = format!("{}x{}", img.width(), img.height());
                    cap_log(
                        LogType::PermissionChecks,
                        "CAP",
                        "ok",
                        &format!("backend={backend} rect={size} checksum={checksum}"),
                    );
                    CapabilityResult {
                        backend: Some(backend.clone()),
                        size: Some(size),
                        checksum: Some(checksum),
                        ..CapabilityResult::ok()
                    }
                }
                Err(e) => {
                    cap_log(
                        LogType::PermissionChecks.failed(),
                        "CAP",
                        "fail",
                        &format!("error={e} op=rect"),
                    );
                    CapabilityResult::fail(e.to_string())
                }
            }
        }),
    );

    caps.insert(
        Capability::CaptureMultiMonitor,
        timed(|| {
            if capture_open_pending {
                return CapabilityResult::pending("waiting for portal ScreenCast permission");
            }
            let Ok(capturer) = sqyre_capture::shared_capturer() else {
                return CapabilityResult::skip("capture.open failed");
            };
            match capturer.monitor_rects_ref() {
                Ok(sizes) if sizes.len() > 1 => CapabilityResult {
                    count: Some(sizes.len()),
                    ..CapabilityResult::ok()
                },
                Ok(sizes) => CapabilityResult::skip(format!("single monitor ({})", sizes.len())),
                Err(e) => CapabilityResult::fail(e.to_string()),
            }
        }),
    );

    caps.insert(
        Capability::CapturePointer,
        timed(|| {
            #[cfg(target_os = "linux")]
            {
                if capture_open_pending {
                    return CapabilityResult::pending("waiting for portal ScreenCast permission");
                }
                if session.capture_backend.as_deref() == Some("portal+pipewire") {
                    return CapabilityResult::skip("portal capture has no pointer API");
                }
                let Ok(cap) = sqyre_capture::shared_capturer() else {
                    return CapabilityResult::fail("capture.open failed");
                };
                match cap.pointer_position() {
                    Ok((x, y)) => {
                        cap_log(
                            LogType::PermissionChecks,
                            "CAP",
                            "ok",
                            &format!("pointer={x},{y}"),
                        );
                        CapabilityResult {
                            size: Some(format!("{x},{y}")),
                            ..CapabilityResult::ok()
                        }
                    }
                    Err(e) => CapabilityResult::fail(e.to_string()),
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
                CapabilityResult::skip("Linux X11 only")
            }
        }),
    );

    // Wayland-native capture implementation status.
    #[cfg(target_os = "linux")]
    if session.capture_backend.as_deref() == Some("portal+pipewire") {
        caps.insert(
            Capability::CaptureWaylandImpl,
            if sqyre_capture::linux::wayland::portal_capture_implemented() {
                CapabilityResult::ok()
            } else {
                CapabilityResult::pending("portal ScreenCast backend not implemented")
            },
        );
    }
}
