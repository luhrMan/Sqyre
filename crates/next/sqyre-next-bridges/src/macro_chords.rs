//! Macro hotkeys: which macro chords fire as the pressed set changes.

use crate::Chord;
use parking_lot::Mutex;
use sqyre_next_domain::{kind, EntityName, HotkeyTrigger, Key, NameKey};
use std::collections::HashSet;
use std::sync::Arc;

/// One macro's chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordBinding {
    pub macro_: EntityName<kind::Macro>,
    pub chord: Chord,
    pub trigger: HotkeyTrigger,
}

/// An edge of a shortcut the desktop delivers itself (a compositor's global
/// shortcuts), not through the hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutEdge {
    Activated,
    Deactivated,
}

/// Where a Release chord is on its way to firing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReleasePhase {
    Idle,
    /// Held: waiting for a key to go.
    Held,
    /// Left: waiting for every key to go.
    Leaving,
}

struct Live {
    binding: ChordBinding,
    latched: bool,
    release: ReleasePhase,
}

impl Live {
    fn new(binding: ChordBinding) -> Self {
        Self {
            binding,
            latched: false,
            release: ReleasePhase::Idle,
        }
    }

    fn reset(&mut self) {
        self.latched = false;
        self.release = ReleasePhase::Idle;
    }

    /// Whether the chord fires on this pressed set.
    fn step(&mut self, pressed: &HashSet<Key>) -> bool {
        let held = self.binding.chord.held_in(pressed);
        match self.binding.trigger {
            HotkeyTrigger::Press => {
                let fires = held && !self.latched;
                self.latched = held;
                fires
            }
            HotkeyTrigger::Release => match self.release {
                ReleasePhase::Idle => {
                    if held {
                        self.release = ReleasePhase::Held;
                    }
                    false
                }
                ReleasePhase::Held => {
                    if !held {
                        self.release = ReleasePhase::Leaving;
                    }
                    false
                }
                ReleasePhase::Leaving => {
                    if self.binding.chord.released_in(pressed) {
                        self.release = ReleasePhase::Idle;
                        true
                    } else {
                        if held {
                            self.release = ReleasePhase::Held;
                        }
                        false
                    }
                }
            },
        }
    }
}

#[derive(Default)]
struct State {
    bindings: Vec<Live>,
    suspended: u32,
    pressed: HashSet<Key>,
    /// Macros whose chords the desktop delivers: the hook skips them so they
    /// do not fire twice.
    desktop_owned: HashSet<NameKey>,
}

/// The shared macro-chord table between the hook thread and the UI.
#[derive(Clone, Default)]
pub struct MacroChords(Arc<Mutex<State>>);

impl MacroChords {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace every binding; empty chords are dropped and no chord is
    /// mid-press afterwards.
    pub fn set_bindings(&self, bindings: Vec<ChordBinding>) {
        self.0.lock().bindings = bindings
            .into_iter()
            .filter(|b| !b.chord.is_empty())
            .map(Live::new)
            .collect();
    }

    pub fn bindings(&self) -> Vec<ChordBinding> {
        let g = self.0.lock();
        g.bindings.iter().map(|l| l.binding.clone()).collect()
    }

    /// The macros whose chords the desktop delivers from now on.
    pub fn set_desktop_owned(&self, macros: HashSet<NameKey>) {
        self.0.lock().desktop_owned = macros;
    }

    /// Run `f` while no chord evaluation is firing, so the macros of a
    /// shared chord are seen all or none. `f` must not call back in.
    pub fn between_fires<R>(&self, f: impl FnOnce() -> R) -> R {
        let _state = self.0.lock();
        f()
    }

    /// Counted: while any suspend is open, no chord fires (a recorder or a
    /// chord field has the keys).
    pub fn suspend(&self) {
        let mut g = self.0.lock();
        g.suspended += 1;
        g.bindings.iter_mut().for_each(Live::reset);
    }

    pub fn resume(&self) {
        let mut g = self.0.lock();
        g.suspended = g.suspended.saturating_sub(1);
        if g.suspended == 0 {
            g.bindings.iter_mut().for_each(Live::reset);
        }
    }

    pub fn is_suspended(&self) -> bool {
        self.0.lock().suspended > 0
    }

    /// The pressed keys, in [`Key`] order (a chord field's live view).
    pub fn pressed_keys(&self) -> Vec<Key> {
        let mut keys: Vec<Key> = self.0.lock().pressed.iter().copied().collect();
        keys.sort();
        keys
    }

    /// Whether no key of `chord` is held any more (a recorder waits on this
    /// before it arms, so the chord that started it is not recorded).
    pub fn released(&self, chord: &Chord) -> bool {
        chord.released_in(&self.0.lock().pressed)
    }

    /// The hook thread: the pressed set changed. Returns the macros that
    /// fire, in binding order.
    pub fn on_pressed_keys(&self, pressed: &HashSet<Key>) -> Vec<EntityName<kind::Macro>> {
        let mut g = self.0.lock();
        g.pressed.clone_from(pressed);
        if g.suspended > 0 {
            return Vec::new();
        }
        let State {
            bindings,
            desktop_owned,
            ..
        } = &mut *g;
        bindings
            .iter_mut()
            .filter(|l| !desktop_owned.contains(l.binding.macro_.key()))
            .filter_map(|l| l.step(pressed).then(|| l.binding.macro_.clone()))
            .collect()
    }

    /// A shortcut the desktop delivered: the macro fires on the edge its
    /// trigger names, unless suspended or not the desktop's.
    pub fn on_desktop_shortcut(
        &self,
        macro_: &NameKey,
        edge: ShortcutEdge,
    ) -> Option<EntityName<kind::Macro>> {
        let g = self.0.lock();
        if g.suspended > 0 || !g.desktop_owned.contains(macro_) {
            return None;
        }
        let live = g
            .bindings
            .iter()
            .find(|l| l.binding.macro_.key() == macro_)?;
        let fires = matches!(
            (live.binding.trigger, edge),
            (HotkeyTrigger::Press, ShortcutEdge::Activated)
                | (HotkeyTrigger::Release, ShortcutEdge::Deactivated)
        );
        fires.then(|| live.binding.macro_.clone())
    }
}

#[cfg(test)]
mod tests;
