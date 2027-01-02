//! The Linux marks: layer-shell surfaces where the compositor offers them,
//! else X11 windows (X11, or XWayland on a compositor without layer-shell).

use crate::linux::session::LinuxSessionInfo;
use crate::linux::wayland::marks::LayerMarks;
use crate::linux::x11::marks::X11Marks;
use crate::marks::Marks;
use crate::CaptureError;
use sqyre_domain::{LogType, Rgb};
use sqyre_ports::outline_geometry::MarkFill;

/// The session's marks in `color`, none created yet.
pub(crate) fn open(fill: MarkFill, color: Rgb) -> Result<Box<dyn Marks>, CaptureError> {
    let session = LinuxSessionInfo::detect();
    if session.uses_layer_shell() {
        match LayerMarks::open(fill, color) {
            Ok(layer) => return Ok(Box::new(layer)),
            Err(e) => {
                sqyre_ports::diag::cap_log(
                    LogType::DesktopMarks.failed(),
                    "OUTLINE",
                    "layer-fail",
                    &format!("falling back to X11: {e}"),
                );
            }
        }
    }
    Ok(Box::new(X11Marks::open(fill, color)?))
}
