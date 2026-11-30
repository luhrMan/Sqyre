//! Serde for [`ActionKind`]: untagged wire variants with a `type` discriminant.
//!
//! Internally tagged enums cannot use `#[serde(flatten)]`, so each variant is a
//! struct that includes `type` plus flattened detection/condition/nav fields.

use super::{
    default_assignments, default_image_blur, default_loop_count, default_match_scale_percent,
    default_ocr_blur, default_ocr_text, default_prompt_questions, default_resize,
    default_target_color, default_true, default_wait_time, is_default_image_blur,
    is_default_item_sort_by, is_default_item_sort_then, is_default_match_method,
    is_default_match_scale_percent, is_default_ocr_blur, is_default_ocr_match_mode,
    is_default_ocr_text, is_default_plane_flip, is_default_resize, is_default_target_color,
    is_false, is_true, is_zero_i32, Action, ActionKind, ConditionBlock, CoordinateRef,
    DetectionBranch, FindPixelData, ImageSearchData, ItemSortBy, ItemSortThen, ListColumn,
    LoopJumpMode, MatchMethod, MouseButton, NavigateSelectData, OcrData, PressState,
    PromptQuestion, ScalarValue, VariableAssignment, WaitMode, DEFAULT_SMOOTH_DELAY_MS,
    DEFAULT_SMOOTH_HIGH, DEFAULT_SMOOTH_LOW,
};
use crate::PlaneFlip;
use serde::{Deserialize, Serialize};

use super::wire_keys::{
    TagClick, TagConditional, TagFindPixel, TagFocusWindow, TagForEachCell, TagForEachRow,
    TagImageSearch, TagKey, TagLoop, TagLoopJump, TagMove, TagNavigateKey, TagNavigateSelect,
    TagOcr, TagPrompt, TagRunMacro, TagSaveVariable, TagSetVariable, TagType, TagWait, TagWhile,
};

fn is_default_wait_mode(v: &WaitMode) -> bool {
    *v == WaitMode::Timed
}

fn is_default_smooth_low(v: &f64) -> bool {
    (*v - DEFAULT_SMOOTH_LOW).abs() < f64::EPSILON
}
fn is_default_smooth_high(v: &f64) -> bool {
    (*v - DEFAULT_SMOOTH_HIGH).abs() < f64::EPSILON
}
fn is_default_smooth_delay(v: &i32) -> bool {
    *v == DEFAULT_SMOOTH_DELAY_MS
}

