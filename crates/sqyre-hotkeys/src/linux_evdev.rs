//! Wayland global input via evdev **without** `EVIOCGRAB`.
//!
//! An exclusive grab of every `/dev/input` node, replayed through uinput, stalls
//! the pointer for seconds on start/stop, and portal dialogs ignore the synthetic
//! clicks (so ScreenCast Share does nothing).

use sqyre_bridges::HookEvent;
use sqyre_domain::MouseButton;
use std::collections::HashMap;
use std::fs::{read_dir, File};
use std::io::ErrorKind;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::io::{AsRawFd, RawFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const DEV_PATH: &str = "/dev/input";
const EPOLL_TIMEOUT_MS: i32 = 100;

/// One watched input device.
trait Source: AsRawFd {
    /// The next event waiting, `None` once there is none. An error means
    /// that the device is gone.
    fn next(&mut self) -> std::io::Result<Option<HookEvent>>;
}

struct EvdevSource(evdev_rs::Device);

impl AsRawFd for EvdevSource {
    fn as_raw_fd(&self) -> RawFd {
        self.0.file().as_raw_fd()
    }
}

impl Source for EvdevSource {
    fn next(&mut self) -> std::io::Result<Option<HookEvent>> {
        while self.0.has_event_pending() {
            match self.0.next_event(evdev_rs::ReadFlag::NORMAL) {
                Ok((_, ev)) => {
                    if let Some(event) = convert_event(&ev) {
                        return Ok(Some(event));
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                    break
                }
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }
}

/// A device under watch, and the releases it still owes for what is held
/// down on it.
struct Watched<S> {
    source: S,
    owed: Vec<HookEvent>,
}

impl<S: Source> Watched<S> {
    /// Hand on every event waiting.
    fn drain(&mut self, on_event: &mut impl FnMut(HookEvent)) -> std::io::Result<()> {
        while let Some(event) = self.source.next()? {
            if let Some((release, pressed)) = release_of(&event) {
                self.owed.retain(|owed| *owed != release);
                if pressed {
                    self.owed.push(release);
                }
            }
            on_event(event);
        }
        Ok(())
    }
}

/// The event that lets go of what `event` presses or releases, and whether
/// it presses it.
fn release_of(event: &HookEvent) -> Option<(HookEvent, bool)> {
    match event {
        HookEvent::Key { key, pressed } => Some((
            HookEvent::Key {
                key: *key,
                pressed: false,
            },
            *pressed,
        )),
        HookEvent::Button {
            button, pressed, ..
        } => Some((
            HookEvent::Button {
                button: *button,
                pressed: false,
                at: None,
            },
            *pressed,
        )),
        _ => None,
    }
}

/// An epoll instance, closed on drop.
struct Epoll(RawFd);

impl Drop for Epoll {
    fn drop(&mut self) {
        let _ = epoll::close(self.0);
    }
}

pub fn watch_events(
    stop: Arc<AtomicBool>,
    on_event: impl FnMut(HookEvent),
) -> Result<(), crate::HotkeyError> {
    let files =
        device_files().map_err(|e| crate::HotkeyError::Install(format!("list {DEV_PATH}: {e}")))?;
    if files.is_empty() {
        return Err(crate::HotkeyError::Install(format!(
            "no usable devices in {DEV_PATH}"
        )));
    }
    let devices = files.into_iter().filter_map(|file| {
        let device = evdev_rs::Device::new_from_file(file).ok()?;
        Some(EvdevSource(device))
    });
    watch_sources(devices, &stop, on_event)
}

/// Hand on the events of `sources` until `stop`. A device that goes away is
/// let go of; it is an error when none is left.
fn watch_sources<S: Source>(
    sources: impl Iterator<Item = S>,
    stop: &AtomicBool,
    mut on_event: impl FnMut(HookEvent),
) -> Result<(), crate::HotkeyError> {
    let epoll = epoll::create(true)
        .map(Epoll)
        .map_err(|e| crate::HotkeyError::Install(format!("epoll create: {e}")))?;
    let mut devices: HashMap<u64, Watched<S>> = HashMap::new();
    for (id, source) in (0..).zip(sources) {
        let event = epoll::Event::new(epoll::Events::EPOLLIN, id);
        let add = epoll::ControlOptions::EPOLL_CTL_ADD;
        if epoll::ctl(epoll.0, add, source.as_raw_fd(), event).is_ok() {
            let owed = Vec::new();
            devices.insert(id, Watched { source, owed });
        }
    }
    if devices.is_empty() {
        return Err(crate::HotkeyError::Install(
            "could not open any evdev devices".into(),
        ));
    }

    let mut buf = [epoll::Event::new(epoll::Events::empty(), 0); 8];
    while !stop.load(Ordering::SeqCst) {
        let n = match epoll::wait(epoll.0, EPOLL_TIMEOUT_MS, &mut buf) {
            Ok(n) => n,
            // A signal, as when the process is paused and continued.
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(crate::HotkeyError::Watch(e)),
        };
        for event in &buf[..n] {
            let id = event.data;
            let Some(device) = devices.get_mut(&id) else {
                continue;
            };
            let read = device.drain(&mut on_event);
            // An unplugged device reads as ready for good: left in, it would
            // end every wait at once.
            let gone = (epoll::Events::EPOLLHUP | epoll::Events::EPOLLERR).bits();
            if read.is_ok() && event.events & gone == 0 {
                continue;
            }
            if let Some(device) = devices.remove(&id) {
                let fd = device.source.as_raw_fd();
                let _ = epoll::ctl(epoll.0, epoll::ControlOptions::EPOLL_CTL_DEL, fd, *event);
                device.owed.into_iter().for_each(&mut on_event);
            }
        }
        if devices.is_empty() {
            return Err(crate::HotkeyError::NoDevicesLeft);
        }
    }
    Ok(())
}

/// True when at least one `/dev/input` event node opens (group membership **or** seat ACL).
pub fn can_open_devices() -> bool {
    matches!(device_files(), Ok(files) if !files.is_empty())
}

fn device_files() -> std::io::Result<Vec<File>> {
    let mut out = Vec::new();
    for entry in read_dir(DEV_PATH)? {
        let entry = entry?;
        if !entry.file_type()?.is_char_device() {
            continue;
        }
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name == "mice" || name.starts_with("mouse") || name.starts_with("js") {
            continue;
        }
        if let Ok(file) = File::open(&path) {
            out.push(file);
        }
    }
    Ok(out)
}

/// Keys, buttons and raw motion, which is counts of the mouse's own, not
/// desktop pixels.
fn convert_event(event: &evdev_rs::InputEvent) -> Option<HookEvent> {
    use evdev_rs::enums::{EventCode, EV_REL};

    match &event.event_code {
        EventCode::EV_KEY(key) => {
            let pressed = event.value != 0;
            if let Some(button) = mouse_button(key) {
                return Some(HookEvent::Button {
                    button,
                    pressed,
                    at: None,
                });
            }
            let key = sqyre_domain::key_for_evdev_code(*key as u32)?;
            Some(HookEvent::Key { key, pressed })
        }
        EventCode::EV_REL(EV_REL::REL_X) => Some(HookEvent::Nudge {
            dx: event.value,
            dy: 0,
        }),
        EventCode::EV_REL(EV_REL::REL_Y) => Some(HookEvent::Nudge {
            dx: 0,
            dy: event.value,
        }),
        _ => None,
    }
}

fn mouse_button(key: &evdev_rs::enums::EV_KEY) -> Option<MouseButton> {
    use evdev_rs::enums::EV_KEY;
    match key {
        EV_KEY::BTN_LEFT => Some(MouseButton::Left),
        EV_KEY::BTN_RIGHT => Some(MouseButton::Right),
        EV_KEY::BTN_MIDDLE => Some(MouseButton::Middle),
        EV_KEY::BTN_SIDE | EV_KEY::BTN_BACK => Some(MouseButton::Mouse4),
        EV_KEY::BTN_EXTRA | EV_KEY::BTN_FORWARD => Some(MouseButton::Mouse5),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evdev_rs::enums::{EventCode, EV_KEY};
    use evdev_rs::{InputEvent, TimeVal};
    use sqyre_domain::Key;

    fn convert(code: EV_KEY, value: i32) -> Option<HookEvent> {
        let code = EventCode::EV_KEY(code);
        let ev = InputEvent::new(&TimeVal::new(0, 0), &code, value);
        convert_event(&ev)
    }

    #[test]
    fn maps_escape_and_left_click() {
        assert_eq!(
            convert(EV_KEY::KEY_ESC, 1),
            Some(HookEvent::Key {
                key: Key::Esc,
                pressed: true
            })
        );
        assert_eq!(
            convert(EV_KEY::BTN_LEFT, 0),
            Some(HookEvent::Button {
                button: MouseButton::Left,
                pressed: false,
                at: None
            })
        );
        assert_eq!(
            convert(EV_KEY::BTN_SIDE, 1),
            Some(HookEvent::Button {
                button: MouseButton::Mouse4,
                pressed: true,
                at: None
            })
        );
        assert_eq!(
            convert(EV_KEY::BTN_EXTRA, 1),
            Some(HookEvent::Button {
                button: MouseButton::Mouse5,
                pressed: true,
                at: None
            })
        );
    }

    #[test]
    fn key_codes_come_from_the_domain_table() {
        for (code, key) in [
            (EV_KEY::KEY_MINUS, Key::Minus),
            (EV_KEY::KEY_LEFTBRACE, Key::LeftBracket),
            (EV_KEY::KEY_GRAVE, Key::Grave),
            (EV_KEY::KEY_RIGHTCTRL, Key::RCtrl),
            (EV_KEY::KEY_RIGHTALT, Key::RAlt),
            (EV_KEY::KEY_KPPLUS, Key::NumPlus),
            (EV_KEY::KEY_KPDOT, Key::NumPeriod),
        ] {
            assert_eq!(
                convert(code, 1),
                Some(HookEvent::Key { key, pressed: true }),
                "{code:?}"
            );
        }
    }

    #[test]
    fn relative_motion_is_sent_as_raw_motion() {
        use evdev_rs::enums::EV_REL;
        let nudge = |dx, dy| Some(HookEvent::Nudge { dx, dy });
        for (code, sent) in [
            (EV_REL::REL_X, nudge(5, 0)),
            (EV_REL::REL_Y, nudge(0, 5)),
            (EV_REL::REL_WHEEL, None),
        ] {
            let ev = InputEvent::new(&TimeVal::new(0, 0), &EventCode::EV_REL(code), 5);
            assert_eq!(convert_event(&ev), sent, "{code:?}");
        }
    }

    /// A socket in a device's place: each byte presses A (1) or lets go of
    /// it (0), and the other end closing is the device unplugged.
    struct Socket(std::os::unix::net::UnixStream);

    impl AsRawFd for Socket {
        fn as_raw_fd(&self) -> RawFd {
            self.0.as_raw_fd()
        }
    }

    impl Source for Socket {
        fn next(&mut self) -> std::io::Result<Option<HookEvent>> {
            use std::io::Read;
            let mut byte = [0];
            match self.0.read(&mut byte) {
                Ok(0) => Err(ErrorKind::NotConnected.into()),
                Ok(_) => Ok(Some(a(byte[0] == 1))),
                Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(None),
                Err(e) => Err(e),
            }
        }
    }

    fn a(pressed: bool) -> HookEvent {
        HookEvent::Key {
            key: Key::A,
            pressed,
        }
    }

    fn socket() -> (std::os::unix::net::UnixStream, Socket) {
        let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
        theirs.set_nonblocking(true).unwrap();
        (ours, Socket(theirs))
    }

    #[test]
    fn an_unplugged_keyboard_lets_go_of_its_keys_and_the_others_go_on() {
        use std::io::Write;
        let ((mut gone, first), (mut stays, second)) = (socket(), socket());
        gone.write_all(&[1]).unwrap();
        drop(gone);
        let stop = AtomicBool::new(false);
        let mut seen = Vec::new();
        let watched = watch_sources([first, second].into_iter(), &stop, |event| {
            seen.push(event);
            match seen.len() {
                // The first is gone: the second still counts.
                2 => stays.write_all(&[1, 0]).unwrap(),
                4 => stop.store(true, Ordering::SeqCst),
                _ => {}
            }
        });
        assert!(watched.is_ok());
        assert_eq!(seen, [a(true), a(false), a(true), a(false)]);
    }

    #[test]
    fn a_watch_whose_last_device_goes_says_so() {
        let (gone, source) = socket();
        drop(gone);
        let watched = watch_sources([source].into_iter(), &AtomicBool::new(false), |_| {});
        assert!(matches!(watched, Err(crate::HotkeyError::NoDevicesLeft)));
    }
}
