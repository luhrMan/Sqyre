//! Dedicated-thread click marker: places a hollow gold square as soon
//! as the executor reports a press, without waiting for a frame.
//!
//! Copied behaviour from the kept capture crate's `click_fx_host.rs`
//! at `f40e66e1` (newest press wins, queued presses coalesce, the
//! marker expires on its flash duration), over this crate's
//! [`SelectionOutline`] and the adapters marks pool. The pure
//! coalesce/expire machine ([`FlashState`]) is what the worker drives,
//! so it is tested headless on a fake clock; the app installs
//! [`ClickFxHost::listener`] on the ports `SharedClickFx`.

use crate::marks::{PoolSurface, SelectionOutline};
use sqyre_next_ports::diag::{cap_log, event_log, mark_site, note};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

/// Hollow square edge length (virtual-desktop pixels).
const FLASH_PX: i32 = 48;

/// Default flash duration in milliseconds.
const FLASH_MS_DEFAULT: i32 = 360;

/// What the flash machine decided for one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashStep {
    /// Show the hollow square for these corners.
    Show {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    },
    /// Hide the square (its duration expired).
    Clear,
    /// Nothing changed.
    None,
}

/// The coalesce/expire machine behind the worker: a press shows its
/// square at once and (re)arms the expiry; presses before the next
/// step replace the shown square (newest wins).
#[derive(Debug)]
pub struct FlashState {
    flash_ms: i64,
    shown: Option<(i32, i32, i32, i32)>,
    deadline: Option<Instant>,
}

impl FlashState {
    pub fn new(flash_ms: i64) -> Self {
        Self {
            flash_ms: flash_ms.max(1),
            shown: None,
            deadline: None,
        }
    }

    /// Record a press at `(x, y)`: show its square now.
    pub fn press(&mut self, x: i32, y: i32, now: Instant) -> FlashStep {
        let half = FLASH_PX / 2;
        let rect = (x - half, y - half, x + half, y + half);
        self.shown = Some(rect);
        self.deadline = Some(now + Duration::from_millis(self.flash_ms.max(1) as u64));
        FlashStep::Show {
            left: rect.0,
            top: rect.1,
            right: rect.2,
            bottom: rect.3,
        }
    }

    /// Advance to `now`: expire the shown square once its duration ends.
    pub fn poll(&mut self, now: Instant) -> FlashStep {
        match self.deadline {
            Some(until) if now >= until => {
                self.deadline = None;
                if self.shown.take().is_some() {
                    FlashStep::Clear
                } else {
                    FlashStep::None
                }
            }
            _ => FlashStep::None,
        }
    }

    /// How long until the current square expires, if one is shown.
    pub fn until_expiry(&self, now: Instant) -> Option<Duration> {
        self.deadline
            .map(|until| until.saturating_duration_since(now))
    }

    /// Whether a square is currently shown.
    pub fn is_showing(&self) -> bool {
        self.shown.is_some()
    }
}

enum Cmd {
    Flash { x: i32, y: i32 },
}

/// Background click-marker host. Clone freely; dropping every clone
/// stops the worker.
#[derive(Clone)]
pub struct ClickFxHost {
    tx: mpsc::Sender<Cmd>,
    flash_ms: Arc<AtomicI32>,
}

impl ClickFxHost {
    /// Open the outline on a worker thread and return a handle. The
    /// outline opens there (today's thread affinity); if it cannot,
    /// the worker drains commands until every clone drops.
    pub fn start() -> Result<Self, sqyre_next_ports::CaptureError> {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let flash_ms = Arc::new(AtomicI32::new(FLASH_MS_DEFAULT));
        let flash_ms_worker = Arc::clone(&flash_ms);
        thread::Builder::new()
            .name("sqyre-clickfx".into())
            .spawn(move || worker_loop(rx, flash_ms_worker))
            .map_err(|e| sqyre_next_ports::CaptureError::Backend {
                op: "spawn click-flash worker",
                source: Arc::new(e),
            })?;
        Ok(Self { tx, flash_ms })
    }

    pub fn set_flash_ms(&self, ms: i32) {
        self.flash_ms.store(ms.max(1), Ordering::Relaxed);
    }

    /// Show the marker at `(x, y)` immediately (newest press wins).
    pub fn flash(&self, x: i32, y: i32) {
        // Unbounded channel + low press rate: never blocks the executor.
        if self.tx.send(Cmd::Flash { x, y }).is_err() {
            note("clickfx: worker gone");
        }
    }

