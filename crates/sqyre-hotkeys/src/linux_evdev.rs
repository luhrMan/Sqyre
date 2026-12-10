//! Wayland global input via evdev **without** `EVIOCGRAB`.
//!
//! `rdev::grab` exclusive-grabs every `/dev/input` node and replays through uinput.
//! That stalls the pointer for seconds on start/stop, and portal dialogs ignore the
//! synthetic clicks (so ScreenCast Share does nothing).

use crate::router::HookEvent;
use sqyre_domain::MouseButton;
use std::fs::{read_dir, File};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const DEV_PATH: &str = "/dev/input";
const EPOLL_TIMEOUT_MS: i32 = 100;

static WATCHING: AtomicBool = AtomicBool::new(false);

/// True while [`watch_events`] is reading devices.
pub fn watching() -> bool {
    WATCHING.load(Ordering::SeqCst)
}

pub fn watch_events(
    stop: Arc<AtomicBool>,
    mut on_event: impl FnMut(HookEvent),
) -> Result<(), crate::HotkeyError> {
    let files =
        device_files().map_err(|e| crate::HotkeyError::Install(format!("list {DEV_PATH}: {e}")))?;
    if files.is_empty() {
        return Err(crate::HotkeyError::Install(format!(
            "no usable devices in {DEV_PATH}"
        )));
    }

    let epoll_fd = epoll::create(true)
        .map_err(|e| crate::HotkeyError::Install(format!("epoll create: {e}")))?;
    let mut devices = Vec::new();
    for file in files {
        let fd = file.as_raw_fd();
        let Ok(device) = evdev_rs::Device::new_from_file(file) else {
            continue;
        };
        let idx = devices.len() as u64;
        let event = epoll::Event::new(epoll::Events::EPOLLIN, idx);
        if epoll::ctl(epoll_fd, epoll::ControlOptions::EPOLL_CTL_ADD, fd, event).is_err() {
            continue;
        }
        devices.push(device);
    }
    if devices.is_empty() {
        let _ = epoll::close(epoll_fd);
        return Err(crate::HotkeyError::Install(
            "could not open any evdev devices".into(),
        ));
    }

    let mut buf = [epoll::Event::new(epoll::Events::empty(), 0); 8];
    let mut x = 0_i32;
    let mut y = 0_i32;

    WATCHING.store(true, Ordering::SeqCst);
    while !stop.load(Ordering::SeqCst) {
        let n = match epoll::wait(epoll_fd, EPOLL_TIMEOUT_MS, &mut buf) {
            Ok(n) => n,
            Err(_) => break,
        };
        for event in &buf[..n] {
            let idx = event.data as usize;
            let Some(device) = devices.get(idx) else {
                continue;
            };
            while device.has_event_pending() {
                let ev = match device.next_event(evdev_rs::ReadFlag::NORMAL) {
                    Ok((_, ev)) => ev,
                    Err(_) => break,
                };
                if let Some(event) = convert_event(&ev, &mut x, &mut y) {
                    on_event(event);
                }
            }
        }
    }
    WATCHING.store(false, Ordering::SeqCst);

    let _ = epoll::close(epoll_fd);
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

fn convert_event(event: &evdev_rs::InputEvent, x: &mut i32, y: &mut i32) -> Option<HookEvent> {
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
        EventCode::EV_REL(EV_REL::REL_X) => {
            *x = x.saturating_add(event.value);
            Some(HookEvent::RelativeMove { x: *x, y: *y })
        }
        EventCode::EV_REL(EV_REL::REL_Y) => {
            *y = y.saturating_add(event.value);
            Some(HookEvent::RelativeMove { x: *x, y: *y })
        }
        _ => None,
    }
}

fn mouse_button(key: &evdev_rs::enums::EV_KEY) -> Option<MouseButton> {
    use evdev_rs::enums::EV_KEY;
    match key {
        EV_KEY::BTN_LEFT => Some(MouseButton::Left),
        EV_KEY::BTN_RIGHT => Some(MouseButton::Right),
        EV_KEY::BTN_MIDDLE => Some(MouseButton::Middle),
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
        convert_event(&ev, &mut 0, &mut 0)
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
    fn relative_motion_accumulates() {
        use evdev_rs::enums::EV_REL;
        let (mut x, mut y) = (0, 0);
        let rel = |c, v| InputEvent::new(&TimeVal::new(0, 0), &EventCode::EV_REL(c), v);
        convert_event(&rel(EV_REL::REL_X, 5), &mut x, &mut y);
        let got = convert_event(&rel(EV_REL::REL_Y, -3), &mut x, &mut y);
        assert_eq!(got, Some(HookEvent::RelativeMove { x: 5, y: -3 }));
    }
}
