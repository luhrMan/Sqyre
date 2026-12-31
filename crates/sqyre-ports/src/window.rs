//! Top-level windows: what the OS lists, and the port that lists and
//! activates them. Which window a binding means is decided once, in
//! [`crate::WindowBinding`], never by the OS code (I7).

use crate::BackendCause;
use crate::WindowBinding;
use thiserror::Error;

/// An icon as unmultiplied RGBA, four bytes a pixel: an OS window's or
/// executable's, or an overlay button's painted face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaIcon {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// One top-level application window.
#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub title: String,
    pub process_name: String,
    pub process_path: String,
    /// The OS's icon, when it gave one.
    pub icon: Option<RgbaIcon>,
}

/// A window is the same window with or without its icon.
impl PartialEq for WindowInfo {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
            && self.process_name == other.process_name
            && self.process_path == other.process_path
    }
}

impl Eq for WindowInfo {}

impl WindowInfo {
    /// A list line: `title  (name — path)`.
    pub fn label(&self) -> String {
        let title = self.title.trim();
        let title = if title.is_empty() {
            "(untitled)"
        } else {
            title
        };
        let name = self.process_name.trim();
        let path = self.process_path.trim();
        match (name.is_empty(), path.is_empty()) {
            (false, false) => format!("{title}  ({name} — {path})"),
            (false, true) => format!("{title}  ({name})"),
            (true, false) => format!("{title}  ({path})"),
            (true, true) => title.to_string(),
        }
    }

    /// What a program binds to: the path, else the process name, else the
    /// title.
    pub fn process_key(&self) -> &str {
        [&self.process_path, &self.process_name, &self.title]
            .into_iter()
            .find(|s| !s.trim().is_empty())
            .map_or("", |s| s.as_str())
    }
}

/// Why a window could not be listed or focused.
#[derive(Debug, Clone, Error)]
pub enum FocusError {
    /// No open window matches the binding.
    #[error("no open window matches {binding}")]
    NotFound { binding: WindowBinding },
    /// This platform or build cannot list or focus windows.
    #[error("focusing windows is not supported here")]
    Unsupported,
    /// The window backend failed; `op` names the step.
    #[error("window focus failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

/// Lists windows, reports the active one, and activates one it listed. It
/// matches nothing itself.
pub trait WindowFocuser: Send + Sync {
    /// The open top-level windows.
    fn list(&self) -> Result<Vec<WindowInfo>, FocusError>;

    /// The window that has focus now, when the OS can tell.
    fn active(&self) -> Result<Option<WindowInfo>, FocusError>;

    /// Bring `window`, one [`Self::list`] gave, to the front.
    fn activate(&self, window: &WindowInfo) -> Result<(), FocusError>;
}

#[cfg(test)]
mod tests;
