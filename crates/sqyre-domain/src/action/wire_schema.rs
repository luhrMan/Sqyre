//! Shared wire-field descriptors for macros and actions.
//!
//! Powers the YAML document check in `sqyre-serialize`, YAML autocomplete,
//! and drift tests, so autocomplete and validation cannot disagree about
//! allowed keys/enums.

use super::model::{
    ClickButton, ConditionOperator, ItemSortBy, ItemSortThen, LoopJumpMode, MatchGrouping,
    MatchMethod, MatchMode, MouseButton, NavPressMode, NavSelectDevice, PressState,
    PromptQuestionKind, RepeatMode, WaitMode,
};
use crate::variables::VariableType;
use crate::{Bounded, OcrMatchMode, HOTKEY_TRIGGER_PRESS, HOTKEY_TRIGGER_RELEASE};

/// How a YAML field is typed for schema / autocomplete.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WireFieldKind {
    String,
    Bool,
    Number,
    /// Number limited to a [`Bounded`] field's range.
    Bounded(Bounded),
    /// Untagged scalar: null | bool | number | string.
    Scalar,
    /// Coordinate / entity string ref.
    CoordRef,
    StringList,
    Enum(&'static [&'static str]),
    /// A single action (the macro `root`).
    Action,
    /// Array of nested objects described by `nested` on [`WireField`].
    ObjectList,
    /// Recursive action list (`subactions` / `elseactions`).
    ActionList,
}

#[derive(Debug, Clone, Copy)]
pub struct WireField {
    pub key: &'static str,
    pub kind: WireFieldKind,
    pub required: bool,
    /// Object fields when `kind` is [`WireFieldKind::ObjectList`].
    pub nested: &'static [WireField],
}

#[derive(Debug, Clone, Copy)]
pub struct ActionWireDesc {
    pub type_key: &'static str,
    pub fields: &'static [WireField],
}

const EMPTY: &[WireField] = &[];

const CLAUSE_FIELDS: &[WireField] = &[
    WireField {
        key: "left",
        kind: WireFieldKind::Scalar,
        required: false,
        nested: EMPTY,
    },
    WireField {
        key: "operator",
        kind: WireFieldKind::Enum(ConditionOperator::KEYS),
        required: false,
        nested: EMPTY,
    },
    WireField {
        key: "right",
        kind: WireFieldKind::Scalar,
        required: false,
        nested: EMPTY,
    },
];

const LIST_COLUMN_FIELDS: &[WireField] = &[
    WireField {
        key: "source",
        kind: WireFieldKind::String,
        required: false,
        nested: EMPTY,
    },
    WireField {
        key: "outputvar",
        kind: WireFieldKind::String,
        required: false,
        nested: EMPTY,
    },
    WireField {
        key: "isfile",
        kind: WireFieldKind::Bool,
        required: false,
        nested: EMPTY,
    },
    WireField {
        key: "skipblanklines",
        kind: WireFieldKind::Bool,
        required: false,
        nested: EMPTY,
    },
];

const ASSIGNMENT_FIELDS: &[WireField] = &[
    WireField {
        key: "variablename",
        kind: WireFieldKind::String,
        required: false,
        nested: EMPTY,
    },
    WireField {
        key: "value",
        kind: WireFieldKind::Scalar,
        required: false,
        nested: EMPTY,
    },
];

const VARIABLE_DECL_FIELDS: &[WireField] = &[
    WireField {
        key: "name",
        kind: WireFieldKind::String,
        required: false,
        nested: EMPTY,
    },
    WireField {
        key: "type",
        kind: WireFieldKind::Enum(VariableType::KEYS),
        required: false,
        nested: EMPTY,
    },
    WireField {
        key: "initialvalue",
        kind: WireFieldKind::String,
        required: false,
        nested: EMPTY,
    },
    WireField {
        key: "description",
        kind: WireFieldKind::String,
        required: false,
        nested: EMPTY,
    },
];

const HOTKEY_TRIGGER_VALUES: &[&str] = &[HOTKEY_TRIGGER_PRESS, HOTKEY_TRIGGER_RELEASE];

