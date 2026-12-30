//! Linux overlay button host: layer-shell when available, else X11.

pub mod wayland;
pub mod x11;

use crate::host_common::HostQueues;
use crate::host_handle::{HostHandle, HostStartError};
use sqyre_domain::LogType;
use sqyre_ports::{CaptureSession, MonitorLayout};
use std::sync::Arc;

/// Prefer layer-shell when the compositor can configure an overlay surface.
pub fn start(
    queues: HostQueues,
    session: Arc<dyn CaptureSession>,
    monitors: Arc<dyn MonitorLayout>,
) -> Result<HostHandle, HostStartError> {
    if crate::host::has_wayland() && crate::host::layer_overlay_available() {
        match crate::linux::wayland::start(
            queues.clone(),
            Arc::clone(&session),
            Arc::clone(&monitors),
        ) {
            Ok(host) => return Ok(host),
            Err(e) => {
                sqyre_ports::diag::note(
                    LogType::OverlayButtons.failed(),
                    &format!("overlay: layer-shell host failed, falling back to X11: {e}"),
                );
            }
        }
    }
    crate::linux::x11::start(queues, session, monitors)
}
