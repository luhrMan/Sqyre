//! Linux overlay button host: layer-shell when available, else X11.

pub(crate) mod wayland;
pub(crate) mod x11;

use crate::host_common::HostQueues;
use crate::host_handle::{HostHandle, HostStartError};

/// Prefer layer-shell when the compositor can configure an overlay surface.
pub(crate) fn start(queues: HostQueues) -> Result<HostHandle, HostStartError> {
    let session = sqyre_capture::LinuxSessionInfo::detect();
    if session.has_wayland && sqyre_capture::layer_overlay_available().is_ok() {
        match crate::linux::wayland::start(queues.clone()) {
            Ok(host) => return Ok(host),
            Err(e) => {
                sqyre_ports::note(&format!(
                    "overlay: layer-shell host failed, falling back to X11: {e}"
                ));
            }
        }
    }
    crate::linux::x11::start(queues)
}
