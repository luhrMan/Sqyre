//! OS-neutral parts of the desktop `AutomationBackend` (Linux and Windows):
//! held-input tracking, rustautogui (lite) for the mouse and text, and the pure
//! move math. Each OS's [`crate::platform`] module implements the backend.
//!
//! Tracks keys/buttons this process has pressed so hard exits (failsafe /
//! `process::exit`) can still release them — executor cleanup never runs then.

use crate::held::HeldInputs;
use arboard::Clipboard;
use rustautogui::{MouseClick, RustAutoGui};
use sqyre_domain::{Key, MouseButton};
use sqyre_ports::{AutomationError, MoveOptions};
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

/// Keys/buttons currently held via `key_down` / click-down.
static HELD: LazyLock<Mutex<HeldInputs>> = LazyLock::new(|| Mutex::new(HeldInputs::default()));

fn with_held<R>(f: impl FnOnce(&mut HeldInputs) -> R) -> R {
    let mut g = HELD.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

/// Best-effort release of every key/button this process still has held.
///
/// Safe to call from any thread (including failsafe / `process::exit` paths).
/// When no input backend is available, held state is re-inserted so a later
/// call can retry.
pub fn release_held_inputs() {
    let (keys, buttons) = with_held(|h| h.take());
    if keys.is_empty() && buttons.is_empty() {
        return;
    }
    let (keys, buttons) = crate::platform::release_held(keys, buttons);
    if !keys.is_empty() || !buttons.is_empty() {
        with_held(|h| h.reinsert(keys, buttons));
    }
}

/// Keys and buttons [`release_held_inputs`] could not release yet.
pub(crate) type Leftover = (HashSet<Key>, HashSet<MouseButton>);

/// Press `key` with `send`, then track it as held.
pub(crate) fn key_down(
    key: Key,
    send: impl FnOnce() -> Result<(), AutomationError>,
) -> Result<(), AutomationError> {
    send()?;
    with_held(|h| h.note_key_down(key));
    Ok(())
}

/// Release `key` with `send`, then stop tracking it. A dropped release leaves
/// the key stuck down for the user, so the error names the key.
pub(crate) fn key_up(
    key: Key,
    send: impl FnOnce() -> Result<(), AutomationError>,
) -> Result<(), AutomationError> {
    send().map_err(|e| AutomationError::Message(format!("key up {key}: {e}")))?;
    with_held(|h| h.note_key_up(key));
    Ok(())
}

/// Track a button pressed or released by any backend.
pub(crate) fn note_button(button: MouseButton, down: bool) {
    with_held(|h| {
        if down {
            h.note_button_down(button);
        } else {
            h.note_button_up(button);
        }
    });
}

/// Open rustautogui without letting its init abort the process: on Linux it
/// panics on `XOpenDisplay` failure (including "Maximum number of clients
/// reached") instead of returning `Err`.
pub(crate) fn open_rustautogui() -> Result<RustAutoGui, AutomationError> {
    match std::panic::catch_unwind(|| RustAutoGui::new(false)) {
        Ok(Ok(gui)) => Ok(gui),
        Ok(Err(e)) => Err(AutomationError::Message(format!("rustautogui: {e}"))),
        Err(_) => Err(AutomationError::Message(
            "rustautogui panicked during init (X11 unavailable, max clients, or missing tools)"
                .into(),
        )),
    }
}

pub(crate) fn rustautogui_button(button: MouseButton) -> MouseClick {
    match button {
        MouseButton::Left => MouseClick::LEFT,
        MouseButton::Right => MouseClick::RIGHT,
        MouseButton::Middle => MouseClick::MIDDLE,
    }
}

/// Press or release `button` through rustautogui and track it.
pub(crate) fn gui_click(
    gui: &mut RustAutoGui,
    button: MouseButton,
    down: bool,
) -> Result<(), AutomationError> {
    let btn = rustautogui_button(button);
    if down {
        gui.click_down(btn)
            .map_err(|e| AutomationError::Message(format!("click down: {e}")))?;
    } else {
        gui.click_up(btn)
            .map_err(|e| AutomationError::Message(format!("click up: {e}")))?;
    }
    note_button(button, down);
    Ok(())
}

/// Scroll about three notches through rustautogui.
pub(crate) fn gui_scroll(gui: &mut RustAutoGui, up: bool) -> Result<(), AutomationError> {
    if up {
        gui.scroll_up(3)
            .map_err(|e| AutomationError::Message(format!("scroll up: {e}")))
    } else {
        gui.scroll_down(3)
            .map_err(|e| AutomationError::Message(format!("scroll down: {e}")))
    }
}

/// Type `ch` through rustautogui's keymap.
pub(crate) fn gui_type_char(gui: &mut RustAutoGui, ch: char) -> Result<(), AutomationError> {
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    gui.keyboard_input(s)
        .map_err(|e| AutomationError::Message(format!("type {ch:?}: {e}")))
}

pub(crate) fn milli_sleep(ms: i32) {
    if ms > 0 {
        std::thread::sleep(Duration::from_millis(ms as u64));
    }
}

pub(crate) fn write_clipboard(
    clipboard: &mut Option<Clipboard>,
    s: &str,
) -> Result<(), AutomationError> {
    let clip = clipboard
        .as_mut()
        .ok_or(AutomationError::Unsupported("clipboard"))?;
    clip.set_text(s.to_string())
        .map_err(|e| AutomationError::Message(format!("clipboard: {e}")))
}

/// Windows smooth-move duration from [`MoveOptions`].
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn smooth_moving_time_secs(opts: MoveOptions) -> f32 {
    if !opts.smooth {
        return 0.0;
    }
    let base = if opts.delay_ms > 0 {
        opts.delay_ms as f32 * 0.05
    } else {
        0.2
    };
    base.clamp(0.05, 2.0)
}

/// Distance-aware smooth-move duration and step interval for Linux.
///
/// rustautogui smooth moves step once per pixel (`step_by` over the path), which
/// is extremely slow on GNOME Wayland where each `XWarpPointer` round-trips through
/// XWayland. Sqyre caps warp count and uses [`MoveOptions::delay_ms`] as the step
/// interval instead.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn linux_smooth_move_plan(opts: MoveOptions, dx: i32, dy: i32) -> (f32, u64) {
    let step_ms = opts.delay_ms.max(1) as u64;
    let distance = ((dx * dx + dy * dy) as f64).sqrt();
    // ~8 px per warp, at most 100 warps (Wayland/XWayland is costly per warp).
    let ideal_steps = ((distance / 8.0).ceil() as u64).clamp(2, 100);
    let mut duration_secs = ideal_steps as f32 * step_ms as f32 / 1000.0;
    let min_t = opts.low as f32;
    let max_t = opts.high as f32;
    duration_secs = if max_t >= min_t {
        duration_secs.clamp(min_t, max_t)
    } else {
        duration_secs.max(min_t)
    };
    (duration_secs, step_ms)
}

