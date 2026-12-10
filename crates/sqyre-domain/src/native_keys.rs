//! Native key-code tables: the one place a [`Key`] meets an OS key code.
//!
//! Linux sends evdev codes (portal EIS; X11 keycode = evdev + 8). Windows reads
//! (LL hook, focused poller) and sends virtual-key codes plus the extended-key bit.
//! Pure data, so headless tests on any host can assert the tables.

use crate::Key;

/// Linux evdev key code (`KEY_*` in `linux/input-event-codes.h`).
pub fn evdev_code(key: Key) -> u32 {
    match key {
        Key::Esc => 1,
        Key::Ctrl => 29,
        Key::RCtrl => 97,
        Key::Shift => 42,
        Key::RShift => 54,
        Key::Alt => 56,
        Key::RAlt => 100,
        Key::Cmd => 125,
        Key::RCmd => 126,
        Key::Space => 57,
        Key::Enter => 28,
        Key::Tab => 15,
        Key::Backspace => 14,
        Key::Delete => 111,
        Key::Up => 103,
        Key::Down => 108,
        Key::Left => 105,
        Key::Right => 106,
        Key::Home => 102,
        Key::End => 107,
        Key::PageUp => 104,
        Key::PageDown => 109,
        Key::Insert => 110,
        Key::CapsLock => 58,
        Key::NumLock => 69,
        Key::ScrollLock => 70,
        Key::PrintScreen => 99,
        Key::Pause => 119,
        Key::F1 => 59,
        Key::F2 => 60,
        Key::F3 => 61,
        Key::F4 => 62,
        Key::F5 => 63,
        Key::F6 => 64,
        Key::F7 => 65,
        Key::F8 => 66,
        Key::F9 => 67,
        Key::F10 => 68,
        Key::F11 => 87,
        Key::F12 => 88,
        Key::A => 30,
        Key::B => 48,
        Key::C => 46,
        Key::D => 32,
        Key::E => 18,
        Key::F => 33,
        Key::G => 34,
        Key::H => 35,
        Key::I => 23,
        Key::J => 36,
        Key::K => 37,
        Key::L => 38,
        Key::M => 50,
        Key::N => 49,
        Key::O => 24,
        Key::P => 25,
        Key::Q => 16,
        Key::R => 19,
        Key::S => 31,
        Key::T => 20,
        Key::U => 22,
        Key::V => 47,
        Key::W => 17,
        Key::X => 45,
        Key::Y => 21,
        Key::Z => 44,
        Key::D0 => 11,
        Key::D1 => 2,
        Key::D2 => 3,
        Key::D3 => 4,
        Key::D4 => 5,
        Key::D5 => 6,
        Key::D6 => 7,
        Key::D7 => 8,
        Key::D8 => 9,
        Key::D9 => 10,
        Key::Minus => 12,
        Key::Equal => 13,
        Key::LeftBracket => 26,
        Key::RightBracket => 27,
        Key::Semicolon => 39,
        Key::Quote => 40,
        Key::Grave => 41,
        Key::Backslash => 43,
        Key::IntlBackslash => 86,
        Key::Comma => 51,
        Key::Period => 52,
        Key::Slash => 53,
        Key::Num0 => 82,
        Key::Num1 => 79,
        Key::Num2 => 80,
        Key::Num3 => 81,
        Key::Num4 => 75,
        Key::Num5 => 76,
        Key::Num6 => 77,
        Key::Num7 => 71,
        Key::Num8 => 72,
        Key::Num9 => 73,
        Key::NumEnter => 96,
        Key::NumPlus => 78,
        Key::NumMinus => 74,
        Key::NumAsterisk => 55,
        Key::NumSlash => 98,
        Key::NumPeriod => 83,
    }
}

/// The [`Key`] a Linux evdev key code names; the reverse of [`evdev_code`].
pub fn key_for_evdev_code(code: u32) -> Option<Key> {
    Key::ALL.iter().copied().find(|&k| evdev_code(k) == code)
}

