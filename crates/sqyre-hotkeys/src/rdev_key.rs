//! rdev key events (X11 `listen`) in Sqyre's key vocabulary.

use sqyre_domain::Key as K;

/// The [`K`] an rdev key event names; `None` for keys Sqyre does not name.
pub(crate) fn rdev_key(key: rdev::Key) -> Option<K> {
    use rdev::Key;
    let name = match key {
        Key::Escape => K::Esc,
        Key::ControlLeft => K::Ctrl,
        Key::ControlRight => K::RCtrl,
        Key::ShiftLeft => K::Shift,
        Key::ShiftRight => K::RShift,
        Key::Alt => K::Alt,
        Key::AltGr => K::RAlt,
        Key::MetaLeft => K::Cmd,
        Key::MetaRight => K::RCmd,
        Key::Space => K::Space,
        Key::Return => K::Enter,
        Key::Tab => K::Tab,
        Key::Backspace => K::Backspace,
        Key::Delete => K::Delete,
        Key::UpArrow => K::Up,
        Key::DownArrow => K::Down,
        Key::LeftArrow => K::Left,
        Key::RightArrow => K::Right,
        Key::Home => K::Home,
        Key::End => K::End,
        Key::PageUp => K::PageUp,
        Key::PageDown => K::PageDown,
        Key::Insert => K::Insert,
        Key::CapsLock => K::CapsLock,
        Key::NumLock => K::NumLock,
        Key::ScrollLock => K::ScrollLock,
        Key::PrintScreen => K::PrintScreen,
        Key::Pause => K::Pause,
        Key::F1 => K::F1,
        Key::F2 => K::F2,
        Key::F3 => K::F3,
        Key::F4 => K::F4,
        Key::F5 => K::F5,
        Key::F6 => K::F6,
        Key::F7 => K::F7,
        Key::F8 => K::F8,
        Key::F9 => K::F9,
        Key::F10 => K::F10,
        Key::F11 => K::F11,
        Key::F12 => K::F12,
        Key::KeyA => K::A,
        Key::KeyB => K::B,
        Key::KeyC => K::C,
        Key::KeyD => K::D,
        Key::KeyE => K::E,
        Key::KeyF => K::F,
        Key::KeyG => K::G,
        Key::KeyH => K::H,
        Key::KeyI => K::I,
        Key::KeyJ => K::J,
        Key::KeyK => K::K,
        Key::KeyL => K::L,
        Key::KeyM => K::M,
        Key::KeyN => K::N,
        Key::KeyO => K::O,
        Key::KeyP => K::P,
        Key::KeyQ => K::Q,
        Key::KeyR => K::R,
        Key::KeyS => K::S,
        Key::KeyT => K::T,
        Key::KeyU => K::U,
        Key::KeyV => K::V,
        Key::KeyW => K::W,
        Key::KeyX => K::X,
        Key::KeyY => K::Y,
        Key::KeyZ => K::Z,
        Key::Num0 => K::D0,
        Key::Num1 => K::D1,
        Key::Num2 => K::D2,
        Key::Num3 => K::D3,
        Key::Num4 => K::D4,
        Key::Num5 => K::D5,
        Key::Num6 => K::D6,
        Key::Num7 => K::D7,
        Key::Num8 => K::D8,
        Key::Num9 => K::D9,
        Key::Minus => K::Minus,
        Key::Equal => K::Equal,
        Key::LeftBracket => K::LeftBracket,
        Key::RightBracket => K::RightBracket,
        Key::SemiColon => K::Semicolon,
        Key::Quote => K::Quote,
        Key::BackQuote => K::Grave,
        Key::BackSlash => K::Backslash,
        Key::IntlBackslash => K::IntlBackslash,
        Key::Comma => K::Comma,
        Key::Dot => K::Period,
        Key::Slash => K::Slash,
        Key::Kp0 => K::Num0,
        Key::Kp1 => K::Num1,
        Key::Kp2 => K::Num2,
        Key::Kp3 => K::Num3,
        Key::Kp4 => K::Num4,
        Key::Kp5 => K::Num5,
        Key::Kp6 => K::Num6,
        Key::Kp7 => K::Num7,
        Key::Kp8 => K::Num8,
        Key::Kp9 => K::Num9,
        Key::KpReturn => K::NumEnter,
        Key::KpPlus => K::NumPlus,
        Key::KpMinus => K::NumMinus,
        Key::KpMultiply => K::NumAsterisk,
        Key::KpDivide => K::NumSlash,
        Key::KpDelete => K::NumPeriod,
        // Fn never reaches the OS on most keyboards and no output backend can
        // press it; scan codes have no stable cross-platform name.
        Key::Function | Key::Unknown(_) => return None,
    };
    Some(name)
}

#[cfg(test)]
mod tests {
    use rdev::Key;
    use std::collections::HashMap;

