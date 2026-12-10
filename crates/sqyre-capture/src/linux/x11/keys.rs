//! [`sqyre_ports::X11KeyInput`] over XTest on one registered connection.

use super::display::XDisplay;
use parking_lot::Mutex;
use sqyre_ports::{AutomationError, X11KeyInput};
use x11::xlib::{CurrentTime, XFlush};
use x11::xtest::XTestFakeKeyEvent;

/// X keycodes are evdev codes plus 8 (evdev/libinput X servers and XWayland).
const EVDEV_TO_X_KEYCODE: u32 = 8;

/// Opened on the first key and kept for the life of the process.
static DISPLAY: Mutex<Option<XDisplay>> = Mutex::new(None);

/// Process-wide XTest keyboard used by `OsAutomation` on X11.
pub struct XTestKeys;

impl X11KeyInput for XTestKeys {
    fn key(&self, evdev: u32, down: bool) -> Result<(), AutomationError> {
        let mut slot = DISPLAY.lock();
        let display = match slot.as_ref() {
            Some(d) => d,
            None => slot.insert(XDisplay::open().map_err(AutomationError::XDisplay)?),
        };
        let keycode = evdev + EVDEV_TO_X_KEYCODE;
        // SAFETY: `display` is a live connection guarded by `DISPLAY`'s lock, so
        // no other call uses it concurrently.
        let sent = unsafe {
            let sent = XTestFakeKeyEvent(display.as_ptr(), keycode, i32::from(down), CurrentTime);
            XFlush(display.as_ptr());
            sent
        };
        if sent == 0 {
            return Err(AutomationError::Message(format!(
                "XTest refused keycode {keycode} (is the XTEST extension missing?)"
            )));
        }
        Ok(())
    }
}