/// Win32 virtual-key code. Pair with [`windows_is_extended`]: numpad Enter shares
/// `VK_RETURN` with Enter and is told apart only by the extended bit.
pub fn windows_vk(key: Key) -> u16 {
    match key {
        Key::Esc => 0x1B,
        Key::Ctrl => 0xA2,
        Key::RCtrl => 0xA3,
        Key::Shift => 0xA0,
        Key::RShift => 0xA1,
        Key::Alt => 0xA4,
        Key::RAlt => 0xA5,
        Key::Cmd => 0x5B,
        Key::RCmd => 0x5C,
        Key::Space => 0x20,
        Key::Enter => 0x0D,
        Key::Tab => 0x09,
        Key::Backspace => 0x08,
        Key::Delete => 0x2E,
        Key::Up => 0x26,
        Key::Down => 0x28,
        Key::Left => 0x25,
        Key::Right => 0x27,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::Insert => 0x2D,
        Key::CapsLock => 0x14,
        Key::NumLock => 0x90,
        Key::ScrollLock => 0x91,
        Key::PrintScreen => 0x2C,
        Key::Pause => 0x13,
        Key::F1 => 0x70,
        Key::F2 => 0x71,
        Key::F3 => 0x72,
        Key::F4 => 0x73,
        Key::F5 => 0x74,
        Key::F6 => 0x75,
        Key::F7 => 0x76,
        Key::F8 => 0x77,
        Key::F9 => 0x78,
        Key::F10 => 0x79,
        Key::F11 => 0x7A,
        Key::F12 => 0x7B,
        Key::A => 0x41,
        Key::B => 0x42,
        Key::C => 0x43,
        Key::D => 0x44,
        Key::E => 0x45,
        Key::F => 0x46,
        Key::G => 0x47,
        Key::H => 0x48,
        Key::I => 0x49,
        Key::J => 0x4A,
        Key::K => 0x4B,
        Key::L => 0x4C,
        Key::M => 0x4D,
        Key::N => 0x4E,
        Key::O => 0x4F,
        Key::P => 0x50,
        Key::Q => 0x51,
        Key::R => 0x52,
        Key::S => 0x53,
        Key::T => 0x54,
        Key::U => 0x55,
        Key::V => 0x56,
        Key::W => 0x57,
        Key::X => 0x58,
        Key::Y => 0x59,
        Key::Z => 0x5A,
        Key::D0 => 0x30,
        Key::D1 => 0x31,
        Key::D2 => 0x32,
        Key::D3 => 0x33,
        Key::D4 => 0x34,
        Key::D5 => 0x35,
        Key::D6 => 0x36,
        Key::D7 => 0x37,
        Key::D8 => 0x38,
        Key::D9 => 0x39,
        Key::Minus => 0xBD,
        Key::Equal => 0xBB,
        Key::LeftBracket => 0xDB,
        Key::RightBracket => 0xDD,
        Key::Semicolon => 0xBA,
        Key::Quote => 0xDE,
        Key::Grave => 0xC0,
        Key::Backslash => 0xDC,
        Key::IntlBackslash => 0xE2,
        Key::Comma => 0xBC,
        Key::Period => 0xBE,
        Key::Slash => 0xBF,
        Key::Num0 => 0x60,
        Key::Num1 => 0x61,
        Key::Num2 => 0x62,
        Key::Num3 => 0x63,
        Key::Num4 => 0x64,
        Key::Num5 => 0x65,
        Key::Num6 => 0x66,
        Key::Num7 => 0x67,
        Key::Num8 => 0x68,
        Key::Num9 => 0x69,
        Key::NumEnter => 0x0D,
        Key::NumPlus => 0x6B,
        Key::NumMinus => 0x6D,
        Key::NumAsterisk => 0x6A,
        Key::NumSlash => 0x6F,
        Key::NumPeriod => 0x6E,
    }
}

