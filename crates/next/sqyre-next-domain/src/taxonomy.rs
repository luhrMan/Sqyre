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
//! 2. Arm in [`ActionType::meta`] below (an exhaustive match); its place in
//!    the wire-key registry is its picker place
//! 3. `ActionKind` variant with its serde field attributes + `ActionKind::blank`
//!    defaults (an exhaustive match)
//! 4. A non-default instance in `sqyre-next-serialize/tests/fixtures/every_action.yaml`
//!    (`every_action_fixture_covers_every_type` checks it)
//! 5. Exhaustive matches: edit UI, executor dispatch, `display_params` / `display_name` /
//!    `children` (and optional validate / rename / bindings)

use crate::action::ActionType;

/// Number of addable [`crate::ActionKind`] variants / taxonomy rows.
///
pub const ACTION_KIND_COUNT: usize = ActionType::ALL.len();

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
}

impl ActionType {
    /// This type's metadata.
    pub const fn meta(self) -> &'static ActionTypeMeta {
        match self {
            Self::Move => &ActionTypeMeta {
            action_type: Self::Move,
            label: "Mouse Move",
            description: "Moves the mouse cursor to a target position.",
            category: ActionCategory::MouseKeyboard,
            icon: "➔",
            },
            Self::Click => &ActionTypeMeta {
            action_type: Self::Click,
            label: "Click",
            description: "Clicks a mouse button at the current cursor position.",
            category: ActionCategory::MouseKeyboard,
            icon: "⬇",
            },
            Self::Scroll => &ActionTypeMeta {
            action_type: Self::Scroll,
            label: "Scroll",
            description: "Turns the mouse wheel three notches up or down.",
            category: ActionCategory::MouseKeyboard,
            icon: "↕",
            },
            Self::Key => &ActionTypeMeta {
            action_type: Self::Key,
            label: "Key",
            description: "Presses or releases a single keyboard key.",
            category: ActionCategory::MouseKeyboard,
            icon: "⬇",
            },
            Self::Type => &ActionTypeMeta {
            action_type: Self::Type,
            label: "Type",
            description: "Types out a string of text, one character at a time.",
            category: ActionCategory::MouseKeyboard,
            icon: "⌨",
            },
            Self::ImageSearch => &ActionTypeMeta {
            action_type: Self::ImageSearch,
            label: "Image Search",
            description: "Searches a screen region for images and saves match coordinates.",
            category: ActionCategory::Detection,
            icon: "🔍",
            },
            Self::Ocr => &ActionTypeMeta {
            action_type: Self::Ocr,
            label: "OCR",
            description:
                "Reads text from a screen region; runs nested actions when the target is found.",
            category: ActionCategory::Detection,
            icon: "🔤",
            },
            Self::FindPixel => &ActionTypeMeta {
            action_type: Self::FindPixel,
            label: "Find pixel",
            description: "Scans a region for a pixel color; runs nested actions when found.",
            category: ActionCategory::Detection,
            icon: "🎨",
            },
            Self::SetVariable => &ActionTypeMeta {
            action_type: Self::SetVariable,
            label: "Set",
            description:
                "Assigns a value to a variable; arithmetic expressions and {refs} are evaluated.",
            category: ActionCategory::Variables,
            icon: "x",
            },
            Self::SaveVariable => &ActionTypeMeta {
            action_type: Self::SaveVariable,
            label: "Save to",
            description: "Writes a variable's value out to a file or the clipboard.",
            category: ActionCategory::Variables,
            icon: "💾",
            },
            Self::Loop => &ActionTypeMeta {
            action_type: Self::Loop,
            label: "Loop",
            description: "Repeats its sub-actions a set number of times.",
            category: ActionCategory::ControlFlow,
            icon: "↻",
            },
            Self::While => &ActionTypeMeta {
            action_type: Self::While,
            label: "While",
            description: "Repeats its sub-actions while conditions remain true.",
            category: ActionCategory::ControlFlow,
            icon: "↻",
            },
            Self::LoopJump => &ActionTypeMeta {
            action_type: Self::LoopJump,
            label: "Break / Continue",
            description: "Break exits the innermost loop; Continue skips to its next iteration.",
            category: ActionCategory::ControlFlow,
            icon: "⏹",
            },
            Self::ForEachRow => &ActionTypeMeta {
            action_type: Self::ForEachRow,
            label: "For each row",
            description: "Runs its sub-actions once per row of a list source.",
            category: ActionCategory::ControlFlow,
            icon: "☰",
            },
            Self::ForEachCell => &ActionTypeMeta {
            action_type: Self::ForEachCell,
            label: "For each cell",
            description: "Runs its sub-actions once per selected search-area cell (no Image Search).",
            category: ActionCategory::ControlFlow,
            icon: "▦",
            },
            Self::Conditional => &ActionTypeMeta {
            action_type: Self::Conditional,
            label: "If",
            description: "Runs its sub-actions only when the conditions are true.",
            category: ActionCategory::ControlFlow,
            icon: "?",
            },
            Self::Wait => &ActionTypeMeta {
            action_type: Self::Wait,
            label: "Wait",
            description: "Sleeps for a duration or until you press the continue key.",
            category: ActionCategory::Wait,
            icon: "⏱",
            },
            Self::Prompt => &ActionTypeMeta {
            action_type: Self::Prompt,
            label: "Prompt",
            description: "Asks for items, areas, text, or other catalog picks and stores the answers in variables.",
            category: ActionCategory::Wait,
            icon: "💬",
            },
            Self::FocusWindow => &ActionTypeMeta {
            action_type: Self::FocusWindow,
            label: "Focus window",
            description: "Brings a window to the front, matched by program and title.",
            category: ActionCategory::Miscellaneous,
            icon: "👁",
            },
            Self::RunMacro => &ActionTypeMeta {
            action_type: Self::RunMacro,
            label: "Run macro",
            description: "Runs another macro inline as a sub-routine.",
            category: ActionCategory::Miscellaneous,
            icon: "▶",
            },
            Self::NavigateSelect => &ActionTypeMeta {
            action_type: Self::NavigateSelect,
            label: "Navigate Select",
            description:
                "Navigates an atlas of search areas and points with chords; Nav Key children branch on custom keys.",
            category: ActionCategory::Miscellaneous,
            icon: "⌖",
            },
            Self::NavigateKey => &ActionTypeMeta {
            action_type: Self::NavigateKey,
            label: "Nav Key",
            description: "Under Navigate Select: when this chord is pressed, runs nested actions.",
            category: ActionCategory::Miscellaneous,
            // ⌨-family / Misc Technical glyphs (⎇) often tofu in egui fonts.
            icon: "🔑",
            },
        }
    }
}

