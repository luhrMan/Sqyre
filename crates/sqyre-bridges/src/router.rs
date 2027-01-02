//! The one router every hook backend feeds
//! (`docs/examples/runtime/global-keys.md`).

use crate::{
    ContinueSource, ContinueWait, MacroChords, PanicKey, PointerButtons, Recording, ScreenClick,
    StopFlag,
};
use sqyre_domain::{failsafe_modifiers_held, kind, EntityName, Key, MouseButton};
use std::collections::HashSet;

/// One event from a global hook, already in Sqyre's keys and buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
    Key {
        key: Key,
        pressed: bool,
    },
    /// `at` is the pointer in desktop pixels, when the backend knows it.
    Button {
        button: MouseButton,
        pressed: bool,
        at: Option<(i32, i32)>,
    },
    /// The pointer, in desktop pixels.
    Move {
        x: i32,
        y: i32,
    },
    /// Raw motion in the mouse's own counts, from a backend that does not
    /// know the pointer (Wayland evdev).
    Nudge {
        dx: i32,
        dy: i32,
    },
}

/// Why a key stopped the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    PanicKey,
    Failsafe,
}

/// The bridges a hook feeds, each shared with the UI or the run.
#[derive(Clone)]
pub struct Bridges {
    pub stop: StopFlag,
    pub panic_key: PanicKey,
    pub continue_wait: ContinueWait,
    pub chords: MacroChords,
    pub recording: Recording,
    pub screen_click: ScreenClick,
    pub pointer: PointerButtons,
}

impl Bridges {
    pub fn new(source: ContinueSource) -> Self {
        Self {
            stop: StopFlag::new(),
            panic_key: PanicKey::default(),
            continue_wait: ContinueWait::new(source),
            chords: MacroChords::new(),
            recording: Recording::new(),
            screen_click: ScreenClick::new(),
            pointer: PointerButtons::new(),
        }
    }

    /// Whether any bridge wants pointer motion. Lock-free, so a backend
    /// asks before doing any work for a move: a flood of moves must stay
    /// cheap.
    pub fn wants_moves(&self) -> bool {
        self.recording.wants_moves() || self.screen_click.wants_moves()
    }
}

/// What a key still does once the backend may run it. Windows settles a
/// key inside its hook's time budget and runs this after; other backends
/// run it at once.
#[must_use]
pub struct Effects(Option<KeyEffects>);

struct KeyEffects {
    stop: Option<Stop>,
    pressed: HashSet<Key>,
    bridges: Bridges,
}

/// What running a key did, for the app.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fired {
    pub stop: Option<Stop>,
    /// Macros whose chords fired, in binding order.
    pub macros: Vec<EntityName<kind::Macro>>,
    /// The desktop's record shortcut asks for a recording to start.
    pub record: bool,
}

impl Effects {
    /// Nothing left to do (a pointer event acts at once).
    pub fn none() -> Self {
        Self(None)
    }

    /// The stop first, so it never waits on the continue wait, the chords
    /// or the recording; then the pressed set goes to each of them.
    pub fn run(self) -> Fired {
        let Some(e) = self.0 else {
            return Fired::default();
        };
        if e.stop.is_some() {
            e.bridges.stop.raise();
        }
        e.bridges.continue_wait.on_pressed_keys(&e.pressed);
        let macros = e.bridges.chords.on_pressed_keys(&e.pressed);
        // On the hook thread, so a press is not lost while the recorder's
        // focus settles.
        e.bridges.recording.sync_pressed_keys(&e.pressed);
        Fired {
            stop: e.stop,
            macros,
            record: false,
        }
    }
}

/// Routes one hook's events. Plain data: a test drives it with no hook.
pub struct Router {
    bridges: Bridges,
    pressed: HashSet<Key>,
}

impl Router {
    pub fn new(bridges: Bridges) -> Self {
        Self {
            bridges,
            pressed: HashSet::new(),
        }
    }

    pub fn bridges(&self) -> &Bridges {
        &self.bridges
    }

    /// Route `event`. A pointer event acts at once. A key updates the
    /// pressed set and settles who takes it here; the rest waits in the
    /// returned [`Effects`].
    pub fn route(&mut self, event: HookEvent) -> Effects {
        match event {
            HookEvent::Key { key, pressed } => return self.on_key(key, pressed),
            HookEvent::Button {
                button,
                pressed,
                at,
            } => return self.on_button(button, pressed, at),
            HookEvent::Move { x, y } => self.on_move(x, y),
            HookEvent::Nudge { dx, dy } => self.bridges.recording.nudged(dx, dy),
        }
        Effects::none()
    }

    fn on_key(&mut self, key: Key, pressed: bool) -> Effects {
        if pressed {
            self.pressed.insert(key);
        } else {
            self.pressed.remove(&key);
        }
        let stop = if pressed { self.stop_for(key) } else { None };
        Effects(Some(KeyEffects {
            stop,
            pressed: self.pressed.clone(),
            bridges: self.bridges.clone(),
        }))
    }

    /// Esc goes to the first taker: the recording, the screen click, the
    /// failsafe chord, then the panic key, unless a Pause waits on a lone
    /// Esc, which Esc then resumes. Another panic key stops the
    /// run when pressed without Ctrl or Shift.
    fn stop_for(&self, key: Key) -> Option<Stop> {
        let b = &self.bridges;
        let bare = !Key::Ctrl.held_in(&self.pressed) && !Key::Shift.held_in(&self.pressed);
        let panic = bare && b.panic_key.get() == Some(key);
        if key != Key::Esc {
            return panic.then_some(Stop::PanicKey);
        }
        if b.recording.on_escape() || b.screen_click.on_escape() {
            None
        } else if failsafe_modifiers_held(&self.pressed) {
            Some(Stop::Failsafe)
        } else if panic && !b.continue_wait.continue_is_escape() {
            Some(Stop::PanicKey)
        } else {
            None
        }
    }

    fn on_button(&mut self, button: MouseButton, pressed: bool, at: Option<(i32, i32)>) -> Effects {
        let b = &self.bridges;
        b.pointer.set(button, pressed);
        if let Some((x, y)) = at {
            b.recording.set_pointer(x, y);
            b.screen_click.pointer_at(x, y);
        }
        b.recording.on_button(button, pressed);
        let hook_click = button == MouseButton::Left
            && b.screen_click.is_armed()
            && !b.screen_click.block_hook_clicks();
        if hook_click {
            if pressed {
                b.screen_click.left_press();
            } else {
                b.screen_click.left_release();
            }
        }
        match button.as_key() {
            Some(key) => self.on_key(key, pressed),
            None => Effects::none(),
        }
    }

    /// Returns before any lock unless a bridge wants moves: lock work on
    /// every motion makes the pointer crawl.
    fn on_move(&self, x: i32, y: i32) {
        let b = &self.bridges;
        if !b.wants_moves() {
            return;
        }
        if !b.screen_click.grab_owns_input() {
            b.screen_click.pointer_at(x, y);
        }
        b.recording.pointer_at(x, y);
    }
}

#[cfg(test)]
mod tests;
