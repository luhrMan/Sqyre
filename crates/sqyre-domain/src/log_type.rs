//! What a diagnostic log line is about, so the terminal can leave out the
//! types the user does not want.

crate::string_enum! {
    /// The type of a diagnostic log line. Each has a checkbox in Settings →
    /// Logging, under the same name.
    pub enum LogType {
        Application = "application",
        Hotkeys = "hotkeys",
        SoundCues = "sound_cues",
        SystemTray = "system_tray",
        PermissionChecks = "permission_checks",
        DesktopSession = "desktop_session",
        OpenWindows = "open_windows",
        ScreenCapture = "screen_capture",
        CaptureWaits = "capture_waits",
        DesktopPortal = "desktop_portal",
        PortalCursor = "portal_cursor",
        PipewireStreams = "pipewire_streams",
        SentInput = "sent_input",
        InputDevices = "input_devices",
        ModifierKeys = "modifier_keys",
        InputFrames = "input_frames",
        PointerMoves = "pointer_moves",
        ClicksAndScrolls = "clicks_and_scrolls",
        OverlayButtons = "overlay_buttons",
        OverlayMoving = "overlay_moving",
        OverlayVisibility = "overlay_visibility",
        OverlayFps = "overlay_fps",
        DesktopMarks = "desktop_marks",
    }
}

impl LogType {
    /// The tag of a line that reports a failure, which always shows.
    pub const fn failed(self) -> LogTag {
        self.failed_if(true)
    }

    /// The tag of a line that reports a failure when `failed`.
    pub const fn failed_if(self, failed: bool) -> LogTag {
        LogTag {
            log_type: self,
            failed,
        }
    }
}

/// A log line's type, and whether it reports a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogTag {
    pub log_type: LogType,
    pub failed: bool,
}

impl From<LogType> for LogTag {
    fn from(log_type: LogType) -> Self {
        log_type.failed_if(false)
    }
}