const ACTION_TYPE_TABLE: [ActionTypeMeta; ActionType::ALL.len()] = {
    let mut table = [*ActionType::Move.meta(); ActionType::ALL.len()];
    let mut i = 0;
    while i < table.len() {
        table[i] = *ActionType::ALL[i].meta();
        i += 1;
    }
    table
};

/// Every type's metadata, in [`ActionType::ALL`] (picker) order.
pub fn action_type_table() -> &'static [ActionTypeMeta] {
    &ACTION_TYPE_TABLE
}

impl ActionType {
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
}

impl crate::ActionKind {
    /// Which of the macro's input delays follows this action (playback-input.md):
    /// the mouse delay after a mouse press, a scroll or a move, the keyboard
    /// delay after a key press or typed text.
    #[deny(clippy::wildcard_enum_match_arm)]
    pub const fn delay_class(&self) -> DelayClass {
        use crate::ActionKind::*;
        match self {
            Move { .. } | Click { .. } | Scroll { .. } => DelayClass::Mouse,
            Key { .. } | Type { .. } => DelayClass::Keyboard,
            Loop { .. }
            | While { .. }
            | Conditional { .. }
            | ImageSearch(_)
            | Ocr(_)
            | FindPixel(_)
            | ForEachRow { .. }
            | ForEachCell { .. }
            | Wait { .. }
            | Prompt { .. }
            | SetVariable { .. }
            | SaveVariable { .. }
            | FocusWindow { .. }
            | RunMacro { .. }
            | NavigateSelect(_)
            | NavigateKey { .. }
            | LoopJump { .. } => DelayClass::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_every_type_in_order() {
        assert_eq!(ACTION_KIND_COUNT, ActionType::ALL.len());
        for (m, &t) in ACTION_TYPE_TABLE.iter().zip(ActionType::ALL) {
            assert_eq!(m.action_type, t);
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

    /// playback-input.md: the mouse delay follows a mouse press, a scroll or
    /// a move; the keyboard delay a key press or typed text.
    #[test]
    fn the_delay_after_an_action_comes_from_the_action() {
        use crate::ActionKind;
        let class = |t| ActionKind::blank(t).delay_class();
        assert_eq!(class(ActionType::Move), DelayClass::Mouse);
        assert_eq!(class(ActionType::Click), DelayClass::Mouse);
        assert_eq!(class(ActionType::Scroll), DelayClass::Mouse);
        assert_eq!(class(ActionType::Key), DelayClass::Keyboard);
        assert_eq!(class(ActionType::Type), DelayClass::Keyboard);
        assert_eq!(class(ActionType::Wait), DelayClass::None);
    }
}
