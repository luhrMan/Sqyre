//! Shared continue-chord wait used by Pause and NavigateSelect.

use parking_lot::{Condvar, Mutex};
use sqyre_domain::{validate_not_failsafe, Key};

use crate::HotkeyError;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use web_time::{Duration, Instant};

/// What can end a continue wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContinueSource {
    /// No global keys and no shell signal: every wait fails.
    Unavailable,
    /// Global key hooks feed [`ContinueWaitBridge::on_pressed_keys`].
    Keys,
    /// No global keys: only [`ContinueWaitBridge::signal_continue`] (a notification
    /// action) ends a single-chord wait. Multi-chord waits fail.
    Signal,
}

/// Bridge between the hotkey listener thread and key waiters.
#[derive(Clone)]
pub struct ContinueWaitBridge {
    inner: Arc<Inner>,
    source: ContinueSource,
}

struct Inner {
    state: Mutex<WaitState>,
    cv: Condvar,
}

#[derive(Default)]
struct WaitState {
    waiting: bool,
    /// When non-empty, waiting for any of these chords (longest match wins).
    chords: Vec<Vec<Key>>,
    /// Parallel to `chords`: which indices re-fire while held.
    hold_repeat: Vec<bool>,
    hold_repeat_ms: u64,
    /// Continue chord is a lone Escape — Esc should resume, not stop.
    continue_is_esc: bool,
    /// Matched chord index when `signaled`.
    matched: Option<usize>,
    signaled: bool,
    /// Indices currently considered “held since last edge”.
    latched: HashSet<usize>,
    /// For hold-repeat: last fire time per index.
    last_fire: Vec<Option<Instant>>,
    /// Latest pressed-key snapshot from the hook thread.
    last_pressed: HashSet<Key>,
}

impl ContinueWaitBridge {
    pub fn new(source: ContinueSource) -> Self {
        Self {
            inner: Arc::new(Inner {
                state: Mutex::new(WaitState::default()),
                cv: Condvar::new(),
            }),
            source,
        }
    }

    /// End the current single-chord wait (Pause) as if its chord were pressed.
    /// No-op when nothing waits or the wait has several chords.
    pub fn signal_continue(&self) {
        let mut g = self.inner.state.lock();
        if !g.waiting || g.signaled || g.chords.len() != 1 {
            return;
        }
        g.matched = Some(0);
        g.signaled = true;
        self.inner.cv.notify_all();
    }

    /// Whether a lone Escape should resume Pause instead of stopping the macro.
    pub fn continue_is_escape(&self) -> bool {
        let g = self.inner.state.lock();
        g.waiting && g.continue_is_esc
    }

    /// Called from the hotkey thread when the set of pressed keys changes.
    pub fn on_pressed_keys(&self, pressed: &HashSet<Key>) {
        let mut g = self.inner.state.lock();
        // Always refresh — wait arming reads last_pressed for already-held chords.
        g.last_pressed.clone_from(pressed);
        if !g.waiting || g.signaled {
            return;
        }
        Self::try_match_locked(&mut g);
        if g.signaled {
            self.inner.cv.notify_all();
        }
    }

    fn try_match_locked(g: &mut WaitState) {
        if g.chords.is_empty() || g.signaled {
            return;
        }
        let pressed = &g.last_pressed;

        let mut best: Option<(usize, usize)> = None; // (len, index)
        for (i, chord) in g.chords.iter().enumerate() {
            if chord.is_empty() {
                continue;
            }
            let all = chord.iter().all(|k| k.held_in(pressed));
            if all {
                let len = chord.len();
                match best {
                    Some((best_len, _)) if len <= best_len => {}
                    _ => best = Some((len, i)),
                }
            } else {
                g.latched.remove(&i);
            }
        }

        let Some((_, idx)) = best else {
            return;
        };

        let hold = g.hold_repeat.get(idx).copied().unwrap_or(false);
        if g.latched.contains(&idx) {
            if !hold {
                return;
            }
            let ms = g.hold_repeat_ms.max(1);
            let due = g
                .last_fire
                .get(idx)
                .and_then(|t| *t)
                .map(|t| t.elapsed() >= Duration::from_millis(ms))
                .unwrap_or(true);
            if !due {
                return;
            }
        }

        g.latched.insert(idx);
        if let Some(slot) = g.last_fire.get_mut(idx) {
            *slot = Some(Instant::now());
        }
        g.matched = Some(idx);
        g.signaled = true;
    }

