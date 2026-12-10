//! Linux `AutomationBackend`: keys by evdev code (portal EIS on Wayland, XTest
//! on X11), the mouse through the portal on Wayland, and rustautogui (lite) for
//! the X11 mouse and for text.

use crate::desktop::{self, Leftover};
use crate::held::{release_held_into, HeldReleaseError, HeldReleaseSink};
use arboard::Clipboard;
use rustautogui::RustAutoGui;
use sqyre_domain::{Key, MouseButton};
use sqyre_ports::{AutomationBackend, AutomationError, LinuxInput, MoveOptions, PortalRemoteInput};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The input providers of the last [`OsAutomation`], for [`release_held_inputs`].
static PROCESS_INPUT: Mutex<Option<LinuxInput>> = Mutex::new(None);

fn install_process_input(input: LinuxInput) {
    *PROCESS_INPUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(input);
}

fn process_input() -> Option<LinuxInput> {
    PROCESS_INPUT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn portal_of(input: &LinuxInput) -> Option<&Arc<dyn PortalRemoteInput>> {
    match input {
        LinuxInput::Portal(portal) => Some(portal),
        LinuxInput::X11(_) => None,
    }
}

/// Press or release `key` by its evdev code, through the portal or XTest.
fn send_key(input: &LinuxInput, key: Key, down: bool) -> Result<(), AutomationError> {
    let evdev = sqyre_domain::evdev_code(key);
    match input {
        LinuxInput::Portal(portal) => {
            if down {
                portal.ensure()?;
            }
            portal.key(evdev, down)
        }
        LinuxInput::X11(x11) => x11.key(evdev, down),
    }
}

/// Release what is still held through the last [`OsAutomation`]'s providers.
pub(crate) fn release_held(keys: HashSet<Key>, buttons: HashSet<MouseButton>) -> Leftover {
    let Some(input) = process_input() else {
        return release_held_into(keys, buttons, None);
    };
    // Keys pressed through the portal can only be released through it: keep
    // them for a retry until its session is back.
    if portal_of(&input).is_some_and(|portal| !portal.ready()) {
        return release_held_into(keys, buttons, None);
    }
    let mut sink = NativeHeldSink { input, gui: None };
    release_held_into(keys, buttons, Some(&mut sink as &mut dyn HeldReleaseSink))
}

/// Releases keys by evdev code and buttons through the portal or rustautogui.
struct NativeHeldSink {
    input: LinuxInput,
    /// Opened on the first button release.
    gui: Option<RustAutoGui>,
}

impl HeldReleaseSink for NativeHeldSink {
    fn key_up(&mut self, key: Key) -> Result<(), HeldReleaseError> {
        send_key(&self.input, key, false).map_err(HeldReleaseError::Automation)
    }

    fn button_up(&mut self, button: MouseButton) -> Result<(), HeldReleaseError> {
        if let Some(portal) = portal_of(&self.input) {
            return portal
                .click(button, false)
                .map_err(HeldReleaseError::Automation);
        }
        let gui = match self.gui.as_mut() {
            Some(gui) => gui,
            None => self.gui.insert(open_gui()?),
        };
        gui.click_up(desktop::rustautogui_button(button))
            .map_err(|e| HeldReleaseError::Message(e.to_string()))
    }
}

/// No OS capture state to clear before a run on Linux.
pub fn prepare_for_automation() {}

/// rustautogui Linux `Keyboard::new` runs `setxkbmap -query` with `.expect`.
/// Missing binary (common in Flatpak) panics before we can use XTest.
fn linux_setxkbmap_preflight() -> Result<(), AutomationError> {
    use std::io::ErrorKind;
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;
    static CHECK: OnceLock<Result<(), AutomationError>> = OnceLock::new();
    match CHECK.get_or_init(|| {
        match Command::new("setxkbmap")
            .arg("-query")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(AutomationError::Message(
                "setxkbmap not found (required by rustautogui keyboard init)".into(),
            )),
            Err(e) => Err(AutomationError::Message(format!(
                "cannot run setxkbmap: {e}"
            ))),
        }
    }) {
        Ok(()) => Ok(()),
        Err(e) => Err(e.clone()),
    }
}

/// Open rustautogui after checking for `setxkbmap`, whose absence its
/// keyboard init turns into a panic.
fn open_gui() -> Result<RustAutoGui, AutomationError> {
    linux_setxkbmap_preflight()?;
    desktop::open_rustautogui()
}

