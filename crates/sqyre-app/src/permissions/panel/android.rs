//! Settings → Permissions on Android: what the phone shell needs to run macros.

use eframe::egui;
use sqyre_android::{bridge, frames, AndroidError, Projection};
use sqyre_ports::PermStatus;
use sqyre_ui::permissions::{PermButton, PermPanel, PermPanelAction, PermRow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fix {
    AllowRecording,
    AccessibilitySettings,
    NotificationSettings,
}

type Row = PermRow<Fix>;

/// System-settings rows are read over JNI only when the page opens or Sqyre returns to
/// the front (also while Settings is closed, for the missing-permission badge); screen
/// recording state is in memory and read every frame.
#[derive(Default)]
pub struct PermissionsPanel {
    system_rows: Vec<Row>,
    /// Pass this page last painted in; a gap means it was just opened.
    last_pass: Option<u64>,
    shell_shown: u64,
}

impl PermissionsPanel {
    /// No-op on Android (docs harnesses are desktop-only).
    #[cfg(test)]
    pub fn suppress_for_tests(&mut self) {}

    /// Keeps [`Self::has_missing`] current while Settings is closed.
    pub fn tick(&mut self, _ctx: &egui::Context) {
        self.refresh_system_rows(false);
    }

    /// Accessibility or notifications are off, or screen recording was denied.
    /// A projection that has not started yet does not count: it is requested per run.
    pub fn has_missing(&self) -> bool {
        frames().projection() == Projection::Stopped
            || self
                .system_rows
                .iter()
                .any(|r| r.status == PermStatus::Needed)
    }

    fn refresh_system_rows(&mut self, force: bool) {
        let shown = frames().shell_shown_count();
        if force || shown != self.shell_shown || self.system_rows.is_empty() {
            self.system_rows = vec![
                accessibility(bridge::accessibility_enabled()),
                notifications(bridge::notifications_enabled()),
            ];
            self.shell_shown = shown;
        }
    }

    pub fn paint(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pass = ctx.cumulative_pass_nr();
        let opened = self.last_pass.is_none_or(|p| p + 1 < pass);
        self.last_pass = Some(pass);
        self.refresh_system_rows(opened);
        let recording = screen_recording(frames().projection());

        let rows: Vec<Row> = std::iter::once(recording)
            .chain(self.system_rows.iter().cloned())
            .collect();
        let clicked = sqyre_ui::permissions::paint_panel(
            ui,
            PermPanel {
                title: "Android permissions",
                blurb: "Grant these so macros can see the screen, tap, type, and be stopped.",
                busy: false,
                refresh: None,
                error: None,
                loading: None,
                empty: None,
                rows: &rows,
            },
        );
        if let Some(PermPanelAction::Row(fix)) = clicked {
            let result = match fix {
                Fix::AllowRecording => {
                    frames().rearm();
                    bridge::request_projection()
                }
                Fix::AccessibilitySettings => bridge::open_accessibility_settings(),
                Fix::NotificationSettings => bridge::open_notification_settings(),
            };
            if let Err(e) = result {
                sqyre_ui::host::log::warn(format_args!("permissions: {fix:?} failed: {e}"));
            }
        }
    }
}

fn screen_recording(projection: Projection) -> Row {
    let (status, detail) = match projection {
        Projection::Running => (PermStatus::Granted, None),
        Projection::NotStarted => (
            PermStatus::Needed,
            Some("Android asks again each time Sqyre starts.".to_string()),
        ),
        Projection::Stopped => (
            PermStatus::Needed,
            Some("Screen recording was denied or stopped.".to_string()),
        ),
    };
    let running = projection == Projection::Running;
    let summary = "Lets image search, OCR, Find Pixel, and previews see the screen.";
    Row {
        title: "Screen recording",
        tip: summary.to_string(),
        summary,
        status,
        detail,
        setup_steps: Vec::new(),
        copy_command: None,
        buttons: vec![PermButton {
            label: "Allow screen recording",
            tip: if running {
                "Already allowed until Sqyre closes."
            } else {
                "Show Android's screen recording prompt."
            },
            enabled: !running,
            action: Fix::AllowRecording,
        }],
    }
}

fn accessibility(enabled: Result<bool, AndroidError>) -> Row {
    let (status, detail) = match enabled {
        Ok(true) => (PermStatus::Granted, None),
        Ok(false) => (
            PermStatus::Needed,
            Some("Turn on Sqyre under Accessibility → Installed apps.".to_string()),
        ),
        Err(e) => (
            PermStatus::Unknown,
            Some(format!(
                "Could not check: {}",
                sqyre_ui::widgets::status_banner::user_error_detail(&e)
            )),
        ),
    };
    let summary = "Lets macros tap, swipe, type text, and tell which app is in front.";
    Row {
        title: "Accessibility service",
        tip: summary.to_string(),
        summary,
        status,
        detail,
        setup_steps: Vec::new(),
        copy_command: None,
        buttons: vec![PermButton {
            label: "Open accessibility settings",
            tip: "Open Android's accessibility settings to turn Sqyre on or off.",
            enabled: true,
            action: Fix::AccessibilitySettings,
        }],
    }
}

fn notifications(enabled: Result<bool, AndroidError>) -> Row {
    let (status, detail) = match enabled {
        Ok(true) => (PermStatus::Granted, None),
        Ok(false) => (
            PermStatus::Needed,
            Some(
                "Without them, a running macro can only be stopped from inside Sqyre.".to_string(),
            ),
        ),
        Err(e) => (
            PermStatus::Unknown,
            Some(format!(
                "Could not check: {}",
                sqyre_ui::widgets::status_banner::user_error_detail(&e)
            )),
        ),
    };
    let summary =
        "Shows Stop and Continue for a running macro on the screen recording notification.";
    Row {
        title: "Notifications",
        tip: summary.to_string(),
        summary,
        status,
        detail,
        setup_steps: Vec::new(),
        copy_command: None,
        buttons: vec![PermButton {
            label: "Open notification settings",
            tip: "Open Sqyre's notification settings.",
            enabled: true,
            action: Fix::NotificationSettings,
        }],
    }
}