    /// Block until the continue chord is pressed or `stop` is set.
    pub fn wait_for_continue(
        &self,
        keys: &[Key],
        pass_through: bool,
        stop: &AtomicBool,
    ) -> Result<(), HotkeyError> {
        self.wait_for_any_chord(&[keys.to_vec()], &[], pass_through, stop)
            .map(|_| ())
    }

    /// Block until one of `chords` is pressed. Returns the matched chord index.
    ///
    /// `hold_repeat` is parallel to `chords` (missing entries = false). While a
    /// hold-repeat chord stays pressed, it re-fires every ~180ms after the first edge.
    pub fn wait_for_any_chord(
        &self,
        chords: &[Vec<Key>],
        hold_repeat: &[bool],
        _pass_through: bool,
        stop: &AtomicBool,
    ) -> Result<usize, HotkeyError> {
        if self.source == ContinueSource::Unavailable {
            return Err(HotkeyError::WaitUnavailable);
        }
        let normalized = chords.to_vec();
        if normalized.iter().all(|c| c.is_empty()) {
            return Err(HotkeyError::NoChords);
        }
        if self.source == ContinueSource::Signal && normalized.len() != 1 {
            return Err(HotkeyError::WaitUnavailable);
        }
        for c in &normalized {
            if !c.is_empty() {
                validate_not_failsafe(c)?;
            }
        }

        let hold: Vec<bool> = (0..normalized.len())
            .map(|i| hold_repeat.get(i).copied().unwrap_or(false))
            .collect();

        {
            let mut g = self.inner.state.lock();
            g.waiting = true;
            g.chords = normalized.clone();
            g.hold_repeat = hold;
            g.hold_repeat_ms = 180;
            g.continue_is_esc = normalized.len() == 1 && normalized[0] == [Key::Esc];
            g.matched = None;
            g.signaled = false;
            // Re-latch from current physical keys so hold-repeat can continue
            // across wait calls without needing a new key event.
            g.latched.clear();
            g.last_fire = vec![None; normalized.len()];
            let already: Vec<usize> = g
                .chords
                .iter()
                .enumerate()
                .filter(|(_, chord)| {
                    !chord.is_empty() && chord.iter().all(|k| k.held_in(&g.last_pressed))
                })
                .map(|(i, _)| i)
                .collect();
            for i in already {
                g.latched.insert(i);
                if g.hold_repeat.get(i).copied().unwrap_or(false) {
                    if let Some(slot) = g.last_fire.get_mut(i) {
                        *slot = Some(Instant::now());
                    }
                }
            }
            Self::try_match_locked(&mut g);
        }

        let result = loop {
            if stop.load(Ordering::SeqCst) {
                break Err(HotkeyError::Stopped);
            }
            {
                let mut g = self.inner.state.lock();
                if !g.signaled {
                    // Hold-repeat can become due without a new key event.
                    Self::try_match_locked(&mut g);
                }
                if g.signaled {
                    break Ok(g.matched.unwrap_or(0));
                }
                self.inner.cv.wait_for(&mut g, Duration::from_millis(50));
                if !g.signaled {
                    Self::try_match_locked(&mut g);
                }
                if g.signaled {
                    break Ok(g.matched.unwrap_or(0));
                }
            }
        };

        {
            let mut g = self.inner.state.lock();
            g.waiting = false;
            g.chords.clear();
            g.hold_repeat.clear();
            g.continue_is_esc = false;
            g.matched = None;
            g.signaled = false;
            g.latched.clear();
            g.last_fire.clear();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    /// Spawn a thread that sets the stop flag once the bridge starts waiting.
    fn spawn_stop_on_waiting(b: &ContinueWaitBridge) -> (Arc<AtomicBool>, thread::JoinHandle<()>) {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let s = Arc::clone(&stop_flag);
        let bridge = b.clone();
        let handle = thread::spawn(move || {
            while !bridge.inner.state.lock().waiting {
                thread::yield_now();
            }
            s.store(true, Ordering::SeqCst);
        });
        (stop_flag, handle)
    }

    #[test]
    fn wait_errors_without_hooks() {
        let b = ContinueWaitBridge::new(ContinueSource::Unavailable);
        let stop = AtomicBool::new(false);
        let err = b
            .wait_for_continue(&[sqyre_domain::Key::F9], false, &stop)
            .unwrap_err();
        assert!(matches!(err, HotkeyError::WaitUnavailable));
    }

    #[test]
    fn signal_ends_a_pause_wait() {
        let b = ContinueWaitBridge::new(ContinueSource::Signal);
        let stop = AtomicBool::new(false);
        let bridge = b.clone();
        let handle = thread::spawn(move || {
            while !bridge.inner.state.lock().waiting {
                thread::yield_now();
            }
            bridge.signal_continue();
        });
        b.wait_for_continue(&[sqyre_domain::Key::F9], false, &stop)
            .unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn signal_before_a_wait_is_dropped() {
        let b = ContinueWaitBridge::new(ContinueSource::Signal);
        b.signal_continue();
        let g = b.inner.state.lock();
        assert!(!g.signaled);
        assert!(g.matched.is_none());
    }

    #[test]
    fn signal_mode_rejects_multi_chord_waits() {
        let b = ContinueWaitBridge::new(ContinueSource::Signal);
        let stop = AtomicBool::new(false);
        let err = b
            .wait_for_any_chord(
                &[vec![sqyre_domain::Key::Up], vec![sqyre_domain::Key::Down]],
                &[],
                false,
                &stop,
            )
            .unwrap_err();
        assert!(matches!(err, HotkeyError::WaitUnavailable));
    }

    #[test]
    fn signal_mode_wait_stops_on_flag() {
        let b = ContinueWaitBridge::new(ContinueSource::Signal);
        let (stop_flag, handle) = spawn_stop_on_waiting(&b);
        let err = b
            .wait_for_continue(&[sqyre_domain::Key::F9], false, stop_flag.as_ref())
            .unwrap_err();
        assert!(matches!(err, HotkeyError::Stopped));
        handle.join().unwrap();
    }

    #[test]
    fn wait_signaled_by_pressed_keys() {
        let b = ContinueWaitBridge::new(ContinueSource::Keys);
        let stop = AtomicBool::new(false);
        let bridge = b.clone();
        let handle = thread::spawn(move || {
            while !bridge.inner.state.lock().waiting {
                thread::yield_now();
            }
            let mut pressed = HashSet::new();
            pressed.insert(sqyre_domain::Key::F9);
            bridge.on_pressed_keys(&pressed);
        });
        b.wait_for_continue(&[sqyre_domain::Key::F9], false, &stop)
            .unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn wait_any_picks_longest_chord() {
        let b = ContinueWaitBridge::new(ContinueSource::Keys);
        let stop = AtomicBool::new(false);
        let bridge = b.clone();
        let handle = thread::spawn(move || {
            while !bridge.inner.state.lock().waiting {
                thread::yield_now();
            }
            let mut pressed = HashSet::new();
            pressed.insert(sqyre_domain::Key::Ctrl);
            pressed.insert(sqyre_domain::Key::A);
            bridge.on_pressed_keys(&pressed);
        });
        let idx = b
            .wait_for_any_chord(
                &[
                    vec![sqyre_domain::Key::A],
                    vec![sqyre_domain::Key::Ctrl, sqyre_domain::Key::A],
                ],
                &[],
                false,
                &stop,
            )
            .unwrap();
        assert_eq!(idx, 1);
        handle.join().unwrap();
    }

    #[test]
    fn wait_chord_saved_as_ctrl_fires_from_right_ctrl() {
        let b = ContinueWaitBridge::new(ContinueSource::Keys);
        let stop = AtomicBool::new(false);
        let bridge = b.clone();
        let handle = thread::spawn(move || {
            while !bridge.inner.state.lock().waiting {
                thread::yield_now();
            }
            let pressed = HashSet::from([sqyre_domain::Key::RCtrl, sqyre_domain::Key::A]);
            bridge.on_pressed_keys(&pressed);
        });
        b.wait_for_continue(
            &[sqyre_domain::Key::Ctrl, sqyre_domain::Key::A],
            false,
            &stop,
        )
        .unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn wait_stops_on_flag() {
        let b = ContinueWaitBridge::new(ContinueSource::Keys);
        let (stop_flag, handle) = spawn_stop_on_waiting(&b);
        let err = b
            .wait_for_continue(&[sqyre_domain::Key::F9], false, stop_flag.as_ref())
            .unwrap_err();
        assert!(matches!(err, HotkeyError::Stopped));
        handle.join().unwrap();
    }
}
