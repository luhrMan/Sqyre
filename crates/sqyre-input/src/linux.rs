//! Linux `AutomationBackend`: on Wayland the portal's EIS session for keys and
//! the mouse, with text the key vocabulary cannot spell typed over XWayland;
//! on X11 everything through capture's XTest input.

use crate::desktop::{self, Leftover};
use crate::held::{release_held_into, HeldReleaseSink};
use arboard::Clipboard;
use sqyre_domain::{Key, MouseButton};
use sqyre_ports::{
    AutomationBackend, AutomationError, LinuxInput, MoveOptions, PortalRemoteInput, X11Input,
};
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
        LinuxInput::Portal { portal, .. } => Some(portal),
        LinuxInput::X11(_) => None,
    }
}

/// XTest: the X server on X11, XWayland on Wayland.
fn x11_of(input: &LinuxInput) -> &Arc<dyn X11Input> {
    match input {
        LinuxInput::Portal { xwayland, .. } => xwayland,
        LinuxInput::X11(x11) => x11,
    }
}

/// Press or release `key` by its evdev code, through the portal or XTest.
fn send_key(input: &LinuxInput, key: Key, down: bool) -> Result<(), AutomationError> {
    let evdev = sqyre_domain::evdev_code(key);
    match input {
        LinuxInput::Portal { portal, .. } => {
            if down {
                portal.ensure()?;
            }
            portal.key(evdev, down)
        }
        LinuxInput::X11(x11) => x11.key(evdev, down),
    }
}

