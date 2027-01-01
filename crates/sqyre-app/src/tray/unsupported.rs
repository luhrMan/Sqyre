//! No system tray on this platform.

use sqyre_ports::TrayError;

use super::BackendLink;

/// Never constructed: installing always fails.
pub(super) enum Backend {}

impl Backend {
    pub(super) fn install(_link: BackendLink) -> Result<Self, TrayError> {
        Err(TrayError::Unsupported)
    }

    pub(super) fn sync_hidden(&self, _hidden: bool) {
        match *self {}
    }

    pub(super) fn set_icon(&self, _rgba: Vec<u8>, _width: u32, _height: u32) {
        match *self {}
    }
}
