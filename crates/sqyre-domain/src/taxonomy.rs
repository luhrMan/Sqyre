//! Single source of truth for action type metadata (label, description, categories,
//! icon, color key, delay class).
//!
//! Keyed by [`ActionType`]; the lookups are methods on it. Labels are used by
//! the executor (action logs) as well as the UI. Category labels
//! (`color_category`) drive both the Add Action picker and Appearance color
//! buckets; column order lives in `sqyre_ui::model`
//! ([`sqyre_ui::model::ACTION_PICKER_CATEGORIES`]). Keep wire keys stable.
//!
//! # Adding a kind
//!
//! 1. Registry row in [`crate::action::wire_keys`] (`define_action_wire_keys!`)
//! 2. Row in [`ACTION_TYPE_TABLE`] below (`every_type_has_one_row` checks it)
//! 3. `ActionKind` variant with its serde field attributes + `ActionKind::blank`
//!    defaults (an exhaustive match)
//! 4. A non-default instance in `sqyre-serialize/tests/fixtures/every_action.yaml`
//!    (`every_action_fixture_covers_every_type` checks it)
//! 5. Exhaustive matches: edit UI, executor dispatch, `display_params` / `display_name` /
//!    `children` (and optional validate / rename / bindings)

use crate::action::ActionType;
use crate::color::{
    ACTION_COLOR_KEY_CONTROL_FLOW, ACTION_COLOR_KEY_DETECTION, ACTION_COLOR_KEY_MISCELLANEOUS,
    ACTION_COLOR_KEY_MOUSE_KEYBOARD, ACTION_COLOR_KEY_VARIABLES, ACTION_COLOR_KEY_WAIT,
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

/// Static metadata for one action type.
#[derive(Debug, Clone, Copy)]
pub struct ActionTypeMeta {
    pub action_type: ActionType,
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
        action_type: ActionType::Move,
        label: "Mouse Move",
        description: "Moves the mouse cursor to a target position.",
        color_category: "Mouse & Keyboard",
        color_key: ACTION_COLOR_KEY_MOUSE_KEYBOARD,
        icon: "➔",
        delay_class: DelayClass::Mouse,
    },
    ActionTypeMeta {
        action_type: ActionType::Click,
        label: "Click",
        description: "Clicks a mouse button at the current cursor position.",
        color_category: "Mouse & Keyboard",
        color_key: ACTION_COLOR_KEY_MOUSE_KEYBOARD,
        icon: "⬇",
        delay_class: DelayClass::Mouse,
    },
    ActionTypeMeta {
        action_type: ActionType::Key,
        label: "Key",
        description: "Presses or releases a single keyboard key.",
        color_category: "Mouse & Keyboard",
        color_key: ACTION_COLOR_KEY_MOUSE_KEYBOARD,
        icon: "⬇",
        delay_class: DelayClass::Keyboard,
    },
    ActionTypeMeta {
        action_type: ActionType::Type,
        label: "Type",
        description: "Types out a string of text, one character at a time.",
        color_category: "Mouse & Keyboard",
        color_key: ACTION_COLOR_KEY_MOUSE_KEYBOARD,
        icon: "⌨",
        delay_class: DelayClass::Keyboard,
    },
    ActionTypeMeta {
        action_type: ActionType::ImageSearch,
        label: "Image Search",
        description: "Searches a screen region for images and saves match coordinates.",
        color_category: "Detection",
        color_key: ACTION_COLOR_KEY_DETECTION,
        icon: "🔍",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Ocr,
        label: "OCR",
        description:
            "Reads text from a screen region; runs nested actions when the target is found.",
        color_category: "Detection",
        color_key: ACTION_COLOR_KEY_DETECTION,
        icon: "🔤",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::FindPixel,
        label: "Find pixel",
        description: "Scans a region for a pixel color; runs nested actions when found.",
        color_category: "Detection",
        color_key: ACTION_COLOR_KEY_DETECTION,
        icon: "🎨",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::SetVariable,
        label: "Set",
        description:
            "Assigns a value to a variable; arithmetic expressions and {refs} are evaluated.",
        color_category: "Variables",
        color_key: ACTION_COLOR_KEY_VARIABLES,
        icon: "x",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::SaveVariable,
        label: "Save to",
        description: "Writes a variable's value out to a file or the clipboard.",
        color_category: "Variables",
        color_key: ACTION_COLOR_KEY_VARIABLES,
        icon: "💾",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Loop,
        label: "Loop",
        description: "Repeats its sub-actions a set number of times.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "↻",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::While,
        label: "While",
        description: "Repeats its sub-actions while conditions remain true.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "↻",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::LoopJump,
        label: "Break / Continue",
        description: "Break exits the innermost loop; Continue skips to its next iteration.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "⏹",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::ForEachRow,
        label: "For each row",
        description: "Runs its sub-actions once per row of a list source.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "☰",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::ForEachCell,
        label: "For each cell",
        description: "Runs its sub-actions once per selected search-area cell (no Image Search).",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "▦",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Conditional,
        label: "If",
        description: "Runs its sub-actions only when the conditions are true.",
        color_category: "Control flow",
        color_key: ACTION_COLOR_KEY_CONTROL_FLOW,
        icon: "?",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Wait,
        label: "Wait",
        description: "Sleeps for a duration or until you press the continue key.",
        color_category: "Wait",
        color_key: ACTION_COLOR_KEY_WAIT,
        icon: "⏱",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Prompt,
        label: "Prompt",
        description: "Asks for items, areas, text, or other catalog picks and stores the answers in variables.",
        color_category: "Wait",
        color_key: ACTION_COLOR_KEY_WAIT,
        icon: "💬",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::FocusWindow,
        label: "Focus window",
        description: "Brings a window to the front, matched by program and title.",
        color_category: "Miscellaneous",
        color_key: ACTION_COLOR_KEY_MISCELLANEOUS,
        icon: "👁",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::RunMacro,
        label: "Run macro",
        description: "Runs another macro inline as a sub-routine.",
        color_category: "Miscellaneous",
        color_key: ACTION_COLOR_KEY_MISCELLANEOUS,
        icon: "▶",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::NavigateSelect,
        label: "Navigate Select",
        description:
            "Navigates an atlas of search areas and points with chords; Nav Key children branch on custom keys.",
        color_category: "Miscellaneous",
        color_key: ACTION_COLOR_KEY_MISCELLANEOUS,
        icon: "⌖",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::NavigateKey,
        label: "Nav Key",
        description: "Under Navigate Select: when this chord is pressed, runs nested actions.",
        color_category: "Miscellaneous",
        color_key: ACTION_COLOR_KEY_MISCELLANEOUS,
        // ⌨-family / Misc Technical glyphs (⎇) often tofu in egui fonts.
        icon: "🔑",
        delay_class: DelayClass::None,
    },
];