/// Press or release `button` through the portal or XTest.
fn send_button(input: &LinuxInput, button: MouseButton, down: bool) -> Result<(), AutomationError> {
    match input {
        LinuxInput::Portal { portal, .. } => {
            if down {
                portal.ensure()?;
            }
            portal.click(button, down)
        }
        LinuxInput::X11(x11) => x11.button(button, down),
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
    let mut sink = NativeHeldSink(input);
    release_held_into(keys, buttons, Some(&mut sink as &mut dyn HeldReleaseSink))
}

/// Releases keys by evdev code and buttons, through the portal or XTest.
struct NativeHeldSink(LinuxInput);

impl HeldReleaseSink for NativeHeldSink {
    fn key_up(&mut self, key: Key) -> Result<(), AutomationError> {
        send_key(&self.0, key, false)
    }

    fn button_up(&mut self, button: MouseButton) -> Result<(), AutomationError> {
        send_button(&self.0, button, false)
    }
}

/// No OS capture state to clear before a run on Linux.
pub fn prepare_for_automation() {}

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

/// XTest move: an instant warp, or a timed path of warps from the pointer.
fn move_mouse_x11(x11: &dyn X11Input, x: i32, y: i32, opts: MoveOptions) {
    let start = opts.smooth.then(|| x11.pointer()).flatten();
    let Some(start) = start else {
        let _ = x11.move_to(x, y);
        return;
    };
    run_linux_smooth_move(start, (x, y), opts, |px, py| {
        let _ = x11.move_to(px, py);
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

/// Press and release `key` through the portal, inside Shift when `shift`.
fn portal_type(
    portal: &dyn PortalRemoteInput,
    key: Key,
    shift: bool,
) -> Result<(), AutomationError> {
    let shift_code = sqyre_domain::evdev_code(Key::Shift);
    let code = sqyre_domain::evdev_code(key);
    if shift {
        portal.key(shift_code, true)?;
    }
    let typed = portal
        .key(code, true)
        .and_then(|()| portal.key(code, false));
    if shift {
        portal.key(shift_code, false)?;
    }
    typed
}

/// Notches one Scroll action turns the wheel.
const SCROLL_NOTCHES: usize = 3;

pub struct OsAutomation {
    clipboard: Option<Clipboard>,
    input: LinuxInput,
}

impl OsAutomation {
    /// `input` comes from `sqyre_capture::linux_input`. XTest opens its
    /// connection on first use, so a missing X server is an error from the
    /// action that needs it, not from opening the backend.
    pub fn new(input: LinuxInput) -> Self {
        install_process_input(input.clone());
        Self {
            clipboard: Clipboard::new().ok(),
            input,
        }
    }

    /// One Scroll action: [`SCROLL_NOTCHES`] notches on either backend.
    /// X11's wheel takes one event per notch; the portal sends one
    /// discrete notch per call, so it is called [`SCROLL_NOTCHES`] times.
    /// Additive for `sqyre-next-adapters` (the new tree's port is one
    /// Scroll action per call); the old tree's `scroll` is unchanged.
    pub fn scroll_action(&mut self, up: bool) -> Result<(), AutomationError> {
        match &self.input {
            LinuxInput::Portal { portal, .. } => {
                portal.ensure()?;
                (0..SCROLL_NOTCHES).try_for_each(|_| portal.scroll(up))
            }
            LinuxInput::X11(x11) => (0..SCROLL_NOTCHES).try_for_each(|_| x11.wheel(up)),
        }
    }
}

impl AutomationBackend for OsAutomation {
    fn milli_sleep(&mut self, ms: i32) {
        desktop::milli_sleep(ms);
    }

    fn move_to(&mut self, x: i32, y: i32, opts: MoveOptions) {
        let Some(portal) = portal_of(&self.input) else {
            move_mouse_x11(x11_of(&self.input).as_ref(), x, y, opts);
            return;
        };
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
                .or_else(|| x11_of(&self.input).pointer());
            move_mouse_portal(portal.as_ref(), start, x, y, opts);
        } else if let Err(e) = portal.move_pointer(x, y) {
            portal.note(&format!("input move: {e}"));
        }
    }

    fn cursor_position(&mut self) -> Option<(i32, i32)> {
        match portal_of(&self.input) {
            Some(portal) => portal.cursor_pos().or_else(|| portal.last_pos()),
            None => x11_of(&self.input).pointer(),
        }
    }

    fn click(&mut self, button: MouseButton, down: bool) -> Result<(), AutomationError> {
        send_button(&self.input, button, down)?;
        desktop::note_button(button, down);
        Ok(())
    }

    fn scroll(&mut self, up: bool) -> Result<(), AutomationError> {
        match &self.input {
            LinuxInput::Portal { portal, .. } => {
                portal.ensure()?;
                portal.scroll(up)
            }
            LinuxInput::X11(x11) => (0..SCROLL_NOTCHES).try_for_each(|_| x11.wheel(up)),
        }
    }

    fn key_down(&mut self, key: Key) -> Result<(), AutomationError> {
        desktop::key_down(key, || send_key(&self.input, key, true))
    }

    fn key_up(&mut self, key: Key) -> Result<(), AutomationError> {
        desktop::key_up(key, || send_key(&self.input, key, false))
    }

    /// On Wayland a letter or digit the key vocabulary spells is pressed
    /// through the portal (with Shift for a capital); anything else (`!`,
    /// `é`) is typed over XWayland, which only reaches X11 windows.
    fn type_char(&mut self, ch: char) -> Result<(), AutomationError> {
        if let Some(portal) = portal_of(&self.input) {
            if let Some(key) = Key::try_parse(&ch.to_ascii_lowercase().to_string()) {
                if portal.ensure().is_ok() {
                    return portal_type(portal.as_ref(), key, ch.is_ascii_uppercase())
                        .map_err(|e| AutomationError::Message(format!("type {ch:?}: {e}")));
                }
            }
        }
        x11_of(&self.input).type_char(ch)
    }

    fn write_clipboard(&mut self, s: &str) -> Result<(), AutomationError> {
        desktop::write_clipboard(&mut self.clipboard, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a fake provider was asked to do, in order.
    #[derive(Debug, Clone, PartialEq)]
    enum Sent {
        Key(u32, bool),
        Button(MouseButton, bool),
        Wheel(bool),
        Move(i32, i32),
        Type(char),
        Scroll(bool),
    }

    #[derive(Default)]
    struct Recording(Mutex<Vec<Sent>>);

    impl Recording {
        fn push(&self, sent: Sent) -> Result<(), AutomationError> {
            self.0.lock().unwrap().push(sent);
            Ok(())
        }

        fn take(&self) -> Vec<Sent> {
            std::mem::take(&mut self.0.lock().unwrap())
        }
    }

    impl X11Input for Recording {
        fn key(&self, evdev: u32, down: bool) -> Result<(), AutomationError> {
            self.push(Sent::Key(evdev, down))
        }
        fn button(&self, button: MouseButton, down: bool) -> Result<(), AutomationError> {
            self.push(Sent::Button(button, down))
        }
        fn wheel(&self, up: bool) -> Result<(), AutomationError> {
            self.push(Sent::Wheel(up))
        }
        fn move_to(&self, x: i32, y: i32) -> Result<(), AutomationError> {
            self.push(Sent::Move(x, y))
        }
        fn pointer(&self) -> Option<(i32, i32)> {
            Some((0, 0))
        }
        fn type_char(&self, ch: char) -> Result<(), AutomationError> {
            self.push(Sent::Type(ch))
        }
    }

    impl PortalRemoteInput for Recording {
        fn ready(&self) -> bool {
            true
        }
        fn ensure(&self) -> Result<(), AutomationError> {
            Ok(())
        }
        fn last_pos(&self) -> Option<(i32, i32)> {
            None
        }
        fn move_pointer(&self, x: i32, y: i32) -> Result<(), AutomationError> {
            self.push(Sent::Move(x, y))
        }
        fn click(&self, button: MouseButton, down: bool) -> Result<(), AutomationError> {
            self.push(Sent::Button(button, down))
        }
        fn key(&self, evdev: u32, down: bool) -> Result<(), AutomationError> {
            self.push(Sent::Key(evdev, down))
        }
        fn scroll(&self, up: bool) -> Result<(), AutomationError> {
            self.push(Sent::Scroll(up))
        }
    }

    /// Keys go out by evdev code on X11.
    #[test]
    fn x11_keys_go_out_by_evdev_code() {
        let rec = Arc::new(Recording::default());
        let input = LinuxInput::X11(rec.clone());
        for key in [Key::PageUp, Key::Insert, Key::Num0, Key::Cmd, Key::RCtrl] {
            send_key(&input, key, true).unwrap();
            send_key(&input, key, false).unwrap();
        }
        let codes: Vec<_> = rec
            .take()
            .into_iter()
            .map(|s| match s {
                Sent::Key(code, down) => (code, down),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            codes,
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

    /// On X11 the mouse and text all go through XTest: a click, three
    /// wheel notches per scroll, a warp, and any character typed as is.
    #[test]
    fn x11_mouse_and_text_go_through_xtest() {
        let rec = Arc::new(Recording::default());
        let mut os = OsAutomation::new(LinuxInput::X11(rec.clone()));
        os.click(MouseButton::Right, true).unwrap();
        os.click(MouseButton::Right, false).unwrap();
        os.scroll(false).unwrap();
        os.move_to(-5, 40, MoveOptions::default());
        for ch in ['A', '!', 'é'] {
            os.type_char(ch).unwrap();
        }
        assert_eq!(
            rec.take(),
            [
                Sent::Button(MouseButton::Right, true),
                Sent::Button(MouseButton::Right, false),
                Sent::Wheel(false),
                Sent::Wheel(false),
                Sent::Wheel(false),
                Sent::Move(-5, 40),
                Sent::Type('A'),
                Sent::Type('!'),
                Sent::Type('é'),
            ]
        );
    }

    /// On Wayland letters go through the portal, a capital inside Shift;
    /// characters the key vocabulary cannot spell are typed over XWayland.
    #[test]
    fn wayland_types_letters_by_portal_and_the_rest_over_xwayland() {
        let portal = Arc::new(Recording::default());
        let xwayland = Arc::new(Recording::default());
        let mut os = OsAutomation::new(LinuxInput::Portal {
            portal: portal.clone(),
            xwayland: xwayland.clone(),
        });
        for ch in ['a', 'A', '!', 'é'] {
            os.type_char(ch).unwrap();
        }
        let (shift, a) = (
            sqyre_domain::evdev_code(Key::Shift),
            sqyre_domain::evdev_code(Key::A),
        );
        assert_eq!(
            portal.take(),
            [
                Sent::Key(a, true),
                Sent::Key(a, false),
                Sent::Key(shift, true),
                Sent::Key(a, true),
                Sent::Key(a, false),
                Sent::Key(shift, false),
            ]
        );
        assert_eq!(xwayland.take(), [Sent::Type('!'), Sent::Type('é')]);
    }

    /// One Scroll action turns three notches on either backend: three
    /// XTest wheel events on X11, three portal discretes on Wayland
    /// (`playback-input.md`).
    #[test]
    fn scroll_action_turns_three_notches_on_either_backend() {
        let rec = Arc::new(Recording::default());
        let mut os = OsAutomation::new(LinuxInput::X11(rec.clone()));
        os.scroll_action(true).unwrap();
        assert_eq!(
            rec.take(),
            [Sent::Wheel(true), Sent::Wheel(true), Sent::Wheel(true)]
        );

        let portal = Arc::new(Recording::default());
        let xwayland = Arc::new(Recording::default());
        let mut os = OsAutomation::new(LinuxInput::Portal {
            portal: portal.clone(),
            xwayland,
        });
        os.scroll_action(false).unwrap();
        assert_eq!(
            portal.take(),
            [
                Sent::Scroll(false),
                Sent::Scroll(false),
                Sent::Scroll(false)
            ]
        );
    }
}
