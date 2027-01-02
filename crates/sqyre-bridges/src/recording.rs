//! Macro recording: the input samples while a recording is armed.

use parking_lot::Mutex;
use sqyre_domain::{Key, MouseButton};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::PointerSource;

/// Raw motion closer together than this is kept as one: a mouse reports up to
/// eight times in a millisecond, and each axis apart.
const NUDGE_SPAN: Duration = Duration::from_millis(4);

/// One input sample, in desktop pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordEvent {
    Move {
        x: i32,
        y: i32,
        at: Instant,
    },
    /// The mouse's raw motion, in counts of its own, where the system
    /// reports its position only now and then (Wayland).
    Nudge {
        dx: i32,
        dy: i32,
        at: Instant,
    },
    Button {
        button: MouseButton,
        pressed: bool,
        x: i32,
        y: i32,
        at: Instant,
    },
    Key {
        key: Key,
        pressed: bool,
        at: Instant,
    },
}

/// What the recording HUD shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordingStatus {
    pub pointer: (i32, i32),
    pub events: usize,
}

#[derive(Default)]
struct State {
    armed: bool,
    pointer: (i32, i32),
    events: Vec<RecordEvent>,
    /// Esc ended the recording; the UI has not taken its events yet.
    finished: bool,
    cancelled: bool,
    started_at: Option<Instant>,
    /// The keys held at the last sync, so a held key records one press.
    held: HashSet<Key>,
    /// Keys down since before the recording: letting go of one is not part
    /// of it.
    carried: HashSet<Key>,
}

struct Shared {
    state: Mutex<State>,
    /// Lock-free, so a hook skips pointer motion while nothing records.
    wants_moves: AtomicBool,
    /// Where the pointer is, as last reported, for raw motion.
    pointer_source: Mutex<Option<PointerSource>>,
}

/// The shared recording between the hook thread and the recorder UI.
#[derive(Clone)]
pub struct Recording(Arc<Shared>);

impl Default for Recording {
    fn default() -> Self {
        Self(Arc::new(Shared {
            state: Mutex::new(State::default()),
            wants_moves: AtomicBool::new(false),
            pointer_source: Mutex::new(None),
        }))
    }
}

impl Recording {
    pub fn new() -> Self {
        Self::default()
    }

    fn set_armed(&self, g: &mut State, armed: bool) {
        g.armed = armed;
        self.0.wants_moves.store(armed, Ordering::Relaxed);
    }

    /// Start a recording from nothing (the pointer is kept).
    pub fn arm(&self) {
        self.arm_over([]);
    }

    /// [`arm`](Self::arm) with `held` keys still down from whatever started
    /// the recording; they are not recorded until pressed again.
    pub fn arm_over(&self, held: impl IntoIterator<Item = Key>) {
        let held: HashSet<Key> = held.into_iter().collect();
        let mut g = self.0.state.lock();
        *g = State {
            pointer: g.pointer,
            started_at: Some(Instant::now()),
            carried: held.clone(),
            held,
            ..State::default()
        };
        self.set_armed(&mut g, true);
    }

    pub fn is_armed(&self) -> bool {
        self.0.state.lock().armed
    }

    /// Armed, or finished with events the UI has not taken.
    pub fn is_active(&self) -> bool {
        let g = self.0.state.lock();
        g.armed || g.finished
    }

