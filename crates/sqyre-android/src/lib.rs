//! Bridge between Sqyre and the Kotlin Android shell (`android/`).
//!
//! The only crate that talks JNI. Frame storage, gesture planning, and status decoding
//! are plain Rust so they build and test on the host; [`bridge`] exists only on Android.

mod apps;
mod error;
mod frame;
mod insets;
pub mod overlay_input;
mod picks;
mod pointer;
mod screenshot;
pub mod status;

#[cfg(target_os = "android")]
pub mod bridge;

pub use apps::{parse_app_line, parse_app_list, AppIcon, LaunchableApp};
pub use error::AndroidError;
pub use frame::{Frame, FrameLayout, FrameStore, Projection, ShotRequest, DEMAND_WINDOW};
pub use insets::{InsetStore, Insets};
pub use overlay_input::{
    clear_overlay_input_handlers, request_overlay_run, set_overlay_run_handler, OverlayTouch,
};
pub use picks::DocumentPicks;
pub use pointer::{
    Gesture, PointerError, PointerPlanner, LONG_PRESS_MS, MAX_GESTURE_MS, SCROLL_MS, TAP_MS,
};
pub use screenshot::{
    enter_screenshot_capture, prefer_screenshot, screenshots_keep_up, shot_delay, ScreenshotGuard,
};
pub use sqyre_domain::MouseButton;

use parking_lot::Mutex;
use std::sync::Arc;

static FRAMES: FrameStore = FrameStore::new();

/// Process-wide projection frame store fed by the shell.
pub fn frames() -> &'static FrameStore {
    &FRAMES
}

static PICKS: DocumentPicks = DocumentPicks::new();

/// Process-wide document pick slot answered by the shell.
pub fn picks() -> &'static DocumentPicks {
    &PICKS
}

static INSETS: InsetStore = InsetStore::new();

/// Process-wide window insets reported by the shell.
pub fn insets() -> &'static InsetStore {
    &INSETS
}

/// Keep the insets the shell reported and tell the registered handler.
pub fn report_insets(insets: Insets) {
    INSETS.set(insets);
    INSETS_HANDLER.fire();
}

pub type ShellHandler = Arc<dyn Fn() + Send + Sync>;

/// The callback for one thing the shell tells of, replaced when the app reloads.
struct HandlerSlot(Mutex<Option<ShellHandler>>);

impl HandlerSlot {
    const fn new() -> Self {
        Self(Mutex::new(None))
    }

    fn set(&self, handler: ShellHandler) {
        *self.0.lock() = Some(handler);
    }

    /// No-op before a handler is set. The lock is released before the call.
    fn fire(&self) {
        let handler = self.0.lock().clone();
        if let Some(handler) = handler {
            handler();
        }
    }
}

static QUIT_HANDLER: HandlerSlot = HandlerSlot::new();
static INSETS_HANDLER: HandlerSlot = HandlerSlot::new();

/// Called when the system covers more or less of the window's edges, as
/// when the keyboard opens or closes.
pub fn set_insets_handler(handler: ShellHandler) {
    INSETS_HANDLER.set(handler);
}

/// Called when the user taps Quit on the notification.
pub fn set_quit_handler(handler: ShellHandler) {
    QUIT_HANDLER.set(handler);
}

/// Forward a Quit tap to the registered handler.
pub fn request_quit() {
    QUIT_HANDLER.fire();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn counting_handler() -> (ShellHandler, Arc<AtomicUsize>) {
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        let handler: ShellHandler = Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        (handler, hits)
    }

    #[test]
    fn slot_reaches_the_latest_handler() {
        let slot = HandlerSlot::new();
        slot.fire();
        let (first, first_hits) = counting_handler();
        slot.set(first);
        slot.fire();
        let (second, second_hits) = counting_handler();
        slot.set(second);
        slot.fire();
        slot.fire();
        assert_eq!(first_hits.load(Ordering::SeqCst), 1);
        assert_eq!(second_hits.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn the_insets_handler_reads_what_was_just_reported() {
        let seen = Arc::new(Mutex::new(Insets::default()));
        let slot = Arc::clone(&seen);
        set_insets_handler(Arc::new(move || *slot.lock() = insets().get()));
        let keyboard = Insets::from_px(0, 128, 0, 883);
        report_insets(keyboard);
        assert_eq!(*seen.lock(), keyboard);
    }
}
