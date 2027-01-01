//! Global key, button and pointer watch over the X RECORD extension.
//!
//! RECORD copies every client's device events to a second connection without
//! grabbing anything, so other applications keep receiving their input. The
//! data connection is polled with a short timeout, so the watch returns soon
//! after `stop` is set.

use super::display::XDisplay;
use crate::linux::fd_poll::poll_readable_timeout;
use crate::CaptureError;
use sqyre_domain::{key_for_evdev_code, Key, MouseButton};
use std::cell::RefCell;
use std::os::fd::BorrowedFd;
use std::os::raw::{c_char, c_int};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use x11::xlib::{
    ButtonPress, ButtonRelease, False, KeyPress, KeyRelease, MotionNotify, XConnectionNumber,
    XFlush, XFree, XSync,
};
use x11::xrecord::{
    XRecordAllClients, XRecordAllocRange, XRecordContext, XRecordCreateContext,
    XRecordDisableContext, XRecordEnableContextAsync, XRecordFreeContext, XRecordFreeData,
    XRecordFromServer, XRecordInterceptData, XRecordProcessReplies, XRecordQueryVersion,
    XRecordRange8,
};

/// How long one wait on the data connection lasts before `stop` is checked again.
const STOP_POLL: Duration = Duration::from_millis(100);

/// X11 keycodes are evdev codes offset by 8 (see `sqyre_domain::native_keys`).
const X11_KEYCODE_OFFSET: u8 = 8;

/// One device event seen by [`watch_input`]; input Sqyre does not name is dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordedInput {
    Key {
        key: Key,
        pressed: bool,
    },
    Button {
        button: MouseButton,
        pressed: bool,
    },
    /// Pointer position in root pixels.
    Move {
        x: i32,
        y: i32,
    },
}