// `type_` fields are only read by the derived untagged-enum matching logic
// (each variant is tried in turn and only matches if its tag deserializes),
// never by ordinary field access, so they trip `dead_code` post-monomorphization.
#[expect(dead_code, reason = "`type_` tags are read only by untagged matching")]
#[derive(Deserialize)]
#[serde(untagged)]
enum ActionKindWire {
    Loop {
        #[serde(rename = "type")]
        type_: TagLoop,
        name: String,
        #[serde(default = "default_loop_count")]
        count: ScalarValue,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        subactions: Vec<Action>,
    },
    While {
        #[serde(rename = "type")]
        type_: TagWhile,
        #[serde(flatten)]
        condition: ConditionBlock,
        #[serde(rename = "maxiterations", default, skip_serializing_if = "is_zero_i32")]
        max_iterations: i32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        subactions: Vec<Action>,
    },
    Conditional {
        #[serde(rename = "type")]
        type_: TagConditional,
        #[serde(flatten)]
        condition: ConditionBlock,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        subactions: Vec<Action>,
        #[serde(rename = "elseactions", default, skip_serializing_if = "Vec::is_empty")]
        else_actions: Vec<Action>,
    },
    ImageSearch {
        #[serde(rename = "type")]
        type_: TagImageSearch,
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        targets: Vec<String>,
        #[serde(rename = "targettags", default, skip_serializing_if = "Vec::is_empty")]
        target_tags: Vec<String>,
        #[serde(rename = "searcharea", default)]
        search_area: CoordinateRef,
        #[serde(default)]
        tolerance: f64,
        #[serde(
            default = "default_image_blur",
            skip_serializing_if = "is_default_image_blur"
        )]
        blur: i32,
        #[serde(
            rename = "matchscalepercent",
            default = "default_match_scale_percent",
            skip_serializing_if = "is_default_match_scale_percent"
        )]
        match_scale_percent: i32,
        #[serde(
            rename = "matchmethod",
            default,
            skip_serializing_if = "is_default_match_method"
        )]
        match_method: MatchMethod,
        #[serde(
            rename = "planeflip",
            default,
            skip_serializing_if = "is_default_plane_flip"
        )]
        plane_flip: PlaneFlip,
        #[serde(
            rename = "sortby",
            default,
            skip_serializing_if = "is_default_item_sort_by"
        )]
        sort_by: ItemSortBy,
        #[serde(
            rename = "sortthen",
            default,
            skip_serializing_if = "is_default_item_sort_then"
        )]
        sort_then: ItemSortThen,
        #[serde(rename = "tagpriority", default, skip_serializing_if = "Vec::is_empty")]
        tag_priority: Vec<String>,
        #[serde(flatten)]
        detection: DetectionBranch,
    },
    Ocr {
        #[serde(rename = "type")]
        type_: TagOcr,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        target: String,
        #[serde(rename = "searcharea", default)]
        search_area: CoordinateRef,
        #[serde(
            rename = "outputvariable",
            default = "default_ocr_text",
            skip_serializing_if = "is_default_ocr_text"
        )]
        output_variable: String,
        #[serde(
            rename = "matchmode",
            default,
            skip_serializing_if = "is_default_ocr_match_mode"
        )]
        match_mode: crate::OcrMatchMode,
        #[serde(rename = "casesensitive", default, skip_serializing_if = "is_false")]
        case_sensitive: bool,
        #[serde(
            default = "default_ocr_blur",
            skip_serializing_if = "is_default_ocr_blur"
        )]
        blur: i32,
        #[serde(rename = "minthreshold", default, skip_serializing_if = "is_zero_i32")]
        min_threshold: i32,
        #[serde(default = "default_resize", skip_serializing_if = "is_default_resize")]
        resize: f64,
        #[serde(default = "default_true", skip_serializing_if = "is_true")]
        grayscale: bool,
        #[serde(rename = "thresholdotsu", default, skip_serializing_if = "is_false")]
        threshold_otsu: bool,
        #[serde(rename = "thresholdinvert", default, skip_serializing_if = "is_false")]
        threshold_invert: bool,
        #[serde(flatten)]
        detection: DetectionBranch,
    },
    FindPixel {
        #[serde(rename = "type")]
        type_: TagFindPixel,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(rename = "searcharea", default)]
        search_area: CoordinateRef,
        #[serde(
            rename = "targetcolor",
            default = "default_target_color",
            skip_serializing_if = "is_default_target_color"
        )]
        target_color: String,
        #[serde(
            rename = "colortolerance",
            default,
            skip_serializing_if = "is_zero_i32"
        )]
        color_tolerance: i32,
        #[serde(flatten)]
        detection: DetectionBranch,
    },
    ForEachRow {
        #[serde(rename = "type")]
        type_: TagForEachRow,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sources: Vec<ListColumn>,
        #[serde(
            rename = "startrow",
            default,
            skip_serializing_if = "ScalarValue::is_null"
        )]
        start_row: ScalarValue,
        #[serde(
            rename = "endrow",
            default,
            skip_serializing_if = "ScalarValue::is_null"
        )]
        end_row: ScalarValue,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        subactions: Vec<Action>,
    },
    ForEachCell {
        #[serde(rename = "type")]
        type_: TagForEachCell,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default)]
        cells: CoordinateRef,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        subactions: Vec<Action>,
    },
    Wait {
        #[serde(rename = "type")]
        type_: TagWait,
        #[serde(
            rename = "waitmode",
            default,
            skip_serializing_if = "is_default_wait_mode"
        )]
        mode: WaitMode,
        #[serde(default = "default_wait_time")]
        time: ScalarValue,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        message: String,
        #[serde(rename = "continuekey", default, skip_serializing_if = "Vec::is_empty")]
        continue_key: Vec<String>,
        #[serde(rename = "passthrough", default, skip_serializing_if = "is_false")]
        pass_through: bool,
    },
    Prompt {
        #[serde(rename = "type")]
        type_: TagPrompt,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        message: String,
        #[serde(default = "default_prompt_questions")]
        questions: Vec<PromptQuestion>,
    },
    Move {
        #[serde(rename = "type")]
        type_: TagMove,
        #[serde(default)]
        point: CoordinateRef,
        #[serde(default, skip_serializing_if = "is_false")]
        smooth: bool,
        #[serde(
            rename = "smoothlow",
            default = "default_smooth_low",
            skip_serializing_if = "is_default_smooth_low"
        )]
        smooth_low: f64,
        #[serde(
            rename = "smoothhigh",
            default = "default_smooth_high",
            skip_serializing_if = "is_default_smooth_high"
        )]
        smooth_high: f64,
        #[serde(
            rename = "smoothdelayms",
            default = "default_smooth_delay",
            skip_serializing_if = "is_default_smooth_delay"
        )]
        smooth_delay_ms: i32,
    },
    Click {
        #[serde(rename = "type")]
        type_: TagClick,
        button: MouseButton,
        #[serde(default)]
        state: PressState,
    },
    Key {
        #[serde(rename = "type")]
        type_: TagKey,
        key: String,
        #[serde(default)]
        state: PressState,
    },
    Type {
        #[serde(rename = "type")]
        type_: TagType,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
        #[serde(rename = "delayms", default, skip_serializing_if = "is_zero_i32")]
        delay_ms: i32,
    },
    SetVariable {
        #[serde(rename = "type")]
        type_: TagSetVariable,
        #[serde(default = "default_assignments", skip_serializing_if = "Vec::is_empty")]
        assignments: Vec<VariableAssignment>,
    },
    SaveVariable {
        #[serde(rename = "type")]
        type_: TagSaveVariable,
        #[serde(rename = "variablename")]
        variable_name: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        destination: String,
        #[serde(default, skip_serializing_if = "is_false")]
        append: bool,
        #[serde(rename = "appendnewline", default, skip_serializing_if = "is_false")]
        append_newline: bool,
    },
    FocusWindow {
        #[serde(rename = "type")]
        type_: TagFocusWindow,
        #[serde(
            rename = "processpath",
            default,
            skip_serializing_if = "String::is_empty"
        )]
        process_path: String,
        #[serde(
            rename = "windowtitle",
            default,
            skip_serializing_if = "String::is_empty"
        )]
        window_title: String,
        #[serde(default, skip_serializing_if = "is_false")]
        previous: bool,
    },
    RunMacro {
        #[serde(rename = "type")]
        type_: TagRunMacro,
        #[serde(
            rename = "macroname",
            default,
            skip_serializing_if = "String::is_empty"
        )]
        macro_name: String,
    },
    NavigateSelect {
        #[serde(rename = "type")]
        type_: TagNavigateSelect,
        #[serde(flatten)]
        data: Box<NavigateSelectData>,
    },
    NavigateKey {
        #[serde(rename = "type")]
        type_: TagNavigateKey,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        chord: Vec<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        exit: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        subactions: Vec<Action>,
    },
    LoopJump {
        #[serde(rename = "type")]
        type_: TagLoopJump,
        mode: LoopJumpMode,
    },
}

