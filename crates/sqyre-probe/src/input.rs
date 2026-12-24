//! Input check: the automation backend the app's run would open.

use crate::{timed, CapStatus, Capability, CapabilityResult, SessionReport};
use sqyre_ports::diag::cap_log;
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
                            cap_log("INPUT", "ok", "backend=eis");
                            CapabilityResult {
                                status: CapStatus::Ok,
                                backend: Some("eis".into()),
                                ..CapabilityResult::default()
                            }
                        }
                        Err(e) => {
                            cap_log("INPUT", "fail", "reason=eis_not_ready");
                            CapabilityResult::fail(e.to_string())
                        }
                    };
                }
                if sqyre_capture::portal_screencast_granted() {
                    cap_log("INPUT", "fail", "reason=no_remote_interaction");
                    CapabilityResult::fail(String::from(
                        "enable Allow Remote Interaction in the screen share dialog",
                    ))
                } else {
                    cap_log("INPUT", "fail", "reason=portal_input_not_granted");
                    CapabilityResult::fail(String::from(
                        "grant screen share with Allow Remote Interaction so mouse playback works",
                    ))
                }
            }),
        );
        caps.insert(
            Capability::InputWaylandImpl,
            if sqyre_capture::portal_input_ready() {
                CapabilityResult {
                    status: CapStatus::Ok,
                    backend: Some("eis".into()),
                    ..CapabilityResult::default()
                }
            } else {
                CapabilityResult::pending("RemoteDesktop EIS (combined ScreenCast session)")
            },
        );
        return;
    }

    caps.insert(
        Capability::InputOpen,
        timed(|| {
            // XTest opens its connection on first use: query the pointer to
            // reach the X server the way a run would.
            #[cfg(target_os = "linux")]
            let x11 = match &input {
                sqyre_capture::LinuxInput::X11(x11) => x11,
                sqyre_capture::LinuxInput::Portal { xwayland, .. } => xwayland,
            };
            #[cfg(target_os = "linux")]
            let (open, backend) = (
                x11.pointer().map(|_| ()).ok_or_else(|| {
                    sqyre_capture::AutomationError::Message("cannot reach the X server".into())
                }),
                "xtest",
            );
            // SendInput needs no connection: there is nothing to open.
            #[cfg(target_os = "windows")]
            let (open, backend) = (Ok::<(), sqyre_capture::AutomationError>(()), "sendinput");
            // The app links this crate on Android but never runs the desktop
            // probe there (`settings::probe_permissions` is unavailable).
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            let (open, backend) = (
                Err::<(), _>(sqyre_capture::AutomationError::Message(
                    "the desktop probe does not check input on this platform".into(),
                )),
                "none",
            );
            match open {
                Ok(_) => {
                    cap_log("INPUT", "ok", &format!("backend={backend}"));
                    CapabilityResult {
                        status: CapStatus::Ok,
                        backend: Some(backend.into()),
                        ..CapabilityResult::default()
                    }
                }
                Err(e) => {
                    cap_log("INPUT", "fail", &format!("error={e}"));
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
