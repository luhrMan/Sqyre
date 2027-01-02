//! [`crate::linux::X11Input`] over XTest on one registered connection.

use super::display::XDisplay;
use crate::linux::seam::input_error;
use crate::linux::X11Input;
use crate::AutomationError;
use parking_lot::Mutex;
use sqyre_domain::MouseButton;
use sqyre_ports::InputError;
use x11::xlib::{
    CurrentTime, Display, False, XChangeKeyboardMapping, XDisplayKeycodes, XFlush, XFree,
    XGetKeyboardMapping, XKeysymToKeycode, XSync,
};
use x11::xtest::{XTestFakeButtonEvent, XTestFakeKeyEvent, XTestFakeMotionEvent};

/// X keycodes are evdev codes plus 8 (evdev/libinput X servers and XWayland).
const EVDEV_TO_X_KEYCODE: u32 = 8;
const XK_SHIFT_L: u64 = 0xffe1;
const NO_SYMBOL: u64 = 0;

/// Opened on first use and kept for the life of the process.
static DISPLAY: Mutex<Option<XDisplay>> = Mutex::new(None);

/// Run `f` on the process-wide XTest connection, opening it if needed.
fn with_display<R>(
    f: impl FnOnce(&XDisplay) -> Result<R, AutomationError>,
) -> Result<R, AutomationError> {
    let mut slot = DISPLAY.lock();
    let display = match slot.as_ref() {
        Some(d) => d,
        None => slot.insert(XDisplay::open().map_err(AutomationError::XDisplay)?),
    };
    // The lock is held for the whole call, so no other call uses the
    // connection concurrently.
    f(display)
}

/// `sent == 0` means the server refused the fake event.
fn refused(what: &str, sent: i32) -> Result<(), AutomationError> {
    if sent == 0 {
        Err(AutomationError::Message(format!(
            "XTest refused {what} (is the XTEST extension missing?)"
        )))
    } else {
        Ok(())
    }
}

/// Fake one key event and flush it.
///
/// # Safety
/// `display` must be a live connection no other thread is using.
unsafe fn fake_key(display: *mut Display, keycode: u32, down: bool) -> Result<(), AutomationError> {
    // SAFETY: the caller's contract.
    let sent = unsafe {
        let sent = XTestFakeKeyEvent(display, keycode, i32::from(down), CurrentTime);
        XFlush(display);
        sent
    };
    refused(&format!("keycode {keycode}"), sent)
}

/// The core protocol's button number for `button`.
fn button_number(button: MouseButton) -> u32 {
    match button {
        MouseButton::Left => 1,
        MouseButton::Middle => 2,
        MouseButton::Right => 3,
        MouseButton::Mouse4 => 8,
        MouseButton::Mouse5 => 9,
    }
}

/// The X keysym that types `ch`: Latin-1 keysyms equal the code point,
/// everything else is `0x0100_0000 + code point`; newline and tab are the
/// Return and Tab keys.
fn char_keysym(ch: char) -> u64 {
    match ch {
        '\n' | '\r' => 0xff0d,
        '\t' => 0xff09,
        ' '..='~' | '\u{a0}'..='\u{ff}' => u64::from(ch),
        _ => 0x0100_0000 + u64::from(ch),
    }
}

/// How to press a keysym on the current keyboard map.
#[derive(Debug, PartialEq, Eq)]
enum Press {
    /// The layout has it: this keycode, with Shift when it is the shifted symbol.
    Mapped { keycode: u8, shift: bool },
    /// The layout lacks it: bind it to this spare keycode for the press.
    Spare(u8),
}

/// Find `keysym` unshifted or shifted in `map` (`per` symbols per keycode,
/// starting at `min`), else the first keycode with no symbols at all.
fn plan_press(map: &[u64], per: usize, min: u8, keysym: u64) -> Option<Press> {
    let rows = map.chunks(per.max(1));
    let keycode = |i: usize| min.checked_add(u8::try_from(i).ok()?);
    for (i, row) in rows.clone().enumerate() {
        if let Some(level) = row.iter().take(2).position(|&s| s == keysym) {
            return Some(Press::Mapped {
                keycode: keycode(i)?,
                shift: level == 1,
            });
        }
    }
    rows.enumerate()
        .find(|(_, row)| row.iter().all(|&s| s == NO_SYMBOL))
        .and_then(|(i, _)| keycode(i).map(Press::Spare))
}

