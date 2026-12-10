//! One field table per action type: what fields an action has, their wire
//! key, label, kind and where they show.
//!
//! Every consumer that needs an action's fields (the YAML check, YAML
//! completions, and later bindings, references, validate, pills and the
//! editor) reads [`ActionType::fields`] instead of matching on kinds.

use super::model::{
    ClickButton, ConditionOperator, ItemSortBy, ItemSortThen, LoopJumpMode, MatchGrouping,
    MatchMethod, MatchMode, MouseButton, NavPressMode, NavSelectDevice, PressState,
    PromptQuestionKind, RepeatMode, WaitMode,
};
use crate::variables::VariableType;
use crate::{
    ActionType, BindingRole, Bounded, EntityKind, OcrMatchMode, PlaneFlip, ProgramEntityKind,
};

/// One field of an action (or of a nested row, or of the macro document).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldSpec {
    /// Wire key; serde writes the same one.
    pub key: &'static str,
    /// The one label the editor, pills and validate use.
    pub label: &'static str,
    pub kind: FieldKind,
    /// The YAML check reports the field when it is missing.
    pub required: bool,
    pub show: Show,
}

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldKind {
    Text,
    Bool,
    /// One of the listed wire strings.
    Enum(&'static [&'static str]),
    /// Number, text, true/false or nothing; text may be an expression.
    Scalar,
    Number,
    /// Number limited to the range.
    Bounded(Bounded),
    /// Name of one entity of this kind.
    Ref(EntityKind),
    /// `program~name` (with an optional `@cells` suffix) of one program
    /// entity, written as null when unset.
    Coord(ProgramEntityKind),
    /// Names of entities of this kind.
    Refs(EntityKind),
    /// Name of a variable the action sets.
    Output(BindingRole),
    Key,
    Keys,
    Strings,
    /// Rows, each with these fields.
    Rows(&'static [FieldSpec]),
    /// A single action (the macro's `root`).
    Action,
    /// Nested actions (`subactions` / `elseactions`).
    Actions,
}

/// Where a field's value shows outside the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Tree pill and tip.
    Tree,
    /// Tip only.
    Tip,
    Never,
}

impl FieldSpec {
    /// An optional field that shows nowhere.
    pub const fn new(key: &'static str, label: &'static str, kind: FieldKind) -> Self {
        Self {
            key,
            label,
            kind,
            required: false,
            show: Show::Never,
        }
    }

    pub const fn required(self) -> Self {
        Self {
            required: true,
            ..self
        }
    }

    pub const fn tree(self) -> Self {
        Self {
            show: Show::Tree,
            ..self
        }
    }

    pub const fn tip(self) -> Self {
        Self {
            show: Show::Tip,
            ..self
        }
    }

    /// Rows nested under this field, if it holds rows.
    pub const fn rows(&self) -> &'static [FieldSpec] {
        match self.kind {
            FieldKind::Rows(rows) => rows,
            _ => &[],
        }
    }
}

/// `parts`, one after another, as an array of `N` (their total length).
pub(crate) const fn concat<const N: usize>(parts: &[&[FieldSpec]]) -> [FieldSpec; N] {
    let mut out = [FieldSpec::new("", "", FieldKind::Text); N];
    let mut i = 0;
    let mut p = 0;
    while p < parts.len() {
        let mut j = 0;
        while j < parts[p].len() {
            out[i] = parts[p][j];
            i += 1;
            j += 1;
        }
        p += 1;
    }
    assert!(i == N, "field list length");
    out
}