/// Why [`watch_input`] could not start or keep watching.
///
/// Not `Clone`/`Eq`: [`RecordError::Poll`] keeps its `io::Error` source.
#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    #[error(transparent)]
    Display(#[from] CaptureError),
    #[error("X server has no RECORD extension")]
    NoRecordExtension,
    #[error("X11 {0} failed")]
    Refused(&'static str),
    #[error("poll RECORD connection: {0}")]
    Poll(#[source] std::io::Error),
}

/// Deliver every key, button and pointer-motion event on the X server to
/// `on_input` until `stop` is set.
///
/// Blocks the calling thread. Fails when `$DISPLAY` cannot be opened or the
/// server lacks RECORD.
pub fn watch_input(
    stop: &AtomicBool,
    mut on_input: impl FnMut(RecordedInput),
) -> Result<(), RecordError> {
    // Closing off-thread keeps a hotkey `stop()` that joins this thread from
    // waiting on a slow `XCloseDisplay`.
    let control = XDisplay::open()?.closing_off_thread();
    let data = XDisplay::open()?.closing_off_thread();
    let context = RecordContext::create(&control)?;
    let pending: RefCell<Vec<RecordedInput>> = RefCell::new(Vec::new());
    // SAFETY: `data` and `context` are live; `pending` outlives every
    // `XRecordProcessReplies` call below, which is the only place Xlib runs
    // `intercept` with this closure pointer.
    let enabled = unsafe {
        XRecordEnableContextAsync(
            data.as_ptr(),
            context.id,
            Some(intercept),
            (&pending as *const RefCell<Vec<RecordedInput>>)
                .cast_mut()
                .cast::<c_char>(),
        )
    };
    if enabled == 0 {
        return Err(RecordError::Refused("XRecordEnableContextAsync"));
    }
    // SAFETY: `data` is a live connection.
    let raw_fd = unsafe { XConnectionNumber(data.as_ptr()) };
    // SAFETY: the connection's socket stays open until `data` drops, after
    // this borrow's last use.
    let fd = unsafe { BorrowedFd::borrow_raw(raw_fd) };
    while !stop.load(Ordering::SeqCst) {
        poll_readable_timeout(fd, STOP_POLL).map_err(RecordError::Poll)?;
        // Also runs on timeout: Xlib may already hold replies read with an
        // earlier batch, which the socket no longer reports as readable.
        // SAFETY: `data` is live and has the context enabled above.
        unsafe { XRecordProcessReplies(data.as_ptr()) };
        let batch = std::mem::take(&mut *pending.borrow_mut());
        for input in batch {
            on_input(input);
        }
    }
    Ok(())
}

/// A RECORD context on the control connection, disabled and freed on drop.
struct RecordContext<'a> {
    control: &'a XDisplay,
    id: XRecordContext,
}

impl<'a> RecordContext<'a> {
    /// Context recording device events (key, button, motion) from all clients.
    fn create(control: &'a XDisplay) -> Result<Self, RecordError> {
        let (mut major, mut minor) = (0, 0);
        // SAFETY: `control` is live; the out-params are stack locals.
        if unsafe { XRecordQueryVersion(control.as_ptr(), &mut major, &mut minor) } == 0 {
            return Err(RecordError::NoRecordExtension);
        }
        // SAFETY: plain allocation; null-checked below and freed with `XFree`.
        let range = unsafe { XRecordAllocRange() };
        if range.is_null() {
            return Err(RecordError::Refused("XRecordAllocRange"));
        }
        let mut clients = XRecordAllClients;
        let mut ranges = range;
        // SAFETY: `range` is a zeroed XRecordRange from Xlib; the client and
        // range arrays each hold exactly the one element passed as their count.
        let id = unsafe {
            (*range).device_events = XRecordRange8 {
                first: KeyPress as u8,
                last: MotionNotify as u8,
            };
            let id = XRecordCreateContext(control.as_ptr(), 0, &mut clients, 1, &mut ranges, 1);
            XFree(range.cast());
            id
        };
        if id == 0 {
            return Err(RecordError::Refused("XRecordCreateContext"));
        }
        // SAFETY: `control` is live. Waits for the context to exist on the
        // server before the data connection enables it.
        unsafe { XSync(control.as_ptr(), False) };
        Ok(Self { control, id })
    }
}

impl Drop for RecordContext<'_> {
    fn drop(&mut self) {
        // SAFETY: `self.control` is live (it outlives `self`) and created `self.id`.
        unsafe {
            XRecordDisableContext(self.control.as_ptr(), self.id);
            XRecordFreeContext(self.control.as_ptr(), self.id);
            XFlush(self.control.as_ptr());
        }
    }
}

/// Xlib's RECORD callback: queue the decoded event and free the record.
///
/// Runs inside `XRecordProcessReplies` on the watch thread. It only decodes
/// and queues, and cannot panic; `watch_input` runs callers' code after Xlib
/// returns.
///
/// # Safety
///
/// `closure` must point to a live `RefCell<Vec<RecordedInput>>`, and `record`
/// must be a record Xlib hands over, not yet freed.
unsafe extern "C" fn intercept(closure: *mut c_char, record: *mut XRecordInterceptData) {
    // SAFETY: `closure` is the `&RefCell` `watch_input` passed, alive while it
    // processes replies; nothing else borrows it during that call.
    let pending = unsafe { &*closure.cast_const().cast::<RefCell<Vec<RecordedInput>>>() };
    // SAFETY: Xlib hands over a valid record, owned here until freed below.
    let datum = unsafe { &*record };
    if datum.category == XRecordFromServer && !datum.data.is_null() {
        // `data_len` counts 4-byte units.
        let len = usize::try_from(datum.data_len)
            .unwrap_or(0)
            .saturating_mul(4);
        // SAFETY: Xlib's buffer holds `data_len * 4` bytes until `XRecordFreeData`.
        let bytes = unsafe { std::slice::from_raw_parts(datum.data, len) };
        // `watch_input` only borrows `pending` between `XRecordProcessReplies`
        // calls, so the borrow is always free here.
        if let (Some(input), Ok(mut queue)) = (decode_device_event(bytes), pending.try_borrow_mut())
        {
            queue.push(input);
        }
    }
    // SAFETY: freed exactly once, after its last use.
    unsafe { XRecordFreeData(record) };
}