macro_rules! f {
    ($key:literal, $kind:expr) => {
        WireField {
            key: $key,
            kind: $kind,
            required: false,
            nested: EMPTY,
        }
    };
    (req $key:literal, $kind:expr) => {
        WireField {
            key: $key,
            kind: $kind,
            required: true,
            nested: EMPTY,
        }
    };
    ($key:literal, $kind:expr, $nested:expr) => {
        WireField {
            key: $key,
            kind: $kind,
            required: false,
            nested: $nested,
        }
    };
}

const LOOP_FIELDS: &[WireField] = &[
    f!(req "name", WireFieldKind::String),
    f!("count", WireFieldKind::Scalar),
    f!("subactions", WireFieldKind::ActionList),
];

const WHILE_FIELDS: &[WireField] = &[
    f!("name", WireFieldKind::String),
    f!("match", WireFieldKind::Enum(MatchMode::KEYS)),
    f!("clauses", WireFieldKind::ObjectList, CLAUSE_FIELDS),
    f!(
        "maxiterations",
        WireFieldKind::Bounded(Bounded::MAX_ITERATIONS)
    ),
    f!("subactions", WireFieldKind::ActionList),
];

const CONDITIONAL_FIELDS: &[WireField] = &[
    f!("name", WireFieldKind::String),
    f!("match", WireFieldKind::Enum(MatchMode::KEYS)),
    f!("clauses", WireFieldKind::ObjectList, CLAUSE_FIELDS),
    f!("subactions", WireFieldKind::ActionList),
    f!("elseactions", WireFieldKind::ActionList),
];

/// Wrap an action's specific wire fields in the shared [`DetectionBranch`]
/// wait/output/subaction tail used by image search, OCR, and find pixel.
macro_rules! detection_fields {
    ($($f:expr),* $(,)?) => {
        &[
            $($f,)*
            f!("repeatmode", WireFieldKind::Enum(RepeatMode::KEYS)),
            f!("waittilfoundseconds", WireFieldKind::Bounded(Bounded::WAIT_SECONDS)),
            f!("waittilfoundintervalms", WireFieldKind::Bounded(Bounded::WAIT_INTERVAL)),
            f!("maxiterations", WireFieldKind::Bounded(Bounded::MAX_ITERATIONS)),
            f!("outputxvariable", WireFieldKind::String),
            f!("outputyvariable", WireFieldKind::String),
            f!("grouping", WireFieldKind::Enum(MatchGrouping::KEYS)),
            f!("horizontal", WireFieldKind::String),
            f!("vertical", WireFieldKind::String),
            f!("subactions", WireFieldKind::ActionList),
            f!("elseactions", WireFieldKind::ActionList),
        ]
    };
}

const IMAGE_SEARCH_FIELDS: &[WireField] = detection_fields![
    f!(req "name", WireFieldKind::String),
    f!("targets", WireFieldKind::StringList),
    f!("targettags", WireFieldKind::StringList),
    f!("searcharea", WireFieldKind::CoordRef),
    f!(
        "tolerance",
        WireFieldKind::Bounded(Bounded::MATCH_TOLERANCE)
    ),
    f!("blur", WireFieldKind::Bounded(Bounded::BLUR)),
    f!(
        "matchscalepercent",
        WireFieldKind::Bounded(Bounded::MATCH_SCALE_PERCENT)
    ),
    f!("matchmethod", WireFieldKind::Enum(MatchMethod::KEYS)),
    f!("planeflip", WireFieldKind::Enum(crate::PlaneFlip::KEYS)),
    f!("sortby", WireFieldKind::Enum(ItemSortBy::KEYS)),
    f!("sortthen", WireFieldKind::Enum(ItemSortThen::KEYS)),
    f!("tagpriority", WireFieldKind::StringList),
];

const OCR_FIELDS: &[WireField] = detection_fields![
    f!("name", WireFieldKind::String),
    f!("target", WireFieldKind::String),
    f!("searcharea", WireFieldKind::CoordRef),
    f!("outputvariable", WireFieldKind::String),
    f!("matchmode", WireFieldKind::Enum(OcrMatchMode::KEYS)),
    f!("casesensitive", WireFieldKind::Bool),
    f!("blur", WireFieldKind::Bounded(Bounded::BLUR)),
    f!(
        "minthreshold",
        WireFieldKind::Bounded(Bounded::OCR_THRESHOLD)
    ),
    f!("resize", WireFieldKind::Bounded(Bounded::OCR_RESIZE)),
    f!("grayscale", WireFieldKind::Bool),
    f!("thresholdotsu", WireFieldKind::Bool),
    f!("thresholdinvert", WireFieldKind::Bool),
];