    /// The `SharedClickFx` listener delivering each press here.
    pub fn listener(&self) -> Arc<dyn Fn(i32, i32) + Send + Sync> {
        let host = self.clone();
        Arc::new(move |x, y| host.flash(x, y))
    }
}

fn worker_loop(rx: mpsc::Receiver<Cmd>, flash_ms: Arc<AtomicI32>) {
    mark_site("clickfx:worker:open");
    let open_start = Instant::now();
    let mut outline = match PoolSurface::open(4).map(SelectionOutline::over) {
        Ok(o) => o,
        Err(e) => {
            note(&format!("clickfx: outline open failed: {e}"));
            // Drain until disconnect so senders do not hang forever.
            while rx.recv().is_ok() {}
            return;
        }
    };
    event_log(
        "SQYRE_CLICKFX",
        &[
            ("op", "open"),
            ("open_ms", &open_start.elapsed().as_millis().to_string()),
        ],
    );

    let mut state = FlashState::new(flash_ms.load(Ordering::Relaxed) as i64);
    loop {
        let cmd = match state.until_expiry(Instant::now()) {
            None => match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            },
            Some(left) if left.is_zero() => {
                if state.poll(Instant::now()) == FlashStep::Clear {
                    outline.clear();
                    event_log("SQYRE_CLICKFX", &[("op", "clear"), ("reason", "expire")]);
                }
                continue;
            }
            Some(left) => match rx.recv_timeout(left) {
                Ok(c) => c,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if state.poll(Instant::now()) == FlashStep::Clear {
                        outline.clear();
                        event_log("SQYRE_CLICKFX", &[("op", "clear"), ("reason", "expire")]);
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
        };

        // Coalesce: if more flashes are already queued, keep only the newest.
        let Cmd::Flash { mut x, mut y } = cmd;
        while let Ok(Cmd::Flash { x: nx, y: ny }) = rx.try_recv() {
            x = nx;
            y = ny;
        }

        state.flash_ms = flash_ms.load(Ordering::Relaxed) as i64;
        let t0 = Instant::now();
        let step = state.press(x, y, Instant::now());
        if let FlashStep::Show {
            left,
            top,
            right,
            bottom,
        } = step
        {
            outline.set_rect(left, top, right, bottom);
        }
        let set_ms = t0.elapsed().as_millis();
        if set_ms >= 16 {
            cap_log("CLICKFX", "slow", &format!("set_rect_ms={set_ms}"));
        }
        event_log(
            "SQYRE_CLICKFX",
            &[
                ("op", "show"),
                ("xy", &format!("{x},{y}")),
                ("set_rect_ms", &set_ms.to_string()),
            ],
        );
    }

    outline.clear();
    mark_site("clickfx:worker:exit");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_shows_its_square_and_the_newest_wins() {
        let mut state = FlashState::new(360);
        let t0 = Instant::now();
        assert_eq!(
            state.press(100, 200, t0),
            FlashStep::Show {
                left: 76,
                top: 176,
                right: 124,
                bottom: 224
            }
        );
        assert_eq!(
            state.press(300, 400, t0),
            FlashStep::Show {
                left: 276,
                top: 376,
                right: 324,
                bottom: 424
            },
            "a second press replaces the first before any poll"
        );
        assert!(state.is_showing());
    }

    #[test]
    fn the_square_expires_once_on_its_duration() {
        let mut state = FlashState::new(360);
        let t0 = Instant::now();
        state.press(0, 0, t0);
        assert_eq!(state.poll(t0 + Duration::from_millis(359)), FlashStep::None);
        assert_eq!(
            state.poll(t0 + Duration::from_millis(360)),
            FlashStep::Clear
        );
        assert_eq!(
            state.poll(t0 + Duration::from_millis(720)),
            FlashStep::None,
            "expiry fires once"
        );
        assert!(!state.is_showing());
        // A fresh press after expiry shows again.
        assert!(matches!(
            state.press(10, 10, t0 + Duration::from_millis(720)),
            FlashStep::Show { .. }
        ));
    }

    #[test]
    fn presses_extend_the_deadline() {
        let mut state = FlashState::new(100);
        let t0 = Instant::now();
        state.press(0, 0, t0);
        state.press(0, 0, t0 + Duration::from_millis(90));
        assert_eq!(
            state.poll(t0 + Duration::from_millis(150)),
            FlashStep::None,
            "the second press re-armed expiry"
        );
        assert_eq!(
            state.poll(t0 + Duration::from_millis(190)),
            FlashStep::Clear
        );
    }
}
