//! Dedicated-thread click marker: places a hollow square as soon
//! as the executor reports a press, without waiting for a frame.
//!
//! Copied behaviour from the kept capture crate's `click_fx_host.rs`
//! at `f40e66e1` (newest press wins, queued presses coalesce, the
//! marker expires on its flash duration), over this crate's
//! [`SelectionOutline`] and the adapters marks pool. The pure
//! coalesce/expire machine ([`FlashState`]) is what the worker drives,
//! so it is tested headless on a fake clock; the app installs
//! [`ClickFxHost::listener`] on the ports `SharedClickFx`.

use crate::marks::{log_if_slow, PoolSurface, SelectionOutline};
use parking_lot::Mutex;
use sqyre_domain::{LogType, Rgb};
use sqyre_ports::diag::{event_log, mark_site, note};
use sqyre_ports::outline_geometry::MarkFill;
use sqyre_ports::DesktopRect;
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
    color: Arc<Mutex<Rgb>>,
}

impl ClickFxHost {
    /// Open the outline, in `color`, on a worker thread and return a handle. The
    /// outline opens there (today's thread affinity); if it cannot,
    /// the worker drains commands until every clone drops.
    pub fn start(color: Rgb) -> Result<Self, sqyre_ports::CaptureError> {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let flash_ms = Arc::new(AtomicI32::new(FLASH_MS_DEFAULT));
        let flash_ms_worker = Arc::clone(&flash_ms);
        let color = Arc::new(Mutex::new(color));
        let color_worker = Arc::clone(&color);
        thread::Builder::new()
            .name("sqyre-clickfx".into())
            .spawn(move || worker_loop(rx, flash_ms_worker, color_worker))
            .map_err(|e| sqyre_ports::CaptureError::Backend {
                op: "spawn click-flash worker",
                source: Arc::new(e),
            })?;
        Ok(Self {
            tx,
            flash_ms,
            color,
        })
    }

    pub fn set_flash_ms(&self, ms: i32) {
        self.flash_ms.store(ms.max(1), Ordering::Relaxed);
    }

    /// Draw the next marker in `color`.
    pub fn set_color(&self, color: Rgb) {
        *self.color.lock() = color;
    }

    /// Show the marker at `(x, y)` immediately (newest press wins).
    pub fn flash(&self, x: i32, y: i32) {
        // Unbounded channel + low press rate: never blocks the executor.
        if self.tx.send(Cmd::Flash { x, y }).is_err() {
            note(LogType::DesktopMarks.failed(), "clickfx: worker gone");
        }
    }

    /// The `SharedClickFx` listener delivering each press here.
    pub fn listener(&self) -> Arc<dyn Fn(i32, i32) + Send + Sync> {
        let host = self.clone();
        Arc::new(move |x, y| host.flash(x, y))
    }
}

/// Hide the square once its duration has ended.
fn expire(state: &mut FlashState, outline: &mut SelectionOutline<PoolSurface>) {
    if state.poll(Instant::now()) == FlashStep::Clear {
        outline.clear();
        let fields = [("op", "clear"), ("reason", "expire")];
        event_log(LogType::DesktopMarks, "SQYRE_CLICKFX", &fields);
    }
}

fn open_outline(color: Rgb) -> Option<SelectionOutline<PoolSurface>> {
    match PoolSurface::open(4, MarkFill::Solid, color) {
        Ok(surface) => Some(SelectionOutline::over(surface)),
        Err(e) => {
            note(
                LogType::DesktopMarks.failed(),
                &format!("clickfx: outline open failed: {e}"),
            );
            None
        }
    }
}

fn worker_loop(rx: mpsc::Receiver<Cmd>, flash_ms: Arc<AtomicI32>, color: Arc<Mutex<Rgb>>) {
    mark_site("clickfx:worker:open");
    let open_start = Instant::now();
    let mut drawn_in = *color.lock();
    let Some(mut outline) = open_outline(drawn_in) else {
        // Drain until disconnect so senders do not hang forever.
        while rx.recv().is_ok() {}
        return;
    };
    event_log(
        LogType::DesktopMarks,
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
                expire(&mut state, &mut outline);
                continue;
            }
            Some(left) => match rx.recv_timeout(left) {
                Ok(c) => c,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    expire(&mut state, &mut outline);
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

        let wanted = *color.lock();
        if wanted != drawn_in {
            drawn_in = wanted;
            // The one there is stays if none opens in the new colour.
            outline = open_outline(wanted).unwrap_or(outline);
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
            outline.set_rects(&[DesktopRect::from_corners(left, top, right, bottom)]);
        }
        let set_ms = t0.elapsed().as_millis();
        log_if_slow("CLICKFX", set_ms);
        event_log(
            LogType::DesktopMarks,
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
        assert!(state.until_expiry(t0).is_some());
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
        assert_eq!(state.until_expiry(t0), None);
        // A fresh press after expiry shows again.
        assert!(matches!(
            state.press(10, 10, t0 + Duration::from_millis(720)),
            FlashStep::Show { .. }
        ));
    }

    /// Clicks go on when the marker's worker has ended.
    #[test]
    fn a_press_without_a_worker_is_dropped() {
        let (tx, rx) = mpsc::channel();
        let flash_ms = Arc::new(AtomicI32::new(FLASH_MS_DEFAULT));
        let color = Arc::new(Mutex::new(Rgb::new(0, 0, 0)));
        let host = ClickFxHost {
            tx,
            flash_ms,
            color,
        };
        host.set_flash_ms(0);
        assert_eq!(host.flash_ms.load(Ordering::Relaxed), 1);
        let listener = host.listener();
        listener(1, 2);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Flash { x: 1, y: 2 })));
        drop(rx);
        listener(3, 4);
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
