//! Pure hotkey-name vocabulary: normalization, the failsafe chord, and chord validation.
//!
//! No OS hooks live here — `sqyre-hotkeys` owns listening and waiting, this module
//! owns the key-name strings that end up in `db.yaml` and the rules about them.

use std::collections::HashSet;
use thiserror::Error;

/// Failure validating a Pause continue-key or wait chord against the failsafe.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum KeyError {
    #[error("pause: continue key not set")]
    ContinueKeyNotSet,
    #[error("pause: continue key cannot match the failsafe hotkey ({label})", label = FAILSAFE_LABEL)]
    ContinueKeyIsFailsafe,
    #[error("key wait: chord cannot match the failsafe hotkey ({label})", label = FAILSAFE_LABEL)]
    WaitChordIsFailsafe,
}

crate::string_enum! {
    /// A physical key, named the way `db.yaml` stores it.
    ///
    /// The first name of each variant is the stored name; the others are aliases read
    /// from older files and from other key vocabularies (rdev, evdev, xkb, rustautogui).
    /// Each OS backend maps its native key codes to and from this enum; no backend
    /// keeps its own name table.
    #[derive(Hash, PartialOrd, Ord)]
    pub enum Key {
        Esc = "esc" | "escape",
        Ctrl = "ctrl" | "control" | "controlleft" | "ctrlleft" | "lctrl",
        RCtrl = "rctrl" | "rcontrol" | "controlright" | "ctrlright",
        Shift = "shift" | "shiftleft" | "shift_left" | "lshift",
        RShift = "rshift" | "shiftright" | "shift_right",
        Alt = "alt" | "altleft" | "alt_left" | "lalt",
        RAlt = "ralt" | "altright" | "alt_right" | "altgr",
        Cmd = "cmd" | "command" | "super" | "meta" | "win" | "windows" | "meta_left" | "metaleft",
        RCmd = "rcmd" | "meta_right" | "metaright",
        Space = "space" | "spacebar",
        Enter = "enter" | "return",
        Tab = "tab",
        Backspace = "backspace" | "back_space",
        Delete = "delete" | "del",
        Up = "up",
        Down = "down",
        Left = "left",
        Right = "right",
        Home = "home",
        End = "end",
        PageUp = "pageup" | "page_up",
        PageDown = "pagedown" | "page_down",
        Insert = "insert",
        CapsLock = "capslock" | "caps",
        NumLock = "numlock" | "num_lock",
        ScrollLock = "scrolllock" | "scroll_lock",
        PrintScreen = "printscreen" | "print" | "prtsc" | "print_screen",
        Pause = "pause",
        F1 = "f1",
        F2 = "f2",
        F3 = "f3",
        F4 = "f4",
        F5 = "f5",
        F6 = "f6",
        F7 = "f7",
        F8 = "f8",
        F9 = "f9",
        F10 = "f10",
        F11 = "f11",
        F12 = "f12",
        A = "a",
        B = "b",
        C = "c",
        D = "d",
        E = "e",
        F = "f",
        G = "g",
        H = "h",
        I = "i",
        J = "j",
        K = "k",
        L = "l",
        M = "m",
        N = "n",
        O = "o",
        P = "p",
        Q = "q",
        R = "r",
        S = "s",
        T = "t",
        U = "u",
        V = "v",
        W = "w",
        X = "x",
        Y = "y",
        Z = "z",
        D0 = "0",
        D1 = "1",
        D2 = "2",
        D3 = "3",
        D4 = "4",
        D5 = "5",
        D6 = "6",
        D7 = "7",
        D8 = "8",
        D9 = "9",
        Minus = "minus" | "-" | "_",
        Equal = "equal" | "=" | "+" | "plus",
        LeftBracket = "leftbracket" | "[" | "{",
        RightBracket = "rightbracket" | "]" | "}",
        Semicolon = "semicolon" | ";" | ":",
        Quote = "quote" | "'" | "\"",
        Grave = "grave" | "`" | "~" | "backtick",
        Backslash = "backslash" | "\\" | "|",
        IntlBackslash = "intlbackslash",
        Comma = "comma" | ",",
        Period = "period" | ".",
        Slash = "slash" | "/" | "?",
        Num0 = "num0" | "num_0" | "numpad0",
        Num1 = "num1" | "num_1" | "numpad1",
        Num2 = "num2" | "num_2" | "numpad2",
        Num3 = "num3" | "num_3" | "numpad3",
        Num4 = "num4" | "num_4" | "numpad4",
        Num5 = "num5" | "num_5" | "numpad5",
        Num6 = "num6" | "num_6" | "numpad6",
        Num7 = "num7" | "num_7" | "numpad7",
        Num8 = "num8" | "num_8" | "numpad8",
        Num9 = "num9" | "num_9" | "numpad9",
        NumEnter = "num_enter",
        NumPlus = "num_plus",
        NumMinus = "num_minus",
        NumAsterisk = "num_asterisk",
        NumSlash = "num_slash",
        NumPeriod = "num_period",
        Mouse4 = "mouse4",
        Mouse5 = "mouse5",
    }
}

