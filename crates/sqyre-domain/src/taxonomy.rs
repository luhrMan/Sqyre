//! Single source of truth for action type metadata (label, description, categories,
//! icon, color key, delay class).
//!
//! Labels are used by the executor (action logs) as well as the UI. Category
//! labels (`color_category`) drive both the Add Action picker and Appearance
//! color buckets; column order lives in `sqyre-ui-model`
//! ([`sqyre_ui_model::ACTION_PICKER_CATEGORIES`]). Keep wire `type_key` values
//! stable.
//!
//! # Adding a kind
//!
//! 1. Registry row in [`crate::action::wire_keys`] (`define_action_wire_keys!`)
//! 2. Row in [`ACTION_TYPE_TABLE`] below
//! 3. `ActionKind` variant + `blank_kind` defaults
//! 4. Serde wire struct / `From` mirrors in `action_serde`
//! 5. Exhaustive matches: edit UI, executor dispatch, `display_params` / `display_name` /
//!    `children` (and optional validate / rename / bindings)

use crate::color::{
    ACTION_COLOR_KEY_CONTROL_FLOW, ACTION_COLOR_KEY_DEFAULT, ACTION_COLOR_KEY_DETECTION,
    ACTION_COLOR_KEY_MISCELLANEOUS, ACTION_COLOR_KEY_MOUSE_KEYBOARD, ACTION_COLOR_KEY_VARIABLES,
    ACTION_COLOR_KEY_WAIT,
};

/// Number of addable [`crate::ActionKind`] variants / taxonomy rows.
///
/// Derived from [`ACTION_TYPE_TABLE`].
pub const ACTION_KIND_COUNT: usize = ACTION_TYPE_TABLE.len();

/// Post-action delay bucket for macro mouse/keyboard delay settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DelayClass {
    None,
    Mouse,
    Keyboard,
}

/// Static metadata for one action type key.
#[derive(Debug, Clone, Copy)]
pub struct ActionTypeMeta {
    pub type_key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// Picker column and Appearance color-bucket label (same IA as
    /// `ACTION_PICKER_CATEGORIES` / [`ACTION_COLOR_CATEGORIES`](crate::color::ACTION_COLOR_CATEGORIES)).
    pub color_category: &'static str,
    /// Settings pastel override key ([`ACTION_COLOR_KEY_*`](crate::color)).
    pub color_key: &'static str,
    /// Static tree-pill glyph (Click/Key may override by press state in UI).
    pub icon: &'static str,
    pub delay_class: DelayClass,
}

