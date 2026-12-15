//! Scheduling for the overlay visibility gate (`show when found` buttons).
//!
//! Copied helpers from today's `gate_poll.rs` at `f40e66e1`: which gated
//! button is due next (round-robin), and how long to wait for it. The
//! anti-stuck tracker does not carry over; the poller itself is rebuilt
//! on the ports in commit 5 of `next-overlay` (Decision 4 there), over
//! these helpers and the [`GateButton`] row it hands them.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Retry quickly when the last look did not advance (do not burn a full interval).
const STALE_RETRY: Duration = Duration::from_millis(50);

/// When a button was last looked at, and whether that look saw a fresh frame.
#[derive(Clone, Copy)]
pub enum LastAttempt {
    Fresh(Instant),
    Stale(Instant),
}

/// One gated button's scheduling row: its id, poll interval, and whether
/// this tick may look at it (focus eligibility is the poller's to decide).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateButton {
    pub id: String,
    pub interval_ms: u64,
    pub eligible: bool,
}

/// The next due eligible button, scanning round-robin from `start`.
pub fn next_due<'a>(
    buttons: &'a [GateButton],
    last_poll: &HashMap<String, LastAttempt>,
    now: Instant,
    start: usize,
) -> Option<(usize, &'a GateButton)> {
    let n = buttons.len();
    if n == 0 {
        return None;
    }
    let start = start % n;
    for k in 0..n {
        let i = (start + k) % n;
        let btn = &buttons[i];
        if btn.eligible && is_due(btn, last_poll, now) {
            return Some((i, btn));
        }
    }
    None
}

/// How long until the next eligible button is due (at least 16 ms, so the
/// worker never busy-spins; 50 ms when nothing is eligible).
pub fn next_wait(
    buttons: &[GateButton],
    last_poll: &HashMap<String, LastAttempt>,
    now: Instant,
) -> Duration {
    let mut soonest: Option<Duration> = None;
    for btn in buttons {
        if !btn.eligible {
            continue;
        }
        if last_poll.get(&btn.id).is_none() {
            return Duration::ZERO;
        }
        if !is_due(btn, last_poll, now) {
            let remain = remain_until_due(btn, last_poll, now);
            soonest = Some(match soonest {
                Some(s) => s.min(remain),
                None => remain,
            });
        }
    }
    soonest
        .unwrap_or(Duration::from_millis(50))
        .max(Duration::from_millis(16))
}

fn remain_until_due(
    btn: &GateButton,
    last_poll: &HashMap<String, LastAttempt>,
    now: Instant,
) -> Duration {
    match last_poll.get(&btn.id) {
        None => Duration::ZERO,
        Some(LastAttempt::Stale(t)) => {
            STALE_RETRY.saturating_sub(now.saturating_duration_since(*t))
        }
        Some(LastAttempt::Fresh(t)) => Duration::from_millis(btn.interval_ms.max(1))
            .saturating_sub(now.saturating_duration_since(*t)),
    }
}

fn is_due(btn: &GateButton, last_poll: &HashMap<String, LastAttempt>, now: Instant) -> bool {
    match last_poll.get(&btn.id) {
        None => true,
        Some(LastAttempt::Stale(t)) => now.saturating_duration_since(*t) >= STALE_RETRY,
        Some(LastAttempt::Fresh(t)) => {
            now.saturating_duration_since(*t) >= Duration::from_millis(btn.interval_ms.max(1))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gated_btn(id: &str, interval_ms: u64) -> GateButton {
        GateButton {
            id: id.into(),
            interval_ms,
            eligible: true,
        }
    }

    #[test]
    fn next_due_prefers_never_polled_in_round_robin() {
        let buttons = vec![gated_btn("a", 1_000), gated_btn("b", 1_000)];
        let now = Instant::now();
        let last = HashMap::new();
        let (i, btn) = next_due(&buttons, &last, now, 0).expect("due");
        assert_eq!(i, 0);
        assert_eq!(btn.id, "a");
        let (i, btn) = next_due(&buttons, &last, now, 1).expect("due");
        assert_eq!(i, 1);
        assert_eq!(btn.id, "b");
    }

    #[test]
    fn next_due_skips_until_interval() {
        let buttons = vec![gated_btn("a", 1_000)];
        let now = Instant::now();
        let mut last = HashMap::new();
        last.insert("a".into(), LastAttempt::Fresh(now));
        assert!(next_due(&buttons, &last, now, 0).is_none());
        let later = now + Duration::from_millis(1_000);
        assert!(next_due(&buttons, &last, later, 0).is_some());
    }

    #[test]
    fn stale_attempt_is_due_before_interval() {
        let buttons = vec![gated_btn("a", 1_000)];
        let now = Instant::now();
        let mut last = HashMap::new();
        last.insert("a".into(), LastAttempt::Stale(now));
        assert!(next_due(&buttons, &last, now, 0).is_none());
        let later = now + STALE_RETRY;
        assert!(next_due(&buttons, &last, later, 0).is_some());
    }

    #[test]
    fn ineligible_buttons_are_skipped_and_wait_is_the_floor() {
        let mut a = gated_btn("a", 1_000);
        a.eligible = false;
        let buttons = vec![a];
        let now = Instant::now();
        let last = HashMap::new();
        assert!(next_due(&buttons, &last, now, 0).is_none());
        assert_eq!(next_wait(&buttons, &last, now), Duration::from_millis(50));
    }
}
