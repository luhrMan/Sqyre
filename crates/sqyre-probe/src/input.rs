//! Input check: the automation backend the app's run would open.

use crate::{timed, Capability, CapabilityResult, SessionReport};
use sqyre_ports::diag::cap_log;
use sqyre_ports::diag::LogType;
use std::collections::BTreeMap;

pub(crate) fn probe_input(
    session: &SessionReport,
    caps: &mut BTreeMap<Capability, CapabilityResult>,
) {
    #[cfg(not(target_os = "linux"))]
    let _ = session;
    // The same choice the app's run makes.
    #[cfg(target_os = "linux")]
    let input = sqyre_capture::linux_input();
    #[cfg(target_os = "linux")]
    if let sqyre_capture::LinuxInput::Portal { portal, .. } = &input {
        caps.insert(
            Capability::InputOpen,
            timed(|| {
                if sqyre_capture::portal_input_ready()
                    || sqyre_capture::portal_remote_desktop_granted()
                {
                    // The capturer returns on the first frame, which on COSMIC can
                    // precede the EIS device resume. Wait out that handshake.
                    return match portal.ensure() {
                        Ok(()) => {
                            cap_log(LogType::PermissionChecks, "INPUT", "ok", "backend=eis");
                            CapabilityResult::ok_on("eis")
                        }
                        Err(e) => {
                            cap_log(
                                LogType::PermissionChecks.failed(),
                                "INPUT",
                                "fail",
                                "reason=eis_not_ready",
                            );
                            CapabilityResult::fail(e.to_string())
                        }
                    };
                }
                if sqyre_capture::portal_screencast_granted() {
                    cap_log(
                        LogType::PermissionChecks.failed(),
                        "INPUT",
                        "fail",
                        "reason=no_remote_interaction",
                    );
                    CapabilityResult::fail(String::from(
                        "enable Allow Remote Interaction in the screen share dialog",
                    ))
                } else {
                    cap_log(
                        LogType::PermissionChecks.failed(),
                        "INPUT",
                        "fail",
                        "reason=portal_input_not_granted",
                    );
                    CapabilityResult::fail(String::from(
                        "grant screen share with Allow Remote Interaction so mouse playback works",
                    ))
                }
            }),
        );
        caps.insert(
            Capability::InputWaylandImpl,
            if sqyre_capture::portal_input_ready() {
                CapabilityResult::ok_on("eis")
            } else {
                CapabilityResult::pending("RemoteDesktop EIS (combined ScreenCast session)")
            },
        );
        return;
    }

    caps.insert(
        Capability::InputOpen,
        timed(|| {
            // The backend a run would open, and whether it opened; `None` where
            // there is no desktop session to probe.
            // XTest opens its connection on first use: query the pointer to
            // reach the X server the way a run would.
            #[cfg(target_os = "linux")]
            let opened = {
                let x11 = match &input {
                    sqyre_capture::LinuxInput::X11(x11) => x11,
                    sqyre_capture::LinuxInput::Portal { xwayland, .. } => xwayland,
                };
                Some(x11.pointer().map(|_| "xtest").ok_or_else(|| {
                    sqyre_capture::AutomationError::Message("cannot reach the X server".into())
                }))
            };
            // SendInput needs no connection: there is nothing to open.
            #[cfg(target_os = "windows")]
            let opened = Some(Ok::<_, sqyre_capture::AutomationError>("sendinput"));
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            let opened = None::<Result<&str, sqyre_capture::AutomationError>>;
            match opened {
                None => CapabilityResult::skip("desktop sessions only"),
                Some(Ok(backend)) => {
                    cap_log(
                        LogType::PermissionChecks,
                        "INPUT",
                        "ok",
                        &format!("backend={backend}"),
                    );
                    CapabilityResult::ok_on(backend)
                }
                Some(Err(e)) => {
                    cap_log(
                        LogType::PermissionChecks.failed(),
                        "INPUT",
                        "fail",
                        &format!("error={e}"),
                    );
                    CapabilityResult::fail(e.to_string())
                }
            }
        }),
    );

    #[cfg(target_os = "linux")]
    if session.kind.is_wayland() && session.display.is_none() {
        caps.insert(
            Capability::InputWaylandImpl,
            CapabilityResult::pending("uinput backend not implemented"),
        );
    }
}
