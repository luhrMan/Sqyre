//! Wake the egui loop when a global hotkey queues a macro.
//!
//! Esc-stop writes an [`sqyre_hotkeys::StopFlag`] on the hook thread and needs no UI
//! frame. Macro start only runs on the UI thread via
//! [`crate::app::SqyreApp::drain_pending_hotkey_macros`]. On GNOME Wayland an unfocused
//! idle window often ignores a single `request_repaint`, so
//! [`sqyre_ui::host::wake::DrainWaker`] nudges until the queue drains.

use eframe::egui;
use parking_lot::Mutex;
use sqyre_ui::host::wake::DrainWaker;
use std::sync::Arc;

static WAKER: DrainWaker = DrainWaker::new("sqyre-hotkey-wake");

/// Queue `name` for the UI thread and ensure egui wakes to drain it.
pub fn queue_macro_hotkey(
    pending: &Arc<Mutex<Vec<String>>>,
    repaint: &Arc<Mutex<Option<egui::Context>>>,
    name: String,
) {
    #[cfg(feature = "native-runtime")]
    {
        sqyre_ports::event_log(
            "SQYRE_HOTKEY",
            &[("fire", "queue"), ("name", name.as_str())],
        );
    }
    pending.lock().push(name);
    let Some(ctx) = repaint.lock().clone() else {
        return;
    };
    WAKER.wake_until_drained(&ctx, pending);
}
