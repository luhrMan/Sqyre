//! Background job receivers and one-shot flags owned by the Data Editor.

use std::sync::mpsc;

use super::running_programs::RunningProgramsRx;

/// Search-area image capture polled each frame; its PNG is committed as
/// `target`'s image.
pub(super) struct CollectionCapturePending {
    pub target: sqyre_domain::EntityTarget,
    pub rx: mpsc::Receiver<
        Result<Vec<u8>, crate::data_editor::collection_capture::CollectionCaptureError>,
    >,
}

/// ScreenCap / collection / running-program jobs and related one-shot flags.
#[derive(Default)]
pub(crate) struct BackgroundJobs {
    /// After New Point/Search Area: auto-arm record and persist on capture.
    pub(crate) save_after_record: bool,
    /// Program rename changed macro or hotkey tags; refresh bindings after paint.
    pub(crate) hotkey_refresh: bool,
    /// Background ScreenCap capture+save; polled each frame.
    pub(crate) screen_cap_pending:
        Option<mpsc::Receiver<Result<String, crate::data_editor::variants::ScreenCapSaveError>>>,
    /// Create a catalog item from the current ScreenCap preview (processed after paint).
    pub(crate) screen_cap_new_item: bool,
    /// Background collection image capture+save; polled each frame.
    pub(crate) collection_capture_pending: Option<CollectionCapturePending>,
    /// Background open-window fetch for Programs "Add running".
    pub(crate) running_programs_pending: Option<RunningProgramsRx>,
}

impl BackgroundJobs {
    /// Take the one-shot flag set when a program rename rewrote name tags.
    pub fn take_hotkey_refresh(&mut self) -> bool {
        std::mem::take(&mut self.hotkey_refresh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_hotkey_refresh_is_one_shot() {
        let mut jobs = BackgroundJobs {
            hotkey_refresh: true,
            ..Default::default()
        };
        assert!(jobs.take_hotkey_refresh());
        assert!(!jobs.take_hotkey_refresh());
        assert!(!jobs.hotkey_refresh);
    }

    #[test]
    fn default_has_no_pending_jobs() {
        let jobs = BackgroundJobs::default();
        assert!(jobs.screen_cap_pending.is_none());
        assert!(jobs.collection_capture_pending.is_none());
        assert!(!jobs.screen_cap_new_item);
        assert!(!jobs.save_after_record);
        assert!(jobs.running_programs_pending.is_none());
    }
}
