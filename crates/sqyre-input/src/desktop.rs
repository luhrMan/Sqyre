//! OS-neutral parts of the desktop input backend (Linux and Windows):
//! held-input tracking, the clipboard, and the pure move math. Each OS's [`crate::platform`] module implements the backend.
//!
//! Tracks keys/buttons this process has pressed so hard exits (failsafe /
//! `process::exit`) can still release them — executor cleanup never runs then.

use crate::held::HeldInputs;
use crate::plan::{backend, MovePlan};
use arboard::Clipboard;
use sqyre_domain::{Key, MouseButton};
use sqyre_ports::InputError;
use std::sync::{LazyLock, Mutex};
#[cfg(any(test, target_os = "windows"))]
use std::time::Duration;

/// Keys/buttons currently held via `key_down` / click-down.
static HELD: LazyLock<Mutex<HeldInputs>> = LazyLock::new(|| Mutex::new(HeldInputs::default()));

fn with_held<R>(f: impl FnOnce(&mut HeldInputs) -> R) -> R {
    let mut g = HELD.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

/// Release every key/button this process still has held. What cannot be
/// released stays held for the next call, and the first reason is the error.
///
/// Safe to call from any thread (including failsafe / `process::exit` paths).
pub fn release_held_inputs() -> Result<(), InputError> {
    let (keys, buttons) = with_held(|h| h.take());
    if keys.is_empty() && buttons.is_empty() {
        return Ok(());
    }
    let ((keys, buttons), released) = crate::platform::release_held(keys, buttons);
    with_held(|h| h.reinsert(keys, buttons));
    released
}

/// Press `key` with `send`, then track it as held.
pub(crate) fn key_down(
    key: Key,
    send: impl FnOnce() -> Result<(), InputError>,
) -> Result<(), InputError> {
    send()?;
    with_held(|h| h.note_key_down(key));
    Ok(())
}

/// Release `key` with `send`, then stop tracking it. A dropped release leaves
/// the key stuck down for the user, so the error names the key.
pub(crate) fn key_up(
    key: Key,
    send: impl FnOnce() -> Result<(), InputError>,
) -> Result<(), InputError> {
    send().map_err(|e| backend("press a key", e))?;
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

pub(crate) fn write_clipboard(
    clipboard: &mut Option<Clipboard>,
    s: &str,
) -> Result<(), InputError> {
    let clip = clipboard.as_mut().ok_or(InputError::Unsupported {
        op: "write the clipboard",
    })?;
    clip.set_text(s.to_string())
        .map_err(|e| backend("write the clipboard", e))
}

/// Ask `ready` every 10 ms for up to half a second, pausing with `sleep`.
/// Returns whether it became ready.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn poll_until(mut ready: impl FnMut() -> bool, mut sleep: impl FnMut(Duration)) -> bool {
    const LOOKS: u32 = 50;
    for _ in 0..LOOKS {
        if ready() {
            return true;
        }
        sleep(Duration::from_millis(10));
    }
    ready()
}

/// Windows smooth-move duration from [`MovePlan`].
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn smooth_moving_time_secs(opts: MovePlan) -> f32 {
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
/// Each warp round-trips through the X server (through XWayland on GNOME
/// Wayland), so Sqyre caps the warp count and uses [`MovePlan::delay_ms`] as
/// the step interval.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn linux_smooth_move_plan(opts: MovePlan, dx: i32, dy: i32) -> (f32, u64) {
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

/// `SendInput` mouse flags (`MOUSEEVENTF_*`) for pressing or releasing `button`.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn win_button_flags(button: MouseButton, down: bool) -> u32 {
    match (button, down) {
        (MouseButton::Left, true) => 0x0002,
        (MouseButton::Left, false) => 0x0004,
        (MouseButton::Right, true) => 0x0008,
        (MouseButton::Right, false) => 0x0010,
        (MouseButton::Middle, true) => 0x0020,
        (MouseButton::Middle, false) => 0x0040,
        (MouseButton::Mouse4 | MouseButton::Mouse5, true) => 0x0080,
        (MouseButton::Mouse4 | MouseButton::Mouse5, false) => 0x0100,
    }
}

/// `SendInput` mouse data for `button`: XBUTTON1 / XBUTTON2 for the side
/// buttons, 0 for the others.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn win_button_data(button: MouseButton) -> i32 {
    match button {
        MouseButton::Left | MouseButton::Right | MouseButton::Middle => 0,
        MouseButton::Mouse4 => 1,
        MouseButton::Mouse5 => 2,
    }
}