const FIND_PIXEL_FIELDS: &[WireField] = detection_fields![
    f!("name", WireFieldKind::String),
    f!("searcharea", WireFieldKind::CoordRef),
    f!("targetcolor", WireFieldKind::String),
    f!(
        "colortolerance",
        WireFieldKind::Bounded(Bounded::COLOR_TOLERANCE)
    ),
];

const FOREACH_ROW_FIELDS: &[WireField] = &[
    f!("name", WireFieldKind::String),
    f!("sources", WireFieldKind::ObjectList, LIST_COLUMN_FIELDS),
    f!("startrow", WireFieldKind::Scalar),
    f!("endrow", WireFieldKind::Scalar),
    f!("subactions", WireFieldKind::ActionList),
];

const FOREACH_CELL_FIELDS: &[WireField] = &[
    f!("name", WireFieldKind::String),
    f!("cells", WireFieldKind::CoordRef),
    f!("subactions", WireFieldKind::ActionList),
];

const WAIT_FIELDS: &[WireField] = &[
    f!("waitmode", WireFieldKind::Enum(WaitMode::KEYS)),
    f!("time", WireFieldKind::Scalar),
    f!("message", WireFieldKind::String),
    f!("continuekey", WireFieldKind::StringList),
    f!("passthrough", WireFieldKind::Bool),
];

const PROMPT_QUESTION_FIELDS: &[WireField] = &[
    f!("label", WireFieldKind::String),
    // Not schema-required: blank Prompt seeds an empty name (skip-serialized);
    // semantic validate still rejects empty names at run/edit time.
    f!("variablename", WireFieldKind::String),
    f!("kind", WireFieldKind::Enum(PromptQuestionKind::KEYS)),
];

const PROMPT_FIELDS: &[WireField] = &[
    f!("message", WireFieldKind::String),
    f!(
        "questions",
        WireFieldKind::ObjectList,
        PROMPT_QUESTION_FIELDS
    ),
];

const MOVE_FIELDS: &[WireField] = &[
    f!("point", WireFieldKind::CoordRef),
    f!("smooth", WireFieldKind::Bool),
    f!("smoothlow", WireFieldKind::Bounded(Bounded::SMOOTH_LOW)),
    f!("smoothhigh", WireFieldKind::Bounded(Bounded::SMOOTH_HIGH)),
    f!(
        "smoothdelayms",
        WireFieldKind::Bounded(Bounded::SMOOTH_DELAY)
    ),
];

const CLICK_FIELDS: &[WireField] = &[
    f!(req "button", WireFieldKind::Enum(ClickButton::KEYS)),
    f!("state", WireFieldKind::Enum(PressState::KEYS)),
];

const KEY_FIELDS: &[WireField] = &[
    f!(req "key", WireFieldKind::String),
    f!("state", WireFieldKind::Enum(PressState::KEYS)),
];

const TYPE_FIELDS: &[WireField] = &[
    f!("text", WireFieldKind::String),
    f!("delayms", WireFieldKind::Bounded(Bounded::TYPE_DELAY)),
];

const SET_VARIABLE_FIELDS: &[WireField] = &[f!(
    "assignments",
    WireFieldKind::ObjectList,
    ASSIGNMENT_FIELDS
)];

const SAVE_VARIABLE_FIELDS: &[WireField] = &[
    f!(req "variablename", WireFieldKind::String),
    f!("destination", WireFieldKind::String),
    f!("append", WireFieldKind::Bool),
    f!("appendnewline", WireFieldKind::Bool),
];

const FOCUS_WINDOW_FIELDS: &[WireField] = &[
    f!("processpath", WireFieldKind::String),
    f!("windowtitle", WireFieldKind::String),
    f!("previous", WireFieldKind::Bool),
];

