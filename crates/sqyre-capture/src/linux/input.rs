//! Which input providers `OsAutomation` uses in this Linux session.

use sqyre_ports::LinuxInput;
use std::sync::Arc;

/// Portal EIS on Wayland (with the `portal-capture` feature), XTest otherwise.
/// The app and the probe both call this, so they never disagree.
pub fn linux_input() -> LinuxInput {
    #[cfg(feature = "portal-capture")]
    if super::LinuxSessionInfo::detect().session_kind == sqyre_ports::LinuxSessionKind::Wayland {
        return LinuxInput::Portal(Arc::new(super::wayland::PortalEisInput));
    }
    LinuxInput::X11(Arc::new(super::x11::keys::XTestKeys))
}
