//! On Wayland, mirror egui key state into hotkey bridges when the evdev watch is
//! not running.
//!
//! Macro recording and key/hotkey record dialogs prefer evdev when it is
//! watching: egui collapses digit vs numpad (and lacks several physical keys),
//! and feeding egui would overwrite the more accurate pressed set.

use super::{egui_pressed, feed_idle, feed_record_mode};
use crate::app::SqyreApp;
use eframe::egui;
use sqyre_capture::LinuxSessionInfo;
use sqyre_hotkeys::{linux_evdev_watching, linux_uses_evdev_grab};
use sqyre_ports::LinuxSessionKind;

pub(super) fn feed_focused_keyboard(app: &mut SqyreApp, ctx: &egui::Context) {
    if LinuxSessionInfo::detect().session_kind != LinuxSessionKind::Wayland {
        return;
    }

    let record_ui_open = app.chord_record.is_open();
    let recording = app.hotkey.macro_record_bridge.is_armed();
    let focused = ctx.input(|i| i.focused);

    // evdev owns macro-record input on Wayland (including clicks).
    if recording && linux_uses_evdev_grab() {
        return;
    }
    // evdev already matches chords / Esc / record UI. Do not overwrite with egui
    // (digit vs numpad would collapse; chord latch would also re-fire).
    if linux_evdev_watching() {
        return;
    }

    // Unfocused macro recording relies on the X11 RECORD / evdev hook; do not overwrite with an empty egui snapshot.
    if recording && !focused && !record_ui_open {
        return;
    }
    if !focused && !record_ui_open {
        return;
    }

    let (mut pressed, esc_pressed) = ctx.input(egui_pressed);
    // egui-winit sets `command` to Ctrl here. Never treat `command` as Sqyre
    // `cmd` — that made Ctrl+X match a recorded cmd+ctrl+X chord while focused,
    // while unfocused evdev (real Super) did not.
    if ctx.input(|i| i.modifiers.mac_cmd) {
        pressed.insert(sqyre_domain::Key::Cmd);
    }

    if recording {
        feed_record_mode(app, &pressed);
    } else {
        feed_idle(app, &pressed, esc_pressed);
    }
}
