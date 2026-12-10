//! OS-neutral routing of global hook input.
//!
//! Each backend turns its native events into [`HookEvent`]s and decides *when* to
//! run them; what an event does (the pressed set, the Esc order, the panic key,
//! the fan-out to the bridges) is decided here, once for every platform.

use crate::continue_wait::ContinueWaitBridge;
use crate::macro_hotkeys::MacroHotkeyBridge;
use crate::macro_record::MacroRecordBridge;
use crate::screen_click::ScreenClickBridge;
use crate::service::HotkeyCallbacks;
use sqyre_domain::{Key, MouseButton};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// One input event from a global hook, already in Sqyre's vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HookEvent {
    Key {
        key: Key,
        pressed: bool,
    },
    /// `at` is the pointer in desktop pixels when the backend reports it.
    Button {
        button: MouseButton,
        pressed: bool,
        at: Option<(i32, i32)>,
    },
    /// Pointer position in desktop pixels.
    Move {
        x: i32,
        y: i32,
    },
    /// Accumulated relative motion (Wayland evdev counts): not desktop pixels,
    /// and it keeps growing after the compositor clamps at a screen edge.
    #[cfg(target_os = "linux")]
    RelativeMove {
        x: i32,
        y: i32,
    },
}

/// The bridges a hook feeds.
#[derive(Clone)]
pub(crate) struct Bridges {
    pub continue_wait: ContinueWaitBridge,
    pub screen_click: ScreenClickBridge,
    pub macro_record: MacroRecordBridge,
    pub macro_hotkeys: MacroHotkeyBridge,
}

/// Whether any bridge wants pointer motion. Lock-free, so a backend can test it
/// before doing any work for a move (pointer floods must stay cheap).
pub(crate) fn wants_mouse_moves() -> bool {
    crate::macro_record::hook_wants_mouse_moves() || crate::screen_click::hook_wants_mouse_moves()
}

/// What a key event still has to do once the backend may run callbacks.
///
/// Windows builds this under its hook lock and runs it after releasing the lock
/// (the LL-hook time budget); other backends run it at once.
#[must_use]
pub(crate) struct KeyEffects {
    stop: Option<Arc<dyn Fn() + Send + Sync>>,
    pressed: HashSet<Key>,
    continue_wait: ContinueWaitBridge,
    macro_hotkeys: MacroHotkeyBridge,
    on_macro_hotkey: Arc<dyn Fn(String) + Send + Sync>,
    macro_record: Option<MacroRecordBridge>,
}

impl KeyEffects {
    pub(crate) fn run(self) {
        // Stop first: it must not wait on hotkey / record bridge work.
        if let Some(stop) = self.stop {
            stop();
        }
        self.continue_wait.on_pressed_keys(&self.pressed);
        self.macro_hotkeys
            .on_pressed_keys(&self.pressed, &*self.on_macro_hotkey);
        // Record keys on the hook thread so presses are not lost while the
        // recording HUD / focus settles (UI sync alone needed a click first).
        if let Some(rec) = self.macro_record {
            rec.sync_pressed_keys(&self.pressed);
        }
    }
}

/// Routes one hook thread's events. Plain data: tests drive it without a hook.
pub(crate) struct HookRouter {
    stop: Arc<AtomicBool>,
    callbacks: HotkeyCallbacks,
    bridges: Bridges,
    pressed: HashSet<Key>,
}

