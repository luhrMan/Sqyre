//! The system tray: a desktop icon with a menu whose picks arrive as
//! commands the app applies on its frame. What the menu asks for is
//! decided once here (labels, order); a platform backend builds its
//! own menu from [`TRAY_MENU`] and only forwards picks.

use crate::BackendCause;
use thiserror::Error;

/// What the tray menu (or a left click on the icon) asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    /// Show and focus the main window.
    Focus,
    /// Flip between hidden in the tray and shown (the checked Hide item).
    ToggleHidden,
    /// Quit the app.
    Quit,
}

impl TrayCommand {
    /// The menu label every backend shows for this command.
    pub fn label(self) -> &'static str {
        match self {
            Self::Focus => "Focus window",
            Self::ToggleHidden => "Hide application",
            Self::Quit => "Quit",
        }
    }
}

/// The tray menu, top to bottom; `None` is a separator. Every backend
/// builds its menu from this table and nothing else.
pub const TRAY_MENU: [Option<TrayCommand>; 4] = [
    Some(TrayCommand::Focus),
    Some(TrayCommand::ToggleHidden),
    None,
    Some(TrayCommand::Quit),
];

/// Why installing the tray failed. The app logs it and runs without a
/// tray; the failure never refuses the start.
#[derive(Debug, Error)]
pub enum TrayError {
    /// This platform has no system tray.
    #[error("system tray is not supported on this platform")]
    Unsupported,
    /// The tray icon could not be rasterized.
    #[error("could not rasterize the tray icon")]
    Rasterize,
    /// The platform tray backend failed; `op` names the step.
    #[error("system tray failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

/// The installed tray icon. Dropping it removes the icon.
///
/// Lives on the UI thread (Windows `tray-icon` menu items are `!Send`,
/// backed by `Rc`, and must stay on the window-loop thread). The app
/// owns window visibility: it writes the hidden state here (the backend
/// reads it for the Hide check mark and the left click) and drains picks
/// with [`Tray::poll`]. A pick wakes the UI through the closure the
/// backend was installed with, so a click while shown and idle still
/// lands on a frame.
pub trait Tray {
    /// Whether an icon is installed (close-to-tray, once wired, needs
    /// one as its way back).
    fn is_active(&self) -> bool;

    /// The commands queued since the last poll, oldest first.
    fn poll(&self) -> Vec<TrayCommand>;

    /// Sync the Hide item's check mark with the window's hidden state.
    fn set_hidden(&self, hidden: bool);

    /// Replace the tray icon with unpremultiplied RGBA at `width`×`height`.
    fn set_icon(&self, rgba: Vec<u8>, width: u32, height: u32);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_is_focus_hide_separator_quit_with_their_labels() {
        let labels: Vec<Option<&str>> = TRAY_MENU
            .iter()
            .map(|command| command.map(TrayCommand::label))
            .collect();
        assert_eq!(
            labels,
            vec![
                Some("Focus window"),
                Some("Hide application"),
                None,
                Some("Quit"),
            ]
        );
    }

    #[test]
    fn every_command_has_a_label() {
        for command in TRAY_MENU.into_iter().flatten() {
            assert!(!command.label().is_empty(), "{command:?} is labelled");
        }
    }

    #[test]
    fn install_failures_say_what_happened() {
        assert_eq!(
            TrayError::Unsupported.to_string(),
            "system tray is not supported on this platform"
        );
        assert_eq!(
            TrayError::Rasterize.to_string(),
            "could not rasterize the tray icon"
        );
        let backend = TrayError::Backend {
            op: "register",
            source: std::sync::Arc::new(std::io::Error::other("dbus offline")),
        };
        assert_eq!(backend.to_string(), "system tray failed: register");
    }
}
