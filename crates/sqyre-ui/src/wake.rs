//! Wake the egui loop until a cross-thread queue drains.
//!
//! Work queued from a hook or overlay thread (macro hotkeys, overlay clicks) only
//! drains on a UI frame. On GNOME Wayland an unfocused idle window often ignores a
//! single `request_repaint`, so a [`DrainWaker`] keeps nudging until the queue empties.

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nudging_clears_once_the_queue_is_empty() {
        static WAKER: DrainWaker = DrainWaker::new("sqyre-test-wake");
        let ctx = Context::default();
        let pending = Arc::new(Mutex::new(vec![1u8]));
        WAKER.wake_until_drained(&ctx, &pending);
        assert!(WAKER.nudging.load(Ordering::SeqCst));
        pending.lock().clear();
        for _ in 0..100 {
            if !WAKER.nudging.load(Ordering::SeqCst) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("nudge thread never cleared its flag");
    }
}
