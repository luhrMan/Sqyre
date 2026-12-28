//! Click feedback: where each press lands, so the shell can flash a marker
//! there.

use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Receives each press's position from the run thread.
pub trait ClickFx: Send + Sync {
    /// A press landed at desktop pixel `(x, y)`.
    fn click_at(&self, x: i32, y: i32);
}

type OnClick = Arc<dyn Fn(i32, i32) + Send + Sync>;

/// The click feedback the shell shows. A press goes straight to its
/// listener (the marker's own worker), not through a frame.
#[derive(Clone)]
pub struct SharedClickFx {
    enabled: Arc<AtomicBool>,
    on_click: Arc<Mutex<Option<OnClick>>>,
}

impl Default for SharedClickFx {
    fn default() -> Self {
        Self {
            enabled: Arc::new(AtomicBool::new(true)),
            on_click: Arc::default(),
        }
    }
}

impl std::fmt::Debug for SharedClickFx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedClickFx")
            .field("enabled", &self.enabled.load(Ordering::SeqCst))
            .field("listening", &self.on_click.lock().is_some())
            .finish()
    }
}

impl SharedClickFx {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    /// The listener each press goes to; `None` stops delivery.
    pub fn set_listener(&self, on_click: Option<OnClick>) {
        *self.on_click.lock() = on_click;
    }
}

impl ClickFx for SharedClickFx {
    fn click_at(&self, x: i32, y: i32) {
        if !self.enabled.load(Ordering::SeqCst) {
            return;
        }
        let listener = self.on_click.lock().clone();
        if let Some(on_click) = listener {
            on_click(x, y);
        }
    }
}

#[cfg(test)]
mod tests;
