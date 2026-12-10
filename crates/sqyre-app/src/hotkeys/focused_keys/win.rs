//! When Sqyre is focused on Windows, `WH_KEYBOARD_LL` is suppressed because egui/winit
//! registers Raw Input — so feed egui's key state into the hotkey bridges instead.
//!
//! While macro recording is armed, also poll `GetAsyncKeyState` so keys register
//! immediately even if a recording HUD / hidden root leaves us without a reliable
//! LL-hook or egui focus feed (previously required an extra click).

use super::{egui_pressed, feed_idle, feed_record_mode};
use crate::app::SqyreApp;
use eframe::egui;
use std::collections::{BTreeSet, HashSet};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LWIN, VK_RWIN};

pub(super) fn feed_focused_keyboard(app: &mut SqyreApp, ctx: &egui::Context) {
    let recording = app.hotkey.macro_record_bridge.is_armed();
    let record_ui_open = app.chord_record.is_open();

    // Prefer physical VK state while recording or capturing a key/hotkey: egui
    // collapses DigitN/NumpadN, and Raw Input suppresses WH_KEYBOARD_LL when focused.
    if recording || record_ui_open {
        feed_record_mode(app, &poll_async_pressed_keys());
        return;
    }

    let Some((mut pressed, esc_pressed)) = ctx.input(|i| i.focused.then(|| egui_pressed(i))) else {
        return;
    };

    // egui-winit drops the Win key; read it directly.
    let (lwin, rwin) = win_logo_down();
    if lwin {
        pressed.insert(sqyre_domain::Key::Cmd);
    }
    if rwin {
        pressed.insert(sqyre_domain::Key::RCmd);
    }

    feed_idle(app, &pressed, esc_pressed);
}

/// Every virtual-key code the key table names, once each.
///
/// `GetAsyncKeyState` has no extended bit, so numpad Enter polls as Enter.
fn record_vks() -> BTreeSet<u16> {
    sqyre_domain::Key::ALL
        .iter()
        .map(|&k| sqyre_domain::windows_vk(k))
        .collect()
}

fn poll_async_pressed_keys() -> HashSet<sqyre_domain::Key> {
    let mut pressed = HashSet::new();
    for vk in record_vks() {
        // SAFETY: GetAsyncKeyState is process-safe; high bit means currently down.
        if (unsafe { GetAsyncKeyState(i32::from(vk)) }) < 0 {
            if let Some(key) = sqyre_domain::key_for_windows_vk(u32::from(vk), false) {
                pressed.insert(key);
            }
        }
    }
    pressed
}

fn win_logo_down() -> (bool, bool) {
    // SAFETY: GetAsyncKeyState is process-safe; high bit means currently down.
    // Parens required: `unsafe { … } < 0` is parsed as a type, not a comparison.
    let left = (unsafe { GetAsyncKeyState(i32::from(VK_LWIN.0)) }) < 0;
    // SAFETY: same as above.
    let right = (unsafe { GetAsyncKeyState(i32::from(VK_RWIN.0)) }) < 0;
    (left, right)
}