/// Whether the key is sent / reported with the Windows extended-key bit
/// (`KEYEVENTF_EXTENDEDKEY` / `LLKHF_EXTENDED`).
pub fn windows_is_extended(key: Key) -> bool {
    match key {
        Key::RCtrl
        | Key::RAlt
        | Key::Cmd
        | Key::RCmd
        | Key::Delete
        | Key::Up
        | Key::Down
        | Key::Left
        | Key::Right
        | Key::Home
        | Key::End
        | Key::PageUp
        | Key::PageDown
        | Key::Insert
        | Key::NumLock
        | Key::PrintScreen
        | Key::NumEnter
        | Key::NumSlash => true,
        Key::Esc
        | Key::Ctrl
        | Key::Shift
        | Key::RShift
        | Key::Alt
        | Key::Space
        | Key::Enter
        | Key::Tab
        | Key::Backspace
        | Key::CapsLock
        | Key::ScrollLock
        | Key::Pause
        | Key::F1
        | Key::F2
        | Key::F3
        | Key::F4
        | Key::F5
        | Key::F6
        | Key::F7
        | Key::F8
        | Key::F9
        | Key::F10
        | Key::F11
        | Key::F12
        | Key::A
        | Key::B
        | Key::C
        | Key::D
        | Key::E
        | Key::F
        | Key::G
        | Key::H
        | Key::I
        | Key::J
        | Key::K
        | Key::L
        | Key::M
        | Key::N
        | Key::O
        | Key::P
        | Key::Q
        | Key::R
        | Key::S
        | Key::T
        | Key::U
        | Key::V
        | Key::W
        | Key::X
        | Key::Y
        | Key::Z
        | Key::D0
        | Key::D1
        | Key::D2
        | Key::D3
        | Key::D4
        | Key::D5
        | Key::D6
        | Key::D7
        | Key::D8
        | Key::D9
        | Key::Minus
        | Key::Equal
        | Key::LeftBracket
        | Key::RightBracket
        | Key::Semicolon
        | Key::Quote
        | Key::Grave
        | Key::Backslash
        | Key::IntlBackslash
        | Key::Comma
        | Key::Period
        | Key::Slash
        | Key::Num0
        | Key::Num1
        | Key::Num2
        | Key::Num3
        | Key::Num4
        | Key::Num5
        | Key::Num6
        | Key::Num7
        | Key::Num8
        | Key::Num9
        | Key::NumPlus
        | Key::NumMinus
        | Key::NumAsterisk
        | Key::NumPeriod => false,
    }
}

/// The [`Key`] a Win32 virtual-key code names; the reverse of [`windows_vk`].
///
/// `extended` is the LLKHF_EXTENDED bit from `KBDLLHOOKSTRUCT::flags`. Only numpad
/// Enter depends on it here: a hook may omit the bit on other keys, so it is not
/// required to match for them.
pub fn key_for_windows_vk(vk: u32, extended: bool) -> Option<Key> {
    if vk == 0x0D && extended {
        return Some(Key::NumEnter);
    }
    Key::ALL
        .iter()
        .copied()
        .find(|&k| k != Key::NumEnter && u32::from(windows_vk(k)) == vk)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn evdev_codes_are_distinct() {
        let codes: HashSet<u32> = Key::ALL.iter().map(|&k| evdev_code(k)).collect();
        assert_eq!(codes.len(), Key::ALL.len());
    }

    #[test]
    fn evdev_code_round_trips() {
        for &k in Key::ALL {
            assert_eq!(key_for_evdev_code(evdev_code(k)), Some(k), "{k:?}");
        }
        assert_eq!(key_for_evdev_code(0), None);
    }

    #[test]
    fn windows_vk_and_extended_pairs_are_distinct() {
        let pairs: HashSet<(u16, bool)> = Key::ALL
            .iter()
            .map(|&k| (windows_vk(k), windows_is_extended(k)))
            .collect();
        assert_eq!(pairs.len(), Key::ALL.len());
    }

    #[test]
    fn windows_vk_round_trips() {
        for &k in Key::ALL {
            let got = key_for_windows_vk(u32::from(windows_vk(k)), windows_is_extended(k));
            assert_eq!(got, Some(k), "{k:?}");
        }
    }

    #[test]
    fn numpad_enter_needs_the_extended_bit() {
        assert_eq!(key_for_windows_vk(0x0D, false), Some(Key::Enter));
        assert_eq!(key_for_windows_vk(0x0D, true), Some(Key::NumEnter));
    }

    #[test]
    fn sides_of_a_modifier_are_distinct_keys() {
        assert_eq!(key_for_windows_vk(0xA2, false), Some(Key::Ctrl));
        assert_eq!(key_for_windows_vk(0xA3, false), Some(Key::RCtrl));
        assert_eq!(key_for_windows_vk(0xA0, false), Some(Key::Shift));
        assert_eq!(key_for_windows_vk(0xA1, false), Some(Key::RShift));
    }

    #[test]
    fn top_row_digits_are_not_numpad_digits() {
        for i in 0u32..10 {
            let row = key_for_windows_vk(0x30 + i, false).map(Key::as_str);
            let pad = key_for_windows_vk(0x60 + i, false).map(Key::as_str);
            assert_eq!(row, Some(format!("{i}").as_str()));
            assert_eq!(pad, Some(format!("num{i}").as_str()));
        }
    }

    #[test]
    fn unmapped_vk_is_none() {
        assert_eq!(key_for_windows_vk(0xFF, false), None);
    }
}