    fn rdev_key_name(key: Key) -> Option<&'static str> {
        super::rdev_key(key).map(sqyre_domain::Key::as_str)
    }

    #[test]
    fn right_ctrl_is_its_own_key() {
        assert_eq!(rdev_key_name(Key::ControlLeft), Some("ctrl"));
        assert_eq!(rdev_key_name(Key::ControlRight), Some("rctrl"));
    }

    #[test]
    fn maps_operator_and_lock_keys() {
        assert_eq!(rdev_key_name(Key::Minus), Some("minus"));
        assert_eq!(rdev_key_name(Key::Equal), Some("equal"));
        assert_eq!(rdev_key_name(Key::LeftBracket), Some("leftbracket"));
        assert_eq!(rdev_key_name(Key::RightBracket), Some("rightbracket"));
        assert_eq!(rdev_key_name(Key::BackQuote), Some("grave"));
        assert_eq!(rdev_key_name(Key::CapsLock), Some("capslock"));
        assert_eq!(rdev_key_name(Key::NumLock), Some("numlock"));
        assert_eq!(rdev_key_name(Key::KpPlus), Some("num_plus"));
        assert_eq!(rdev_key_name(Key::Backspace), Some("backspace"));
        assert_eq!(rdev_key_name(Key::Delete), Some("delete"));
        assert_eq!(rdev_key_name(Key::Unknown(42)), None);
    }

    /// Every physical key we care about for recording (Unknown excluded).
    fn recordable_keys() -> &'static [Key] {
        &[
            Key::Escape,
            Key::ControlLeft,
            Key::ControlRight,
            Key::ShiftLeft,
            Key::ShiftRight,
            Key::Alt,
            Key::AltGr,
            Key::MetaLeft,
            Key::MetaRight,
            Key::Space,
            Key::Return,
            Key::Tab,
            Key::Backspace,
            Key::Delete,
            Key::UpArrow,
            Key::DownArrow,
            Key::LeftArrow,
            Key::RightArrow,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::Insert,
            Key::CapsLock,
            Key::NumLock,
            Key::ScrollLock,
            Key::PrintScreen,
            Key::Pause,
            Key::F1,
            Key::F2,
            Key::F3,
            Key::F4,
            Key::F5,
            Key::F6,
            Key::F7,
            Key::F8,
            Key::F9,
            Key::F10,
            Key::F11,
            Key::F12,
            Key::KeyA,
            Key::KeyB,
            Key::KeyC,
            Key::KeyD,
            Key::KeyE,
            Key::KeyF,
            Key::KeyG,
            Key::KeyH,
            Key::KeyI,
            Key::KeyJ,
            Key::KeyK,
            Key::KeyL,
            Key::KeyM,
            Key::KeyN,
            Key::KeyO,
            Key::KeyP,
            Key::KeyQ,
            Key::KeyR,
            Key::KeyS,
            Key::KeyT,
            Key::KeyU,
            Key::KeyV,
            Key::KeyW,
            Key::KeyX,
            Key::KeyY,
            Key::KeyZ,
            Key::Num0,
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
            Key::Minus,
            Key::Equal,
            Key::LeftBracket,
            Key::RightBracket,
            Key::SemiColon,
            Key::Quote,
            Key::BackQuote,
            Key::BackSlash,
            Key::IntlBackslash,
            Key::Comma,
            Key::Dot,
            Key::Slash,
            Key::Kp0,
            Key::Kp1,
            Key::Kp2,
            Key::Kp3,
            Key::Kp4,
            Key::Kp5,
            Key::Kp6,
            Key::Kp7,
            Key::Kp8,
            Key::Kp9,
            Key::KpReturn,
            Key::KpPlus,
            Key::KpMinus,
            Key::KpMultiply,
            Key::KpDivide,
            Key::KpDelete,
        ]
    }

    #[test]
    fn every_recordable_key_has_a_name() {
        for key in recordable_keys() {
            assert!(
                rdev_key_name(*key).is_some(),
                "missing rdev name for {key:?}"
            );
        }
    }

    #[test]
    fn mapped_names_unique() {
        let mut by_name: HashMap<&str, Vec<Key>> = HashMap::new();
        for key in recordable_keys() {
            let name = rdev_key_name(*key).expect("mapped");
            by_name.entry(name).or_default().push(*key);
        }
        for (name, keys) in &by_name {
            assert_eq!(
                keys.len(),
                1,
                "name {name:?} shared by multiple keys: {keys:?}"
            );
        }
    }

    #[test]
    fn top_row_digits_distinct_from_numpad() {
        let pairs = [
            (Key::Num0, Key::Kp0, "0", "num0"),
            (Key::Num1, Key::Kp1, "1", "num1"),
            (Key::Num2, Key::Kp2, "2", "num2"),
            (Key::Num3, Key::Kp3, "3", "num3"),
            (Key::Num4, Key::Kp4, "4", "num4"),
            (Key::Num5, Key::Kp5, "5", "num5"),
            (Key::Num6, Key::Kp6, "6", "num6"),
            (Key::Num7, Key::Kp7, "7", "num7"),
            (Key::Num8, Key::Kp8, "8", "num8"),
            (Key::Num9, Key::Kp9, "9", "num9"),
        ];
        for (row, pad, want_row, want_pad) in pairs {
            assert_eq!(rdev_key_name(row), Some(want_row));
            assert_eq!(rdev_key_name(pad), Some(want_pad));
            assert_ne!(want_row, want_pad);
        }
        assert_eq!(rdev_key_name(Key::Return), Some("enter"));
        assert_eq!(rdev_key_name(Key::KpReturn), Some("num_enter"));
        assert_ne!(rdev_key_name(Key::Backspace), rdev_key_name(Key::Delete));
        assert_ne!(rdev_key_name(Key::Minus), rdev_key_name(Key::KpMinus));
        assert_ne!(rdev_key_name(Key::Dot), rdev_key_name(Key::KpDelete));
    }
}
