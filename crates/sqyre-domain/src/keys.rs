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

/// Canonical Sqyre key name for `key` (lowercase, left/right variants folded where
/// the chord vocabulary does not distinguish them).
pub fn normalize_key_name(key: &str) -> String {
    match key.trim().to_ascii_lowercase().as_str() {
        "escape" => "esc".into(),
        "control" | "rcontrol" | "controlleft" | "controlright" => "ctrl".into(),
        "return" => "enter".into(),
        "super" | "meta" | "win" | "windows" | "meta_left" | "metaleft" => "cmd".into(),
        "meta_right" | "metaright" => "rcmd".into(),
        "back_space" => "backspace".into(),
        "del" => "delete".into(),
        // Numpad aliases → canonical `num0`…`num9` (distinct from top-row `"0"`…`"9"`).
        "num_0" | "numpad0" => "num0".into(),
        "num_1" | "numpad1" => "num1".into(),
        "num_2" | "numpad2" => "num2".into(),
        "num_3" | "numpad3" => "num3".into(),
        "num_4" | "numpad4" => "num4".into(),
        "num_5" | "numpad5" => "num5".into(),
        "num_6" | "numpad6" => "num6".into(),
        "num_7" | "numpad7" => "num7".into(),
        "num_8" | "numpad8" => "num8".into(),
        "num_9" | "numpad9" => "num9".into(),
        "shiftleft" | "shift_left" => "shift".into(),
        "shiftright" | "shift_right" => "rshift".into(),
        "altleft" | "alt_left" => "alt".into(),
        "altright" | "alt_right" | "altgr" => "ralt".into(),
        // Punctuation / lock aliases (glyphs → stable chord vocabulary).
        "-" | "_" => "minus".into(),
        "=" | "+" => "equal".into(),
        "[" | "{" => "leftbracket".into(),
        "]" | "}" => "rightbracket".into(),
        ";" | ":" => "semicolon".into(),
        "'" | "\"" => "quote".into(),
        "`" | "~" | "backtick" => "grave".into(),
        "\\" | "|" => "backslash".into(),
        "," => "comma".into(),
        "." => "period".into(),
        "/" | "?" => "slash".into(),
        "caps" => "capslock".into(),
        "num_lock" => "numlock".into(),
        "scroll_lock" => "scrolllock".into(),
        "print" | "prtsc" | "print_screen" => "printscreen".into(),
        other => other.to_string(),
    }
}

/// Normalize a chord, dropping entries that normalize to an empty name.
pub fn normalize_keys(keys: &[String]) -> Vec<String> {
    keys.iter()
        .map(|k| normalize_key_name(k))
        .filter(|k| !k.is_empty())
        .collect()
}

/// Emergency-stop chord keys (order-independent): Ctrl + Alt + Shift + Esc.
///
/// Includes Alt so the chord does not collide with Windows Task Manager
/// (`Ctrl+Shift+Esc`), which the OS often delivers outside user-mode hooks.
pub const FAILSAFE_KEYS: &[&str] = &["alt", "ctrl", "esc", "shift"];

/// Human-readable failsafe chord for UI / logs.
pub const FAILSAFE_LABEL: &str = "Esc+Ctrl+Alt+Shift";

/// Collapse left/right modifier variants for failsafe matching.
fn canonicalize_failsafe_key(key: &str) -> &str {
    match key {
        "rshift" => "shift",
        "ralt" => "alt",
        other => other,
    }
}

/// Whether `keys` (already normalized) match the failsafe chord.
///
/// Left/right Shift and Alt are treated as equivalent.
pub fn is_failsafe_chord(keys: &[String]) -> bool {
    let mut sorted: Vec<&str> = keys
        .iter()
        .map(|k| canonicalize_failsafe_key(k.as_str()))
        .collect();
    sorted.sort_unstable();
    sorted.dedup();
    if sorted.len() != FAILSAFE_KEYS.len() {
        return false;
    }
    let mut failsafe = FAILSAFE_KEYS.to_vec();
    failsafe.sort_unstable();
    sorted == failsafe
}

/// Whether Ctrl, Alt, and Shift are all held (left/right variants accepted).
pub fn failsafe_modifiers_held(pressed: &HashSet<&'static str>) -> bool {
    let ctrl = pressed.contains("ctrl");
    let alt = pressed.contains("alt") || pressed.contains("ralt");
    let shift = pressed.contains("shift") || pressed.contains("rshift");
    ctrl && alt && shift
}

