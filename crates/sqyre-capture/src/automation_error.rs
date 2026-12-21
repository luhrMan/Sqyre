//! Failures driving window focus or the Linux input seam.

use thiserror::Error;

/// Failure driving mouse / keyboard / clipboard input or window focus.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AutomationError {
    /// The operation has no implementation on this platform / build.
    #[error("{0}: not supported on this platform")]
    Unsupported(&'static str),
    /// Caller passed an unusable argument (empty path, unknown key, …).
    #[error("invalid argument: {0}")]
    InvalidArg(String),
    /// No window matched the requested executable path + title.
    #[error("no window with title {title:?} from {process_path:?}")]
    WindowNotFound { process_path: String, title: String },
    /// The X connection used for key input could not be opened.
    #[error("cannot open the X display for key input")]
    XDisplay(#[source] crate::CaptureError),
    /// The underlying OS input / window-manager call failed.
    #[error("{0}")]
    Message(String),
}

/// A window addressed the same way [`crate::WindowFocuser::focus`] takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusedWindow {
    pub process_path: String,
    pub window_title: String,
}

/// Bring a window to the front by executable path + title.
pub trait WindowFocuser: Send + Sync {
    fn focus(&self, process_path: &str, window_title: &str) -> Result<(), AutomationError>;
    /// The window that currently has focus, if it can be focused again by [`Self::focus`].
    fn focused(&self) -> Result<Option<FocusedWindow>, AutomationError>;
}