const RUN_MACRO_FIELDS: &[WireField] = &[f!("macroname", WireFieldKind::String)];

const NAVIGATE_SELECT_FIELDS: &[WireField] = &[
    f!("program", WireFieldKind::String),
    f!("atlas", WireFieldKind::String),
    f!("chordup", WireFieldKind::StringList),
    f!("chorddown", WireFieldKind::StringList),
    f!("chordleft", WireFieldKind::StringList),
    f!("chordright", WireFieldKind::StringList),
    f!("chordselect", WireFieldKind::StringList),
    f!("chordback", WireFieldKind::StringList),
    f!("wrapedges", WireFieldKind::Bool),
    f!("movecursorwithnav", WireFieldKind::Bool),
    f!("smooth", WireFieldKind::Bool),
    f!("passthrough", WireFieldKind::Bool),
    f!("holdrepeat", WireFieldKind::Bool),
    f!("selectdevice", WireFieldKind::Enum(NavSelectDevice::KEYS)),
    f!("selectbutton", WireFieldKind::Enum(MouseButton::KEYS)),
    f!("selectkey", WireFieldKind::String),
    f!("selectpressmode", WireFieldKind::Enum(NavPressMode::KEYS)),
    f!("inatlas", WireFieldKind::String),
    f!("inrow", WireFieldKind::String),
    f!("incol", WireFieldKind::String),
    f!("incollection", WireFieldKind::String),
    f!("outputref", WireFieldKind::String),
    f!("outputatlas", WireFieldKind::String),
    f!("outputrow", WireFieldKind::String),
    f!("outputcol", WireFieldKind::String),
    f!("outputcollection", WireFieldKind::String),
    f!("subactions", WireFieldKind::ActionList),
];

const NAVIGATE_KEY_FIELDS: &[WireField] = &[
    f!("name", WireFieldKind::String),
    f!("chord", WireFieldKind::StringList),
    f!("exit", WireFieldKind::Bool),
    f!("subactions", WireFieldKind::ActionList),
];

const LOOP_JUMP_FIELDS: &[WireField] = &[f!(req "mode", WireFieldKind::Enum(LoopJumpMode::KEYS))];

const MACRO_FIELDS: &[WireField] = &[
    f!(req "name", WireFieldKind::String),
    f!(req "root", WireFieldKind::Action),
    f!("globaldelay", WireFieldKind::Number),
    f!("keyboarddelay", WireFieldKind::Number),
    f!("mousedelay", WireFieldKind::Number),
    f!("hotkey", WireFieldKind::StringList),
    f!("hotkey_trigger", WireFieldKind::Enum(HOTKEY_TRIGGER_VALUES)),
    f!("tags", WireFieldKind::StringList),
    f!("variables", WireFieldKind::ObjectList, VARIABLE_DECL_FIELDS),
];

/// Fields every action may carry beside its type-specific ones.
pub const ACTION_COMMON_FIELDS: &[WireField] = &[
    f!("disabled", WireFieldKind::Bool),
    f!("elseenabled", WireFieldKind::Bool),
];