fn default_smooth_low() -> f64 {
    DEFAULT_SMOOTH_LOW
}
fn default_smooth_high() -> f64 {
    DEFAULT_SMOOTH_HIGH
}
fn default_smooth_delay() -> i32 {
    DEFAULT_SMOOTH_DELAY_MS
}

impl From<ActionKindWire> for ActionKind {
    fn from(w: ActionKindWire) -> Self {
        match w {
            ActionKindWire::Loop {
                name,
                mut count,
                subactions,
                ..
            } => {
                if name == "root" {
                    count = ScalarValue::Int(1);
                }
                Self::Loop {
                    name,
                    count,
                    subactions,
                }
            }
            ActionKindWire::While {
                condition,
                max_iterations,
                subactions,
                ..
            } => Self::While {
                condition,
                max_iterations,
                subactions,
            },
            ActionKindWire::Conditional {
                condition,
                subactions,
                else_actions,
                ..
            } => Self::Conditional {
                condition,
                subactions,
                else_actions,
            },
            ActionKindWire::ImageSearch {
                name,
                targets,
                target_tags,
                search_area,
                tolerance,
                blur,
                match_scale_percent,
                match_method,
                plane_flip,
                sort_by,
                sort_then,
                tag_priority,
                detection,
                ..
            } => Self::ImageSearch(Box::new(ImageSearchData {
                name,
                targets,
                target_tags,
                search_area,
                tolerance,
                blur,
                match_scale_percent: crate::clamp_match_scale_percent(match_scale_percent),
                match_method,
                plane_flip,
                sort_by,
                sort_then,
                tag_priority,
                detection,
            })),
            ActionKindWire::Ocr {
                name,
                target,
                search_area,
                output_variable,
                match_mode,
                case_sensitive,
                mut blur,
                min_threshold,
                resize,
                grayscale,
                threshold_otsu,
                threshold_invert,
                detection,
                ..
            } => {
                if blur < 1 {
                    blur = 1;
                }
                Self::Ocr(Box::new(OcrData {
                    name,
                    target,
                    search_area,
                    output_variable,
                    match_mode,
                    case_sensitive,
                    blur,
                    min_threshold,
                    resize,
                    grayscale,
                    threshold_otsu,
                    threshold_invert,
                    detection,
                }))
            }
            ActionKindWire::FindPixel {
                name,
                search_area,
                target_color,
                mut color_tolerance,
                detection,
                ..
            } => {
                if !(0..=100).contains(&color_tolerance) {
                    color_tolerance = 0;
                }
                Self::FindPixel(Box::new(FindPixelData {
                    name,
                    search_area,
                    target_color,
                    color_tolerance,
                    detection,
                }))
            }
            ActionKindWire::ForEachRow {
                name,
                sources,
                start_row,
                end_row,
                subactions,
                ..
            } => Self::ForEachRow {
                name,
                sources,
                start_row,
                end_row,
                subactions,
            },
            ActionKindWire::ForEachCell {
                name,
                cells,
                subactions,
                ..
            } => Self::ForEachCell {
                name,
                cells,
                subactions,
            },
            ActionKindWire::Wait {
                mode,
                time,
                message,
                continue_key,
                pass_through,
                ..
            } => Self::Wait {
                mode,
                time,
                message,
                continue_key,
                pass_through,
            },
            ActionKindWire::Prompt {
                message, questions, ..
            } => Self::Prompt { message, questions },
            ActionKindWire::Move {
                point,
                smooth,
                smooth_low,
                smooth_high,
                smooth_delay_ms,
                ..
            } => Self::Move {
                point,
                smooth,
                smooth_low: if smooth {
                    smooth_low
                } else {
                    DEFAULT_SMOOTH_LOW
                },
                smooth_high: if smooth {
                    smooth_high
                } else {
                    DEFAULT_SMOOTH_HIGH
                },
                smooth_delay_ms: if smooth {
                    smooth_delay_ms
                } else {
                    DEFAULT_SMOOTH_DELAY_MS
                },
            },
            ActionKindWire::Click { button, state, .. } => Self::Click { button, state },
            ActionKindWire::Key { key, state, .. } => Self::Key { key, state },
            ActionKindWire::Type { text, delay_ms, .. } => Self::Type { text, delay_ms },
            ActionKindWire::SetVariable { assignments, .. } => Self::SetVariable { assignments },
            ActionKindWire::SaveVariable {
                variable_name,
                destination,
                append,
                append_newline,
                ..
            } => Self::SaveVariable {
                variable_name,
                destination,
                append,
                append_newline,
            },
            ActionKindWire::FocusWindow {
                process_path,
                window_title,
                previous,
                ..
            } => Self::FocusWindow {
                process_path,
                window_title,
                previous,
            },
            ActionKindWire::RunMacro { macro_name, .. } => Self::RunMacro { macro_name },
            ActionKindWire::NavigateSelect { data, .. } => Self::NavigateSelect(data),
            ActionKindWire::NavigateKey {
                name,
                chord,
                exit,
                subactions,
                ..
            } => Self::NavigateKey {
                name,
                chord,
                exit,
                subactions,
            },
            ActionKindWire::LoopJump { mode, .. } => Self::LoopJump { mode },
        }
    }
}

