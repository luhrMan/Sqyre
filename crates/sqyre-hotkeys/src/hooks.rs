//! rdev / evdev Esc stop + failsafe + per-macro chords (Linux).
//!
//! X11 sessions use [`rdev::listen`]. Wayland sessions read `/dev/input` **without**
//! exclusive grab — `rdev::grab` freezes the pointer and makes portal dialogs ignore clicks.

use crate::continue_wait::ContinueWaitBridge;
use crate::error::HotkeyError;
use crate::macro_hotkeys::MacroHotkeyBridge;
use crate::macro_record::MacroRecordBridge;
use crate::rdev_key::rdev_key;
use crate::router::{Bridges, HookEvent, HookRouter};
use crate::screen_click::ScreenClickBridge;
use crate::service::{HotkeyBackend, HotkeyCallbacks, HotkeyService};
use parking_lot::Mutex;
use rdev::{listen, Button, Event, EventType};
use sqyre_domain::MouseButton;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

pub struct RdevHotkeys {
    stop: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
    bridges: Bridges,
}

impl RdevHotkeys {
    pub fn new(
        continue_wait: ContinueWaitBridge,
        screen_click: ScreenClickBridge,
        macro_record: MacroRecordBridge,
        macro_hotkeys: MacroHotkeyBridge,
    ) -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            join: Mutex::new(None),
            bridges: Bridges {
                continue_wait,
                screen_click,
                macro_record,
                macro_hotkeys,
            },
        }
    }
}

/// True when the hook thread should use evdev (Wayland) instead of X11 listen.
///
/// The evdev path does **not** exclusive-grab devices (see [`crate::linux_evdev`]).
pub fn linux_uses_evdev_grab() -> bool {
    if std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland")) {
        return true;
    }
    std::env::var("WAYLAND_DISPLAY")
        .ok()
        .is_some_and(|s| !s.is_empty())
}

/// Whether `/dev/input` event nodes are readable (logind seat ACL and/or `input` group).
///
/// Do **not** gate on `id -Gn` containing `input`: Toolbx and some Atomic hosts grant
/// access via ACLs while the container's group list omits `input`.
#[cfg(target_os = "linux")]
pub fn linux_can_open_evdev() -> bool {
    crate::linux_evdev::can_open_devices()
}

#[cfg(not(target_os = "linux"))]
pub fn linux_can_open_evdev() -> bool {
    true
}

/// Whether the Wayland evdev watch is live (it sees keys whether or not Sqyre is focused).
#[cfg(target_os = "linux")]
pub fn linux_evdev_watching() -> bool {
    crate::linux_evdev::watching()
}

#[cfg(not(target_os = "linux"))]
pub fn linux_evdev_watching() -> bool {
    false
}

fn rdev_button(button: Button) -> Option<MouseButton> {
    match button {
        Button::Left => Some(MouseButton::Left),
        Button::Right => Some(MouseButton::Right),
        Button::Middle => Some(MouseButton::Middle),
        _ => None,
    }
}

/// An X11 `listen` event as a [`HookEvent`]; `None` for input Sqyre does not name.
fn hook_event(event: &Event) -> Option<HookEvent> {
    Some(match event.event_type {
        EventType::KeyPress(key) => HookEvent::Key {
            key: rdev_key(key)?,
            pressed: true,
        },
        EventType::KeyRelease(key) => HookEvent::Key {
            key: rdev_key(key)?,
            pressed: false,
        },
        EventType::ButtonPress(button) => HookEvent::Button {
            button: rdev_button(button)?,
            pressed: true,
            at: None,
        },
        EventType::ButtonRelease(button) => HookEvent::Button {
            button: rdev_button(button)?,
            pressed: false,
            at: None,
        },
        // X11 `listen` delivers root coordinates.
        EventType::MouseMove { x, y } => HookEvent::Move {
            x: x as i32,
            y: y as i32,
        },
        EventType::Wheel { .. } => return None,
    })
}

/// Route `event` and run its callbacks at once: nothing here has a time budget.
fn route_now(router: &mut HookRouter, event: HookEvent) {
    if let Some(effects) = router.route(event) {
        effects.run();
    }
}

fn run_hook_loop(
    mut router: HookRouter,
    stop: Arc<AtomicBool>,
    on_warn: Arc<dyn Fn(String) + Send + Sync>,
) {
    #[cfg(target_os = "linux")]
    if linux_uses_evdev_grab() {
        if !linux_can_open_evdev() {
            (on_warn)(
                "sqyre-hotkeys: evdev watch skipped (cannot open /dev/input). \
                 Global hotkeys need seat access to input devices (logind ACL), or: \
                 sudo usermod -aG input $USER, then re-login."
                    .into(),
            );
            return;
        }
        match crate::linux_evdev::watch_events(stop, |event| route_now(&mut router, event)) {
            Ok(()) => {}
            Err(e) => {
                (on_warn)(format!(
                    "sqyre-hotkeys: evdev watch failed ({e}). \
                     Ensure /dev/input is readable (seat ACL or: sudo usermod -aG input $USER, then re-login)"
                ));
            }
        }
        return;
    }

    let listen_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        listen(move |event: Event| {
            if let Some(event) = hook_event(&event) {
                route_now(&mut router, event);
            }
        })
    }));
    match listen_result {
        Ok(Ok(())) => {}
        Ok(Err(e)) => (on_warn)(format!("sqyre-hotkeys: X11 listen failed ({e:?})")),
        Err(_) => (on_warn)("sqyre-hotkeys: X11 listen panicked".into()),
    }
}

impl HotkeyService for RdevHotkeys {
    fn start(&mut self, callbacks: HotkeyCallbacks) -> Result<(), HotkeyError> {
        self.stop();
        let stop = Arc::clone(&self.stop);
        stop.store(false, Ordering::SeqCst);
        #[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
        if linux_uses_evdev_grab() {
            crate::linux_portal_shortcuts::spawn(
                self.bridges.macro_hotkeys.clone(),
                Arc::clone(&callbacks.on_macro_hotkey),
                Arc::clone(&callbacks.on_warn),
            );
        }
        let on_warn = Arc::clone(&callbacks.on_warn);
        let router = HookRouter::new(Arc::clone(&stop), callbacks, self.bridges.clone());
        let handle = thread::Builder::new()
            .name("sqyre-hotkeys".into())
            .spawn(move || run_hook_loop(router, stop, on_warn))
            .map_err(|e| HotkeyError::ThreadSpawn(e.to_string()))?;
        *self.join.lock() = Some(handle);
        Ok(())
    }

    fn backend(&self) -> HotkeyBackend {
        if linux_uses_evdev_grab() {
            HotkeyBackend::Evdev
        } else {
            HotkeyBackend::RdevX11
        }
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        crate::pointer_buttons::set_left_button_down(false);
        crate::pointer_buttons::set_right_button_down(false);
        #[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
        crate::linux_portal_shortcuts::stop(&self.bridges.macro_hotkeys);
        // Wayland evdev watch uses a short epoll timeout and can join. X11 `listen` blocks forever.
        #[cfg(target_os = "linux")]
        if linux_uses_evdev_grab() {
            if let Some(handle) = self.join.lock().take() {
                let _ = handle.join();
            }
            return;
        }
        let _ = self.join.lock().take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_detection_from_env() {
        // Do not mutate env in parallel tests; just ensure the helper is callable.
        let _ = linux_uses_evdev_grab();
        let _ = linux_can_open_evdev();
    }
}