/// Normalize and validate a Pause continue-key chord.
///
/// Returns normalized key names, or an error if empty / equals the failsafe chord.
pub fn validate_continue_key(keys: &[String]) -> Result<Vec<String>, KeyError> {
    let normalized = normalize_keys(keys);
    if normalized.is_empty() {
        return Err(KeyError::ContinueKeyNotSet);
    }
    if is_failsafe_chord(&normalized) {
        return Err(KeyError::ContinueKeyIsFailsafe);
    }
    Ok(normalized)
}

/// Reject a wait chord that collides with the failsafe hotkey.
pub fn validate_not_failsafe(keys: &[String]) -> Result<(), KeyError> {
    if is_failsafe_chord(keys) {
        return Err(KeyError::WaitChordIsFailsafe);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_aliases_and_case() {
        assert_eq!(normalize_key_name(" Escape "), "esc");
        assert_eq!(normalize_key_name("ControlRight"), "ctrl");
        assert_eq!(normalize_key_name("AltGr"), "ralt");
        assert_eq!(normalize_key_name("F9"), "f9");
        assert_eq!(normalize_key_name("-"), "minus");
        assert_eq!(normalize_key_name("="), "equal");
        assert_eq!(normalize_key_name("+"), "equal");
        assert_eq!(normalize_key_name("{"), "leftbracket");
        assert_eq!(normalize_key_name("~"), "grave");
        assert_eq!(normalize_key_name("Caps"), "capslock");
        assert_eq!(normalize_key_name("backspace"), "backspace");
        assert_eq!(normalize_key_name("Back_Space"), "backspace");
        assert_eq!(normalize_key_name("Delete"), "delete");
        assert_eq!(normalize_key_name("del"), "delete");
        assert_eq!(normalize_key_name("1"), "1");
        assert_eq!(normalize_key_name("num1"), "num1");
        assert_eq!(normalize_key_name("num_1"), "num1");
        assert_eq!(normalize_key_name("numpad1"), "num1");
        assert_ne!(normalize_key_name("1"), normalize_key_name("num1"));
        assert_ne!(
            normalize_key_name("backspace"),
            normalize_key_name("delete")
        );
    }

    /// Every key name the recorders write to `db.yaml` (hooks, Win32, evdev,
    /// egui). Each is already canonical, so these strings must never change.
    const PERSISTED_KEY_NAMES: &[&str] = &[
        "esc",
        "ctrl",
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
    ];

    /// Aliases accepted on load today, and the name each one is stored as.
    const KEY_ALIASES: &[(&str, &str)] = &[
        ("escape", "esc"),
        ("control", "ctrl"),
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
            assert_eq!(normalize_key_name(name), *name, "{name:?} changed");
        }
        for (alias, name) in KEY_ALIASES {
            assert_eq!(normalize_key_name(alias), *name, "alias {alias:?}");
        }
    }

    #[test]
    fn normalize_keys_drops_blanks() {
        let keys = vec!["Ctrl".to_string(), "  ".to_string(), "A".to_string()];
        assert_eq!(normalize_keys(&keys), vec!["ctrl", "a"]);
    }

    #[test]
    fn failsafe_chord_requires_alt() {
        assert!(!is_failsafe_chord(&[
            "ctrl".into(),
            "esc".into(),
            "shift".into(),
        ]));
        assert!(is_failsafe_chord(&[
            "ctrl".into(),
            "alt".into(),
            "esc".into(),
            "shift".into(),
        ]));
        assert!(is_failsafe_chord(&[
            "ctrl".into(),
            "ralt".into(),
            "esc".into(),
            "rshift".into(),
        ]));
    }

    #[test]
    fn failsafe_modifiers_accept_left_right() {
        let mut pressed = HashSet::new();
        pressed.insert("ctrl");
        pressed.insert("ralt");
        pressed.insert("rshift");
        assert!(failsafe_modifiers_held(&pressed));
        pressed.remove("ralt");
        assert!(!failsafe_modifiers_held(&pressed));
    }

    #[test]
    fn continue_key_rejects_empty_and_failsafe() {
        assert_eq!(
            validate_continue_key(&[]).unwrap_err(),
            KeyError::ContinueKeyNotSet
        );
        let failsafe = vec![
            "Escape".to_string(),
            "Control".to_string(),
            "alt".to_string(),
            "shift".to_string(),
        ];
        let err = validate_continue_key(&failsafe).unwrap_err();
        assert_eq!(err, KeyError::ContinueKeyIsFailsafe);
        assert!(err.to_string().contains("failsafe"));
        assert_eq!(
            validate_continue_key(&["F9".to_string()]).unwrap(),
            vec!["f9"]
        );
    }
}
