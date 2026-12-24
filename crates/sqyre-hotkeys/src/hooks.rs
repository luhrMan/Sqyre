//! The Linux input watch.
//!
//! X11 sessions watch the RECORD extension ([`sqyre_capture::linux::x11::record`]).
//! Wayland sessions read `/dev/input` **without** an exclusive grab, which would
//! freeze the pointer and make portal dialogs ignore clicks.

use crate::error::HotkeyError;
use crate::os_hooks::HotkeyBackend;
use crate::tap::HookTap;
use sqyre_bridges::HookEvent;
use sqyre_capture::linux::x11::record::{self, RecordedInput};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

/// True when the hook thread should use evdev (Wayland) instead of X11 listen.
///
/// The evdev path does **not** exclusive-grab devices (see [`crate::linux_evdev`]).
pub(crate) fn linux_uses_evdev_grab() -> bool {
    if std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland")) {
        return true;
    }
    std::env::var("WAYLAND_DISPLAY")
        .ok()
        .is_some_and(|s| !s.is_empty())
}

/// The hook watched in this session.
pub(crate) fn session_backend() -> HotkeyBackend {
    if linux_uses_evdev_grab() {
        HotkeyBackend::Evdev
    } else {
        HotkeyBackend::X11Record
    }
}

/// Whether `/dev/input` event nodes are readable (logind seat ACL and/or `input` group).
///
/// Do **not** gate on `id -Gn` containing `input`: Toolbx and some Atomic hosts grant
/// access via ACLs while the container's group list omits `input`.
pub fn linux_can_open_evdev() -> bool {
    crate::linux_evdev::can_open_devices()
}

/// A RECORD event as a [`HookEvent`]. RECORD delivers root coordinates.
fn hook_event(input: RecordedInput) -> HookEvent {
    match input {
        RecordedInput::Key { key, pressed } => HookEvent::Key { key, pressed },
        RecordedInput::Button { button, pressed } => HookEvent::Button {
            button,
            pressed,
            at: None,
        },
        RecordedInput::Move { x, y } => HookEvent::Move { x, y },
    }
}

/// Why a Linux watch ended, for [`HookTap::on_end`].
#[derive(Debug, thiserror::Error)]
pub enum TapError {
    #[error("cannot open /dev/input: global keys need seat access to the input devices")]
    NoInputDevices,
    #[error("the evdev input watch failed")]
    Evdev(#[source] HotkeyError),
    #[error("the X11 input watch failed")]
    Record(#[source] record::RecordError),
    #[error("the X11 input watch panicked")]
    Panicked,
    #[error("cannot start the hook thread")]
    Spawn(#[source] std::io::Error),
}

/// Watch the session's input (evdev on Wayland, RECORD on X11) until
/// `stop`, handing each event to `on_event`.
fn watch(stop: Arc<AtomicBool>, on_event: &mut dyn FnMut(HookEvent)) -> Result<(), TapError> {
    if linux_uses_evdev_grab() {
        if !linux_can_open_evdev() {
            return Err(TapError::NoInputDevices);
        }
        return crate::linux_evdev::watch_events(stop, on_event).map_err(TapError::Evdev);
    }
    let watch_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        record::watch_input(&stop, |input| on_event(hook_event(input)))
    }));
    match watch_result {
        Ok(result) => result.map_err(TapError::Record),
        Err(_) => Err(TapError::Panicked),
    }
}

/// A running tap; dropping it stops the watch and waits for its thread.
pub(crate) struct TapHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Drop for TapHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Both watches poll with a short timeout, so the thread ends soon.
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Watch the session's input on a thread of its own, handing every event to
/// `tap`, until the handle is dropped.
pub(crate) fn start_tap(tap: HookTap) -> Result<TapHandle, TapError> {
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let join = thread::Builder::new()
        .name("sqyre-hotkeys-tap".into())
        .spawn(move || {
            let mut on_event = |event: HookEvent| {
                if matches!(event, HookEvent::Move { .. }) && !(tap.wants_moves)() {
                    return;
                }
                (tap.on_event)(event);
            };
            if let Err(e) = watch(thread_stop, &mut on_event) {
                (tap.on_end)(e);
            }
        })
        .map_err(TapError::Spawn)?;
    Ok(TapHandle {
        stop,
        join: Some(join),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_detection_from_env() {
        // Do not mutate env in parallel tests; just ensure the helper is callable.
        let _ = linux_uses_evdev_grab();
        let _ = linux_can_open_evdev();
    }
}