/// Map a virtual-desktop pixel into SendInput's 0..65535 absolute range.
///
/// `None` when the virtual desktop metrics are unusable (caller should fall back).
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn virtual_desk_normalized(
    x: i32,
    y: i32,
    virt_x: i32,
    virt_y: i32,
    virt_w: i32,
    virt_h: i32,
) -> Option<(i32, i32)> {
    if virt_w <= 1 || virt_h <= 1 {
        return None;
    }
    let nx = ((x - virt_x) as i64 * 65535) / (virt_w as i64 - 1);
    let ny = ((y - virt_y) as i64 * 65535) / (virt_h as i64 - 1);
    Some((nx.clamp(0, 65535) as i32, ny.clamp(0, 65535) as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_move_time_clamped() {
        let opts = MoveOptions {
            smooth: true,
            low: 0.05,
            high: 0.2,
            delay_ms: 100,
        };
        assert!((smooth_moving_time_secs(opts) - 2.0).abs() < f32::EPSILON);
        assert_eq!(
            smooth_moving_time_secs(MoveOptions {
                smooth: false,
                ..opts
            }),
            0.0
        );
    }

    #[test]
    fn linux_smooth_move_plan_caps_warps_and_duration() {
        let opts = MoveOptions {
            smooth: true,
            low: 0.05,
            high: 0.2,
            delay_ms: 1,
        };
        // Short move: distance-based, clamped up to smooth_low.
        let (dur, step) = linux_smooth_move_plan(opts, 40, 0);
        assert_eq!(step, 1);
        assert!((dur - 0.05).abs() < f32::EPSILON);

        // Long move: warp count capped at 100 → 100ms at 1ms steps.
        let (dur_long, _) = linux_smooth_move_plan(opts, 3000, 0);
        assert!((dur_long - 0.1).abs() < f32::EPSILON);

        // Duration capped at smooth_high when steps would exceed it.
        let slow = MoveOptions {
            smooth: true,
            low: 0.05,
            high: 0.2,
            delay_ms: 5,
        };
        let (dur_capped, _) = linux_smooth_move_plan(slow, 3000, 0);
        assert!((dur_capped - 0.2).abs() < f32::EPSILON);
    }

    #[test]
    fn virtual_desk_normalized_primary_and_negative_origin() {
        // Primary corners → absolute range endpoints.
        assert_eq!(
            virtual_desk_normalized(0, 0, 0, 0, 1920, 1080),
            Some((0, 0))
        );
        assert_eq!(
            virtual_desk_normalized(1919, 1079, 0, 0, 1920, 1080),
            Some((65535, 65535))
        );
        // Secondary monitor left of primary (virt origin negative).
        let (nx, ny) = virtual_desk_normalized(-100, 10, -1920, 0, 3840, 1080).unwrap();
        assert!((1..65535).contains(&nx));
        assert!((0..65535).contains(&ny));
        assert!(virtual_desk_normalized(0, 0, 0, 0, 0, 0).is_none());
    }
}