fn move_mouse_instant(gui: &mut RustAutoGui, px: i32, py: i32) {
    let xu = u32::try_from(px).unwrap_or(0);
    let yu = u32::try_from(py).unwrap_or(0);
    let _ = gui.move_mouse_to_pos(xu, yu, 0.0);
}

/// Timed interpolation between `start` and `end`, calling `warp` each step.
fn run_linux_smooth_move(
    start: (i32, i32),
    end: (i32, i32),
    opts: MoveOptions,
    mut warp: impl FnMut(i32, i32),
) {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    if dx == 0 && dy == 0 {
        return;
    }
    let (moving_time, step_ms) = desktop::linux_smooth_move_plan(opts, dx, dy);
    if moving_time <= 0.0 {
        warp(end.0, end.1);
        return;
    }
    let start_t = std::time::Instant::now();
    let step = Duration::from_millis(step_ms);
    loop {
        let t = start_t.elapsed().as_secs_f32() / moving_time;
        if t >= 1.0 {
            warp(end.0, end.1);
            break;
        }
        let nx = start.0 as f32 + t * dx as f32;
        let ny = start.1 as f32 + t * dy as f32;
        warp(nx as i32, ny as i32);
        std::thread::sleep(step);
    }
}

/// Linux smooth move: timed interpolation with instant warps (moving_time=0).
///
/// Avoids rustautogui's per-pixel smooth path (XTest + sleep per pixel).
fn move_mouse_linux(gui: &mut RustAutoGui, x: i32, y: i32, opts: MoveOptions) {
    let start = match gui.get_mouse_position() {
        Ok(pos) => pos,
        Err(_) => {
            move_mouse_instant(gui, x, y);
            return;
        }
    };
    run_linux_smooth_move(start, (x, y), opts, |px, py| {
        move_mouse_instant(gui, px, py)
    });
}

/// Portal EIS smooth move. Start is the live cursor, else the last warp.
fn move_mouse_portal(
    portal: &dyn PortalRemoteInput,
    start: Option<(i32, i32)>,
    x: i32,
    y: i32,
    opts: MoveOptions,
) {
    let Some(start) = start else {
        portal.note("input: portal smooth has no start pos, instant warp");
        if let Err(e) = portal.move_pointer(x, y) {
            portal.note(&format!("input move: {e}"));
        }
        return;
    };
    if start.0 == x && start.1 == y {
        portal.note(&format!("input move skip already {x},{y}"));
        return;
    }
    run_linux_smooth_move(start, (x, y), opts, |px, py| {
        if let Err(e) = portal.move_pointer(px, py) {
            portal.note(&format!("input move: {e}"));
        }
    });
}

pub struct OsAutomation {
    gui: Option<RustAutoGui>,
    clipboard: Option<Clipboard>,
    input: LinuxInput,
}

impl OsAutomation {
    /// `input` comes from `sqyre_capture::linux_input`. On Wayland rustautogui
    /// is optional (XWayland may be missing); on X11 it moves the mouse.
    pub fn new(input: LinuxInput) -> Result<Self, AutomationError> {
        let clipboard = Clipboard::new().ok();
        let gui = match &input {
            LinuxInput::Portal(portal) => match open_gui() {
                Ok(gui) => Some(gui),
                Err(e) => {
                    portal.note(&format!("input: rustautogui skipped: {e}"));
                    None
                }
            },
            LinuxInput::X11(_) => Some(open_gui()?),
        };
        install_process_input(input.clone());
        Ok(Self {
            gui,
            clipboard,
            input,
        })
    }

    fn gui(&mut self) -> Result<&mut RustAutoGui, AutomationError> {
        self.gui
            .as_mut()
            .ok_or(AutomationError::Message("no X11 input backend".into()))
    }
}

impl AutomationBackend for OsAutomation {
    fn milli_sleep(&mut self, ms: i32) {
        desktop::milli_sleep(ms);
    }