/// Decode one wire `xEvent` (core protocol layout, client byte order).
fn decode_device_event(event: &[u8]) -> Option<RecordedInput> {
    let kind = c_int::from(*event.first()?);
    let detail = *event.get(1)?;
    if kind == KeyPress || kind == KeyRelease {
        Some(RecordedInput::Key {
            key: key_for_evdev_code(u32::from(detail.checked_sub(X11_KEYCODE_OFFSET)?))?,
            pressed: kind == KeyPress,
        })
    } else if kind == ButtonPress || kind == ButtonRelease {
        Some(RecordedInput::Button {
            button: core_button(detail)?,
            pressed: kind == ButtonPress,
        })
    } else if kind == MotionNotify {
        Some(RecordedInput::Move {
            x: wire_i16(event, ROOT_X_OFFSET)?.into(),
            y: wire_i16(event, ROOT_Y_OFFSET)?.into(),
        })
    } else {
        None
    }
}

/// `rootX` / `rootY` in the core key/button/motion event layout.
const ROOT_X_OFFSET: usize = 20;
const ROOT_Y_OFFSET: usize = 22;

fn wire_i16(event: &[u8], offset: usize) -> Option<i16> {
    Some(i16::from_ne_bytes(
        event.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

/// Core pointer buttons 1–3 and the side buttons 8–9; 4–7 are wheel steps.
fn core_button(detail: u8) -> Option<MouseButton> {
    match detail {
        1 => Some(MouseButton::Left),
        2 => Some(MouseButton::Middle),
        3 => Some(MouseButton::Right),
        8 => Some(MouseButton::Mouse4),
        9 => Some(MouseButton::Mouse5),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::evdev_code;
    use x11::xlib::Expose;

    fn wire_event(kind: c_int, detail: u8, root: (i16, i16)) -> [u8; 32] {
        let mut event = [0u8; 32];
        event[0] = kind as u8;
        event[1] = detail;
        event[ROOT_X_OFFSET..ROOT_X_OFFSET + 2].copy_from_slice(&root.0.to_ne_bytes());
        event[ROOT_Y_OFFSET..ROOT_Y_OFFSET + 2].copy_from_slice(&root.1.to_ne_bytes());
        event
    }

    fn keycode(key: Key) -> u8 {
        u8::try_from(evdev_code(key)).expect("evdev code fits a keycode") + X11_KEYCODE_OFFSET
    }

    #[test]
    fn right_ctrl_is_its_own_key() {
        for (key, name) in [(Key::Ctrl, "ctrl"), (Key::RCtrl, "rctrl")] {
            let got = decode_device_event(&wire_event(KeyPress, keycode(key), (0, 0)));
            assert_eq!(got, Some(RecordedInput::Key { key, pressed: true }));
            assert_eq!(key.as_str(), name);
        }
    }

    #[test]
    fn keycodes_come_from_the_evdev_table() {
        for key in [
            Key::Esc,
            Key::A,
            Key::F12,
            Key::Enter,
            Key::NumEnter,
            Key::Num0,
            Key::RAlt,
        ] {
            assert_eq!(
                decode_device_event(&wire_event(KeyRelease, keycode(key), (0, 0))),
                Some(RecordedInput::Key {
                    key,
                    pressed: false
                }),
                "{key:?}"
            );
        }
    }

    #[test]
    fn keycodes_below_the_offset_are_dropped() {
        assert_eq!(decode_device_event(&wire_event(KeyPress, 3, (0, 0))), None);
    }

    #[test]
    fn buttons_map_and_wheel_is_dropped() {
        assert_eq!(
            decode_device_event(&wire_event(ButtonPress, 3, (0, 0))),
            Some(RecordedInput::Button {
                button: MouseButton::Right,
                pressed: true
            })
        );
        assert_eq!(
            decode_device_event(&wire_event(ButtonRelease, 1, (0, 0))),
            Some(RecordedInput::Button {
                button: MouseButton::Left,
                pressed: false
            })
        );
        assert_eq!(
            decode_device_event(&wire_event(ButtonPress, 4, (0, 0))),
            None
        );
        assert_eq!(
            decode_device_event(&wire_event(ButtonPress, 8, (0, 0))),
            Some(RecordedInput::Button {
                button: MouseButton::Mouse4,
                pressed: true
            })
        );
        assert_eq!(
            decode_device_event(&wire_event(ButtonRelease, 9, (0, 0))),
            Some(RecordedInput::Button {
                button: MouseButton::Mouse5,
                pressed: false
            })
        );
    }

    #[test]
    fn motion_carries_root_coordinates() {
        assert_eq!(
            decode_device_event(&wire_event(MotionNotify, 0, (1920, -5))),
            Some(RecordedInput::Move { x: 1920, y: -5 })
        );
    }

    #[test]
    fn short_or_unknown_events_are_dropped() {
        assert_eq!(decode_device_event(&[]), None);
        assert_eq!(decode_device_event(&[MotionNotify as u8, 0]), None);
        assert_eq!(decode_device_event(&wire_event(Expose, 0, (0, 0))), None);
    }

    #[test]
    #[ignore = "requires an X server that applies XTest input; `make x11-test` runs it under Xvfb"]
    fn watch_sees_xtest_input_and_stops() {
        use std::sync::mpsc;
        use std::sync::Arc;
        use std::time::Instant;
        use x11::xlib::True;
        use x11::xtest::{XTestFakeKeyEvent, XTestFakeMotionEvent};

        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let watch = std::thread::spawn({
            let stop = Arc::clone(&stop);
            move || {
                watch_input(&stop, |input| {
                    // The receiver outlives the watch; a send can only fail after the asserts.
                    let _ = tx.send(input);
                })
            }
        });
        // Let the RECORD context come up before faking input.
        std::thread::sleep(Duration::from_millis(300));

        let fake = XDisplay::open().expect("open display");
        let (x, y) = fake.pointer().expect("pointer on screen");
        let shift = u32::from(keycode(Key::Shift));
        // SAFETY: `fake` is live. The server drops a motion that does not
        // move, so nudge one pixel and return; Shift alone types nothing.
        // `XSync` makes sure the fake input reached the server.
        unsafe {
            let screen = fake.default_screen();
            XTestFakeMotionEvent(fake.as_ptr(), screen, x + 1, y, 0);
            XTestFakeMotionEvent(fake.as_ptr(), screen, x, y, 0);
            XTestFakeKeyEvent(fake.as_ptr(), shift, True, 0);
            XTestFakeKeyEvent(fake.as_ptr(), shift, False, 0);
            XSync(fake.as_ptr(), False);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let seen: Vec<RecordedInput> = std::iter::from_fn(|| {
            rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .ok()
        })
        .take_while(|input| {
            *input
                != RecordedInput::Key {
                    key: Key::Shift,
                    pressed: false,
                }
        })
        .collect();

        stop.store(true, Ordering::SeqCst);
        let stopped_at = Instant::now();
        let watched = watch.join().expect("watch thread");
        let stop_took = stopped_at.elapsed();
        watched.expect("watch ok");
        assert!(
            seen.contains(&RecordedInput::Move { x: x + 1, y }),
            "{seen:?}"
        );
        assert!(
            seen.contains(&RecordedInput::Key {
                key: Key::Shift,
                pressed: true
            }),
            "{seen:?}"
        );
        assert!(
            stop_took < Duration::from_secs(1),
            "stop took {stop_took:?}"
        );
    }
}
