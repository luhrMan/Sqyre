//! Time, as a run reads it: a test drives a fake one with no sleeps.

use sqyre_next_ports::StopSignal;
use std::time::{Duration, Instant};

/// The run's clock.
pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;

    /// Sleep `duration`, waking early once the run is stopped. `true` when
    /// it was stopped.
    fn sleep(&self, duration: Duration, stop: &StopSignal) -> bool;
}

/// How often a sleep looks at the stop flag.
const STOP_POLL: Duration = Duration::from_millis(10);

/// The wall clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, duration: Duration, stop: &StopSignal) -> bool {
        let deadline = Instant::now() + duration;
        loop {
            if stop.is_stopped() {
                return true;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            std::thread::sleep(left.min(STOP_POLL));
        }
    }
}

#[cfg(test)]
mod tests;
