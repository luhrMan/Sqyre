//! Starter [`ActionKind`] per [`ActionType`] (what Add Action inserts).

use super::*;
use crate::{
    CELL_COORDINATES, DEFAULT_SEARCH_AREA, GENERAL_PROGRAM, IMAGE_SEARCH_REFERENCE,
    PROGRAM_DELIMITER,
};

/// `General~<name>` ref for a seeded well-known point or search area ([`GENERAL_PROGRAM`]).
fn general_entity_ref(name: &str) -> CoordinateRef {
    CoordinateRef(format!("{GENERAL_PROGRAM}{PROGRAM_DELIMITER}{name}"))
}

/// Starter child for actions that produce screen coordinates: follow each
/// hit / cell with the cursor ([`Move`] to `point`).
fn move_children(point: CoordinateRef) -> Vec<Action> {
    vec![Action::new(ActionKind::Move {
        point,
        smooth: true,
        smooth_low: DEFAULT_SMOOTH_LOW,
        smooth_high: DEFAULT_SMOOTH_HIGH,
        smooth_delay_ms: DEFAULT_SMOOTH_DELAY_MS,
    })]
}

/// Detection branch whose child moves to each hit ([`IMAGE_SEARCH_REFERENCE`]).
fn detection_with_move() -> DetectionBranch {
    DetectionBranch {
        subactions: move_children(general_entity_ref(IMAGE_SEARCH_REFERENCE)),
        ..DetectionBranch::default()
    }
}

impl ActionKind {
    /// Default instance of `action_type` (what Add Action inserts).
    pub fn blank(action_type: ActionType) -> Self {
        match action_type {
            ActionType::Move => ActionKind::Move {
                point: CoordinateRef::default(),
                smooth: true,
                smooth_low: DEFAULT_SMOOTH_LOW,
                smooth_high: DEFAULT_SMOOTH_HIGH,
                smooth_delay_ms: DEFAULT_SMOOTH_DELAY_MS,
            },
            ActionType::Click => ActionKind::Click {
                button: MouseButton::Left,
                state: PressState::Tap,
            },
            ActionType::Key => ActionKind::Key {
                key: "ctrl".into(),
                state: PressState::Tap,
            },
            ActionType::Type => ActionKind::Type {
                text: String::new(),
                delay_ms: 0,
            },
            ActionType::Wait => ActionKind::timed_wait(ScalarValue::Int(DEFAULT_WAIT_TIME_MS)),
            ActionType::Prompt => ActionKind::Prompt {
                message: String::new(),
                questions: default_prompt_questions(),
            },
            ActionType::FocusWindow => ActionKind::FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous: false,
            },
            ActionType::RunMacro => ActionKind::RunMacro {
                macro_name: String::new(),
            },
            ActionType::Conditional => ActionKind::Conditional {
                condition: ConditionBlock::default(),
                subactions: Vec::new(),
                else_actions: Vec::new(),
            },
            ActionType::Loop => ActionKind::Loop {
                name: String::new(),
                count: ScalarValue::Int(1),
                subactions: Vec::new(),
            },
            ActionType::While => ActionKind::While {
                condition: ConditionBlock::default(),
                max_iterations: 0,
                subactions: Vec::new(),
            },
            ActionType::LoopJump => ActionKind::LoopJump {
                mode: LoopJumpMode::Break,
            },
            ActionType::ImageSearch => ActionKind::ImageSearch(Box::new(ImageSearchData {
                tolerance: 0.95,
                blur: 5,
                match_scale_percent: DEFAULT_MATCH_SCALE_PERCENT,
                match_method: MatchMethod::CcoeffNormed,
                search_area: general_entity_ref(DEFAULT_SEARCH_AREA),
                detection: detection_with_move(),
                ..Default::default()
            })),
            ActionType::Ocr => ActionKind::Ocr(Box::new(OcrData {
                target: "template".into(),
                resize: 1.0,
                search_area: general_entity_ref(DEFAULT_SEARCH_AREA),
                detection: detection_with_move(),
                ..Default::default()
            })),
            ActionType::FindPixel => ActionKind::FindPixel(Box::new(FindPixelData {
                target_color: "ffffff".into(),
                search_area: general_entity_ref(DEFAULT_SEARCH_AREA),
                detection: detection_with_move(),
                ..Default::default()
            })),
            ActionType::SetVariable => ActionKind::SetVariable {
                assignments: vec![VariableAssignment::default()],
            },
            ActionType::ForEachRow => ActionKind::ForEachRow {
                name: String::new(),
                sources: vec![ListColumn::default()],
                start_row: ScalarValue::Int(1),
                end_row: ScalarValue::Null,
                subactions: Vec::new(),
            },
            ActionType::ForEachCell => ActionKind::ForEachCell {
                name: String::new(),
                cells: CoordinateRef::default(),
                subactions: move_children(general_entity_ref(CELL_COORDINATES)),
            },
            ActionType::SaveVariable => ActionKind::SaveVariable {
                variable_name: String::new(),
                destination: String::new(),
                append: false,
                append_newline: false,
            },
            ActionType::NavigateSelect => ActionKind::NavigateSelect(Box::default()),
            ActionType::NavigateKey => ActionKind::NavigateKey {
                name: String::new(),
                chord: Vec::new(),
                exit: false,
                subactions: Vec::new(),
            },
        }
    }

    /// Timed wait; continue-key fields stay empty.
    pub fn timed_wait(time: ScalarValue) -> Self {
        Self::Wait {
            mode: WaitMode::Timed,
            time,
            message: String::new(),
            continue_key: Vec::new(),
            pass_through: false,
        }
    }

    /// Wait until the continue chord is pressed (former Pause).
    pub fn continue_key_wait(
        message: impl Into<String>,
        continue_key: Vec<String>,
        pass_through: bool,
    ) -> Self {
        Self::Wait {
            mode: WaitMode::ContinueKey,
            time: ScalarValue::Int(DEFAULT_WAIT_TIME_MS),
            message: message.into(),
            continue_key,
            pass_through,
        }
    }
}