/// The keyboard map: its symbols, symbols per keycode, and first keycode.
///
/// # Safety
/// `display` must be a live connection no other thread is using.
unsafe fn keyboard_map(display: *mut Display) -> Option<(Vec<u64>, usize, u8)> {
    let (mut min, mut max, mut per) = (0, 0, 0);
    // SAFETY: the caller's contract; out-params are stack locals, and the
    // returned array holds `(max - min + 1) * per` symbols until `XFree`.
    unsafe {
        XDisplayKeycodes(display, &mut min, &mut max);
        let count = max - min + 1;
        let raw = XGetKeyboardMapping(display, u8::try_from(min).ok()?, count, &mut per);
        if raw.is_null() {
            return None;
        }
        let len = usize::try_from(count * per).ok()?;
        let map = std::slice::from_raw_parts(raw, len).to_vec();
        XFree(raw.cast());
        Some((map, usize::try_from(per).ok()?, u8::try_from(min).ok()?))
    }
}

/// Bind `keysym` (both levels) to `keycode`, or clear it with [`NO_SYMBOL`].
///
/// # Safety
/// `display` must be a live connection no other thread is using.
unsafe fn bind(display: *mut Display, keycode: u8, keysym: u64) {
    let mut syms = [keysym, keysym];
    // SAFETY: the caller's contract; `syms` holds one keycode's two symbols.
    unsafe {
        XChangeKeyboardMapping(display, i32::from(keycode), 2, syms.as_mut_ptr(), 1);
        XSync(display, False);
    }
}

/// Process-wide XTest input used by `OsAutomation` on X11 and for XWayland
/// text on Wayland.
pub struct XTestInput;

impl X11Input for XTestInput {
    fn key(&self, evdev: u32, down: bool) -> Result<(), InputError> {
        // SAFETY: `with_display` hands over a live, locked connection.
        with_display(|d| unsafe { fake_key(d.as_ptr(), evdev + EVDEV_TO_X_KEYCODE, down) })
            .map_err(|e| input_error("press a key", e))
    }

    fn button(&self, button: MouseButton, down: bool) -> Result<(), InputError> {
        let number = button_number(button);
        with_display(|d| {
            let d = d.as_ptr();
            // SAFETY: `with_display` hands over a live, locked connection.
            let sent = unsafe {
                let sent = XTestFakeButtonEvent(d, number, i32::from(down), CurrentTime);
                XFlush(d);
                sent
            };
            refused(&format!("button {number}"), sent)
        })
        .map_err(|e| input_error("press a mouse button", e))
    }

    fn wheel(&self, up: bool) -> Result<(), InputError> {
        let number = if up { 4 } else { 5 };
        with_display(|d| {
            let d = d.as_ptr();
            for down in [1, 0] {
                // SAFETY: `with_display` hands over a live, locked connection.
                let sent = unsafe { XTestFakeButtonEvent(d, number, down, CurrentTime) };
                refused(&format!("wheel button {number}"), sent)?;
            }
            // SAFETY: as above.
            unsafe { XFlush(d) };
            Ok(())
        })
        .map_err(|e| input_error("scroll", e))
    }

    fn move_to(&self, x: i32, y: i32) -> Result<(), InputError> {
        with_display(|d| {
            let d = d.as_ptr();
            // SAFETY: `with_display` hands over a live, locked connection;
            // screen -1 is the pointer's current screen.
            let sent = unsafe {
                let sent = XTestFakeMotionEvent(d, -1, x, y, CurrentTime);
                XFlush(d);
                sent
            };
            refused(&format!("motion to {x},{y}"), sent)
        })
        .map_err(|e| input_error("move the pointer", e))
    }

