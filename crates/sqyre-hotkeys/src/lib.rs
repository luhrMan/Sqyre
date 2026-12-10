//! Global hotkey service with injectable no-op stub.

mod continue_wait;
mod error;
mod macro_hotkeys;
mod macro_record;
mod pending;
mod pointer_buttons;
mod popup_escape;
mod screen_click;
mod system_shortcuts;

pub use continue_wait::{ContinueSource, ContinueWaitBridge};
pub use macro_hotkeys::{
    chord_all_pressed, chord_fully_released, format_hotkey, HotkeyTrigger, MacroHotkeyBinding,
    MacroHotkeyBridge,
};
pub use macro_record::{MacroRecordBridge, MacroRecordEvent};
pub use pending::{chord_of, partition_pending, ChordGroup, ChordKey};
pub use pointer_buttons::{left_button_down, right_button_down};
pub use popup_escape::{claim_popup_escape, take_popup_escape};
pub use screen_click::ScreenClickBridge;
pub use sqyre_domain::{
    failsafe_modifiers_held, is_failsafe_chord, validate_continue_key, validate_not_failsafe,
    KeyError, FAILSAFE_KEYS, FAILSAFE_LABEL,
};
pub use system_shortcuts::{
    open_system_shortcuts, system_shortcuts_configurable, system_shortcuts_status,
    SystemShortcutsStatus,
};

pub use error::HotkeyError;

mod service;
pub use service::{HotkeyBackend, HotkeyCallbacks, HotkeyService, NullHotkeys, StopFlag};

#[cfg(all(feature = "hooks", not(target_os = "windows")))]
mod hooks;

#[cfg(all(feature = "hooks", target_os = "linux"))]
mod linux_evdev;

#[cfg(all(feature = "hooks", not(target_os = "windows")))]
mod rdev_key;

#[cfg(feature = "hooks")]
mod router;

#[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
mod linux_portal_shortcuts;

#[cfg(all(feature = "hooks", not(target_os = "windows")))]
pub use hooks::{linux_can_open_evdev, linux_evdev_watching, linux_uses_evdev_grab, RdevHotkeys};

#[cfg(all(feature = "hooks", target_os = "windows"))]
mod win_hooks;

#[cfg(all(feature = "hooks", target_os = "windows"))]
pub use win_hooks::OsHotkeys;

/// Default hotkeys + bridges (continue-wait, screen-click, macro record, chords).
pub fn default_hotkeys() -> (
    Box<dyn HotkeyService>,
    ContinueWaitBridge,
    ScreenClickBridge,
    MacroRecordBridge,
    MacroHotkeyBridge,
) {
    let screen_click = ScreenClickBridge::new();
    let macro_record = MacroRecordBridge::new();
    let macro_hotkeys = MacroHotkeyBridge::new();
    #[cfg(all(feature = "hooks", target_os = "windows"))]
    {
        let bridge = ContinueWaitBridge::new(ContinueSource::Keys);
        (
            Box::new(OsHotkeys::new(
                bridge.clone(),
                screen_click.clone(),
                macro_record.clone(),
                macro_hotkeys.clone(),
            )),
            bridge,
            screen_click,
            macro_record,
            macro_hotkeys,
        )
    }
    #[cfg(all(feature = "hooks", not(target_os = "windows")))]
    {
        let bridge = ContinueWaitBridge::new(ContinueSource::Keys);
        (
            Box::new(RdevHotkeys::new(
                bridge.clone(),
                screen_click.clone(),
                macro_record.clone(),
                macro_hotkeys.clone(),
            )),
            bridge,
            screen_click,
            macro_record,
            macro_hotkeys,
        )
    }
    #[cfg(not(feature = "hooks"))]
    {
        // Android has no global keys; the screen-recording notification signals Continue.
        #[cfg(target_os = "android")]
        let source = ContinueSource::Signal;
        #[cfg(not(target_os = "android"))]
        let source = ContinueSource::Unavailable;
        (
            Box::new(NullHotkeys::default()),
            ContinueWaitBridge::new(source),
            screen_click,
            macro_record,
            macro_hotkeys,
        )
    }
}

/// Press-latch helpers for macro chord logic.
pub mod latch {
    use parking_lot::Mutex;
    use std::time::Duration;

    pub fn try_acquire(mu: &Mutex<bool>) -> bool {
        let mut g = mu.lock();
        if *g {
            return false;
        }
        *g = true;
        true
    }

    pub fn clear(mu: &Mutex<bool>) {
        *mu.lock() = false;
    }

    /// Poll until `all_pressed` is false.
    pub fn wait_while_all_pressed(mut all_pressed: impl FnMut() -> bool, poll: Duration) {
        while all_pressed() {
            std::thread::sleep(poll);
        }
    }

    /// Fire after leaving the chord, then full release.
    pub fn run_after_chord_then_full_release(
        mut all_pressed: impl FnMut() -> bool,
        mut fully_released: impl FnMut() -> bool,
        poll: Duration,
        on_fire: impl FnOnce(),
    ) {
        while all_pressed() {
            std::thread::sleep(poll);
        }
        while !fully_released() {
            std::thread::sleep(poll);
        }
        on_fire();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_flag_roundtrip() {
        let f = StopFlag::new();
        assert!(!f.is_stopped());
        f.request_stop();
        assert!(f.is_stopped());
        f.clear();
        assert!(!f.is_stopped());
    }

    #[test]
    fn null_hotkeys_start_stop() {
        let mut h = NullHotkeys::default();
        h.start(HotkeyCallbacks::default()).unwrap();
        h.stop();
    }

    #[test]
    fn hotkey_error_display() {
        let err = HotkeyError::ThreadSpawn("spawn failed".into());
        assert!(err.to_string().contains("hotkey thread"));
    }

    #[test]
    fn latch_blocks_repeat() {
        let m = parking_lot::Mutex::new(false);
        assert!(latch::try_acquire(&m));
        assert!(!latch::try_acquire(&m));
        latch::clear(&m);
        assert!(latch::try_acquire(&m));
    }
}
