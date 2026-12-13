//! Which window a binding means: one answer on every OS (I7, S7).
//!
//! The rule is the one in `docs/examples/runtime/window-focus.md`. OS code only
//! lists and activates windows ([`WindowFocuser`]); [`focus`] is the only
//! way to focus a binding.

use crate::{FocusError, WindowFocuser, WindowInfo};
use sqyre_next_domain::FocusWindow;
use std::fmt;

/// An app's window as a program or a Focus Window names it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowBinding {
    /// The app's executable path, or what stood in for it when the picker
    /// could not read one (a process name or a window title).
    pub process_path: String,
    /// The window's title; empty for any window of the app.
    pub window_title: String,
}

impl From<&FocusWindow> for WindowBinding {
    fn from(action: &FocusWindow) -> Self {
        Self {
            process_path: action.process_path.clone(),
            window_title: action.window_title.clone(),
        }
    }
}

impl fmt::Display for WindowBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let title = self.window_title.trim();
        let path = self.process_path.trim();
        if title.is_empty() {
            write!(f, "\"{path}\"")
        } else {
            write!(f, "\"{title}\" of \"{path}\"")
        }
    }
}

impl WindowBinding {
    /// Whether `window` is this binding's: its process matches and, when the
    /// binding has a title, its title is that title.
    pub fn matches(&self, window: &WindowInfo) -> bool {
        self.process_matches(window) && self.title_matches(window)
    }

    /// The first of `windows` that [`Self::matches`].
    pub fn pick<'w>(&self, windows: &'w [WindowInfo]) -> Option<&'w WindowInfo> {
        windows.iter().find(|w| self.matches(w))
    }

    fn title_matches(&self, window: &WindowInfo) -> bool {
        let want = self.window_title.trim();
        want.is_empty() || window.title.trim() == want
    }

    /// The path ignoring case, else the executable's base name, the process
    /// name, or the Wine preloaders as one; else the title, when the binding
    /// stored a title as its process key. An empty path is any process.
    fn process_matches(&self, window: &WindowInfo) -> bool {
        let want = self.process_path.trim();
        if want.is_empty() {
            return true;
        }
        let want_base = base_name(want);
        let got = window.process_path.trim();
        let by_title = window.title.trim().eq_ignore_ascii_case(want);
        if got.is_empty() {
            let name = window.process_name.trim();
            let by_name = !name.is_empty()
                && (name.eq_ignore_ascii_case(want)
                    || name.eq_ignore_ascii_case(&want_base)
                    || same_preloader(name, &want_base));
            return by_name || by_title;
        }
        let got_base = base_name(got);
        got.eq_ignore_ascii_case(want)
            || (!want_base.is_empty() && want_base == got_base)
            || same_preloader(&want_base, &got_base)
            || by_title
    }
}

/// The lowercased file name of `path`, else all of it lowercased. Both
/// separators count, whatever the OS, so a path recorded on one OS reads
/// the same on another.
fn base_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

/// `wine-preloader` and `wine64-preloader` are one process for matching:
/// Proton may report either for one game.
fn same_preloader(a: &str, b: &str) -> bool {
    let is_preloader = |s: &str| {
        matches!(
            s.trim().to_lowercase().as_str(),
            "wine-preloader" | "wine64-preloader"
        )
    };
    is_preloader(a) && is_preloader(b)
}

/// Focus the window `binding` means: list, pick, activate.
pub fn focus(
    focuser: &dyn WindowFocuser,
    binding: &WindowBinding,
) -> Result<WindowInfo, FocusError> {
    let windows = focuser.list()?;
    let window = binding.pick(&windows).ok_or_else(|| FocusError::NotFound {
        binding: binding.clone(),
    })?;
    focuser.activate(window)?;
    Ok(window.clone())
}

#[cfg(test)]
mod tests;
