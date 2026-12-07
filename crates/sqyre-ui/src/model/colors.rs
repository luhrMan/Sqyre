//! Action tree color keys, pastels, and custom overrides.
//!
//! Hex parse/format helpers and category keys live in [`sqyre_domain::color`]
//! so vision and persist can use them without depending on UI chrome.

use sqyre_domain::{
    parse_hex_color, ACTION_COLOR_CATEGORIES, ACTION_COLOR_KEY_CONTROL_FLOW,
    ACTION_COLOR_KEY_DETECTION, ACTION_COLOR_KEY_MISCELLANEOUS, ACTION_COLOR_KEY_MOUSE_KEYBOARD,
    ACTION_COLOR_KEY_VARIABLES, ACTION_COLOR_KEY_WAIT,
};
use sqyre_persist::ActionColorPrefs;

/// The user's category color overrides, parsed from settings. The theme keeps
/// one per egui context (`theme::action_color`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ActionColorOverrides {
    by_key: Vec<(&'static str, [u8; 4])>,
}

impl ActionColorOverrides {
    /// Every category whose preference holds a valid hex color.
    pub(crate) fn from_prefs(prefs: &ActionColorPrefs) -> Self {
        let by_key = ACTION_COLOR_CATEGORIES
            .iter()
            .filter_map(|&(key, _)| parse_hex_color(prefs.get(key)).map(|c| (key, c)))
            .collect();
        Self { by_key }
    }

    /// Pastel of color category `color_key` ([`sqyre_domain::ActionType::color_key`]):
    /// the override when one is set, otherwise the built-in pastel.
    pub(crate) fn pastel(&self, color_key: &str, is_dark: bool) -> [u8; 4] {
        self.by_key
            .iter()
            .find(|(k, _)| *k == color_key)
            .map(|&(_, c)| c)
            .unwrap_or_else(|| default_category_pastel(color_key, is_dark))
    }
}

/// Fill for unset/unknown values: not a category, so never overridden.
pub(crate) fn warning_pastel(is_dark: bool) -> [u8; 4] {
    if is_dark {
        [0x8A, 0x5A, 0x2A, 0xFF]
    } else {
        [0xF0, 0xC0, 0x6A, 0xFF]
    }
}

/// Built-in pastel of color category `color_key`, ignoring user overrides.
pub(crate) fn default_category_pastel(color_key: &str, is_dark: bool) -> [u8; 4] {
    if is_dark {
        return match color_key {
            ACTION_COLOR_KEY_WAIT => [0x7B, 0x4E, 0x3E, 0xFF],
            ACTION_COLOR_KEY_MOUSE_KEYBOARD => [0x5E, 0x6B, 0x4A, 0xFF],
            ACTION_COLOR_KEY_DETECTION => [0x5A, 0x4A, 0x44, 0xFF],
            ACTION_COLOR_KEY_VARIABLES => [0x2A, 0x42, 0x54, 0xFF],
            ACTION_COLOR_KEY_CONTROL_FLOW => [0x3A, 0x5A, 0x58, 0xFF],
            ACTION_COLOR_KEY_MISCELLANEOUS => [0x8A, 0x45, 0x68, 0xFF],
            _ => [0x5C, 0x54, 0x49, 0xFF],
        };
    }
    match color_key {
        ACTION_COLOR_KEY_WAIT => [0xC9, 0x8D, 0x6A, 0xFF],
        ACTION_COLOR_KEY_MOUSE_KEYBOARD => [0xA1, 0xB0, 0x7A, 0xFF],
        ACTION_COLOR_KEY_DETECTION => [0xB4, 0x9A, 0x84, 0xFF],
        ACTION_COLOR_KEY_VARIABLES => [0x5E, 0x8F, 0xB0, 0xFF],
        ACTION_COLOR_KEY_CONTROL_FLOW => [0x7A, 0xB8, 0xB0, 0xFF],
        ACTION_COLOR_KEY_MISCELLANEOUS => [0xE0, 0x90, 0xB0, 0xFF],
        _ => [0xB2, 0xA4, 0x8E, 0xFF],
    }
}

/// Nested `{var}` chip fill.
pub(crate) fn nested_var_ref_color(is_dark: bool) -> [u8; 4] {
    if is_dark {
        [0x46, 0x62, 0x78, 0xFF]
    } else {
        [0x9E, 0xC4, 0xE3, 0xFF]
    }
}