/// Field list of a struct: `field: (spec)` is one field, `field: [LIST]` a
/// flattened struct's list, in wire order.
macro_rules! field_list {
    (
        $(#[$meta:meta])*
        $vis:vis const $NAME:ident = $Struct:ident { $($field:ident: $row:tt),+ $(,)? }
    ) => {
        $(#[$meta])*
        $vis const $NAME: &[FieldSpec] = field_list!(@rows $($row)+);
    };
    (@rows $($row:tt)+) => {
        &concat::<{ 0 $(+ field_list!(@len $row))+ }>(&[$(field_list!(@part $row)),+])
    };
    (@len ($spec:expr)) => { 1 };
    (@len [$list:path]) => { $list.len() };
    (@part ($spec:expr)) => { &[$spec] };
    (@part [$list:path]) => { $list };
}

/// [`ActionType::fields`]: each variant's fields inline, or the list of the
/// struct it boxes.
macro_rules! action_fields {
    ($($Variant:ident $body:tt),+ $(,)?) => {
        impl ActionType {
            /// The fields this type's actions have, in wire order.
            pub const fn fields(self) -> &'static [FieldSpec] {
                match self {
                    $(Self::$Variant => action_fields!(@list $body),)+
                }
            }
        }
    };
    (@list { $($field:ident: $row:tt),+ $(,)? }) => {{
        const LIST: &[FieldSpec] = field_list!(@rows $($row)+);
        LIST
    }};
    (@list ($list:path)) => { $list };
}

use FieldKind::*;

const fn f(key: &'static str, label: &'static str, kind: FieldKind) -> FieldSpec {
    FieldSpec::new(key, label, kind)
}

const NAME: FieldSpec = f("name", "Name", Text).tree();
const SUBACTIONS: FieldSpec = f("subactions", "Actions", Actions);
const ELSE_ACTIONS: FieldSpec = f("elseactions", "Else actions", Actions);
const POINT: ProgramEntityKind = ProgramEntityKind::Point;
const SEARCH_AREA: ProgramEntityKind = ProgramEntityKind::SearchArea;

const CLAUSE_FIELDS: &[FieldSpec] = &[
    f("left", "Left", Scalar),
    f("operator", "Operator", Enum(ConditionOperator::KEYS)),
    f("right", "Right", Scalar),
];

field_list! {
    const CONDITION_FIELDS = ConditionBlock {
        name: (NAME),
        match_mode: (f("match", "Match", Enum(MatchMode::KEYS)).tree()),
        clauses: (f("clauses", "Clauses", Rows(CLAUSE_FIELDS)).tip()),
    }
}

field_list! {
    const WAIT_TIL_FOUND_FIELDS = WaitTilFoundConfig {
        repeat_mode: (f("repeatmode", "Wait mode", Enum(RepeatMode::KEYS)).tip()),
        wait_til_found_seconds: (f(
            "waittilfoundseconds",
            "Wait seconds",
            Bounded(Bounded::WAIT_SECONDS),
        )),
        wait_til_found_interval_ms: (f(
            "waittilfoundintervalms",
            "Interval ms",
            Bounded(Bounded::WAIT_INTERVAL),
        )),
        max_iterations: (f("maxiterations", "Max iterations", Bounded(Bounded::MAX_ITERATIONS))),
    }
}

field_list! {
    const COORDINATE_OUTPUT_FIELDS = CoordinateOutputs {
        output_x_variable: (f("outputxvariable", "Output X", Output(BindingRole::OutputX))),
        output_y_variable: (f("outputyvariable", "Output Y", Output(BindingRole::OutputY))),
    }
}

field_list! {
    const MATCH_ORDER_FIELDS = MatchOrder {
        grouping: (f("grouping", "Grouping", Enum(MatchGrouping::KEYS))),
        horizontal: (f("horizontal", "Horizontal", Text)),
        vertical: (f("vertical", "Vertical", Text)),
    }
}

field_list! {
    const DETECTION_FIELDS = DetectionBranch {
        wait: [WAIT_TIL_FOUND_FIELDS],
        coords: [COORDINATE_OUTPUT_FIELDS],
        order: [MATCH_ORDER_FIELDS],
        subactions: (SUBACTIONS),
        else_actions: (ELSE_ACTIONS),
    }
}

field_list! {
    const IMAGE_SEARCH_FIELDS = ImageSearchData {
        name: (NAME.required()),
        targets: (f("targets", "Items", Refs(EntityKind::Of(ProgramEntityKind::Item))).tree()),
        target_tags: (f("targettags", "Tags", Strings).tree()),
        search_area: (f("searcharea", "Search area", Coord(SEARCH_AREA)).tip()),
        tolerance: (f("tolerance", "Tolerance", Bounded(Bounded::MATCH_TOLERANCE)).tip()),
        blur: (f("blur", "Blur", Bounded(Bounded::BLUR)).tip()),
        match_scale_percent: (f(
            "matchscalepercent",
            "Match scale",
            Bounded(Bounded::MATCH_SCALE_PERCENT),
        )),
        match_method: (f("matchmethod", "Method", Enum(MatchMethod::KEYS)).tip()),
        plane_flip: (f("planeflip", "Plane flip", Enum(PlaneFlip::KEYS))),
        sort_by: (f("sortby", "Sort by", Enum(ItemSortBy::KEYS))),
        sort_then: (f("sortthen", "Then", Enum(ItemSortThen::KEYS))),
        tag_priority: (f("tagpriority", "Tag priority", Strings)),
        detection: [DETECTION_FIELDS],
    }
}

field_list! {
    const OCR_FIELDS = OcrData {
        name: (NAME),
        target: (f("target", "Target", Text).tree()),
        search_area: (f("searcharea", "Search area", Coord(SEARCH_AREA)).tip()),
        output_variable: (f("outputvariable", "Output variable", Output(BindingRole::Output))),
        match_mode: (f("matchmode", "Match", Enum(OcrMatchMode::KEYS))),
        case_sensitive: (f("casesensitive", "Case sensitive", Bool)),
        blur: (f("blur", "Blur", Bounded(Bounded::BLUR))),
        min_threshold: (f("minthreshold", "Min threshold", Bounded(Bounded::OCR_THRESHOLD))),
        resize: (f("resize", "Resize", Bounded(Bounded::OCR_RESIZE))),
        grayscale: (f("grayscale", "Grayscale", Bool)),
        threshold_otsu: (f("thresholdotsu", "Auto black/white cutoff", Bool)),
        threshold_invert: (f("thresholdinvert", "Invert light/dark", Bool)),
        detection: [DETECTION_FIELDS],
    }
}

field_list! {
    const FIND_PIXEL_FIELDS = FindPixelData {
        name: (NAME),
        search_area: (f("searcharea", "Search area", Coord(SEARCH_AREA)).tip()),
        target_color: (f("targetcolor", "Target color", Text).tree()),
        color_tolerance: (f(
            "colortolerance",
            "Color tolerance",
            Bounded(Bounded::COLOR_TOLERANCE),
        )
        .tip()),
        detection: [DETECTION_FIELDS],
    }
}

const LIST_COLUMN_FIELDS: &[FieldSpec] = &[
    f("source", "Source", Text),
    f("outputvar", "Output var", Output(BindingRole::Output)),
    f("isfile", "Is file", Bool),
    f("skipblanklines", "Skip blank lines", Bool),
];

const PROMPT_QUESTION_FIELDS: &[FieldSpec] = &[
    f("label", "Label", Text),
    // Not required: a blank Prompt seeds an empty name (skip-serialized);
    // validate still rejects empty names at run and edit time.
    f("variablename", "Variable", Output(BindingRole::Output)),
    f("kind", "Ask for", Enum(PromptQuestionKind::KEYS)),
];

const ASSIGNMENT_FIELDS: &[FieldSpec] = &[
    f("variablename", "Variable", Output(BindingRole::Value)),
    f("value", "Value", Scalar),
];

field_list! {
    const NAV_CHORD_FIELDS = NavChords {
        up: (f("chordup", "Chord up", Keys)),
        down: (f("chorddown", "Chord down", Keys)),
        left: (f("chordleft", "Chord left", Keys)),
        right: (f("chordright", "Chord right", Keys)),
        select: (f("chordselect", "Chord select", Keys)),
        back: (f("chordback", "Chord back", Keys)),
    }
}

field_list! {
    const NAV_OPTION_FIELDS = NavOptions {
        wrap_edges: (f("wrapedges", "Wrap edges", Bool)),
        move_cursor_with_nav: (f("movecursorwithnav", "Move cursor with nav", Bool)),
        smooth: (f("smooth", "Smooth", Bool)),
        pass_through: (f("passthrough", "Pass through", Bool)),
        hold_repeat: (f("holdrepeat", "Hold repeat", Bool)),
    }
}

field_list! {
    const NAV_SELECT_FIELDS = NavSelectAction {
        device: (f("selectdevice", "Select device", Enum(NavSelectDevice::KEYS))),
        button: (f("selectbutton", "Select button", Enum(MouseButton::KEYS))),
        key: (f("selectkey", "Select key", Key)),
        press_mode: (f("selectpressmode", "Select press mode", Enum(NavPressMode::KEYS))),
    }
}

field_list! {
    const NAV_INPUT_FIELDS = NavInputs {
        atlas: (f("inatlas", "In atlas", Text)),
        row: (f("inrow", "In row", Text)),
        col: (f("incol", "In col", Text)),
        collection: (f("incollection", "In collection", Text)),
    }
}

field_list! {
    const NAV_OUTPUT_FIELDS = NavOutputs {
        output_ref: (f("outputref", "Output ref", Output(BindingRole::Ref))),
        output_atlas: (f("outputatlas", "Output atlas", Output(BindingRole::Atlas))),
        output_row: (f("outputrow", "Output row", Output(BindingRole::Row))),
        output_col: (f("outputcol", "Output col", Output(BindingRole::Col))),
        output_collection: (f(
            "outputcollection",
            "Output collection",
            Output(BindingRole::Collection),
        )),
    }
}

field_list! {
    const NAVIGATE_SELECT_FIELDS = NavigateSelectData {
        program: (f("program", "Program", Ref(EntityKind::Program)).tree()),
        atlas: (f("atlas", "Atlas", Ref(EntityKind::Of(ProgramEntityKind::Atlas))).tree()),
        chords: [NAV_CHORD_FIELDS],
        options: [NAV_OPTION_FIELDS],
        select: [NAV_SELECT_FIELDS],
        inputs: [NAV_INPUT_FIELDS],
        outputs: [NAV_OUTPUT_FIELDS],
        subactions: (SUBACTIONS),
    }
}

action_fields! {
    Loop {
        name: (NAME.required()),
        count: (f("count", "Count", Scalar).tree()),
        subactions: (SUBACTIONS),
    },
    While {
        condition: [CONDITION_FIELDS],
        max_iterations: (f("maxiterations", "Max iterations", Bounded(Bounded::MAX_ITERATIONS))
            .tip()),
        subactions: (SUBACTIONS),
    },
    Conditional {
        condition: [CONDITION_FIELDS],
        subactions: (SUBACTIONS),
        else_actions: (ELSE_ACTIONS),
    },
    ImageSearch(IMAGE_SEARCH_FIELDS),
    Ocr(OCR_FIELDS),
    FindPixel(FIND_PIXEL_FIELDS),
    ForEachRow {
        name: (NAME),
        sources: (f("sources", "Sources", Rows(LIST_COLUMN_FIELDS)).tree()),
        start_row: (f("startrow", "Start row", Scalar).tip()),
        end_row: (f("endrow", "End row", Scalar).tip()),
        subactions: (SUBACTIONS),
    },
    ForEachCell {
        name: (NAME),
        cells: (f("cells", "Cells", Coord(SEARCH_AREA)).tip()),
        subactions: (SUBACTIONS),
    },
    Wait {
        mode: (f("waitmode", "Mode", Enum(WaitMode::KEYS))),
        time: (f("time", "Time (ms)", Scalar).tree()),
        message: (f("message", "Message", Text).tree()),
        continue_key: (f("continuekey", "Continue keys", Keys).tree()),
        pass_through: (f("passthrough", "Pass through", Bool)),
    },
    Prompt {
        message: (f("message", "Message", Text).tree()),
        questions: (f("questions", "Questions", Rows(PROMPT_QUESTION_FIELDS)).tree()),
    },
    Move {
        point: (f("point", "Point", Coord(POINT)).tree()),
        smooth: (f("smooth", "Smooth", Bool).tip()),
        smooth_low: (f("smoothlow", "Smooth low", Bounded(Bounded::SMOOTH_LOW)).tip()),
        smooth_high: (f("smoothhigh", "Smooth high", Bounded(Bounded::SMOOTH_HIGH)).tip()),
        smooth_delay_ms: (f(
            "smoothdelayms",
            "Smooth delay ms",
            Bounded(Bounded::SMOOTH_DELAY),
        )
        .tip()),
    },
    Click {
        button: (f("button", "Button", Enum(ClickButton::KEYS)).required().tree()),
        state: (f("state", "State", Enum(PressState::KEYS)).tree()),
    },
    Key {
        key: (f("key", "Key", Key).required().tree()),
        state: (f("state", "State", Enum(PressState::KEYS)).tree()),
    },
    Type {
        text: (f("text", "Text", Text).tree()),
        delay_ms: (f("delayms", "Delay ms", Bounded(Bounded::TYPE_DELAY)).tip()),
    },
    SetVariable {
        assignments: (f("assignments", "Assignments", Rows(ASSIGNMENT_FIELDS)).tree()),
    },
    SaveVariable {
        variable_name: (f("variablename", "Variable", Text).required().tree()),
        destination: (f("destination", "Destination", Text).tree()),
        append: (f("append", "Append", Bool).tree()),
        append_newline: (f("appendnewline", "Append newline", Bool)),
    },
    FocusWindow {
        process_path: (f("processpath", "App", Text).tip()),
        window_title: (f("windowtitle", "Window title", Text).tree()),
        previous: (f("previous", "Previous window", Bool).tree()),
    },
    RunMacro {
        macro_name: (f("macroname", "Macro", Ref(EntityKind::Macro)).tree()),
    },
    NavigateKey {
        name: (f("name", "Name", Text)),
        chord: (f("chord", "Chord", Keys).tree()),
        exit: (f("exit", "Exit", Bool).tree()),
        subactions: (SUBACTIONS),
    },
    LoopJump {
        mode: (f("mode", "Mode", Enum(LoopJumpMode::KEYS)).required().tree()),
    },
    NavigateSelect(NAVIGATE_SELECT_FIELDS),
}

const VARIABLE_DECL_FIELDS: &[FieldSpec] = &[
    f("name", "Name", Text),
    f("type", "Type", Enum(VariableType::KEYS)),
    f("initialvalue", "Initial value", Text),
    f("description", "Description", Text),
];

/// Fields of the macro document around the root action.
pub const MACRO_FIELDS: &[FieldSpec] = &[
    f("name", "Name", Text).required(),
    f("root", "Root", Action).required(),
    f("globaldelay", "Global delay", Number),
    f("keyboarddelay", "Keyboard delay", Number),
    f("mousedelay", "Mouse delay", Number),
    f("hotkey", "Hotkey", Keys),
    f(
        "hotkey_trigger",
        "Hotkey trigger",
        Enum(&[crate::HOTKEY_TRIGGER_PRESS, crate::HOTKEY_TRIGGER_RELEASE]),
    ),
    f("tags", "Tags", Strings),
    f("variables", "Variables", Rows(VARIABLE_DECL_FIELDS)),
];

/// Fields every action may carry beside its type's own.
pub const ACTION_COMMON_FIELDS: &[FieldSpec] = &[
    f("disabled", "Disabled", Bool),
    f("elseenabled", "Else enabled", Bool),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bounded number is advertised with its range somewhere.
    #[test]
    fn every_bounded_field_has_a_field() {
        for b in Bounded::ALL {
            let used = ActionType::ALL
                .iter()
                .flat_map(|t| t.fields())
                .any(|f| f.kind == Bounded(*b));
            assert!(used, "{b:?} has no field");
        }
    }

    #[test]
    fn keys_are_unique_within_a_type() {
        for &t in ActionType::ALL {
            let mut keys: Vec<_> = t.fields().iter().map(|f| f.key).collect();
            keys.extend(ACTION_COMMON_FIELDS.iter().map(|f| f.key));
            let n = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), n, "{t:?} repeats a key");
        }
    }
}