    fn pointer(&self) -> Option<(i32, i32)> {
        with_display(|d| Ok(d.pointer())).ok().flatten()
    }

    fn type_char(&self, ch: char) -> Result<(), InputError> {
        let keysym = char_keysym(ch);
        with_display(|d| {
            let d = d.as_ptr();
            // SAFETY: `with_display` hands over a live, locked connection for
            // every call below.
            unsafe {
                let direct = XKeysymToKeycode(d, keysym);
                let plan = match keyboard_map(d) {
                    Some((map, per, min)) => plan_press(&map, per, min, keysym),
                    None if direct != 0 => Some(Press::Mapped {
                        keycode: direct,
                        shift: false,
                    }),
                    None => None,
                };
                match plan {
                    Some(Press::Mapped { keycode, shift }) => {
                        let shift_key = u32::from(XKeysymToKeycode(d, XK_SHIFT_L));
                        let shift = shift && shift_key != 0;
                        if shift {
                            fake_key(d, shift_key, true)?;
                        }
                        let typed = fake_key(d, u32::from(keycode), true)
                            .and_then(|()| fake_key(d, u32::from(keycode), false));
                        if shift {
                            fake_key(d, shift_key, false)?;
                        }
                        typed
                    }
                    Some(Press::Spare(keycode)) => {
                        bind(d, keycode, keysym);
                        let typed = fake_key(d, u32::from(keycode), true)
                            .and_then(|()| fake_key(d, u32::from(keycode), false));
                        XSync(d, False);
                        bind(d, keycode, NO_SYMBOL);
                        typed
                    }
                    None => Err(AutomationError::Message(format!(
                        "type {ch:?}: no keycode free to bind it to"
                    ))),
                }
            }
        })
        .map_err(|e| input_error("type", e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_map_to_their_keysyms() {
        assert_eq!(char_keysym('a'), 0x61);
        assert_eq!(char_keysym('!'), 0x21);
        assert_eq!(char_keysym('é'), 0xe9);
        assert_eq!(char_keysym('€'), 0x0100_20ac);
        assert_eq!(char_keysym('\n'), 0xff0d);
        assert_eq!(char_keysym('\t'), 0xff09);
    }

    /// A US-like map from keycode 8, two symbols per keycode: `a`/`A` at 38,
    /// `1`/`!` at 10, an empty keycode at 9 and `é` only at level 3 of 11.
    fn map() -> Vec<u64> {
        let mut map = vec![NO_SYMBOL; 4 * 40];
        let mut put = |keycode: usize, syms: [u64; 4]| {
            map[(keycode - 8) * 4..(keycode - 8) * 4 + 4].copy_from_slice(&syms);
        };
        put(8, [0xff1b, 0, 0, 0]);
        put(10, [0x31, 0x21, 0, 0]);
        put(11, [0x32, 0x40, 0xe9, 0]);
        put(38, [0x61, 0x41, 0, 0]);
        map
    }

    /// The layout's own keys are pressed directly, Shift for the upper
    /// symbol; a symbol only reachable through AltGr, or not on the layout,
    /// goes to the first empty keycode.
    #[test]
    fn a_char_is_pressed_on_its_key_or_bound_to_a_spare_one() {
        let map = map();
        let plan = |ch| plan_press(&map, 4, 8, char_keysym(ch));
        assert_eq!(
            plan('a'),
            Some(Press::Mapped {
                keycode: 38,
                shift: false
            })
        );
        assert_eq!(
            plan('A'),
            Some(Press::Mapped {
                keycode: 38,
                shift: true
            })
        );
        assert_eq!(
            plan('!'),
            Some(Press::Mapped {
                keycode: 10,
                shift: true
            })
        );
        assert_eq!(plan('é'), Some(Press::Spare(9)));
        assert_eq!(plan('€'), Some(Press::Spare(9)));
        let full = vec![0x61; 4 * 40];
        assert_eq!(plan_press(&full, 4, 8, char_keysym('€')), None);
    }
}
