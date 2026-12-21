//! The Android shell's app-level slots over the kept `sqyre-android`
//! bridge: notification Stop/Continue and overlay-button runs are
//! handlers the app installs once, and document picks are the one
//! pick store the Kotlin shell answers into. The app owns the values
//! behind these slots ([`install_shell_handlers`] only hands them
//! over); the kept crate's process-wide slots stay its own until the
//! switch-over (I9, I24).

use std::path::PathBuf;
use std::sync::Arc;

/// One Storage Access Framework document pick at a time: the shell
/// copies the chosen document into app cache and reports its path
/// against the request id. A handle over the kept crate's pick
/// store, which the JNI completion writes into.
#[derive(Debug, Clone)]
pub struct DocumentPicks {
    inner: &'static sqyre_android::DocumentPicks,
}

impl DocumentPicks {
    pub fn new() -> Self {
        Self {
            inner: sqyre_android::picks(),
        }
    }

    /// Start a pick and return its id. A newer pick supersedes an
    /// unfinished one.
    pub fn begin(&self) -> i32 {
        self.inner.begin()
    }

    /// Record the shell's answer. An empty path means cancelled;
    /// stale ids are dropped.
    pub fn complete(&self, id: i32, path: &str) {
        self.inner.complete(id, path);
    }

    /// Whether a pick is still open in the shell.
    pub fn is_pending(&self) -> bool {
        self.inner.is_pending()
    }

    /// Take a finished pick: `Some(None)` is a cancel, `None` means
    /// nothing finished.
    pub fn take(&self) -> Option<Option<PathBuf>> {
        self.inner.take()
    }
}

impl Default for DocumentPicks {
    fn default() -> Self {
        Self::new()
    }
}

/// Hand the app's shell handlers to the kept bridge's slots: Stop
/// and Continue from the screen-recording notification, and overlay
/// button runs. Each handler is a value the app built once; firing
/// happens on the shell's threads, after the bridge releases its
/// lock.
pub fn install_shell_handlers(
    stop: Arc<dyn Fn() + Send + Sync>,
    continue_: Arc<dyn Fn() + Send + Sync>,
    overlay_run: Arc<dyn Fn(&str) + Send + Sync>,
) {
    sqyre_android::set_stop_handler(stop);
    sqyre_android::set_continue_handler(continue_);
    sqyre_android::set_overlay_run_handler(overlay_run);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn installed_handlers_reach_the_bridge_slots() {
        let stops = Arc::new(AtomicUsize::new(0));
        let continues = Arc::new(AtomicUsize::new(0));
        let runs = Arc::new(AtomicUsize::new(0));
        let (stop_hits, continue_hits, run_hits) = (
            Arc::clone(&stops),
            Arc::clone(&continues),
            Arc::clone(&runs),
        );
        install_shell_handlers(
            Arc::new(move || {
                stop_hits.fetch_add(1, Ordering::SeqCst);
            }),
            Arc::new(move || {
                continue_hits.fetch_add(1, Ordering::SeqCst);
            }),
            Arc::new(move |name| {
                assert_eq!(name, "Farm");
                run_hits.fetch_add(1, Ordering::SeqCst);
            }),
        );
        sqyre_android::request_stop();
        sqyre_android::request_continue();
        sqyre_android::request_overlay_run("Farm");
        assert_eq!(stops.load(Ordering::SeqCst), 1);
        assert_eq!(continues.load(Ordering::SeqCst), 1);
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn picks_round_trip_through_the_handle() {
        let picks = DocumentPicks::new();
        let id = picks.begin();
        assert!(picks.is_pending());
        picks.complete(id, "/cache/picked/a.png");
        assert_eq!(
            picks.take(),
            Some(Some(PathBuf::from("/cache/picked/a.png")))
        );
        assert_eq!(picks.take(), None);
    }
}
