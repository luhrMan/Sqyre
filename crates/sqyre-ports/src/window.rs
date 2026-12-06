//! OS-neutral top-level window and process-icon data, plus the
//! [`WindowDirectory`] port that lists windows and looks up icons.

use crate::CaptureError;

/// RGBA icon extracted from an OS window or executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessIcon {
    pub width: u32,
    pub height: u32,
    /// Unmultiplied RGBA, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// One top-level application window (Focus Window picker, focus gates).
#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub title: String,
    pub process_name: String,
    pub process_path: String,
    /// Best-effort OS icon (filled by [`WindowDirectory::open_windows`] when available).
    pub icon: Option<ProcessIcon>,
}

/// Identity ignores [`WindowInfo::icon`]: the same window with or without an icon is equal.
impl PartialEq for WindowInfo {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
            && self.process_name == other.process_name
            && self.process_path == other.process_path
    }
}

impl Eq for WindowInfo {}

impl WindowInfo {
    /// Human-readable list line: `title  (name — path)`.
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

    /// Program process binding: path, else process name, else title.
    pub fn process_key(&self) -> String {
        if !self.process_path.trim().is_empty() {
            self.process_path.clone()
        } else if !self.process_name.trim().is_empty() {
            self.process_name.clone()
        } else {
            self.title.clone()
        }
    }
}

/// Lists open top-level windows and resolves process icons (implemented by
/// `sqyre-capture`; UI takes it as `&dyn WindowDirectory`).
pub trait WindowDirectory: Send + Sync {
    /// Open top-level windows with stable executable path and title.
    fn open_windows(&self) -> Result<Vec<WindowInfo>, CaptureError>;
    /// Best-effort icon for a bound process (`process_path` + optional `window_title`).
    fn process_icon(&self, process_path: &str, window_title: &str) -> Option<ProcessIcon>;
}

/// A [`WindowDirectory`] with no windows and no icons (tests, builds without capture).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoWindows;

impl WindowDirectory for NoWindows {
    fn open_windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        Ok(Vec::new())
    }

    fn process_icon(&self, _process_path: &str, _window_title: &str) -> Option<ProcessIcon> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(title: &str, name: &str, path: &str) -> WindowInfo {
        WindowInfo {
            title: title.into(),
            process_name: name.into(),
            process_path: path.into(),
            icon: None,
        }
    }

    #[test]
    fn label_omits_empty_parts() {
        assert_eq!(win("T", "n", "/p").label(), "T  (n — /p)");
        assert_eq!(win("T", "n", "").label(), "T  (n)");
        assert_eq!(win("", "", "").label(), "(untitled)");
    }

    #[test]
    fn process_key_prefers_path_then_name_then_title() {
        assert_eq!(win("T", "n", "/p").process_key(), "/p");
        assert_eq!(win("T", "n", " ").process_key(), "n");
        assert_eq!(win("T", "", "").process_key(), "T");
    }

    #[test]
    fn equality_ignores_icon() {
        let mut a = win("T", "n", "/p");
        let b = a.clone();
        a.icon = Some(ProcessIcon {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        });
        assert_eq!(a, b);
    }
}
