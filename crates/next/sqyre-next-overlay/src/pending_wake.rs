//! Wake the egui loop when an overlay click is queued.
//!
//! Overlay fires only drain on a ROOT frame; a single `request_repaint`
//! is not enough on an unfocused idle window, so [`DrainWaker`] keeps
//! nudging until the queue empties. Copied from `sqyre-ui`'s
//! `host/wake.rs` at `f40e66e1` (its sleep-poll test does not carry
//! over: tests here never sleep).

use egui::Context;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const NUDGE_ITERS: u32 = 100;
const NUDGE_INTERVAL: Duration = Duration::from_millis(20);

/// One nudge thread at a time per queue; declare one `static` per queue.
pub struct DrainWaker {
    nudging: AtomicBool,
    thread_name: &'static str,
}

impl DrainWaker {
    pub const fn new(thread_name: &'static str) -> Self {
        Self {
            nudging: AtomicBool::new(false),
            thread_name,
        }
    }

    /// `request_repaint` now and keep nudging until `pending` is empty.
    pub fn wake_until_drained<T: Send + 'static>(
        &'static self,
        ctx: &Context,
        pending: &Arc<Mutex<Vec<T>>>,
    ) {
        ctx.request_repaint();
        self.start_nudge(ctx.clone(), Arc::clone(pending));
    }

    fn start_nudge<T: Send + 'static>(&'static self, ctx: Context, pending: Arc<Mutex<Vec<T>>>) {
        if self
            .nudging
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let spawned = thread::Builder::new()
            .name(self.thread_name.into())
            .spawn(move || {
                for _ in 0..NUDGE_ITERS {
                    if pending.lock().is_empty() {
                        break;
                    }
                    ctx.request_repaint();
                    thread::sleep(NUDGE_INTERVAL);
                }
                self.nudging.store(false, Ordering::SeqCst);
                // Something may have queued while we were clearing the flag.
                if !pending.lock().is_empty() {
                    ctx.request_repaint();
                    self.start_nudge(ctx, pending);
                }
            });
        if spawned.is_err() {
            self.nudging.store(false, Ordering::SeqCst);
        }
    }
}

/// Nudges until the shared overlay pending queue drains.
pub(crate) static OVERLAY_WAKER: DrainWaker = DrainWaker::new("sqyre-overlay-wake");