/// Skip predicate for a borrowed slice field (mirrors `Vec::is_empty`, which
/// does not accept `&&[T]` once the wire field itself becomes a reference).
fn is_empty_slice<T>(v: &[T]) -> bool {
    v.is_empty()
}

/// Serialize-only mirror of [`ActionKindWire`] that borrows every field
/// instead of cloning it, so writing YAML never deep-clones a subtree.
///
/// Kept in exact field/tag/rename parity with `ActionKindWire` so the wire
/// format is unaffected; only `Deserialize` needs owned data, so that side
/// keeps using `ActionKindWire`.
#[derive(Serialize)]
#[serde(untagged)]
enum ActionKindWireRef<'a> {
    Loop {
        #[serde(rename = "type")]
        type_: TagLoop,
        name: &'a str,
        count: &'a ScalarValue,
        #[serde(default, skip_serializing_if = "is_empty_slice")]
        subactions: &'a [Action],
    },
    While {
        #[serde(rename = "type")]
        type_: TagWhile,
        #[serde(flatten)]
        condition: &'a ConditionBlock,
        #[serde(rename = "maxiterations", default, skip_serializing_if = "is_zero_i32")]
        max_iterations: i32,
        #[serde(default, skip_serializing_if = "is_empty_slice")]
        subactions: &'a [Action],
    },
    Conditional {
        #[serde(rename = "type")]
        type_: TagConditional,
        #[serde(flatten)]
        condition: &'a ConditionBlock,
        #[serde(default, skip_serializing_if = "is_empty_slice")]
        subactions: &'a [Action],
        #[serde(
            rename = "elseactions",
            default,
            skip_serializing_if = "is_empty_slice"
        )]
        else_actions: &'a [Action],
    },
    ImageSearch {
        #[serde(rename = "type")]
        type_: TagImageSearch,
        name: &'a str,
        #[serde(default, skip_serializing_if = "is_empty_slice")]
        targets: &'a [String],
        #[serde(rename = "targettags", default, skip_serializing_if = "is_empty_slice")]
        target_tags: &'a [String],
        #[serde(rename = "searcharea", default)]
        search_area: &'a CoordinateRef,
        #[serde(default)]
        tolerance: f64,
        #[serde(
            default = "default_image_blur",
            skip_serializing_if = "is_default_image_blur"
        )]
        blur: i32,
        #[serde(
            rename = "matchscalepercent",
            default = "default_match_scale_percent",
            skip_serializing_if = "is_default_match_scale_percent"
        )]
        match_scale_percent: i32,
        #[serde(
            rename = "matchmethod",
            default,
            skip_serializing_if = "is_default_match_method"
        )]
        match_method: MatchMethod,
        #[serde(
            rename = "planeflip",
            default,
            skip_serializing_if = "is_default_plane_flip"
        )]
        plane_flip: PlaneFlip,
        #[serde(
            rename = "sortby",
            default,
            skip_serializing_if = "is_default_item_sort_by"
        )]
        sort_by: ItemSortBy,
        #[serde(
            rename = "sortthen",
            default,
            skip_serializing_if = "is_default_item_sort_then"
        )]
        sort_then: ItemSortThen,
        #[serde(
            rename = "tagpriority",
            default,
            skip_serializing_if = "is_empty_slice"
        )]
        tag_priority: &'a [String],
        #[serde(flatten)]
        detection: &'a DetectionBranch,
    },
    Ocr {
        #[serde(rename = "type")]
        type_: TagOcr,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        name: &'a str,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        target: &'a str,
        #[serde(rename = "searcharea", default)]
        search_area: &'a CoordinateRef,
        #[serde(
            rename = "outputvariable",
            default = "default_ocr_text",
            skip_serializing_if = "is_default_ocr_text"
        )]
        output_variable: &'a str,
        #[serde(
            rename = "matchmode",
            default,
            skip_serializing_if = "is_default_ocr_match_mode"
        )]
        match_mode: crate::OcrMatchMode,
        #[serde(rename = "casesensitive", default, skip_serializing_if = "is_false")]
        case_sensitive: bool,
        #[serde(
            default = "default_ocr_blur",
            skip_serializing_if = "is_default_ocr_blur"
        )]
        blur: i32,
        #[serde(rename = "minthreshold", default, skip_serializing_if = "is_zero_i32")]
        min_threshold: i32,
        #[serde(default = "default_resize", skip_serializing_if = "is_default_resize")]
        resize: f64,
        #[serde(default = "default_true", skip_serializing_if = "is_true")]
        grayscale: bool,
        #[serde(rename = "thresholdotsu", default, skip_serializing_if = "is_false")]
        threshold_otsu: bool,
        #[serde(rename = "thresholdinvert", default, skip_serializing_if = "is_false")]
        threshold_invert: bool,
        #[serde(flatten)]
        detection: &'a DetectionBranch,
    },
    FindPixel {
        #[serde(rename = "type")]
        type_: TagFindPixel,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        name: &'a str,
        #[serde(rename = "searcharea", default)]
        search_area: &'a CoordinateRef,
        #[serde(
            rename = "targetcolor",
            default = "default_target_color",
            skip_serializing_if = "is_default_target_color"
        )]
        target_color: &'a str,
        #[serde(
            rename = "colortolerance",
            default,
            skip_serializing_if = "is_zero_i32"
        )]
        color_tolerance: i32,
        #[serde(flatten)]
        detection: &'a DetectionBranch,
    },
    ForEachRow {
        #[serde(rename = "type")]
        type_: TagForEachRow,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        name: &'a str,
        #[serde(default, skip_serializing_if = "is_empty_slice")]
        sources: &'a [ListColumn],
        #[serde(
            rename = "startrow",
            default,
            skip_serializing_if = "ScalarValue::is_null"
        )]
        start_row: &'a ScalarValue,
        #[serde(
            rename = "endrow",
            default,
            skip_serializing_if = "ScalarValue::is_null"
        )]
        end_row: &'a ScalarValue,
        #[serde(default, skip_serializing_if = "is_empty_slice")]
        subactions: &'a [Action],
    },
    ForEachCell {
        #[serde(rename = "type")]
        type_: TagForEachCell,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        name: &'a str,
        #[serde(default)]
        cells: &'a CoordinateRef,
        #[serde(default, skip_serializing_if = "is_empty_slice")]
        subactions: &'a [Action],
    },
    Wait {
        #[serde(rename = "type")]
        type_: TagWait,
        #[serde(
            rename = "waitmode",
            default,
            skip_serializing_if = "is_default_wait_mode"
        )]
        mode: WaitMode,
        #[serde(default = "default_wait_time")]
        time: &'a ScalarValue,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        message: &'a str,
        #[serde(
            rename = "continuekey",
            default,
            skip_serializing_if = "is_empty_slice"
        )]
        continue_key: &'a [String],
        #[serde(rename = "passthrough", default, skip_serializing_if = "is_false")]
        pass_through: bool,
    },
    Prompt {
        #[serde(rename = "type")]
        type_: TagPrompt,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        message: &'a str,
        #[serde(default)]
        questions: &'a [PromptQuestion],
    },
    Move {
        #[serde(rename = "type")]
        type_: TagMove,
        #[serde(default)]
        point: &'a CoordinateRef,
        #[serde(default, skip_serializing_if = "is_false")]
        smooth: bool,
        #[serde(
            rename = "smoothlow",
            default = "default_smooth_low",
            skip_serializing_if = "is_default_smooth_low"
        )]
        smooth_low: f64,
        #[serde(
            rename = "smoothhigh",
            default = "default_smooth_high",
            skip_serializing_if = "is_default_smooth_high"
        )]
        smooth_high: f64,
        #[serde(
            rename = "smoothdelayms",
            default = "default_smooth_delay",
            skip_serializing_if = "is_default_smooth_delay"
        )]
        smooth_delay_ms: i32,
    },
    Click {
        #[serde(rename = "type")]
        type_: TagClick,
        button: MouseButton,
        #[serde(default)]
        state: PressState,
    },
    Key {
        #[serde(rename = "type")]
        type_: TagKey,
        key: &'a str,
        #[serde(default)]
        state: PressState,
    },
    Type {
        #[serde(rename = "type")]
        type_: TagType,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        text: &'a str,
        #[serde(rename = "delayms", default, skip_serializing_if = "is_zero_i32")]
        delay_ms: i32,
    },
    SetVariable {
        #[serde(rename = "type")]
        type_: TagSetVariable,
        #[serde(
            default = "default_assignments",
            skip_serializing_if = "is_empty_slice"
        )]
        assignments: &'a [VariableAssignment],
    },
    SaveVariable {
        #[serde(rename = "type")]
        type_: TagSaveVariable,
        #[serde(rename = "variablename")]
        variable_name: &'a str,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        destination: &'a str,
        #[serde(default, skip_serializing_if = "is_false")]
        append: bool,
        #[serde(rename = "appendnewline", default, skip_serializing_if = "is_false")]
        append_newline: bool,
    },
    FocusWindow {
        #[serde(rename = "type")]
        type_: TagFocusWindow,
        #[serde(rename = "processpath", default, skip_serializing_if = "str::is_empty")]
        process_path: &'a str,
        #[serde(rename = "windowtitle", default, skip_serializing_if = "str::is_empty")]
        window_title: &'a str,
        #[serde(default, skip_serializing_if = "is_false")]
        previous: bool,
    },
    RunMacro {
        #[serde(rename = "type")]
        type_: TagRunMacro,
        #[serde(rename = "macroname", default, skip_serializing_if = "str::is_empty")]
        macro_name: &'a str,
    },
    NavigateSelect {
        #[serde(rename = "type")]
        type_: TagNavigateSelect,
        #[serde(flatten)]
        data: &'a NavigateSelectData,
    },
    NavigateKey {
        #[serde(rename = "type")]
        type_: TagNavigateKey,
        #[serde(default, skip_serializing_if = "str::is_empty")]
        name: &'a str,
        #[serde(default, skip_serializing_if = "is_empty_slice")]
        chord: &'a [String],
        #[serde(default, skip_serializing_if = "is_false")]
        exit: bool,
        #[serde(default, skip_serializing_if = "is_empty_slice")]
        subactions: &'a [Action],
    },
    LoopJump {
        #[serde(rename = "type")]
        type_: TagLoopJump,
        mode: LoopJumpMode,
    },
}

