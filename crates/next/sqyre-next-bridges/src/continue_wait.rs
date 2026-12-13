//! The continue wait Pause and Navigate Key block on.

use crate::Chord;
use parking_lot::{Condvar, Mutex};
use sqyre_next_domain::{validate_not_failsafe, Key};
use sqyre_next_ports::{ChordWait, ContinueWaiter, StopSignal, WaitError, WaitOutcome};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What can end a continue wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContinueSource {
    /// No global keys and no continue signal: every wait fails.
    Unavailable,
    /// A global hook feeds the pressed keys.
    Keys,
    /// No global keys: only [`ContinueWait::signal_continue`] (a
    /// notification action) ends a wait, so it takes one chord only.
    Signal,
}

/// How often a wait looks at the stop flag, which cannot wake it.
const STOP_POLL: Duration = Duration::from_millis(50);
/// How often a held hold-repeat chord fires again.
const HOLD_REPEAT: Duration = Duration::from_millis(180);

#[derive(Default)]
struct WaitState {
    waiting: bool,
    chords: Vec<Chord>,
    hold_repeat: Vec<bool>,
    /// The wait is on a lone Esc, so Esc resumes it instead of stopping.
    continue_is_esc: bool,
    matched: Option<usize>,
    /// Chords held since their last fire.
    latched: HashSet<usize>,
    last_fire: Vec<Option<Instant>>,
    /// The hook's latest pressed set, kept while nothing waits so a wait
    /// sees a chord already held.
    pressed: HashSet<Key>,
}

struct Shared {
    state: Mutex<WaitState>,
    wake: Condvar,
}

/// The bridge between the hook's pressed keys and a run's wait.
#[derive(Clone)]
pub struct ContinueWait {
    shared: Arc<Shared>,
    source: ContinueSource,
    hold_repeat: Duration,
}

impl ContinueWait {
    pub fn new(source: ContinueSource) -> Self {
        Self::with_hold_repeat(source, HOLD_REPEAT)
    }

    /// A wait whose held hold-repeat chords fire every `interval`.
    pub fn with_hold_repeat(source: ContinueSource, interval: Duration) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(WaitState::default()),
                wake: Condvar::new(),
            }),
            source,
            hold_repeat: interval.max(Duration::from_millis(1)),
        }
    }

    pub fn source(&self) -> ContinueSource {
        self.source
    }

    /// End a one-chord wait as if its chord were pressed. Nothing happens
    /// when nothing waits or the wait has several chords.
    pub fn signal_continue(&self) {
        let mut g = self.shared.state.lock();
        if g.waiting && g.matched.is_none() && g.chords.len() == 1 {
            g.matched = Some(0);
            self.shared.wake.notify_all();
        }
    }

    /// Whether a run is waiting on a chord now.
    pub fn is_waiting(&self) -> bool {
        self.shared.state.lock().waiting
    }

    /// Whether a lone Esc resumes the waiting Pause instead of stopping it.
    pub fn continue_is_escape(&self) -> bool {
        let g = self.shared.state.lock();
        g.waiting && g.continue_is_esc
    }

    /// The hook thread: the pressed set changed.
    pub fn on_pressed_keys(&self, pressed: &HashSet<Key>) {
        let mut g = self.shared.state.lock();
        g.pressed.clone_from(pressed);
        if g.waiting && g.matched.is_none() {
            self.try_match(&mut g);
            if g.matched.is_some() {
                self.shared.wake.notify_all();
            }
        }
    }

    /// The longest held chord fires, once per press, or again every
    /// interval while a hold-repeat chord stays held.
    fn try_match(&self, g: &mut WaitState) {
        let mut best: Option<(usize, usize)> = None;
        for i in 0..g.chords.len() {
            if g.chords[i].held_in(&g.pressed) {
                let len = g.chords[i].keys().len();
                if best.is_none_or(|(best_len, _)| len > best_len) {
                    best = Some((len, i));
                }
            } else {
                g.latched.remove(&i);
            }
        }
        let Some((_, i)) = best else {
            return;
        };
        if g.latched.contains(&i) {
            let due = g.last_fire[i].is_none_or(|t| t.elapsed() >= self.hold_repeat);
            if !g.hold_repeat[i] || !due {
                return;
            }
        }
        g.latched.insert(i);
        g.last_fire[i] = Some(Instant::now());
        g.matched = Some(i);
    }

    fn arm(&self, chords: Vec<Chord>, hold_repeat: Vec<bool>) {
        let mut g = self.shared.state.lock();
        let held: Vec<bool> = chords.iter().map(|c| c.held_in(&g.pressed)).collect();
        g.waiting = true;
        g.continue_is_esc = chords.len() == 1 && chords[0].keys() == [Key::Esc];
        g.matched = None;
        // A chord already held when the wait starts does not fire until it
        // is pressed again, unless it repeats while held.
        g.latched = (0..chords.len()).filter(|&i| held[i]).collect();
        g.last_fire = (0..chords.len())
            .map(|i| (held[i] && hold_repeat[i]).then(Instant::now))
            .collect();
        g.chords = chords;
        g.hold_repeat = hold_repeat;
    }

    fn disarm(&self) {
        let mut g = self.shared.state.lock();
        let pressed = std::mem::take(&mut g.pressed);
        *g = WaitState {
            pressed,
            ..WaitState::default()
        };
    }
}

impl ContinueWaiter for ContinueWait {
    fn wait_for_chord(
        &self,
        chords: &[ChordWait],
        _pass_through: bool,
        stop: &StopSignal,
    ) -> Result<WaitOutcome<usize>, WaitError> {
        if self.source == ContinueSource::Unavailable {
            return Err(WaitError::Unavailable);
        }
        let keyed: Vec<Chord> = chords.iter().map(|c| Chord::new(&c.keys)).collect();
        if keyed.iter().all(Chord::is_empty) {
            return Err(WaitError::NoChords);
        }
        if self.source == ContinueSource::Signal && keyed.len() != 1 {
            return Err(WaitError::Unavailable);
        }
        for chord in &keyed {
            validate_not_failsafe(chord.keys()).map_err(WaitError::Chord)?;
        }
        self.arm(keyed, chords.iter().map(|c| c.hold_repeat).collect());
        let outcome = loop {
            if stop.is_stopped() {
                break WaitOutcome::Stopped;
            }
            let mut g = self.shared.state.lock();
            if g.matched.is_none() {
                // A held hold-repeat chord comes due with no new key event.
                self.try_match(&mut g);
            }
            if let Some(i) = g.matched {
                break WaitOutcome::Done(i);
            }
            self.shared.wake.wait_for(&mut g, STOP_POLL);
        };
        self.disarm();
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests;