/// Descriptors for every wire action type (same order as [`crate::ActionType::ALL`]).
pub const ACTION_WIRE_DESCS: &[ActionWireDesc] = &[
    ActionWireDesc {
        type_key: "loop",
        fields: LOOP_FIELDS,
    },
    ActionWireDesc {
        type_key: "while",
        fields: WHILE_FIELDS,
    },
    ActionWireDesc {
        type_key: "conditional",
        fields: CONDITIONAL_FIELDS,
    },
    ActionWireDesc {
        type_key: "imagesearch",
        fields: IMAGE_SEARCH_FIELDS,
    },
    ActionWireDesc {
        type_key: "ocr",
        fields: OCR_FIELDS,
    },
    ActionWireDesc {
        type_key: "findpixel",
        fields: FIND_PIXEL_FIELDS,
    },
    ActionWireDesc {
        type_key: "foreachrow",
        fields: FOREACH_ROW_FIELDS,
    },
    ActionWireDesc {
        type_key: "foreachcell",
        fields: FOREACH_CELL_FIELDS,
    },
    ActionWireDesc {
        type_key: "wait",
        fields: WAIT_FIELDS,
    },
    ActionWireDesc {
        type_key: "prompt",
        fields: PROMPT_FIELDS,
    },
    ActionWireDesc {
        type_key: "move",
        fields: MOVE_FIELDS,
    },
    ActionWireDesc {
        type_key: "click",
        fields: CLICK_FIELDS,
    },
    ActionWireDesc {
        type_key: "key",
        fields: KEY_FIELDS,
    },
    ActionWireDesc {
        type_key: "type",
        fields: TYPE_FIELDS,
    },
    ActionWireDesc {
        type_key: "setvariable",
        fields: SET_VARIABLE_FIELDS,
    },
    ActionWireDesc {
        type_key: "savevariable",
        fields: SAVE_VARIABLE_FIELDS,
    },
    ActionWireDesc {
        type_key: "focuswindow",
        fields: FOCUS_WINDOW_FIELDS,
    },
    ActionWireDesc {
        type_key: "runmacro",
        fields: RUN_MACRO_FIELDS,
    },
    ActionWireDesc {
        type_key: "navigatekey",
        fields: NAVIGATE_KEY_FIELDS,
    },
    ActionWireDesc {
        type_key: "loopjump",
        fields: LOOP_JUMP_FIELDS,
    },
    ActionWireDesc {
        type_key: "navigateselect",
        fields: NAVIGATE_SELECT_FIELDS,
    },
];

/// Look up an action descriptor by wire `type` key.
pub fn action_wire_desc(type_key: &str) -> Option<&'static ActionWireDesc> {
    let key = type_key.trim().to_ascii_lowercase();
    ACTION_WIRE_DESCS.iter().find(|d| d.type_key == key)
}

/// Top-level macro document fields.
pub fn macro_wire_fields() -> &'static [WireField] {
    MACRO_FIELDS
}

/// Enum allowlists keyed by YAML field name (for autocomplete).
pub fn enum_values_for_field(field: &str) -> Option<&'static [&'static str]> {
    match field {
        "match" => Some(MatchMode::KEYS),
        "repeatmode" => Some(RepeatMode::KEYS),
        "waitmode" => Some(WaitMode::KEYS),
        "kind" => Some(PromptQuestionKind::KEYS),
        "button" => Some(ClickButton::KEYS),
        "selectbutton" => Some(MouseButton::KEYS),
        "state" => Some(PressState::KEYS),
        "mode" => Some(LoopJumpMode::KEYS),
        "matchmethod" => Some(MatchMethod::KEYS),
        "matchmode" => Some(OcrMatchMode::KEYS),
        "planeflip" => Some(crate::PlaneFlip::KEYS),
        "sortby" => Some(ItemSortBy::KEYS),
        "sortthen" => Some(ItemSortThen::KEYS),
        "grouping" => Some(MatchGrouping::KEYS),
        "selectpressmode" => Some(NavPressMode::KEYS),
        "selectdevice" => Some(NavSelectDevice::KEYS),
        "operator" => Some(ConditionOperator::KEYS),
        "hotkey_trigger" => Some(HOTKEY_TRIGGER_VALUES),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ActionType;

    #[test]
    fn every_wire_type_has_exactly_one_desc() {
        assert_eq!(ACTION_WIRE_DESCS.len(), ActionType::ALL.len());
        for t in ActionType::ALL {
            let key = t.key();
            let matches: Vec<_> = ACTION_WIRE_DESCS
                .iter()
                .filter(|d| d.type_key == key)
                .collect();
            assert_eq!(matches.len(), 1, "type {key}");
        }
    }

    /// Every bounded number is advertised with its range somewhere in the schema.
    #[test]
    fn every_bounded_field_appears_in_the_schema() {
        for b in Bounded::ALL {
            let used = ACTION_WIRE_DESCS
                .iter()
                .flat_map(|d| d.fields)
                .any(|f| f.kind == WireFieldKind::Bounded(*b));
            assert!(used, "{b:?} has no wire field");
        }
    }

    #[test]
    fn action_desc_lookup() {
        assert!(action_wire_desc("imagesearch").is_some());
        assert!(action_wire_desc("not-a-type").is_none());
    }
}
