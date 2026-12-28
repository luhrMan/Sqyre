//! [`Jobs`]: the only way the UI starts background work (S20).
//!
//! A job runs on its own thread and hands its result back through
//! [`Jobs::drain`]; finishing wakes the UI (a repaint request on the
//! attached context). No queue, no executor: each job is one thread,
//! joined by draining its result.

use parking_lot::Mutex;
use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// One running or finished job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct JobId(u64);

/// The UI handle a finished job wakes: one `Repaint::Tick`, which
/// an idle window cannot drop (a bare `request_repaint` can be, and
/// a lost wake would strand the result until the next user frame).
struct Waker(egui::Context);

impl Waker {
    fn wake(&self) {
        crate::Repaint::Tick.apply(&self.0);
    }
}

/// What a job that panicked left in place of its result.
struct Panicked;

#[derive(Default)]
struct Inner {
    waker: Mutex<Option<Waker>>,
    next_id: AtomicU64,
    done: Mutex<Vec<(JobId, Box<dyn Any + Send>)>>,
}

/// Background work for the UI. Cloneable; every clone drains the same
/// completions.
#[derive(Clone, Default)]
pub struct Jobs {
    inner: Arc<Inner>,
}

impl Jobs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remember the frame context to wake on completion. Called by
    /// `run` each frame; never stores app state in egui memory, only
    /// the repaint handle jobs need.
    pub(crate) fn attach(&self, ctx: egui::Context) {
        *self.inner.waker.lock() = Some(Waker(ctx));
    }

    /// Wake the UI once `delay` has passed, for an app that has
    /// something due then. Asked for again on every poll.
    pub fn wake_after(&self, delay: std::time::Duration) {
        if let Some(waker) = self.inner.waker.lock().as_ref() {
            crate::Repaint::At(delay).apply(&waker.0);
        }
    }

    /// Wake the UI now (one `Repaint::Tick` on the attached context).
    /// The seam host threads outside the renderer use — the overlay
    /// façade's wake closure — since they hold no egui context.
    pub fn wake(&self) {
        if let Some(waker) = self.inner.waker.lock().as_ref() {
            waker.wake();
        }
    }

    /// Start `work` on a new thread and return its id. The result is
    /// picked up with [`Jobs::drain`].
    #[expect(
        clippy::disallowed_methods,
        reason = "Jobs is the one permitted thread::spawn site (architecture lock)"
    )]
    pub fn spawn<R, F>(&self, work: F) -> JobId
    where
        R: Send + 'static,
        F: FnOnce() -> R + Send + 'static,
    {
        let id = JobId(self.inner.next_id.fetch_add(1, Ordering::Relaxed) + 1);
        let inner = Arc::clone(&self.inner);
        std::thread::spawn(move || {
            // A panic still finishes the job: a caller waiting on it
            // drains `None` instead of waiting for good.
            let result: Box<dyn Any + Send> = match catch_unwind(AssertUnwindSafe(work)) {
                Ok(result) => Box::new(result),
                Err(_) => Box::new(Panicked),
            };
            inner.done.lock().push((id, result));
            if let Some(waker) = inner.waker.lock().as_ref() {
                waker.wake();
            }
        });
        id
    }

    /// Start `work` on a new thread, with nothing to hand back and no one
    /// to wake: a sound, which nothing waits on.
    #[expect(
        clippy::disallowed_methods,
        reason = "Jobs is the one permitted thread::spawn site (architecture lock)"
    )]
    pub fn detach(&self, work: impl FnOnce() + Send + 'static) {
        std::thread::spawn(work);
    }

    /// Take a finished job's result, if it has finished. `None` from a
    /// job that [`Jobs::is_done`] means its work panicked.
    pub fn drain<R: Send + 'static>(&self, id: JobId) -> Option<R> {
        let mut done = self.inner.done.lock();
        let at = done.iter().position(|(job, _)| *job == id)?;
        let (_, boxed) = done.remove(at);
        boxed.downcast::<R>().ok().map(|b| *b)
    }

    /// Whether the job has finished (its result is waiting).
    pub fn is_done(&self, id: JobId) -> bool {
        self.inner.done.lock().iter().any(|(job, _)| *job == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn spawn_then_drain_returns_the_result() {
        let jobs = Jobs::new();
        // Attach a context so completion takes the wake path.
        jobs.attach(egui::Context::default());
        let id = jobs.spawn(|| 40 + 2);
        // Bounded poll on this thread: the job thread is the only wait.
        let mut result = None;
        for _ in 0..5000 {
            if let Some(value) = jobs.drain::<i32>(id) {
                result = Some(value);
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(result, Some(42));
    }

    #[test]
    fn a_job_that_panics_finishes_without_a_result() {
        let jobs = Jobs::new();
        let id = jobs.spawn(|| -> i32 { panic!("boom") });
        for _ in 0..5000 {
            if jobs.is_done(id) {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(jobs.is_done(id), "the panicked job finished");
        assert_eq!(jobs.drain::<i32>(id), None);
        assert!(!jobs.is_done(id), "and it is drained once");
    }
}