impl Key {
    /// The same modifier on the other side of the keyboard (`shift` ↔ `rshift`).
    pub const fn other_side(self) -> Option<Key> {
        match self {
            Key::Ctrl => Some(Key::RCtrl),
            Key::RCtrl => Some(Key::Ctrl),
            Key::Shift => Some(Key::RShift),
            Key::RShift => Some(Key::Shift),
            Key::Alt => Some(Key::RAlt),
            Key::RAlt => Some(Key::Alt),
            Key::Cmd => Some(Key::RCmd),
            Key::RCmd => Some(Key::Cmd),
            _ => None,
        }
    }

    /// Whether `pressed` holds this key or, for a modifier, its other side.
    pub fn held_in(self, pressed: &HashSet<Key>) -> bool {
        pressed.contains(&self) || self.other_side().is_some_and(|o| pressed.contains(&o))
    }

    /// The side button this key is, when it is one.
    pub const fn mouse_button(self) -> Option<crate::MouseButton> {
        match self {
            Key::Mouse4 => Some(crate::MouseButton::Mouse4),
            Key::Mouse5 => Some(crate::MouseButton::Mouse5),
            _ => None,
        }
    }
}

/// The stored names of `keys`, joined by `sep` (`"ctrl+a"`, `"ctrl + a"`).
pub fn join_keys(keys: &[Key], sep: &str) -> String {
    keys.iter()
        .map(|k| k.as_str())
        .collect::<Vec<_>>()
        .join(sep)
}

/// Emergency-stop chord keys (order-independent): Ctrl + Alt + Shift + Esc.
///
/// Includes Alt so the chord does not collide with Windows Task Manager
/// (`Ctrl+Shift+Esc`), which the OS often delivers outside user-mode hooks.
pub const FAILSAFE_KEYS: &[Key] = &[Key::Alt, Key::Ctrl, Key::Esc, Key::Shift];

/// Human-readable failsafe chord for UI / logs.
pub const FAILSAFE_LABEL: &str = "Esc+Ctrl+Alt+Shift";

/// Collapse left/right modifier variants for failsafe matching.
fn failsafe_side_folded(key: Key) -> Key {
    match key {
        Key::RCtrl => Key::Ctrl,
        Key::RShift => Key::Shift,
        Key::RAlt => Key::Alt,
        other => other,
    }
}

/// Whether `keys` match the failsafe chord.
///
/// Left/right Ctrl, Shift and Alt are treated as equivalent.
pub fn is_failsafe_chord(keys: &[Key]) -> bool {
    let mut sorted: Vec<Key> = keys.iter().copied().map(failsafe_side_folded).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut failsafe = FAILSAFE_KEYS.to_vec();
    failsafe.sort_unstable();
    sorted == failsafe
}

/// Whether Ctrl, Alt, and Shift are all held (left/right variants accepted).
pub fn failsafe_modifiers_held(pressed: &HashSet<Key>) -> bool {
    Key::Ctrl.held_in(pressed) && Key::Alt.held_in(pressed) && Key::Shift.held_in(pressed)
}

