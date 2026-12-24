//! The global key hook, started with the app (`global-keys.md`).

#[cfg(any(target_os = "linux", target_os = "windows"))]
use std::sync::{atomic::Ordering, Arc};

#[cfg(any(target_os = "linux", target_os = "windows"))]
use parking_lot::Mutex;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ui::{Path, Problems};

use crate::SqyreApp;

/// Show a global hook failure with its cause, and log it.
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn report_hooks_error(problems: &Mutex<Problems>, error: &sqyre_hotkeys::HooksError) {
    let message = format!("Hotkeys and key recording are off: {}", error.with_causes());
    sqyre_ports::diag::note(&format!("hooks: {message}"));
    problems.lock().error(Path::root(), message);
}

impl SqyreApp {
    /// Whether global hooks can feed a recording.
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    pub(crate) fn has_hooks(&self) -> bool {
        false
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    pub(crate) fn start_hooks(&mut self) {}

    /// Whether global hooks can feed a recording.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn has_hooks(&self) -> bool {
        self.hooks.is_some()
    }

    /// Start the OS hooks over the bridges: macro hotkeys, the panic
    /// key and every recorder read keys from them. A hook that does
    /// not start, or ends early, is a problem on the status bar.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn start_hooks(&mut self) {
        // A set of fakes has no desktop to listen on.
        if self.core.platform.adapters.host.is_none() {
            return;
        }
        // Fired macro chords queue here for the frame to drain
        // (direct fires launch, shared chords open the chooser).
        let fired_queue = self.fired_queue.clone();
        let record_request = Arc::clone(&self.record_request);
        let chords = self.core.platform.bridges.chords.clone();
        let key_jobs = self.core.platform.jobs.clone();
        let end_jobs = self.core.platform.jobs.clone();
        let problems = Arc::clone(&self.core.report.problems);
        let started = sqyre_hotkeys::OsHooks::start(
            self.core.platform.bridges.clone(),
            sqyre_hotkeys::HookSink {
                on_key: Arc::new(move |fired| {
                    // Other keys leave the UI asleep: most are typed
                    // into some other window.
                    let wakes = fired.record || !fired.macros.is_empty() || chords.is_suspended();
                    fired_queue.lock().extend(fired.macros);
                    if fired.record {
                        record_request.store(true, Ordering::SeqCst);
                    }
                    if wakes {
                        key_jobs.wake();
                    }
                }),
                on_end: Arc::new(move |error| {
                    report_hooks_error(&problems, &error);
                    end_jobs.wake();
                }),
                on_note: Arc::new(|line| sqyre_ports::diag::note(&line)),
            },
        );
        match started {
            Ok(hooks) => {
                sqyre_ports::diag::note("hooks: global key watch started");
                self.hooks = Some(hooks);
            }
            Err(error) => report_hooks_error(&self.core.report.problems, &error),
        }
    }
}