const ACTION_TYPE_TABLE: &[ActionTypeMeta] = &[
    ActionTypeMeta {
        type_key: "move",
        label: "Mouse Move",
        description: "Moves the mouse cursor to a target position.",
        color_category: "Mouse & Keyboard",
        color_key: ACTION_COLOR_KEY_MOUSE_KEYBOARD,
        icon: "➔",
        delay_class: DelayClass::Mouse,
    },
    ActionTypeMeta {
        type_key: "click",
        label: "Click",
        description: "Clicks a mouse button at the current cursor position.",
        color_category: "Mouse & Keyboard",
        color_key: ACTION_COLOR_KEY_MOUSE_KEYBOARD,
        icon: "⬇",
        delay_class: DelayClass::Mouse,
    },
    ActionTypeMeta {
        type_key: "key",
        label: "Key",
        description: "Presses or releases a single keyboard key.",
        color_category: "Mouse & Keyboard",
        color_key: ACTION_COLOR_KEY_MOUSE_KEYBOARD,
        icon: "⬇",
        delay_class: DelayClass::Keyboard,
    },
    ActionTypeMeta {
        type_key: "type",
        label: "Type",
        description: "Types out a string of text, one character at a time.",
        color_category: "Mouse & Keyboard",
        color_key: ACTION_COLOR_KEY_MOUSE_KEYBOARD,
        icon: "⌨",
        delay_class: DelayClass::Keyboard,
    },
    ActionTypeMeta {
        type_key: "imagesearch",
        label: "Image Search",
        description: "Searches a screen region for images and saves match coordinates.",
        color_category: "Detection",
        color_key: ACTION_COLOR_KEY_DETECTION,
        icon: "🔍",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "ocr",
        label: "OCR",
        description:
            "Reads text from a screen region; runs nested actions when the target is found.",
        color_category: "Detection",
        color_key: ACTION_COLOR_KEY_DETECTION,
        icon: "🔤",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "findpixel",
        label: "Find pixel",
        description: "Scans a region for a pixel color; runs nested actions when found.",
        color_category: "Detection",
        color_key: ACTION_COLOR_KEY_DETECTION,
        icon: "🎨",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "setvariable",
        label: "Set",
        description:
            "Assigns a value to a variable; arithmetic expressions and {refs} are evaluated.",
        color_category: "Variables",
        color_key: ACTION_COLOR_KEY_VARIABLES,
        icon: "x",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "savevariable",
        label: "Save to",
        description: "Writes a variable's value out to a file or the clipboard.",
        color_category: "Variables",
        color_key: ACTION_COLOR_KEY_VARIABLES,
        icon: "💾",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "loop",
        label: "Loop",
        description: "Repeats its sub-actions a set number of times.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "↻",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "while",
        label: "While",
        description: "Repeats its sub-actions while conditions remain true.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "↻",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "loopjump",
        label: "Break / Continue",
        description: "Break exits the innermost loop; Continue skips to its next iteration.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "⏹",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "foreachrow",
        label: "For each row",
        description: "Runs its sub-actions once per row of a list source.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "☰",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "foreachcell",
        label: "For each cell",
        description: "Runs its sub-actions once per selected search-area cell (no Image Search).",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "▦",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "conditional",
        label: "If",
        description: "Runs its sub-actions only when the conditions are true.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "?",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "wait",
        label: "Wait",
        description: "Pauses for a fixed number of milliseconds, then continues.",
        color_category: "Wait",
        color_key: ACTION_COLOR_KEY_WAIT,
        icon: "⏱",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "pause",
        label: "Pause",
        description: "Halts the macro until you press the continue key.",
        color_category: "Wait",
        color_key: ACTION_COLOR_KEY_WAIT,
        icon: "⏸",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "focuswindow",
        label: "Focus window",
        description: "Brings a window to the front, matched by program and title.",
        color_category: "Miscellaneous",
        color_key: ACTION_COLOR_KEY_MISCELLANEOUS,
        icon: "👁",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "runmacro",
        label: "Run macro",
        description: "Runs another macro inline as a sub-routine.",
        color_category: "Miscellaneous",
        color_key: ACTION_COLOR_KEY_MISCELLANEOUS,
        icon: "▶",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "navigateselect",
        label: "Navigate Select",
        description:
            "Navigates an atlas of search areas and points with chords; Nav Key children branch on custom keys.",
        color_category: "Miscellaneous",
        color_key: ACTION_COLOR_KEY_MISCELLANEOUS,
        icon: "⌖",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        type_key: "navigatekey",
        label: "Nav Key",
        description: "Under Navigate Select: when this chord is pressed, runs nested actions.",
        color_category: "Miscellaneous",
        color_key: ACTION_COLOR_KEY_MISCELLANEOUS,
        // ⌨-family / Misc Technical glyphs (⎇) often tofu in egui fonts.
        icon: "🔑",
        delay_class: DelayClass::None,
    },
];

fn lookup(action_type: &str) -> Option<&'static ActionTypeMeta> {
    let key = action_type.trim().to_ascii_lowercase();
    ACTION_TYPE_TABLE.iter().find(|m| m.type_key == key)
}

/// All known action type metadata rows (picker order).
pub fn action_type_table() -> &'static [ActionTypeMeta] {
    ACTION_TYPE_TABLE
}

pub fn action_type_label(action_type: &str) -> &'static str {
    lookup(action_type).map(|m| m.label).unwrap_or("Unknown")
}

pub fn action_type_description(action_type: &str) -> &'static str {
    lookup(action_type).map(|m| m.description).unwrap_or("")
}
/// Pastel color bucket label for tree/UI badges.
pub fn action_color_category(action_type: &str) -> &'static str {
    lookup(action_type).map(|m| m.color_category).unwrap_or("")
}

/// Settings pastel override key for an action type.
pub fn action_color_key(action_type: &str) -> &'static str {
    lookup(action_type)
        .map(|m| m.color_key)
        .unwrap_or(ACTION_COLOR_KEY_DEFAULT)
}

/// Static tree-pill glyph for an action type key.
pub fn action_icon(action_type: &str) -> &'static str {
    lookup(action_type).map(|m| m.icon).unwrap_or("?")
}

