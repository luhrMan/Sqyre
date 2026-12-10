//! Input check: the automation backend the app's run would open.

use crate::{timed, CapStatus, Capability, CapabilityResult, SessionReport};
use sqyre_input::OsAutomation;
use sqyre_ports::cap_log;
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
    if let sqyre_ports::LinuxInput::Portal(portal) = &input {
        caps.insert(
            Capability::InputOpen,
            timed(|| {
                if sqyre_ports::portal_input_ready()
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
                if sqyre_ports::portal_screencast_granted() {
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
            if sqyre_ports::portal_input_ready() {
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
            // rustautogui's init panics are caught inside `OsAutomation::new`.
            #[cfg(target_os = "linux")]
            let (open, backend) = (OsAutomation::new(input), "xtest");
            #[cfg(target_os = "windows")]
            let (open, backend) = (OsAutomation::new(), "sendinput");
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            let (open, backend) = (OsAutomation::new(), "rustautogui");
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
