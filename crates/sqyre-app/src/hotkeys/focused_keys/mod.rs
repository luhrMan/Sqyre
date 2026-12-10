//! Mirror the focused window's key state into the hotkey bridges.
//!
//! Raw Input (Windows) and Wayland focus delivery suppress the global hooks
//! while Sqyre is focused, so Record / Esc / chords would go dead. Each
//! platform decides *when* and *which* keys to read; the egui snapshot and the
//! dispatch into continue-wait, macro hotkeys, recording and Esc are shared.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod win;

use crate::app::SqyreApp;
use eframe::egui::{self, Key};
use sqyre_domain::Key as SqKey;
use sqyre_ui::record::egui_keys::egui_key;
use std::collections::HashSet;
use std::sync::Arc;

/// Call once per frame before record UI / hotkey drains.
pub(crate) fn feed_focused_keyboard(app: &mut SqyreApp, ctx: &egui::Context) {
    #[cfg(all(target_os = "linux", feature = "native-runtime"))]
    linux::feed_focused_keyboard(app, ctx);
    #[cfg(target_os = "windows")]
    win::feed_focused_keyboard(app, ctx);
    #[cfg(not(any(
        all(target_os = "linux", feature = "native-runtime"),
        target_os = "windows"
    )))]
    let _ = (app, ctx);
}

/// Ctrl / Shift / Alt plus every named key egui reports down, and whether Esc
/// was pressed this frame. Never maps egui's `command` (which is Ctrl off
/// macOS) to Sqyre `cmd`; platforms add the logo key themselves.
fn egui_pressed(i: &egui::InputState) -> (HashSet<SqKey>, bool) {
    let mut pressed: HashSet<SqKey> = HashSet::new();
    for key in &i.keys_down {
        if let Some(k) = egui_key(*key) {
            pressed.insert(k);
        }
    }
    // A modifier flag adds the left key only when egui named no side for it,
    // so a held right Ctrl is `rctrl`, not `ctrl + rctrl`.
    for (on, left) in [
        (i.modifiers.ctrl, SqKey::Ctrl),
        (i.modifiers.shift, SqKey::Shift),
        (i.modifiers.alt, SqKey::Alt),
    ] {
        if on && !left.held_in(&pressed) {
            pressed.insert(left);
        }
    }
    (pressed, i.key_pressed(Key::Escape))
}

/// While recording (a macro or a key/hotkey record dialog): update chord state
/// without launching macros, and, if macro recording is armed, feed the
/// recorder and let Esc end it.
fn feed_record_mode(app: &mut SqyreApp, pressed: &HashSet<SqKey>) {
    app.run_session.continue_wait.on_pressed_keys(pressed);
    app.run_session
        .macro_hotkeys
        .on_pressed_keys(pressed, &|_| {});
    if app.hotkey.macro_record_bridge.is_armed() {
        app.hotkey.macro_record_bridge.sync_pressed_keys(pressed);
        if pressed.contains(&SqKey::Esc) {
            let _ = app.hotkey.macro_record_bridge.on_escape();
        }
    }
}

/// Not recording: drive continue-wait and macro hotkeys, then route Esc to the
/// point/area grab, the failsafe, or Stop.
fn feed_idle(app: &mut SqyreApp, pressed: &HashSet<SqKey>, esc_pressed: bool) {
    app.run_session.continue_wait.on_pressed_keys(pressed);

    let pending = Arc::clone(&app.hotkey.pending_hotkey_macros);
    let repaint = Arc::clone(&app.hotkey.hotkey_repaint);
    app.run_session
        .macro_hotkeys
        .on_pressed_keys(pressed, &move |name| {
            crate::hotkeys::wake::queue_macro_hotkey(&pending, &repaint, name);
        });

    if !esc_pressed || app.chord_record.is_open() {
        return;
    }
    let ctrl = SqKey::Ctrl.held_in(pressed);
    let shift = SqKey::Shift.held_in(pressed);
    if app.hotkey.screen_click.on_escape() {
        // Point/area recording takes Esc; don't also stop macros.
    } else if sqyre_hotkeys::failsafe_modifiers_held(pressed) {
        sqyre_ui::host::log::warn(format_args!(
            "failsafe {} — exiting",
            sqyre_hotkeys::FAILSAFE_LABEL
        ));
        sqyre_input::release_held_inputs();
        std::process::exit(0);
    } else if !ctrl && !shift && !app.run_session.continue_wait.continue_is_escape() {
        app.request_stop();
    }
}
