//! Map egui [`Key`] values to the Sqyre [`K`] they name.

use egui::Key;
use sqyre_domain::Key as K;

/// The Sqyre key an egui key event names.
pub fn egui_key(key: Key) -> Option<K> {
    Some(match key {
        Key::Escape => K::Esc,
        Key::Tab => K::Tab,
        Key::Backspace => K::Backspace,
        Key::Delete => K::Delete,
        Key::Enter => K::Enter,
        Key::Space => K::Space,
        Key::Insert => K::Insert,
        Key::ArrowUp => K::Up,
        Key::ArrowDown => K::Down,
        Key::ArrowLeft => K::Left,
        Key::ArrowRight => K::Right,
        Key::Home => K::Home,
        Key::End => K::End,
        Key::PageUp => K::PageUp,
        Key::PageDown => K::PageDown,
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
        Key::A => K::A,
        Key::B => K::B,
        Key::C => K::C,
        Key::D => K::D,
        Key::E => K::E,
        Key::F => K::F,
        Key::G => K::G,
        Key::H => K::H,
        Key::I => K::I,
        Key::J => K::J,
        Key::K => K::K,
        Key::L => K::L,
        Key::M => K::M,
        Key::N => K::N,
        Key::O => K::O,
        Key::P => K::P,
        Key::Q => K::Q,
        Key::R => K::R,
        Key::S => K::S,
        Key::T => K::T,
        Key::U => K::U,
        Key::V => K::V,
        Key::W => K::W,
        Key::X => K::X,
        Key::Y => K::Y,
        Key::Z => K::Z,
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
        // Punctuation — fold shift-glyph variants onto the physical key name so
        // focused egui recording matches hook/evdev chords (US layout).
        Key::Minus => K::Minus,
        Key::Equals | Key::Plus => K::Equal,
        Key::OpenBracket | Key::OpenCurlyBracket => K::LeftBracket,
        Key::CloseBracket | Key::CloseCurlyBracket => K::RightBracket,
        Key::Semicolon | Key::Colon => K::Semicolon,
        Key::Quote => K::Quote,
        Key::Backtick => K::Grave,
        Key::Backslash | Key::Pipe => K::Backslash,
        Key::Comma => K::Comma,
        Key::Period => K::Period,
        Key::Slash | Key::Questionmark => K::Slash,
        Key::IntlBackslash => K::IntlBackslash,
        // Physical modifiers (egui 0.36+). Left/right Ctrl share one chord name;
        // Shift/Alt keep the side so chords can require the right-hand key.
        Key::ShiftLeft => K::Shift,
        Key::ShiftRight => K::RShift,
        Key::ControlLeft | Key::ControlRight => K::Ctrl,
        Key::AltLeft => K::Alt,
        Key::AltRight => K::RAlt,
        Key::SuperLeft => K::Cmd,
        Key::SuperRight => K::RCmd,
        // egui collapses DigitN and NumpadN into Key::NumN — numpad digits are
        // only distinct on the hook/evdev/Win32 path (`num0`…`num9`).
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use egui::Key;

    fn egui_key_name(key: Key) -> Option<&'static str> {
        super::egui_key(key).map(sqyre_domain::Key::as_str)
    }

    #[test]
    fn maps_common_record_keys() {
        assert_eq!(egui_key_name(Key::Escape), Some("esc"));
        assert_eq!(egui_key_name(Key::A), Some("a"));
        assert_eq!(egui_key_name(Key::F5), Some("f5"));
        assert_eq!(egui_key_name(Key::Enter), Some("enter"));
        assert_eq!(egui_key_name(Key::Backspace), Some("backspace"));
        assert_eq!(egui_key_name(Key::Delete), Some("delete"));
        assert_ne!(egui_key_name(Key::Backspace), egui_key_name(Key::Delete));
        assert_eq!(egui_key_name(Key::ShiftLeft), Some("shift"));
        assert_eq!(egui_key_name(Key::ShiftRight), Some("rshift"));
        assert_eq!(egui_key_name(Key::ControlLeft), Some("ctrl"));
        assert_eq!(egui_key_name(Key::AltRight), Some("ralt"));
        assert_eq!(egui_key_name(Key::SuperLeft), Some("cmd"));
        assert_eq!(egui_key_name(Key::SuperRight), Some("rcmd"));
    }

    #[test]
    fn maps_operator_and_punctuation_keys() {
        assert_eq!(egui_key_name(Key::Minus), Some("minus"));
        assert_eq!(egui_key_name(Key::Equals), Some("equal"));
        assert_eq!(egui_key_name(Key::Plus), Some("equal"));
        assert_eq!(egui_key_name(Key::OpenBracket), Some("leftbracket"));
        assert_eq!(egui_key_name(Key::OpenCurlyBracket), Some("leftbracket"));
        assert_eq!(egui_key_name(Key::CloseCurlyBracket), Some("rightbracket"));
        assert_eq!(egui_key_name(Key::Backtick), Some("grave"));
        assert_eq!(egui_key_name(Key::Semicolon), Some("semicolon"));
        assert_eq!(egui_key_name(Key::Slash), Some("slash"));
    }

    #[test]
    fn mapped_names_unique_aside_from_shift_glyphs_and_ctrl() {
        use std::collections::HashMap;
        let mut by_name: HashMap<&str, Vec<Key>> = HashMap::new();
        for key in Key::ALL {
            if let Some(name) = egui_key_name(*key) {
                by_name.entry(name).or_default().push(*key);
            }
        }
        // Intentional folds: shift-glyph variants share a physical key name; L/R Ctrl share "ctrl".
        let allowed_multi = [
            "equal",
            "leftbracket",
            "rightbracket",
            "semicolon",
            "backslash",
            "slash",
            "ctrl",
        ];
        for (name, keys) in &by_name {
            if allowed_multi.contains(name) {
                assert!(
                    keys.len() >= 2,
                    "{name} expected to fold multiple egui keys, got {keys:?}"
                );
                continue;
            }
            assert_eq!(
                keys.len(),
                1,
                "name {name:?} shared by multiple egui keys: {keys:?}"
            );
        }
        // Digits stay distinct from each other. egui has no separate numpad Key
        // (DigitN and NumpadN both become Key::NumN) — numpad distinction lives
        // on the hook/evdev/VK path as `num0`…`num9`.
        assert_eq!(egui_key_name(Key::Num0), Some("0"));
        assert_eq!(egui_key_name(Key::Num1), Some("1"));
        assert_ne!(egui_key_name(Key::Num0), egui_key_name(Key::Num1));
    }
}