/// Notches one Scroll action turns the wheel.
#[cfg(any(test, target_os = "windows"))]
pub(crate) const SCROLL_NOTCHES: i32 = 3;

/// `SendInput` wheel data for one Scroll action: [`SCROLL_NOTCHES`] notches
/// of `WHEEL_DELTA` (120), positive away from the user.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn win_wheel_data(up: bool) -> i32 {
    let delta = SCROLL_NOTCHES * 120;
    if up {
        delta
    } else {
        -delta
    }
}

/// The `KEYEVENTF_UNICODE` events that type `ch`: each UTF-16 unit pressed,
/// then each released, so a surrogate pair reaches the app as one character.
/// `true` is a release.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn win_unicode_events(ch: char) -> Vec<(u16, bool)> {
    let mut units = [0u16; 2];
    let units = ch.encode_utf16(&mut units);
    let downs = units.iter().map(|&u| (u, false));
    let ups = units.iter().map(|&u| (u, true));
    downs.chain(ups).collect()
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
    fn a_settle_ends_when_ready_and_gives_up_after_half_a_second() {
        let slept = std::cell::Cell::new(Duration::ZERO);
        let sleep = |pause| slept.set(slept.get() + pause);

        assert!(poll_until(|| true, sleep));
        assert_eq!(slept.get(), Duration::ZERO, "ready at once: no pause");

        let mut looks = 0;
        let third_look = || {
            looks += 1;
            looks == 3
        };
        assert!(poll_until(third_look, sleep));
        assert_eq!(slept.get(), Duration::from_millis(20));

        slept.set(Duration::ZERO);
        assert!(!poll_until(|| false, sleep));
        assert_eq!(slept.get(), Duration::from_millis(500));
    }

    #[test]
    fn smooth_move_time_clamped() {
        let opts = MovePlan {
            smooth: true,
            low: 0.05,
            high: 0.2,
            delay_ms: 100,
        };
        assert!((smooth_moving_time_secs(opts) - 2.0).abs() < f32::EPSILON);
        assert_eq!(
            smooth_moving_time_secs(MovePlan {
                smooth: false,
                ..opts
            }),
            0.0
        );
    }

    #[test]
    fn linux_smooth_move_plan_caps_warps_and_duration() {
        let opts = MovePlan {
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
        let slow = MovePlan {
            smooth: true,
            low: 0.05,
            high: 0.2,
            delay_ms: 5,
        };
        let (dur_capped, _) = linux_smooth_move_plan(slow, 3000, 0);
        assert!((dur_capped - 0.2).abs() < f32::EPSILON);
    }

    /// Windows clicks, scrolls and text are plain `SendInput` events: a
    /// button's down and up flags, three wheel notches, and any character
    /// as Unicode units (a surrogate pair pressed together).
    #[test]
    fn windows_mouse_and_text_events() {
        assert_eq!(win_button_flags(MouseButton::Right, true), 0x0008);
        assert_eq!(win_button_flags(MouseButton::Middle, false), 0x0040);
        assert_eq!(win_button_flags(MouseButton::Mouse4, true), 0x0080);
        assert_eq!(win_button_flags(MouseButton::Mouse5, false), 0x0100);
        assert_eq!(win_button_data(MouseButton::Mouse4), 1);
        assert_eq!(win_button_data(MouseButton::Mouse5), 2);
        assert_eq!(win_button_data(MouseButton::Left), 0);
        assert_eq!((win_wheel_data(true), win_wheel_data(false)), (360, -360));
        assert_eq!(win_unicode_events('é'), [(0xe9, false), (0xe9, true)]);
        assert_eq!(
            win_unicode_events('😀'),
            [
                (0xd83d, false),
                (0xde00, false),
                (0xd83d, true),
                (0xde00, true)
            ]
        );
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
