//! No system tray on this platform.

use super::{BackendLink, TrayError};

/// This platform has no system tray.
#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    #[error("system tray not supported on this platform")]
    Unsupported,
}

/// Never constructed: installing always fails.
pub(super) enum Backend {}

impl Backend {
    pub(super) fn install(_link: BackendLink) -> Result<Self, TrayError> {
        Err(BackendError::Unsupported.into())
    }

    pub(super) fn sync_hidden(&self, _hidden: bool) {
        match *self {}
    }
}
