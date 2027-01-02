//! The Android shell's app-level slots over the `sqyre-android`
//! bridge: overlay-button runs are a
//! handler the app installs once, and document picks are the one
//! pick store the Kotlin shell answers into. The app owns the values
//! behind these slots ([`install_shell_handlers`] only hands them
//! over); the android crate's process-wide slots stay its own.

use std::path::PathBuf;
use std::sync::Arc;

/// One Storage Access Framework document pick at a time: the shell
/// copies the chosen document into app cache and reports its path
/// against the request id. A handle over the android crate's pick
/// store, which the JNI completion writes into.
#[derive(Debug, Clone)]
pub struct DocumentPicks {
    inner: &'static sqyre_android::DocumentPicks,
}

impl DocumentPicks {
    pub fn new() -> Self {
        Self::default()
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
        Self {
            inner: sqyre_android::picks(),
        }
    }
}

/// Hand the app's handler of overlay-button runs to the kept bridge's
/// slot. It is a value the app built once; firing happens on the
/// shell's threads, after the bridge releases its lock.
pub fn install_shell_handlers(overlay_run: Arc<dyn Fn(&str) + Send + Sync>) {
    sqyre_android::set_overlay_run_handler(overlay_run);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn installed_handlers_reach_the_bridge_slots() {
        let runs = Arc::new(AtomicUsize::new(0));
        let run_hits = Arc::clone(&runs);
        install_shell_handlers(Arc::new(move |name| {
            assert_eq!(name, "Farm");
            run_hits.fetch_add(1, Ordering::SeqCst);
        }));
        sqyre_android::request_overlay_run("Farm");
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