/// Validate a Pause continue-key chord: it must be set and must not be the failsafe.
pub fn validate_continue_key(keys: &[Key]) -> Result<(), KeyError> {
    if keys.is_empty() {
        return Err(KeyError::ContinueKeyNotSet);
    }
    if is_failsafe_chord(keys) {
        return Err(KeyError::ContinueKeyIsFailsafe);
    }
    Ok(())
}

/// Reject a wait chord that collides with the failsafe hotkey.
pub fn validate_not_failsafe(keys: &[Key]) -> Result<(), KeyError> {
    if is_failsafe_chord(keys) {
        return Err(KeyError::WaitChordIsFailsafe);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key name the recorders write to `db.yaml` (hooks, Win32, evdev,
    /// egui). Each is already canonical, so these strings must never change.
    const PERSISTED_KEY_NAMES: &[&str] = &[
        "esc",
        "ctrl",
        "rctrl",
        "shift",
        "rshift",
        "alt",
        "ralt",
        "cmd",
        "rcmd",
        "space",
        "enter",
        "tab",
        "backspace",
        "delete",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "pageup",
        "pagedown",
        "insert",
        "capslock",
        "numlock",
        "scrolllock",
        "printscreen",
        "pause",
        "f1",
        "f2",
        "f3",
        "f4",
        "f5",
        "f6",
        "f7",
        "f8",
        "f9",
        "f10",
        "f11",
        "f12",
        "a",
        "b",
        "c",
        "d",
        "e",
        "f",
        "g",
        "h",
        "i",
        "j",
        "k",
        "l",
        "m",
        "n",
        "o",
        "p",
        "q",
        "r",
        "s",
        "t",
        "u",
        "v",
        "w",
        "x",
        "y",
        "z",
        "0",
        "1",
        "2",
        "3",
        "4",
        "5",
        "6",
        "7",
        "8",
        "9",
        "minus",
        "equal",
        "leftbracket",
        "rightbracket",
        "semicolon",
        "quote",
        "grave",
        "backslash",
        "intlbackslash",
        "comma",
        "period",
        "slash",
        "num0",
        "num1",
        "num2",
        "num3",
        "num4",
        "num5",
        "num6",
        "num7",
        "num8",
        "num9",
        "num_enter",
        "num_plus",
        "num_minus",
        "num_asterisk",
        "num_slash",
        "num_period",
        "mouse4",
        "mouse5",
    ];

    /// Aliases accepted on load today, and the name each one is stored as.
    const KEY_ALIASES: &[(&str, &str)] = &[
        ("escape", "esc"),
        ("control", "ctrl"),
        ("controlleft", "ctrl"),
        ("ctrlleft", "ctrl"),
        ("lctrl", "ctrl"),
        ("rcontrol", "rctrl"),
        ("controlright", "rctrl"),
        ("ctrlright", "rctrl"),
        ("return", "enter"),
        ("super", "cmd"),
        ("meta", "cmd"),
        ("win", "cmd"),
        ("windows", "cmd"),
        ("meta_left", "cmd"),
        ("metaleft", "cmd"),
        ("meta_right", "rcmd"),
        ("metaright", "rcmd"),
        ("back_space", "backspace"),
        ("del", "delete"),
        ("num_0", "num0"),
        ("numpad0", "num0"),
        ("num_9", "num9"),
        ("numpad9", "num9"),
        ("shiftleft", "shift"),
        ("shift_left", "shift"),
        ("shiftright", "rshift"),
        ("shift_right", "rshift"),
        ("altleft", "alt"),
        ("alt_left", "alt"),
        ("altright", "ralt"),
        ("alt_right", "ralt"),
        ("altgr", "ralt"),
        ("-", "minus"),
        ("_", "minus"),
        ("=", "equal"),
        ("+", "equal"),
        ("[", "leftbracket"),
        ("{", "leftbracket"),
        ("]", "rightbracket"),
        ("}", "rightbracket"),
        (";", "semicolon"),
        (":", "semicolon"),
        ("'", "quote"),
        ("\"", "quote"),
        ("`", "grave"),
        ("~", "grave"),
        ("backtick", "grave"),
        ("\\", "backslash"),
        ("|", "backslash"),
        (",", "comma"),
        (".", "period"),
        ("/", "slash"),
        ("?", "slash"),
        ("caps", "capslock"),
        ("num_lock", "numlock"),
        ("scroll_lock", "scrolllock"),
        ("print", "printscreen"),
        ("prtsc", "printscreen"),
        ("print_screen", "printscreen"),
        (" Escape ", "esc"),
        ("F9", "f9"),
    ];

    #[test]
    fn persisted_key_names_are_stable() {
        for name in PERSISTED_KEY_NAMES {
            let key = Key::try_parse(name).unwrap_or_else(|| panic!("{name:?} not a key"));
            assert_eq!(key.as_str(), *name, "{name:?} changed");
        }
        for (alias, name) in KEY_ALIASES {
            assert_eq!(
                Key::try_parse(alias).map(Key::as_str),
                Some(*name),
                "alias {alias:?}"
            );
        }
        let all: Vec<&str> = Key::ALL.iter().map(|k| k.as_str()).collect();
        let mut persisted = PERSISTED_KEY_NAMES.to_vec();
        persisted.sort_unstable();
        let mut sorted = all.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, persisted, "Key::ALL is the persisted vocabulary");
    }

    #[test]
    fn failsafe_chord_requires_alt() {
        assert!(!is_failsafe_chord(&[Key::Ctrl, Key::Esc, Key::Shift]));
        assert!(is_failsafe_chord(&[
            Key::Ctrl,
            Key::Alt,
            Key::Esc,
            Key::Shift
        ]));
        assert!(is_failsafe_chord(&[
            Key::Ctrl,
            Key::RAlt,
            Key::Esc,
            Key::RShift
        ]));
    }

    #[test]
    fn failsafe_modifiers_accept_left_right() {
        let mut pressed = HashSet::from([Key::RCtrl, Key::RAlt, Key::RShift]);
        assert!(failsafe_modifiers_held(&pressed));
        pressed.remove(&Key::RAlt);
        assert!(!failsafe_modifiers_held(&pressed));
    }

    #[test]
    fn failsafe_folds_right_ctrl() {
        assert!(is_failsafe_chord(&[
            Key::RCtrl,
            Key::Alt,
            Key::Esc,
            Key::Shift
        ]));
        let pressed = HashSet::from([Key::RCtrl, Key::Alt, Key::Shift]);
        assert!(failsafe_modifiers_held(&pressed));
    }

    #[test]
    fn other_side_pairs_each_modifier_both_ways() {
        for k in Key::ALL {
            if let Some(o) = k.other_side() {
                assert_eq!(o.other_side(), Some(*k), "{k}");
            }
        }
        assert_eq!(Key::A.other_side(), None);
    }

    #[test]
    fn mouse4_and_mouse5_are_keys_and_side_buttons() {
        assert_eq!(Key::Mouse4.mouse_button(), Some(crate::MouseButton::Mouse4));
        assert_eq!(Key::Mouse5.mouse_button(), Some(crate::MouseButton::Mouse5));
        assert_eq!(crate::MouseButton::Mouse4.as_key(), Some(Key::Mouse4));
        assert_eq!(crate::MouseButton::Left.as_key(), None);
        assert_eq!(Key::A.mouse_button(), None);
    }

    #[test]
    fn continue_key_rejects_empty_and_failsafe() {
        assert_eq!(
            validate_continue_key(&[]).unwrap_err(),
            KeyError::ContinueKeyNotSet
        );
        let err = validate_continue_key(&[Key::Esc, Key::Ctrl, Key::Alt, Key::Shift]).unwrap_err();
        assert_eq!(err, KeyError::ContinueKeyIsFailsafe);
        assert!(err.to_string().contains("failsafe"));
        assert_eq!(validate_continue_key(&[Key::F9]), Ok(()));
    }
}