impl HookRouter {
    pub(crate) fn new(stop: Arc<AtomicBool>, callbacks: HotkeyCallbacks, bridges: Bridges) -> Self {
        Self {
            stop,
            callbacks,
            bridges,
            pressed: HashSet::new(),
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Route `event`. Pointer events act at once. A key event updates the
    /// pressed set and settles who takes the key here; its callbacks wait in the
    /// returned [`KeyEffects`] until the backend runs them. `None` once the hook
    /// is stopping.
    pub(crate) fn route(&mut self, event: HookEvent) -> Option<KeyEffects> {
        if self.stopped() {
            return None;
        }
        match event {
            HookEvent::Key { key, pressed } => return Some(self.on_key(key, pressed)),
            HookEvent::Button {
                button,
                pressed,
                at,
            } => self.on_button(button, pressed, at),
            HookEvent::Move { x, y } => self.on_move(x, y),
            #[cfg(target_os = "linux")]
            HookEvent::RelativeMove { x, y } => self.on_relative_move(x, y),
        }
        None
    }

    /// Esc goes to the first taker: macro recording, then screen-click, then an
    /// open popup, then the failsafe chord, then the panic key — unless a Pause
    /// waits on a lone Esc, which then resumes it instead. This is decided before
    /// the continue wait sees the key.
    fn on_key(&mut self, key: Key, pressed: bool) -> KeyEffects {
        if pressed {
            self.pressed.insert(key);
        } else {
            self.pressed.remove(&key);
        }
        let stop = if pressed { self.stop_for(key) } else { None };
        let b = &self.bridges;
        KeyEffects {
            stop,
            pressed: self.pressed.clone(),
            continue_wait: b.continue_wait.clone(),
            macro_hotkeys: b.macro_hotkeys.clone(),
            on_macro_hotkey: Arc::clone(&self.callbacks.on_macro_hotkey),
            macro_record: b.macro_record.is_armed().then(|| b.macro_record.clone()),
        }
    }

    fn stop_for(&self, key: Key) -> Option<Arc<dyn Fn() + Send + Sync>> {
        let b = &self.bridges;
        let ctrl = Key::Ctrl.held_in(&self.pressed);
        let shift = Key::Shift.held_in(&self.pressed);
        let is_panic = !ctrl && !shift && *self.callbacks.panic_key.read() == Some(key);
        let panic = || Some(Arc::clone(&self.callbacks.on_escape_stop));
        if key != Key::Esc {
            return if is_panic { panic() } else { None };
        }
        if b.macro_record.on_escape()
            || b.screen_click.on_escape()
            || crate::popup_escape::on_escape()
        {
            None
        } else if crate::failsafe_modifiers_held(&self.pressed) {
            Some(Arc::clone(&self.callbacks.on_failsafe))
        } else if is_panic && !b.continue_wait.continue_is_escape() {
            panic()
        } else {
            None
        }
    }

    /// A mouse button. `at` (desktop pixels) also updates the pointer.
    fn on_button(&self, button: MouseButton, pressed: bool, at: Option<(i32, i32)>) {
        let b = &self.bridges;
        match button {
            MouseButton::Left => crate::pointer_buttons::set_left_button_down(pressed),
            MouseButton::Right => crate::pointer_buttons::set_right_button_down(pressed),
            MouseButton::Middle => {}
        }
        if let Some((x, y)) = at {
            b.macro_record.set_last_pos(x, y);
            b.screen_click.on_mouse_move(x, y);
        }
        b.macro_record.on_button(button, pressed);
        if button == MouseButton::Left
            && b.screen_click.is_armed()
            && !b.screen_click.block_hook_clicks()
        {
            if pressed {
                b.screen_click.on_left_click();
            } else {
                b.screen_click.on_left_release();
            }
        }
    }

    /// The pointer moved to desktop pixel (`x`, `y`). Returns before any lock
    /// unless a bridge wants moves: mutex work on every motion makes the pointer
    /// crawl.
    fn on_move(&self, x: i32, y: i32) {
        if !wants_mouse_moves() {
            return;
        }
        self.screen_click_move(x, y);
        self.bridges.macro_record.on_mouse_move(x, y);
    }

    /// Relative motion. Not pixels, so macro recording ignores it: it samples
    /// portal cursor metadata on the UI thread instead.
    #[cfg(target_os = "linux")]
    fn on_relative_move(&self, x: i32, y: i32) {
        if !wants_mouse_moves() {
            return;
        }
        self.screen_click_move(x, y);
    }

    fn screen_click_move(&self, x: i32, y: i32) {
        if !self.bridges.screen_click.grab_owns_input() {
            self.bridges.screen_click.on_mouse_move(x, y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::continue_wait::ContinueSource;
    use crate::macro_hotkeys::{HotkeyTrigger, MacroHotkeyBinding};
    use parking_lot::Mutex;
    use std::sync::atomic::AtomicUsize;
    use std::thread;

    #[derive(Default)]
    struct Fired {
        stops: AtomicUsize,
        failsafes: AtomicUsize,
        macros: Mutex<Vec<String>>,
    }

    fn router(panic_key: Option<Key>) -> (HookRouter, Arc<Fired>) {
        let fired = Arc::new(Fired::default());
        let (a, b, c) = (Arc::clone(&fired), Arc::clone(&fired), Arc::clone(&fired));
        let callbacks = HotkeyCallbacks {
            on_escape_stop: Arc::new(move || {
                a.stops.fetch_add(1, Ordering::SeqCst);
            }),
            on_failsafe: Arc::new(move || {
                b.failsafes.fetch_add(1, Ordering::SeqCst);
            }),
            on_macro_hotkey: Arc::new(move |name| c.macros.lock().push(name)),
            panic_key: Arc::new(parking_lot::RwLock::new(panic_key)),
            ..HotkeyCallbacks::default()
        };
        let bridges = Bridges {
            continue_wait: ContinueWaitBridge::new(ContinueSource::Keys),
            screen_click: ScreenClickBridge::new(),
            macro_record: MacroRecordBridge::new(),
            macro_hotkeys: MacroHotkeyBridge::new(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        (HookRouter::new(stop, callbacks, bridges), fired)
    }

    fn send(r: &mut HookRouter, event: HookEvent) {
        if let Some(effects) = r.route(event) {
            effects.run();
        }
    }

    fn press(r: &mut HookRouter, keys: &[Key]) {
        for &key in keys {
            send(r, HookEvent::Key { key, pressed: true });
        }
    }

    fn stops(f: &Fired) -> usize {
        f.stops.load(Ordering::SeqCst)
    }

    #[test]
    fn esc_stops_a_run_when_it_is_the_panic_key() {
        let _serial = crate::popup_escape::TEST_LOCK.lock();
        let (mut r, fired) = router(Some(Key::Esc));
        press(&mut r, &[Key::Esc]);
        assert_eq!(stops(&fired), 1);
    }

    #[test]
    fn esc_does_nothing_without_a_panic_key() {
        let _serial = crate::popup_escape::TEST_LOCK.lock();
        let (mut r, fired) = router(None);
        press(&mut r, &[Key::Esc]);
        assert_eq!(stops(&fired), 0);
    }

    #[test]
    fn another_panic_key_stops_unless_ctrl_or_shift_is_held() {
        let (mut r, fired) = router(Some(Key::F9));
        press(&mut r, &[Key::F9]);
        assert_eq!(stops(&fired), 1);
        send(
            &mut r,
            HookEvent::Key {
                key: Key::F9,
                pressed: false,
            },
        );
        press(&mut r, &[Key::RCtrl, Key::F9]);
        assert_eq!(stops(&fired), 1);
    }

    #[test]
    fn macro_recording_takes_esc_before_the_panic_key() {
        let (mut r, fired) = router(Some(Key::Esc));
        r.bridges.macro_record.arm();
        press(&mut r, &[Key::Esc]);
        assert_eq!(stops(&fired), 0);
        assert!(!r.bridges.macro_record.is_armed());
    }

    #[test]
    fn screen_click_takes_esc_before_the_panic_key() {
        let (mut r, fired) = router(Some(Key::Esc));
        r.bridges.screen_click.arm_point();
        press(&mut r, &[Key::Esc]);
        assert_eq!(stops(&fired), 0);
        assert!(r.bridges.screen_click.take_cancelled());
    }

    #[test]
    fn an_open_popup_takes_esc_before_the_panic_key() {
        let _serial = crate::popup_escape::TEST_LOCK.lock();
        let (mut r, fired) = router(Some(Key::Esc));
        crate::claim_popup_escape(true);
        press(&mut r, &[Key::Esc]);
        crate::claim_popup_escape(false);
        assert_eq!(stops(&fired), 0);
    }

    #[test]
    fn the_failsafe_chord_fires_the_failsafe_not_the_panic_key() {
        let _serial = crate::popup_escape::TEST_LOCK.lock();
        let (mut r, fired) = router(Some(Key::Esc));
        press(&mut r, &[Key::Ctrl, Key::RAlt, Key::Shift, Key::Esc]);
        assert_eq!(fired.failsafes.load(Ordering::SeqCst), 1);
        assert_eq!(stops(&fired), 0);
    }

    #[test]
    fn esc_resumes_a_pause_on_esc_instead_of_stopping() {
        let _serial = crate::popup_escape::TEST_LOCK.lock();
        let (mut r, fired) = router(Some(Key::Esc));
        let wait = r.bridges.continue_wait.clone();
        let never = Arc::new(AtomicBool::new(false));
        let waiter = {
            let never = Arc::clone(&never);
            thread::spawn(move || wait.wait_for_continue(&[Key::Esc], false, &never))
        };
        while !r.bridges.continue_wait.continue_is_escape() {
            thread::yield_now();
        }
        press(&mut r, &[Key::Esc]);
        assert!(waiter.join().unwrap().is_ok(), "the Pause resumed");
        assert_eq!(stops(&fired), 0);
    }

    #[test]
    fn a_chord_fires_its_macro() {
        let (mut r, fired) = router(None);
        r.bridges
            .macro_hotkeys
            .set_bindings(vec![MacroHotkeyBinding::new(
                "m",
                vec![Key::Ctrl, Key::K],
                HotkeyTrigger::Press,
            )]);
        press(&mut r, &[Key::Ctrl, Key::K]);
        assert_eq!(*fired.macros.lock(), ["m"]);
    }

    #[test]
    fn a_stopped_router_ignores_input() {
        let (mut r, fired) = router(Some(Key::F9));
        r.stop.store(true, Ordering::SeqCst);
        let f9 = HookEvent::Key {
            key: Key::F9,
            pressed: true,
        };
        assert!(r.route(f9).is_none());
        assert_eq!(stops(&fired), 0);
    }

    #[test]
    fn a_button_with_a_position_moves_the_pointer() {
        let (mut r, _) = router(None);
        let button = HookEvent::Button {
            button: MouseButton::Middle,
            pressed: true,
            at: Some((12, 34)),
        };
        assert!(r.route(button).is_none());
        assert_eq!(r.bridges.macro_record.last_pos(), (12, 34));
        assert_eq!(r.bridges.screen_click.last_pos(), (12, 34));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn relative_motion_is_never_recorded() {
        let (mut r, _) = router(None);
        r.bridges.macro_record.arm();
        send(&mut r, HookEvent::RelativeMove { x: 500, y: 500 });
        use crate::macro_record::MacroRecordEvent;
        let moves = r
            .bridges
            .macro_record
            .peek_events()
            .into_iter()
            .filter(|e| matches!(e, MacroRecordEvent::MouseMove { .. }))
            .count();
        assert_eq!(moves, 0);
    }
}
