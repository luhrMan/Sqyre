//! Process-wide capturer singleton.

/// Define `shared_capturer` and what goes with it for the platform's
/// `OsCapturer`, which must have `open() -> Result<Self, $crate::CaptureError>`
/// and `is_dead(&self) -> bool`.
#[macro_export]
macro_rules! define_shared_capturer {
    () => {
        static SHARED_UI_CAPTURER: ::parking_lot::Mutex<
            Option<Result<::std::sync::Arc<OsCapturer>, $crate::CaptureError>>,
        > = ::parking_lot::Mutex::new(None);
        static SHARED_UI_CAPTURER_CV: ::parking_lot::Condvar = ::parking_lot::Condvar::new();
        static SHARED_UI_OPENING: ::std::sync::atomic::AtomicBool =
            ::std::sync::atomic::AtomicBool::new(false);
        static SHARED_UI_GENERATION: ::std::sync::atomic::AtomicU64 =
            ::std::sync::atomic::AtomicU64::new(0);
        ::std::thread_local! {
            static SHARED_UI_OPEN_GEN: ::std::cell::Cell<u64> = const { ::std::cell::Cell::new(0) };
        }

        /// Shared capturer for UI-thread offload (preview tooltips, ScreenCap, etc.).
        ///
        /// Blocks while `OsCapturer::open()` runs. On Wayland that can wait on the
        /// portal ScreenCast picker — call [`shared_capturer_if_ready`] from the UI
        /// thread instead, and open from a background task.
        pub fn shared_capturer() -> Result<::std::sync::Arc<OsCapturer>, $crate::CaptureError> {
            use ::std::sync::atomic::Ordering;
            loop {
                let mut slot = SHARED_UI_CAPTURER.lock();
                // A cached capturer whose backend died (portal PipeWire stream
                // ended) can never produce another frame — drop it and reopen
                // below instead of serving a permanently failing Arc.
                if matches!(slot.as_ref(), Some(Ok(c)) if c.is_dead()) {
                    ::sqyre_ports::diag::cap_log(sqyre_domain::LogType::ScreenCapture.failed(),
                        "PORTAL",
                        "pw",
                        "capturer dead; reopening shared session",
                    );
                    let stale = slot.take();
                    // Dropping the last Arc joins the pw thread (~session teardown);
                    // never do that under the slot lock.
                    drop(slot);
                    drop(stale);
                    continue;
                }
                if let Some(r) = slot.as_ref() {
                    return match r {
                        Ok(c) => Ok(::std::sync::Arc::clone(c)),
                        Err(e) => Err(e.clone()),
                    };
                }
                if SHARED_UI_OPENING
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    let gen = SHARED_UI_GENERATION.load(Ordering::SeqCst);
                    SHARED_UI_OPEN_GEN.with(|g| g.set(gen));
                    drop(slot);
                    let result = OsCapturer::open().map(::std::sync::Arc::new);
                    let mut slot = SHARED_UI_CAPTURER.lock();
                    if SHARED_UI_GENERATION.load(Ordering::SeqCst) == gen {
                        *slot = Some(result.clone());
                    }
                    SHARED_UI_OPENING.store(false, Ordering::SeqCst);
                    SHARED_UI_CAPTURER_CV.notify_all();
                    return result;
                }
                SHARED_UI_CAPTURER_CV.wait(&mut slot);
            }
        }

        /// Peek at [`shared_capturer`] without starting or waiting for `open()`.
        ///
        /// `None` while another thread is still inside [`shared_capturer`]; `Some`
        /// after the first open attempt has finished (ok or error).
        pub fn shared_capturer_if_ready(
        ) -> Option<Result<::std::sync::Arc<OsCapturer>, $crate::CaptureError>> {
            SHARED_UI_CAPTURER.lock().as_ref().map(|r| match r {
                Ok(c) => Ok(::std::sync::Arc::clone(c)),
                Err(e) => Err(e.clone()),
            })
        }

        /// True while a thread is inside [`OsCapturer::open`] for the shared slot.
        pub fn shared_capturer_is_opening() -> bool {
            SHARED_UI_OPENING.load(::std::sync::atomic::Ordering::SeqCst)
        }

        /// Drop the process-wide capturer so the next [`shared_capturer`] opens a new session.
        pub fn reset_shared_capturer() {
            use ::std::sync::atomic::Ordering;
            SHARED_UI_GENERATION.fetch_add(1, Ordering::SeqCst);
            *SHARED_UI_CAPTURER.lock() = None;
            SHARED_UI_CAPTURER_CV.notify_all();
        }

        /// True when this thread's in-flight [`shared_capturer`] open was cancelled by
        /// [`reset_shared_capturer`].
        pub fn shared_capturer_open_superseded() -> bool {
            SHARED_UI_OPEN_GEN.with(|g| {
                g.get() != SHARED_UI_GENERATION.load(::std::sync::atomic::Ordering::SeqCst)
            })
        }
    };
}