    pub fn wants_moves(&self) -> bool {
        self.0.wants_moves.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> Option<RecordingStatus> {
        let g = self.0.state.lock();
        g.armed.then_some(RecordingStatus {
            pointer: g.pointer,
            events: g
                .events
                .iter()
                .filter(|event| !matches!(event, RecordEvent::Nudge { .. }))
                .count(),
        })
    }

    pub fn started_at(&self) -> Option<Instant> {
        self.0.state.lock().started_at
    }

    /// The pointer moved, in desktop pixels: from a hook that reports them,
    /// or from the UI reading the real pointer where the hook sends no
    /// motion (Wayland evdev). The same spot twice records once.
    pub fn pointer_at(&self, x: i32, y: i32) {
        let mut g = self.0.state.lock();
        g.pointer = (x, y);
        if !g.armed {
            return;
        }
        if let Some(RecordEvent::Move { x: lx, y: ly, .. }) = g.events.last() {
            if (*lx, *ly) == (x, y) {
                return;
            }
        }
        g.events.push(RecordEvent::Move {
            x,
            y,
            at: Instant::now(),
        });
    }

    pub fn set_pointer_source(&self, source: PointerSource) {
        *self.0.pointer_source.lock() = Some(source);
    }

    /// Raw motion, and the position the system has reported by now.
    pub fn nudged(&self, dx: i32, dy: i32) {
        if !self.wants_moves() {
            return;
        }
        // Read before the state's lock: the source may take others.
        let source = self.0.pointer_source.lock().clone();
        let reported = source.and_then(|read| read());
        if let Some((x, y)) = reported.filter(|at| *at != self.0.state.lock().pointer) {
            self.pointer_at(x, y);
        }
        let now = Instant::now();
        let mut g = self.0.state.lock();
        if !g.armed {
            return;
        }
        match g.events.last_mut() {
            Some(RecordEvent::Nudge { dx: x, dy: y, at }) if now - *at < NUDGE_SPAN => {
                *x += dx;
                *y += dy;
            }
            Some(
                RecordEvent::Nudge { .. }
                | RecordEvent::Move { .. }
                | RecordEvent::Button { .. }
                | RecordEvent::Key { .. },
            )
            | None => g.events.push(RecordEvent::Nudge { dx, dy, at: now }),
        }
    }

    /// Where the pointer is, without recording a move (a click's spot).
    pub fn set_pointer(&self, x: i32, y: i32) {
        self.0.state.lock().pointer = (x, y);
    }

    pub fn on_button(&self, button: MouseButton, pressed: bool) {
        let mut g = self.0.state.lock();
        if !g.armed {
            return;
        }
        let (x, y) = g.pointer;
        g.events.push(RecordEvent::Button {
            button,
            pressed,
            x,
            y,
            at: Instant::now(),
        });
    }

    /// Esc ends an armed recording; `true` when it did, so Esc goes no
    /// further.
    pub fn on_escape(&self) -> bool {
        let mut g = self.0.state.lock();
        if !g.armed {
            return false;
        }
        g.finished = true;
        self.set_armed(&mut g, false);
        true
    }

    /// The record shortcut ends an armed recording; `true` when it did. The
    /// presses still held are the shortcut's own, so they are dropped.
    pub fn end_from_shortcut(&self) -> bool {
        let mut g = self.0.state.lock();
        if !g.armed {
            return false;
        }
        for held in std::mem::take(&mut g.held) {
            let press = g.events.iter().rposition(
                |e| matches!(e, RecordEvent::Key { key, pressed: true, .. } if *key == held),
            );
            if let Some(i) = press.filter(|_| !g.carried.contains(&held)) {
                g.events.remove(i);
            }
        }
        g.finished = true;
        self.set_armed(&mut g, false);
        true
    }

    /// The pressed set now: each key that went down or up since the last
    /// sync is recorded once. Esc, which ends the recording, never is.
    /// `mouse4` and `mouse5` never are either: they are recorded as
    /// buttons. The hook calls this on every key, and the UI each frame,
    /// so a press is not lost while focus settles.
    pub fn sync_pressed_keys(&self, pressed: &HashSet<Key>) {
        let mut g = self.0.state.lock();
        if !g.armed {
            g.held.clear();
            return;
        }
        let at = Instant::now();
        let held = std::mem::take(&mut g.held);
        let mut down: Vec<Key> = pressed.difference(&held).copied().collect();
        let mut up: Vec<Key> = held.difference(pressed).copied().collect();
        down.sort();
        up.sort();
        up.retain(|key| !g.carried.remove(key));
        let changes = down
            .into_iter()
            .map(|key| (key, true))
            .chain(up.into_iter().map(|key| (key, false)))
            .filter(|(key, _)| *key != Key::Esc && key.mouse_button().is_none());
        for (key, pressed) in changes {
            g.events.push(RecordEvent::Key { key, pressed, at });
        }
        g.held.clone_from(pressed);
    }

    /// Stop without a review list.
    pub fn cancel(&self) {
        let mut g = self.0.state.lock();
        g.finished = false;
        g.cancelled = true;
        g.events.clear();
        g.started_at = None;
        self.set_armed(&mut g, false);
    }

    /// Stop recording, keeping the events and leaving the recording
    /// unfinished (the recorder closed).
    pub fn disarm(&self) {
        let mut g = self.0.state.lock();
        self.set_armed(&mut g, false);
    }

    pub fn events(&self) -> Vec<RecordEvent> {
        self.0.state.lock().events.clone()
    }

    pub fn take_cancelled(&self) -> bool {
        std::mem::take(&mut self.0.state.lock().cancelled)
    }

    /// The finished recording's start and events, once.
    pub fn take_finished(&self) -> Option<(Instant, Vec<RecordEvent>)> {
        let mut g = self.0.state.lock();
        if !std::mem::take(&mut g.finished) {
            return None;
        }
        let started = g.started_at.take().unwrap_or_else(Instant::now);
        Some((started, std::mem::take(&mut g.events)))
    }
}

#[cfg(test)]
mod tests;
