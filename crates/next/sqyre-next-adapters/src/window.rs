//! Listing and activating windows, over `sqyre-capture`.

use crate::map;
use sqyre_capture::OsWindowFocuser;
use sqyre_next_ports::{FocusError, WindowFocuser, WindowInfo};

/// The OS window list and focus.
///
/// Which window a binding means is the ports' one rule on every OS
/// (decision 10); this only lists and activates.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsWindows;

impl WindowFocuser for OsWindows {
    fn list(&self) -> Result<Vec<WindowInfo>, FocusError> {
        sqyre_capture::list_open_windows()
            .map(|ws| ws.into_iter().map(map::window).collect())
            .map_err(|e| map::list_error("list windows", e))
    }

    fn active(&self) -> Result<Option<WindowInfo>, FocusError> {
        sqyre_capture::get_active_window()
            .map(|w| w.map(map::window))
            .map_err(|e| map::list_error("read the active window", e))
    }

    fn activate(&self, window: &WindowInfo) -> Result<(), FocusError> {
        sqyre_ports::WindowFocuser::focus(&OsWindowFocuser, window.process_key(), &window.title)
            .map_err(|e| map::focus_error(window, e))
    }
}