    fn move_to(&mut self, x: i32, y: i32, opts: MoveOptions) {
        if let Some(portal) = portal_of(&self.input) {
            if let Err(e) = portal.ensure() {
                portal.note(&format!("input move skipped: {e}"));
                return;
            }
            // Cosmic keeps only the first absolute warp of an emulation
            // sequence. A smooth path's first step is one pixel, and the
            // next run then sees last_pos == target and sends nothing.
            if opts.smooth && !sqyre_ports::cosmic_desktop_session() {
                let start = portal
                    .cursor_pos()
                    .or_else(|| portal.last_pos())
                    .or_else(|| self.gui.as_mut().and_then(|g| g.get_mouse_position().ok()));
                move_mouse_portal(portal.as_ref(), start, x, y, opts);
            } else if let Err(e) = portal.move_pointer(x, y) {
                portal.note(&format!("input move: {e}"));
            }
            return;
        }
        let Some(gui) = self.gui.as_mut() else {
            return;
        };
        if opts.smooth {
            move_mouse_linux(gui, x, y, opts);
        } else {
            move_mouse_instant(gui, x, y);
        }
    }

    fn cursor_position(&mut self) -> Option<(i32, i32)> {
        if let Some(portal) = portal_of(&self.input) {
            return portal.cursor_pos().or_else(|| portal.last_pos());
        }
        self.gui.as_mut().and_then(|g| g.get_mouse_position().ok())
    }

    fn click(&mut self, button: MouseButton, down: bool) -> Result<(), AutomationError> {
        if let Some(portal) = portal_of(&self.input) {
            portal.ensure()?;
            portal.click(button, down)?;
            desktop::note_button(button, down);
            return Ok(());
        }
        desktop::gui_click(self.gui()?, button, down)
    }

    fn scroll(&mut self, up: bool) -> Result<(), AutomationError> {
        if let Some(portal) = portal_of(&self.input) {
            portal.ensure()?;
            return portal.scroll(up);
        }
        desktop::gui_scroll(self.gui()?, up)
    }

    fn key_down(&mut self, key: Key) -> Result<(), AutomationError> {
        desktop::key_down(key, || send_key(&self.input, key, true))
    }

    fn key_up(&mut self, key: Key) -> Result<(), AutomationError> {
        desktop::key_up(key, || send_key(&self.input, key, false))
    }

    fn type_char(&mut self, ch: char) -> Result<(), AutomationError> {
        if let Some(portal) = portal_of(&self.input) {
            if portal.ensure().is_ok() {
                if let Some(evdev) = Key::try_parse(&ch.to_ascii_lowercase().to_string())
                    .map(sqyre_domain::evdev_code)
                {
                    portal
                        .key(evdev, true)
                        .and_then(|()| portal.key(evdev, false))
                        .map_err(|e| AutomationError::Message(format!("type {ch:?}: {e}")))?;
                    return Ok(());
                }
            }
        }
        desktop::gui_type_char(self.gui()?, ch)
    }

    fn write_clipboard(&mut self, s: &str) -> Result<(), AutomationError> {
        desktop::write_clipboard(&mut self.clipboard, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keys rustautogui could not send on X11 go out by evdev code.
    #[test]
    fn x11_keys_go_out_by_evdev_code() {
        #[derive(Default)]
        struct Recording(std::sync::Mutex<Vec<(u32, bool)>>);
        impl sqyre_ports::X11KeyInput for Recording {
            fn key(&self, evdev: u32, down: bool) -> Result<(), AutomationError> {
                self.0.lock().unwrap().push((evdev, down));
                Ok(())
            }
        }
        let rec = Arc::new(Recording::default());
        let input = LinuxInput::X11(rec.clone());
        for key in [Key::PageUp, Key::Insert, Key::Num0, Key::Cmd, Key::RCtrl] {
            send_key(&input, key, true).unwrap();
            send_key(&input, key, false).unwrap();
        }
        assert_eq!(
            *rec.0.lock().unwrap(),
            [
                (104, true),
                (104, false),
                (110, true),
                (110, false),
                (82, true),
                (82, false),
                (125, true),
                (125, false),
                (97, true),
                (97, false),
            ]
        );
    }

    /// When `setxkbmap` is absent, rustautogui must not be opened (it would panic).
    #[test]
    fn setxkbmap_preflight_avoids_missing_binary_panic() {
        use std::io::ErrorKind;
        use std::process::{Command, Stdio};
        let missing = matches!(
            Command::new("setxkbmap")
                .arg("-query")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
            Err(e) if e.kind() == ErrorKind::NotFound
        );
        if !missing {
            return;
        }
        let err = linux_setxkbmap_preflight().expect_err("preflight should fail");
        assert!(
            err.to_string().contains("setxkbmap"),
            "unexpected error: {err}"
        );
        match open_gui() {
            Ok(_) => panic!("open should not succeed without setxkbmap"),
            Err(e) => assert!(e.to_string().contains("setxkbmap"), "unexpected error: {e}"),
        }
    }
}
