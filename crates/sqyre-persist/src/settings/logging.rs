//! Which diagnostic log lines the terminal shows.

use serde::{Deserialize, Serialize};
use sqyre_domain::LogType;

/// The log types the terminal shows, a checkbox for each. A failure shows
/// whatever its type; the diagnostic log file has every line.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqyre_domain::Fields)]
#[serde(default)]
pub struct LoggingSettings {
    /// Starting and quitting, saving, backups and updates.
    #[field(section = "App")]
    pub application: bool,
    /// The hotkey listener, desktop shortcuts and hotkey tags.
    pub hotkeys: bool,
    /// The cue sounds.
    pub sound_cues: bool,
    /// The tray icon and hiding the window to it.
    pub system_tray: bool,
    /// What checking the permissions finds.
    pub permission_checks: bool,
    /// The kind of desktop Sqyre runs on and how it connects to it.
    #[field(section = "Desktop")]
    pub desktop_session: bool,
    /// Looking up the open windows and the active one.
    pub open_windows: bool,
    /// Outlines, markers and covers drawn on the desktop.
    pub desktop_marks: bool,
    /// Starting and stopping the recording of the screen.
    #[field(section = "Screen capture")]
    pub screen_capture: bool,
    /// Asking the desktop to share the screen and control input.
    pub desktop_portal: bool,
    /// Waiting for a new picture of the screen. Repeats during a run.
    pub capture_waits: bool,
    /// Where the desktop says the cursor is. Repeats while the screen is recorded.
    pub portal_cursor: bool,
    /// The video streams the screen arrives in. Repeats while the screen is recorded.
    pub pipewire_streams: bool,
    /// Connecting to send keys and mouse input.
    #[field(section = "Input")]
    pub sent_input: bool,
    /// Input devices the desktop adds, removes, pauses and resumes.
    pub input_devices: bool,
    /// Changes of Shift, Ctrl and the like. Repeats all the time.
    pub modifier_keys: bool,
    /// Other input events from the desktop. Repeats all the time.
    pub input_frames: bool,
    /// Moves of the cursor by a macro. Repeats during a run.
    pub pointer_moves: bool,
    /// Clicks and scrolls by a macro. Repeats during a run.
    pub clicks_and_scrolls: bool,
    /// Making the on-screen buttons, pressing them and their menus.
    #[field(section = "Overlay buttons")]
    pub overlay_buttons: bool,
    /// Moving the on-screen buttons.
    pub overlay_moving: bool,
    /// When the on-screen buttons show and hide.
    pub overlay_visibility: bool,
    /// How often the on-screen buttons update. Repeats every second.
    pub overlay_fps: bool,
}

impl Default for LoggingSettings {
    /// All but the types that repeat.
    fn default() -> Self {
        Self {
            application: true,
            hotkeys: true,
            sound_cues: true,
            system_tray: true,
            permission_checks: true,
            desktop_session: true,
            open_windows: true,
            desktop_marks: true,
            screen_capture: true,
            desktop_portal: true,
            capture_waits: false,
            portal_cursor: false,
            pipewire_streams: false,
            sent_input: true,
            input_devices: true,
            modifier_keys: false,
            input_frames: false,
            pointer_moves: false,
            clicks_and_scrolls: false,
            overlay_buttons: true,
            overlay_moving: true,
            overlay_visibility: true,
            overlay_fps: false,
        }
    }
}

impl sqyre_domain::Unused for LoggingSettings {}

impl LoggingSettings {
    /// Whether the terminal shows lines of `log_type`.
    pub fn shows(&self, log_type: LogType) -> bool {
        match log_type {
            LogType::Application => self.application,
            LogType::Hotkeys => self.hotkeys,
            LogType::SoundCues => self.sound_cues,
            LogType::SystemTray => self.system_tray,
            LogType::PermissionChecks => self.permission_checks,
            LogType::DesktopSession => self.desktop_session,
            LogType::OpenWindows => self.open_windows,
            LogType::DesktopMarks => self.desktop_marks,
            LogType::ScreenCapture => self.screen_capture,
            LogType::DesktopPortal => self.desktop_portal,
            LogType::CaptureWaits => self.capture_waits,
            LogType::PortalCursor => self.portal_cursor,
            LogType::PipewireStreams => self.pipewire_streams,
            LogType::SentInput => self.sent_input,
            LogType::InputDevices => self.input_devices,
            LogType::ModifierKeys => self.modifier_keys,
            LogType::InputFrames => self.input_frames,
            LogType::PointerMoves => self.pointer_moves,
            LogType::ClicksAndScrolls => self.clicks_and_scrolls,
            LogType::OverlayButtons => self.overlay_buttons,
            LogType::OverlayMoving => self.overlay_moving,
            LogType::OverlayVisibility => self.overlay_visibility,
            LogType::OverlayFps => self.overlay_fps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{FieldMut, Fields as _, Visit as _};

    /// Every checkbox is one type's, by the same name, and the other way
    /// round.
    #[test]
    fn each_checkbox_shows_the_type_it_names() {
        assert_eq!(LoggingSettings::FIELDS.len(), LogType::ALL.len());
        for spec in LoggingSettings::FIELDS {
            let named = LogType::try_parse(spec.key).expect(spec.key);
            let mut settings = LoggingSettings::default();
            settings.visit_mut(&mut |field, value| {
                let FieldMut::Bool(on) = value else {
                    panic!("{} is no checkbox", field.key);
                };
                *on = field.key == spec.key;
            });
            for log_type in LogType::ALL {
                assert_eq!(settings.shows(*log_type), *log_type == named);
            }
        }
    }

    #[test]
    fn the_types_that_repeat_start_off() {
        let settings = LoggingSettings::default();
        let types = LogType::ALL.iter().copied();
        let off: Vec<_> = types.filter(|t| !settings.shows(*t)).collect();
        assert_eq!(
            off,
            [
                LogType::CaptureWaits,
                LogType::PortalCursor,
                LogType::PipewireStreams,
                LogType::ModifierKeys,
                LogType::InputFrames,
                LogType::PointerMoves,
                LogType::ClicksAndScrolls,
                LogType::OverlayFps,
            ]
        );
    }
}
