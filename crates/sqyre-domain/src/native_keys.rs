//! Native key-code tables: the one place a [`Key`] meets an OS key code.
//!
//! Linux sends evdev codes (portal EIS; X11 keycode = evdev + 8). Windows reads
//! (LL hook, focused poller) and sends virtual-key codes plus the extended-key bit.
//! Pure data, so headless tests on any host can assert the tables.

use crate::Key;

/// `Key => evdev code, Windows virtual-key code`, and `extended` for a key
/// Windows sends and reports with the extended-key bit.
macro_rules! native_keys {
    (@extended) => { false };
    (@extended extended) => { true };
    ($($key:ident => $evdev:literal, $vk:literal $(, $extended:ident)?;)+) => {
        /// Linux evdev key code (`KEY_*` in `linux/input-event-codes.h`).
        pub fn evdev_code(key: Key) -> u32 {
            match key {
                $(Key::$key => $evdev,)+
            }
        }

        /// Win32 virtual-key code. Pair with [`windows_is_extended`]: numpad Enter shares
        /// `VK_RETURN` with Enter and is told apart only by the extended bit.
        pub fn windows_vk(key: Key) -> u16 {
            match key {
                $(Key::$key => $vk,)+
            }
        }

        /// Whether the key is sent / reported with the Windows extended-key bit
        /// (`KEYEVENTF_EXTENDEDKEY` / `LLKHF_EXTENDED`).
        pub fn windows_is_extended(key: Key) -> bool {
            match key {
                $(Key::$key => native_keys!(@extended $($extended)?),)+
            }
        }
    };
}

native_keys! {
    Esc => 1, 0x1B;
    Ctrl => 29, 0xA2;
    RCtrl => 97, 0xA3, extended;
    Shift => 42, 0xA0;
    RShift => 54, 0xA1;
    Alt => 56, 0xA4;
    RAlt => 100, 0xA5, extended;
    Cmd => 125, 0x5B, extended;
    RCmd => 126, 0x5C, extended;
    Space => 57, 0x20;
    Enter => 28, 0x0D;
    Tab => 15, 0x09;
    Backspace => 14, 0x08;
    Delete => 111, 0x2E, extended;
    Up => 103, 0x26, extended;
    Down => 108, 0x28, extended;
    Left => 105, 0x25, extended;
    Right => 106, 0x27, extended;
    Home => 102, 0x24, extended;
    End => 107, 0x23, extended;
    PageUp => 104, 0x21, extended;
    PageDown => 109, 0x22, extended;
    Insert => 110, 0x2D, extended;
    CapsLock => 58, 0x14;
    NumLock => 69, 0x90, extended;
    ScrollLock => 70, 0x91;
    PrintScreen => 99, 0x2C, extended;
    Pause => 119, 0x13;
    F1 => 59, 0x70;
    F2 => 60, 0x71;
    F3 => 61, 0x72;
    F4 => 62, 0x73;
    F5 => 63, 0x74;
    F6 => 64, 0x75;
    F7 => 65, 0x76;
    F8 => 66, 0x77;
    F9 => 67, 0x78;
    F10 => 68, 0x79;
    F11 => 87, 0x7A;
    F12 => 88, 0x7B;
    A => 30, 0x41;
    B => 48, 0x42;
    C => 46, 0x43;
    D => 32, 0x44;
    E => 18, 0x45;
    F => 33, 0x46;
    G => 34, 0x47;
    H => 35, 0x48;
    I => 23, 0x49;
    J => 36, 0x4A;
    K => 37, 0x4B;
    L => 38, 0x4C;
    M => 50, 0x4D;
    N => 49, 0x4E;
    O => 24, 0x4F;
    P => 25, 0x50;
    Q => 16, 0x51;
    R => 19, 0x52;
    S => 31, 0x53;
    T => 20, 0x54;
    U => 22, 0x55;
    V => 47, 0x56;
    W => 17, 0x57;
    X => 45, 0x58;
    Y => 21, 0x59;
    Z => 44, 0x5A;
    D0 => 11, 0x30;
    D1 => 2, 0x31;
    D2 => 3, 0x32;
    D3 => 4, 0x33;
    D4 => 5, 0x34;
    D5 => 6, 0x35;
    D6 => 7, 0x36;
    D7 => 8, 0x37;
    D8 => 9, 0x38;
    D9 => 10, 0x39;
    Minus => 12, 0xBD;
    Equal => 13, 0xBB;
    LeftBracket => 26, 0xDB;
    RightBracket => 27, 0xDD;
    Semicolon => 39, 0xBA;
    Quote => 40, 0xDE;
    Grave => 41, 0xC0;
    Backslash => 43, 0xDC;
    IntlBackslash => 86, 0xE2;
    Comma => 51, 0xBC;
    Period => 52, 0xBE;
    Slash => 53, 0xBF;
    Num0 => 82, 0x60;
    Num1 => 79, 0x61;
    Num2 => 80, 0x62;
    Num3 => 81, 0x63;
    Num4 => 75, 0x64;
    Num5 => 76, 0x65;
    Num6 => 77, 0x66;
    Num7 => 71, 0x67;
    Num8 => 72, 0x68;
    Num9 => 73, 0x69;
    NumEnter => 96, 0x0D, extended;
    NumPlus => 78, 0x6B;
    NumMinus => 74, 0x6D;
    NumAsterisk => 55, 0x6A;
    NumSlash => 98, 0x6F, extended;
    NumPeriod => 83, 0x6E;
    Mouse4 => 275, 0x05;
    Mouse5 => 276, 0x06;
}

/// The [`Key`] a Linux evdev key code names; the reverse of [`evdev_code`].
pub fn key_for_evdev_code(code: u32) -> Option<Key> {
    Key::ALL.iter().copied().find(|&k| evdev_code(k) == code)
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