impl<'a> From<&'a ActionKind> for ActionKindWireRef<'a> {
    fn from(kind: &'a ActionKind) -> Self {
        match kind {
            ActionKind::Loop {
                name,
                count,
                subactions,
            } => Self::Loop {
                type_: TagLoop::Tag,
                name,
                count,
                subactions,
            },
            ActionKind::While {
                condition,
                max_iterations,
                subactions,
            } => Self::While {
                type_: TagWhile::Tag,
                condition,
                max_iterations: *max_iterations,
                subactions,
            },
            ActionKind::Conditional {
                condition,
                subactions,
                else_actions,
            } => Self::Conditional {
                type_: TagConditional::Tag,
                condition,
                subactions,
                else_actions,
            },
            ActionKind::ImageSearch(d) => Self::ImageSearch {
                type_: TagImageSearch::Tag,
                name: &d.name,
                targets: &d.targets,
                target_tags: &d.target_tags,
                search_area: &d.search_area,
                tolerance: d.tolerance,
                blur: d.blur,
                match_scale_percent: d.match_scale_percent,
                match_method: d.match_method,
                plane_flip: d.plane_flip,
                sort_by: d.sort_by,
                sort_then: d.sort_then,
                tag_priority: &d.tag_priority,
                detection: &d.detection,
            },
            ActionKind::Ocr(d) => Self::Ocr {
                type_: TagOcr::Tag,
                name: &d.name,
                target: &d.target,
                search_area: &d.search_area,
                output_variable: &d.output_variable,
                match_mode: d.match_mode,
                case_sensitive: d.case_sensitive,
                blur: d.blur,
                min_threshold: d.min_threshold,
                resize: d.resize,
                grayscale: d.grayscale,
                threshold_otsu: d.threshold_otsu,
                threshold_invert: d.threshold_invert,
                detection: &d.detection,
            },
            ActionKind::FindPixel(d) => Self::FindPixel {
                type_: TagFindPixel::Tag,
                name: &d.name,
                search_area: &d.search_area,
                target_color: &d.target_color,
                color_tolerance: d.color_tolerance,
                detection: &d.detection,
            },
            ActionKind::ForEachRow {
                name,
                sources,
                start_row,
                end_row,
                subactions,
            } => Self::ForEachRow {
                type_: TagForEachRow::Tag,
                name,
                sources,
                start_row,
                end_row,
                subactions,
            },
            ActionKind::ForEachCell {
                name,
                cells,
                subactions,
            } => Self::ForEachCell {
                type_: TagForEachCell::Tag,
                name,
                cells,
                subactions,
            },
            ActionKind::Wait {
                mode,
                time,
                message,
                continue_key,
                pass_through,
            } => Self::Wait {
                type_: TagWait::Tag,
                mode: *mode,
                time,
                message,
                continue_key,
                pass_through: *pass_through,
            },
            ActionKind::Prompt { message, questions } => Self::Prompt {
                type_: TagPrompt::Tag,
                message,
                questions,
            },
            ActionKind::Move {
                point,
                smooth,
                smooth_low,
                smooth_high,
                smooth_delay_ms,
            } => Self::Move {
                type_: TagMove::Tag,
                point,
                smooth: *smooth,
                smooth_low: *smooth_low,
                smooth_high: *smooth_high,
                smooth_delay_ms: *smooth_delay_ms,
            },
            ActionKind::Click { button, state } => Self::Click {
                type_: TagClick::Tag,
                button: *button,
                state: *state,
            },
            ActionKind::Key { key, state } => Self::Key {
                type_: TagKey::Tag,
                key,
                state: *state,
            },
            ActionKind::Type { text, delay_ms } => Self::Type {
                type_: TagType::Tag,
                text,
                delay_ms: *delay_ms,
            },
            ActionKind::SetVariable { assignments } => Self::SetVariable {
                type_: TagSetVariable::Tag,
                assignments,
            },
            ActionKind::SaveVariable {
                variable_name,
                destination,
                append,
                append_newline,
            } => Self::SaveVariable {
                type_: TagSaveVariable::Tag,
                variable_name,
                destination,
                append: *append,
                append_newline: *append_newline,
            },
            ActionKind::FocusWindow {
                process_path,
                window_title,
                previous,
            } => Self::FocusWindow {
                type_: TagFocusWindow::Tag,
                process_path,
                window_title,
                previous: *previous,
            },
            ActionKind::RunMacro { macro_name } => Self::RunMacro {
                type_: TagRunMacro::Tag,
                macro_name,
            },
            ActionKind::NavigateSelect(data) => Self::NavigateSelect {
                type_: TagNavigateSelect::Tag,
                data: data.as_ref(),
            },
            ActionKind::NavigateKey {
                name,
                chord,
                exit,
                subactions,
            } => Self::NavigateKey {
                type_: TagNavigateKey::Tag,
                name,
                chord,
                exit: *exit,
                subactions,
            },
            ActionKind::LoopJump { mode } => Self::LoopJump {
                type_: TagLoopJump::Tag,
                mode: *mode,
            },
        }
    }
}

impl Serialize for ActionKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ActionKindWireRef::from(self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ActionKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        ActionKindWire::deserialize(deserializer).map(Into::into)
    }
}
