//! Single source of truth for action type metadata (label, description, categories,
//! icon, delay class).
//!
//! Keyed by [`ActionType`]; the lookups are methods on it. Labels are used by
//! the executor (action logs) as well as the UI. [`ActionCategory`] drives
//! both the Add Action picker columns and the Appearance colors.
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

/// Number of addable [`crate::ActionKind`] variants / taxonomy rows.
///
/// Derived from [`ACTION_TYPE_TABLE`].
pub const ACTION_KIND_COUNT: usize = ACTION_TYPE_TABLE.len();

crate::string_enum! {
    /// An action type's group: its Add Action picker column and its macro
    /// tree color (Settings → Appearance). Wire keys name the color
    /// preferences; [`Self::ALL`] is picker and Appearance order.
    #[derive(PartialOrd, Ord, Hash)]
    pub enum ActionCategory {
        MouseKeyboard = "mouse_keyboard" => "Mouse & Keyboard",
        Detection = "detection" => "Detection",
        Variables = "variables" => "Variables",
        ControlFlow = "control_flow" => "Control flow",
        Wait = "wait" => "Wait",
        Miscellaneous = "miscellaneous" => "Miscellaneous",
    }
}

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
    pub category: ActionCategory,
    /// Static tree-pill glyph (Click/Key may override by press state in UI).
    pub icon: &'static str,
    pub delay_class: DelayClass,
}

const ACTION_TYPE_TABLE: &[ActionTypeMeta] = &[
    ActionTypeMeta {
        action_type: ActionType::Move,
        label: "Mouse Move",
        description: "Moves the mouse cursor to a target position.",
        category: ActionCategory::MouseKeyboard,
        icon: "➔",
        delay_class: DelayClass::Mouse,
    },
    ActionTypeMeta {
        action_type: ActionType::Click,
        label: "Click",
        description: "Clicks a mouse button at the current cursor position.",
        category: ActionCategory::MouseKeyboard,
        icon: "⬇",
        delay_class: DelayClass::Mouse,
    },
    ActionTypeMeta {
        action_type: ActionType::Key,
        label: "Key",
        description: "Presses or releases a single keyboard key.",
        category: ActionCategory::MouseKeyboard,
        icon: "⬇",
        delay_class: DelayClass::Keyboard,
    },
    ActionTypeMeta {
        action_type: ActionType::Type,
        label: "Type",
        description: "Types out a string of text, one character at a time.",
        category: ActionCategory::MouseKeyboard,
        icon: "⌨",
        delay_class: DelayClass::Keyboard,
    },
    ActionTypeMeta {
        action_type: ActionType::ImageSearch,
        label: "Image Search",
        description: "Searches a screen region for images and saves match coordinates.",
        category: ActionCategory::Detection,
        icon: "🔍",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Ocr,
        label: "OCR",
        description:
            "Reads text from a screen region; runs nested actions when the target is found.",
        category: ActionCategory::Detection,
        icon: "🔤",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::FindPixel,
        label: "Find pixel",
        description: "Scans a region for a pixel color; runs nested actions when found.",
        category: ActionCategory::Detection,
        icon: "🎨",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::SetVariable,
        label: "Set",
        description:
            "Assigns a value to a variable; arithmetic expressions and {refs} are evaluated.",
        category: ActionCategory::Variables,
        icon: "x",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::SaveVariable,
        label: "Save to",
        description: "Writes a variable's value out to a file or the clipboard.",
        category: ActionCategory::Variables,
        icon: "💾",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Loop,
        label: "Loop",
        description: "Repeats its sub-actions a set number of times.",
        category: ActionCategory::ControlFlow,
        icon: "↻",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::While,
        label: "While",
        description: "Repeats its sub-actions while conditions remain true.",
        category: ActionCategory::ControlFlow,
        icon: "↻",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::LoopJump,
        label: "Break / Continue",
        description: "Break exits the innermost loop; Continue skips to its next iteration.",
        category: ActionCategory::ControlFlow,
        icon: "⏹",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::ForEachRow,
        label: "For each row",
        description: "Runs its sub-actions once per row of a list source.",
        category: ActionCategory::ControlFlow,
        icon: "☰",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::ForEachCell,
        label: "For each cell",
        description: "Runs its sub-actions once per selected search-area cell (no Image Search).",
        category: ActionCategory::ControlFlow,
        icon: "▦",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Conditional,
        label: "If",
        description: "Runs its sub-actions only when the conditions are true.",
        category: ActionCategory::ControlFlow,
        icon: "?",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Wait,
        label: "Wait",
        description: "Sleeps for a duration or until you press the continue key.",
        category: ActionCategory::Wait,
        icon: "⏱",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::Prompt,
        label: "Prompt",
        description: "Asks for items, areas, text, or other catalog picks and stores the answers in variables.",
        category: ActionCategory::Wait,
        icon: "💬",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::FocusWindow,
        label: "Focus window",
        description: "Brings a window to the front, matched by program and title.",
        category: ActionCategory::Miscellaneous,
        icon: "👁",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::RunMacro,
        label: "Run macro",
        description: "Runs another macro inline as a sub-routine.",
        category: ActionCategory::Miscellaneous,
        icon: "▶",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::NavigateSelect,
        label: "Navigate Select",
        description:
            "Navigates an atlas of search areas and points with chords; Nav Key children branch on custom keys.",
        category: ActionCategory::Miscellaneous,
        icon: "⌖",
        delay_class: DelayClass::None,
    },
    ActionTypeMeta {
        action_type: ActionType::NavigateKey,
        label: "Nav Key",
        description: "Under Navigate Select: when this chord is pressed, runs nested actions.",
        category: ActionCategory::Miscellaneous,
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

    /// Picker column and macro tree color.
    pub fn category(self) -> ActionCategory {
        self.meta().category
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
    fn every_row_has_a_label() {
        for m in ACTION_TYPE_TABLE {
            assert!(!m.label.is_empty(), "{:?}", m.action_type);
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
            assert_eq!(t.category(), ActionCategory::ControlFlow);
        }
        assert_eq!(
            ActionType::NavigateSelect.category(),
            ActionCategory::Miscellaneous
        );
        assert_eq!(ActionType::NavigateKey.icon(), "🔑");
    }

    #[test]
    fn wait_uses_wait_bucket() {
        assert_eq!(ActionType::Wait.category(), ActionCategory::Wait);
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