/// All action type metadata rows (picker order).
pub fn action_type_table() -> &'static [ActionTypeMeta] {
    ACTION_TYPE_TABLE
}

impl ActionType {
    /// This type's taxonomy row.
    pub fn meta(self) -> &'static ActionTypeMeta {
        ACTION_TYPE_TABLE
            .iter()
            .find(|m| m.action_type == self)
            .expect("every ActionType has a taxonomy row (every_type_has_one_row)")
    }

    pub fn label(self) -> &'static str {
        self.meta().label
    }

    pub fn description(self) -> &'static str {
        self.meta().description
    }

    /// Picker column and Appearance color-bucket label.
    pub fn color_category(self) -> &'static str {
        self.meta().color_category
    }

    /// Settings pastel override key ([`ACTION_COLOR_KEY_*`](crate::color)).
    pub fn color_key(self) -> &'static str {
        self.meta().color_key
    }

    /// Static tree-pill glyph.
    pub fn icon(self) -> &'static str {
        self.meta().icon
    }

    /// Mouse/keyboard delay class for post-action sleep.
    pub fn delay_class(self) -> DelayClass {
        self.meta().delay_class
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::ACTION_COLOR_KEY_DEFAULT;

    #[test]
    fn every_type_has_one_row() {
        assert_eq!(ACTION_TYPE_TABLE.len(), ActionType::ALL.len());
        assert_eq!(ACTION_KIND_COUNT, ActionType::ALL.len());
        for &t in ActionType::ALL {
            let rows = ACTION_TYPE_TABLE
                .iter()
                .filter(|m| m.action_type == t)
                .count();
            assert_eq!(rows, 1, "{t:?} needs exactly one taxonomy row");
            assert_eq!(t.meta().action_type, t);
        }
    }

    #[test]
    fn every_row_has_a_color_bucket_and_label() {
        for m in ACTION_TYPE_TABLE {
            assert!(!m.label.is_empty(), "{:?}", m.action_type);
            assert!(!m.color_category.is_empty(), "{:?}", m.action_type);
            assert_ne!(m.color_key, ACTION_COLOR_KEY_DEFAULT, "{:?}", m.action_type);
        }
    }

    #[test]
    fn control_flow_color_buckets() {
        for t in [
            ActionType::Loop,
            ActionType::ForEachRow,
            ActionType::ForEachCell,
            ActionType::Conditional,
        ] {
            assert_eq!(t.color_category(), "Control flow");
            assert_eq!(t.color_key(), ACTION_COLOR_KEY_CONTROL_FLOW);
        }
        assert_eq!(ActionType::NavigateSelect.color_category(), "Miscellaneous");
        assert_eq!(
            ActionType::NavigateSelect.color_key(),
            ACTION_COLOR_KEY_MISCELLANEOUS
        );
        assert_eq!(ActionType::NavigateKey.icon(), "🔑");
    }

    #[test]
    fn wait_uses_wait_bucket() {
        assert_eq!(ActionType::Wait.color_category(), "Wait");
        assert_eq!(ActionType::Wait.color_key(), ACTION_COLOR_KEY_WAIT);
    }

    #[test]
    fn mouse_keyboard_delay_classes() {
        assert_eq!(ActionType::Move.delay_class(), DelayClass::Mouse);
        assert_eq!(ActionType::Click.delay_class(), DelayClass::Mouse);
        assert_eq!(ActionType::Key.delay_class(), DelayClass::Keyboard);
        assert_eq!(ActionType::Type.delay_class(), DelayClass::Keyboard);
        assert_eq!(ActionType::Wait.delay_class(), DelayClass::None);
    }
}