/// Mouse/keyboard delay class for post-action sleep.
pub fn action_delay_class(action_type: &str) -> DelayClass {
    lookup(action_type)
        .map(|m| m.delay_class)
        .unwrap_or(DelayClass::None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_len_matches_action_kind_count() {
        assert_eq!(
            ACTION_TYPE_TABLE.len(),
            ACTION_KIND_COUNT,
            "bump ACTION_KIND_COUNT when adding a taxonomy row / ActionKind"
        );
    }

    #[test]
    fn table_covers_picker_templates() {
        for m in ACTION_TYPE_TABLE {
            assert_eq!(action_type_label(m.type_key), m.label);
            assert_eq!(action_color_category(m.type_key), m.color_category);
            assert_eq!(action_color_key(m.type_key), m.color_key);
            assert_eq!(action_icon(m.type_key), m.icon);
            assert_eq!(action_delay_class(m.type_key), m.delay_class);
        }
        assert_eq!(action_type_label("nope"), "Unknown");
        assert_eq!(action_color_category("nope"), "");
        assert_eq!(action_color_key("nope"), ACTION_COLOR_KEY_DEFAULT);
        assert_eq!(action_delay_class("nope"), DelayClass::None);
    }

    #[test]
    fn every_taxonomy_row_has_blank_factory() {
        use crate::{Action, ActionKind};
        for m in ACTION_TYPE_TABLE {
            let kind = ActionKind::from_type_key(m.type_key).unwrap_or_else(|| {
                panic!(
                    "from_type_key missing for taxonomy type_key {:?}",
                    m.type_key
                )
            });
            let action = Action::new(kind);
            assert_eq!(
                action.type_key(),
                m.type_key,
                "blank type_key mismatch for {:?}",
                m.type_key
            );
            assert_ne!(
                action_type_label(m.type_key),
                "Unknown",
                "taxonomy label missing for {:?}",
                m.type_key
            );
        }
    }

    #[test]
    fn taxonomy_type_keys_are_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for m in ACTION_TYPE_TABLE {
            assert!(
                seen.insert(m.type_key),
                "duplicate taxonomy type_key {:?}",
                m.type_key
            );
        }
    }

    #[test]
    fn taxonomy_type_keys_match_wire_registry() {
        use crate::WIRE_TYPE_KEYS;
        let table: std::collections::BTreeSet<_> =
            ACTION_TYPE_TABLE.iter().map(|m| m.type_key).collect();
        let wire: std::collections::BTreeSet<_> = WIRE_TYPE_KEYS.iter().copied().collect();
        assert_eq!(
            table, wire,
            "ACTION_TYPE_TABLE type_keys must match WIRE_TYPE_KEYS (wire-key registry)"
        );
        assert_eq!(WIRE_TYPE_KEYS.len(), ACTION_KIND_COUNT);
    }

    #[test]
    fn control_flow_color_buckets() {
        assert_eq!(action_color_category("loop"), "Control flow");
        assert_eq!(action_color_key("loop"), ACTION_COLOR_KEY_CONTROL_FLOW);
        assert_eq!(action_color_category("foreachrow"), "Control flow");
        assert_eq!(
            action_color_key("foreachrow"),
            ACTION_COLOR_KEY_CONTROL_FLOW
        );
        assert_eq!(action_color_category("foreachcell"), "Control flow");
        assert_eq!(
            action_color_key("foreachcell"),
            ACTION_COLOR_KEY_CONTROL_FLOW
        );
        assert_eq!(action_color_category("conditional"), "Control flow");
        assert_eq!(
            action_color_key("conditional"),
            ACTION_COLOR_KEY_CONTROL_FLOW
        );
        assert_eq!(action_color_category("navigateselect"), "Miscellaneous");
        assert_eq!(
            action_color_key("navigateselect"),
            ACTION_COLOR_KEY_MISCELLANEOUS
        );
        assert_eq!(action_icon("navigatekey"), "🔑");
    }

    #[test]
    fn wait_pause_use_wait_bucket() {
        assert_eq!(action_color_category("wait"), "Wait");
        assert_eq!(action_color_category("pause"), "Wait");
        assert_eq!(action_color_key("wait"), ACTION_COLOR_KEY_WAIT);
        assert_eq!(action_color_key("pause"), ACTION_COLOR_KEY_WAIT);
    }

    #[test]
    fn mouse_keyboard_delay_classes() {
        assert_eq!(action_delay_class("move"), DelayClass::Mouse);
        assert_eq!(action_delay_class("click"), DelayClass::Mouse);
        assert_eq!(action_delay_class("key"), DelayClass::Keyboard);
        assert_eq!(action_delay_class("type"), DelayClass::Keyboard);
        assert_eq!(action_delay_class("wait"), DelayClass::None);
    }
}
