//! The Permissions rows on Android: what the phone shell needs to run macros.

use crate::{PermStatus, PermissionFix, PermissionRow, PermissionSection};
use sqyre_android::{AndroidError, Projection};

/// Every row, from the states the shell reported.
pub(crate) fn rows(
    projection: Projection,
    accessibility: Result<bool, AndroidError>,
    notifications: Result<bool, AndroidError>,
) -> Vec<PermissionRow> {
    vec![
        screen_recording(projection),
        switch_row(
            accessibility,
            "Turn on Sqyre under Accessibility → Installed apps.",
            PermissionFix::AccessibilitySettings,
            PermissionSection::Control,
            "accessibility_service",
            "Accessibility service",
            "Lets macros tap, swipe, type text, and tell which app is in front.",
        ),
        switch_row(
            notifications,
            "Without them, a running macro can only be stopped from inside Sqyre.",
            PermissionFix::NotificationSettings,
            PermissionSection::RunControls,
            "notifications",
            "Notifications",
            "Shows Stop and Continue for a running macro on the screen recording notification.",
        ),
    ]
}

/// A session not started yet needs nothing done: a run that needs it asks.
fn screen_recording(projection: Projection) -> PermissionRow {
    let (status, detail) = match projection {
        Projection::Running => (PermStatus::Granted, None),
        Projection::NotStarted => (
            PermStatus::AskedWhenNeeded,
            Some("Android asks again each time Sqyre starts."),
        ),
        Projection::Stopped => (
            PermStatus::Needed,
            Some("Screen recording was denied or stopped."),
        ),
    };
    PermissionRow {
        id: "screen_recording".into(),
        section: PermissionSection::Screen,
        title: "Screen recording".into(),
        summary: "Lets image search, OCR, Find Pixel, and previews see the screen.".into(),
        status,
        detail: detail.map(Into::into),
        setup_steps: Vec::new(),
        copy_command: None,
        fix: (projection != Projection::Running).then_some(PermissionFix::AllowRecording),
    }
}

/// A permission that is on or off in Android's own settings.
fn switch_row(
    enabled: Result<bool, AndroidError>,
    off: &str,
    fix: PermissionFix,
    section: PermissionSection,
    id: &str,
    title: &str,
    summary: &str,
) -> PermissionRow {
    let (status, detail) = match enabled {
        Ok(true) => (PermStatus::Granted, None),
        Ok(false) => (PermStatus::Needed, Some(off.to_string())),
        Err(e) => (PermStatus::Unknown, Some(format!("Could not check: {e}"))),
    };
    PermissionRow {
        id: id.into(),
        section,
        title: title.into(),
        summary: summary.into(),
        status,
        detail,
        setup_steps: Vec::new(),
        copy_command: None,
        fix: Some(fix),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_row_sits_in_its_section_and_offers_its_fix() {
        let rows = rows(Projection::Stopped, Ok(false), Ok(true));
        let got: Vec<_> = rows.iter().map(|r| (r.section, r.status, r.fix)).collect();
        assert_eq!(
            got,
            [
                (
                    PermissionSection::Screen,
                    PermStatus::Needed,
                    Some(PermissionFix::AllowRecording)
                ),
                (
                    PermissionSection::Control,
                    PermStatus::Needed,
                    Some(PermissionFix::AccessibilitySettings)
                ),
                (
                    PermissionSection::RunControls,
                    PermStatus::Granted,
                    Some(PermissionFix::NotificationSettings)
                ),
            ]
        );
    }

    #[test]
    fn recording_not_started_is_asked_when_needed() {
        let row = screen_recording(Projection::NotStarted);
        assert_eq!(row.status, PermStatus::AskedWhenNeeded);
        assert_eq!(row.fix, Some(PermissionFix::AllowRecording));
    }

    #[test]
    fn recording_that_runs_offers_nothing_to_fix() {
        let row = screen_recording(Projection::Running);
        assert_eq!(row.status, PermStatus::Granted);
        assert_eq!(row.fix, None);
    }

    #[test]
    fn a_failed_check_is_unknown_and_says_why() {
        let rows = rows(
            Projection::Running,
            Err(AndroidError::NotInitialized),
            Ok(true),
        );
        assert_eq!(rows[1].status, PermStatus::Unknown);
        let detail = rows[1].detail.as_deref().expect("the cause");
        assert!(detail.contains("not initialized"), "{detail}");
    }
}
