//! The global key hook, started with the app (`global-keys.md`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[cfg(any(target_os = "linux", target_os = "windows"))]
use parking_lot::Mutex;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_domain::{kind, EntityName};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ui::{Path, Problems};

#[cfg(any(target_os = "linux", target_os = "windows"))]
use crate::core::Core;

/// The OS hooks, and what their keys asked for.
#[derive(Default)]
pub(crate) struct Hooks {
    /// They feed the bridges, and stop when dropped. `None` when they did
    /// not start, and in tests. Platforms without global hooks (Android)
    /// have none to hold.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    os: Option<sqyre_hotkeys::OsHooks>,
    /// The desktop's record shortcut asked for a recording.
    record_request: Arc<AtomicBool>,
}

/// Show a global hook failure with its cause, and log it.
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn report_hooks_error(problems: &Mutex<Problems>, error: &sqyre_hotkeys::HooksError) {
    let message = format!("Hotkeys and key recording are off: {}", error.with_causes());
    sqyre_ports::diag::note(
        sqyre_domain::LogType::Hotkeys.failed(),
        &format!("hooks: {message}"),
    );
    problems.lock().error(Path::root(), message);
}

impl Hooks {
    /// Whether global hooks can feed a recording.
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    pub(crate) fn feed_recordings(&self) -> bool {
        false
    }

    /// Whether global hooks can feed a recording.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn feed_recordings(&self) -> bool {
        self.os.is_some()
    }

    /// Whether the desktop's record shortcut was pressed since the last
    /// time.
    pub(crate) fn take_record_request(&self) -> bool {
        self.record_request.swap(false, Ordering::SeqCst)
    }

    /// What the record shortcut does, on the hooks' thread.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn record_sink(&self) -> impl Fn() + Send + Sync {
        let asked = Arc::clone(&self.record_request);
        move || asked.store(true, Ordering::SeqCst)
    }

    /// Start the OS hooks over the bridges: macro hotkeys, the panic
    /// key and every recorder read keys from them. A hook that does
    /// not start, or ends early, is a problem on the status bar. The
    /// macros whose chords fire go to `queue_fired`, for the frame to
    /// drain (direct fires launch, shared chords open the chooser).
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn start(
        &mut self,
        core: &Core,
        queue_fired: impl Fn(Vec<EntityName<kind::Macro>>) + Send + Sync + 'static,
    ) {
        // A set of fakes has no desktop to listen on.
        if core.platform.adapters.host.is_none() {
            return;
        }
        let session = Arc::clone(&core.platform.adapters.session);
        let recording = &core.platform.bridges.recording;
        recording.set_pointer_source(Arc::new(move || {
            session.cursor(sqyre_ports::CursorSource::Session)
        }));
        let ask_to_record = self.record_sink();
        let chords = core.platform.bridges.chords.clone();
        let key_jobs = core.platform.jobs.clone();
        let end_jobs = core.platform.jobs.clone();
        let problems = Arc::clone(&core.report.problems);
        let started = sqyre_hotkeys::OsHooks::start(
            core.platform.bridges.clone(),
            sqyre_hotkeys::HookSink {
                on_key: Arc::new(move |fired| {
                    // Other keys leave the UI asleep: most are typed
                    // into some other window.
                    let wakes = fired.record || !fired.macros.is_empty() || chords.is_suspended();
                    queue_fired(fired.macros);
                    if fired.record {
                        ask_to_record();
                    }
                    if wakes {
                        key_jobs.wake();
                    }
                }),
                on_end: Arc::new(move |error| {
                    report_hooks_error(&problems, &error);
                    end_jobs.wake();
                }),
                on_note: Arc::new(|tag, line| sqyre_ports::diag::note(tag, &line)),
            },
        );
        match started {
            Ok(hooks) => {
                sqyre_ports::diag::note(
                    sqyre_domain::LogType::Hotkeys,
                    "hooks: global key watch started",
                );
                self.os = Some(hooks);
            }
            Err(error) => report_hooks_error(&core.report.problems, &error),
        }
    }
}
