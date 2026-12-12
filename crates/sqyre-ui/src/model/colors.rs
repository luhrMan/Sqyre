//! Action tree color keys, pastels, and custom overrides.
//!
use sqyre_domain::{parse_hex_color, ActionCategory};
use sqyre_persist::ActionColorPrefs;

/// The user's category color overrides, parsed from settings. The theme keeps
/// one per egui context (`theme::action_color`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ActionColorOverrides {
    by_category: Vec<(ActionCategory, [u8; 4])>,
}

impl ActionColorOverrides {
    /// Every category whose preference holds a valid hex color.
    pub(crate) fn from_prefs(prefs: &ActionColorPrefs) -> Self {
        let by_category = ActionCategory::ALL
            .iter()
            .filter_map(|&c| parse_hex_color(prefs.get(c)).map(|rgba| (c, rgba)))
            .collect();
        Self { by_category }
    }

    /// Pastel of `category`: the override when one is set, otherwise the
    /// built-in pastel.
    pub(crate) fn pastel(&self, category: ActionCategory, is_dark: bool) -> [u8; 4] {
        self.by_category
            .iter()
            .find(|(c, _)| *c == category)
            .map(|&(_, rgba)| rgba)
            .unwrap_or_else(|| default_category_pastel(category, is_dark))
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

/// Built-in pastel of `category`, ignoring user overrides.
pub(crate) fn default_category_pastel(category: ActionCategory, is_dark: bool) -> [u8; 4] {
    use ActionCategory as C;
    if is_dark {
        return match category {
            C::Wait => [0x7B, 0x4E, 0x3E, 0xFF],
            C::MouseKeyboard => [0x5E, 0x6B, 0x4A, 0xFF],
            C::Detection => [0x5A, 0x4A, 0x44, 0xFF],
            C::Variables => [0x2A, 0x42, 0x54, 0xFF],
            C::ControlFlow => [0x3A, 0x5A, 0x58, 0xFF],
            C::Miscellaneous => [0x8A, 0x45, 0x68, 0xFF],
        };
    }
    match category {
        C::Wait => [0xC9, 0x8D, 0x6A, 0xFF],
        C::MouseKeyboard => [0xA1, 0xB0, 0x7A, 0xFF],
        C::Detection => [0xB4, 0x9A, 0x84, 0xFF],
        C::Variables => [0x5E, 0x8F, 0xB0, 0xFF],
        C::ControlFlow => [0x7A, 0xB8, 0xB0, 0xFF],
        C::Miscellaneous => [0xE0, 0x90, 0xB0, 0xFF],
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
