//! Starter [`ActionKind`] per [`ActionType`] (what Add Action inserts).

use super::*;
use crate::{
    CoordRef, CELL_COORDINATES, DEFAULT_SEARCH_AREA, GENERAL_PROGRAM, IMAGE_SEARCH_REFERENCE,
};

/// A seeded well-known point in [`GENERAL_PROGRAM`].
fn general_point(name: &str) -> CoordRef<crate::kind::Point> {
    CoordRef::point(GENERAL_PROGRAM, name)
}

/// A seeded well-known search area in [`GENERAL_PROGRAM`].
fn general_area(name: &str) -> CoordRef<crate::kind::SearchArea> {
    CoordRef::area(GENERAL_PROGRAM, name)
}

/// Starter child for actions that produce screen coordinates: follow each
/// hit / cell with the cursor ([`Move`] to `point`).
fn move_children(point: CoordRef<crate::kind::Point>) -> Vec<Action> {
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
        subactions: move_children(general_point(IMAGE_SEARCH_REFERENCE)),
        ..DetectionBranch::default()
    }
}

impl Action {
    /// Blank action of `action_type` with a fresh UID (what Add Action inserts).
    pub fn blank(action_type: ActionType) -> Self {
        Self::new(ActionKind::blank(action_type))
    }
}

impl ActionKind {
    /// Default instance of `action_type` (what Add Action inserts).
    pub fn blank(action_type: ActionType) -> Self {
        match action_type {
            ActionType::Move => ActionKind::Move {
                point: CoordRef::Unset,
                smooth: true,
                smooth_low: DEFAULT_SMOOTH_LOW,
                smooth_high: DEFAULT_SMOOTH_HIGH,
                smooth_delay_ms: DEFAULT_SMOOTH_DELAY_MS,
            },
            ActionType::Click => ActionKind::Click {
                button: MouseButton::Left,
                state: PressState::Tap,
            },
            ActionType::Scroll => ActionKind::Scroll {
                direction: ScrollDirection::Down,
            },
            ActionType::Key => ActionKind::Key {
                key: crate::Key::Ctrl,
                state: PressState::Tap,
            },
            ActionType::Type => ActionKind::Type {
                text: String::new(),
                delay_ms: 0,
            },
            ActionType::Wait => ActionKind::timed_wait(ScalarValue::Int(DEFAULT_WAIT_TIME_MS)),
            ActionType::Prompt => ActionKind::Prompt {
                message: String::new(),
                questions: vec![PromptQuestion::default()],
            },
            ActionType::FocusWindow => ActionKind::FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous: false,
            },
            ActionType::RunMacro => ActionKind::RunMacro {
                macro_name: EntityName::default(),
            },
            ActionType::Conditional => ActionKind::Conditional {
                condition: ConditionBlock::default(),
                subactions: Vec::new(),
                else_actions: Vec::new(),
            },
            ActionType::Loop => ActionKind::Loop {
                name: String::new(),
                count: Some(crate::Count::Times(1)),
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
                search_area: general_area(DEFAULT_SEARCH_AREA),
                detection: detection_with_move(),
                ..Default::default()
            })),
            ActionType::Ocr => ActionKind::Ocr(Box::new(OcrData {
                target: "template".into(),
                resize: 1.0,
                search_area: general_area(DEFAULT_SEARCH_AREA),
                detection: detection_with_move(),
                ..Default::default()
            })),
            ActionType::FindPixel => ActionKind::FindPixel(Box::new(FindPixelData {
                target_color: crate::Rgb::WHITE.into(),
                search_area: general_area(DEFAULT_SEARCH_AREA),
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
                cells: CoordRef::Unset,
                subactions: move_children(general_point(CELL_COORDINATES)),
            },
            ActionType::SaveVariable => ActionKind::SaveVariable {
                variable_name: VarName::default(),
                destination: String::new(),
                append: false,
                append_newline: false,
            },
            ActionType::NavigateSelect => {
                ActionKind::NavigateSelect(Box::new(NavigateSelectData {
                    chords: NavChords::blank_defaults(),
                    inputs: NavInputs::blank_defaults(),
                    outputs: NavOutputs::blank_defaults(),
                    ..Default::default()
                }))
            }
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
        continue_key: Vec<crate::Key>,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        PressState, ScalarValue, WaitMode, ACTION_KIND_COUNT, CELL_COORDINATES,
        DEFAULT_SEARCH_AREA, DEFAULT_SMOOTH_LOW, DEFAULT_WAIT_TIME_MS, GENERAL_PROGRAM,
        IMAGE_SEARCH_REFERENCE, PROGRAM_DELIMITER,
    };

    #[test]
    fn every_blank_is_its_own_type() {
        assert_eq!(
            ActionType::ALL.len(),
            ACTION_KIND_COUNT,
            "bump ACTION_KIND_COUNT when adding a kind"
        );
        for &t in ActionType::ALL {
            let a = Action::blank(t);
            assert_eq!(a.action_type(), t);
            assert!(!a.id.is_root());
        }
    }

    #[test]
    fn blank_wait_defaults_to_one_second() {
        let a = Action::blank(ActionType::Wait);
        match a.kind {
            ActionKind::Wait { mode, time, .. } => {
                assert_eq!(mode, WaitMode::Timed);
                assert_eq!(time, ScalarValue::Int(DEFAULT_WAIT_TIME_MS));
            }
            other => panic!("expected Wait, got {other:?}"),
        }
    }

    #[test]
    fn blank_move_has_expected_defaults() {
        let a = Action::blank(ActionType::Move);
        match a.kind {
            ActionKind::Move {
                smooth, smooth_low, ..
            } => {
                assert!(smooth);
                assert!((smooth_low - DEFAULT_SMOOTH_LOW).abs() < f64::EPSILON);
            }
            other => panic!("expected Move, got {other:?}"),
        }
    }

    /// Seeded children: a single `Move` to `General~<point_name>`.
    fn assert_seeded_move(subactions: &[Action], point_name: &str) {
        assert_eq!(subactions.len(), 1, "expected one seeded Move child");
        match &subactions[0].kind {
            ActionKind::Move { point, .. } => assert_eq!(
                point.to_wire(),
                format!("{GENERAL_PROGRAM}{PROGRAM_DELIMITER}{point_name}")
            ),
            other => panic!("expected seeded Move child, got {other:?}"),
        }
        assert!(!subactions[0].id.is_root());
    }

    #[test]
    fn blank_detection_kinds_seed_move_to_match() {
        for key in [
            ActionType::ImageSearch,
            ActionType::Ocr,
            ActionType::FindPixel,
        ] {
            let a = Action::blank(key);
            let (search_area, subs) = match &a.kind {
                ActionKind::ImageSearch(d) => (&d.search_area, &d.detection.subactions),
                ActionKind::Ocr(d) => (&d.search_area, &d.detection.subactions),
                ActionKind::FindPixel(d) => (&d.search_area, &d.detection.subactions),
                other => panic!("expected detection kind for {key:?}, got {other:?}"),
            };
            assert_eq!(
                search_area.to_wire(),
                format!("{GENERAL_PROGRAM}{PROGRAM_DELIMITER}{DEFAULT_SEARCH_AREA}")
            );
            assert_seeded_move(subs, IMAGE_SEARCH_REFERENCE);
        }
    }

    #[test]
    fn blank_foreachcell_seeds_move_to_cell() {
        let a = Action::blank(ActionType::ForEachCell);
        match &a.kind {
            ActionKind::ForEachCell { subactions, .. } => {
                assert_seeded_move(subactions, CELL_COORDINATES);
            }
            other => panic!("expected ForEachCell, got {other:?}"),
        }
    }

    #[test]
    fn blank_click_and_key_default_to_tap() {
        let click = Action::blank(ActionType::Click);
        match click.kind {
            ActionKind::Click { state, .. } => assert_eq!(state, PressState::Tap),
            other => panic!("expected Click, got {other:?}"),
        }
        assert!(click.matching_release().is_none());

        let key = Action::blank(ActionType::Key);
        match key.kind {
            ActionKind::Key { state, .. } => assert_eq!(state, PressState::Tap),
            other => panic!("expected Key, got {other:?}"),
        }
        assert!(key.matching_release().is_none());
    }

    #[test]
    fn blank_navigateselect_seeds_passthrough_vars() {
        use crate::{
            NavOutputs, NAV_VAR_ATLAS, NAV_VAR_COL, NAV_VAR_COLLECTION, NAV_VAR_REF, NAV_VAR_ROW,
        };
        let a = Action::blank(ActionType::NavigateSelect);
        match a.kind {
            ActionKind::NavigateSelect(data) => {
                assert_eq!(data.inputs.atlas.as_str(), NAV_VAR_ATLAS);
                assert_eq!(data.inputs.row.as_str(), NAV_VAR_ROW);
                assert_eq!(data.inputs.col.as_str(), NAV_VAR_COL);
                assert_eq!(data.inputs.collection.as_str(), NAV_VAR_COLLECTION);
                assert_eq!(data.outputs.output_ref.as_str(), NAV_VAR_REF);
                assert_eq!(data.outputs.output_atlas.as_str(), NAV_VAR_ATLAS);
                assert_eq!(data.outputs.output_row.as_str(), NAV_VAR_ROW);
                assert_eq!(data.outputs.output_col.as_str(), NAV_VAR_COL);
                assert_eq!(data.outputs.output_collection.as_str(), NAV_VAR_COLLECTION);
                assert_eq!(data.chords.back, vec![crate::Key::Backspace]);
                // Empty Default still binds nothing (blank helpers are opt-in).
                let empty = ActionKind::NavigateSelect(Box::new(NavigateSelectData {
                    outputs: NavOutputs::default(),
                    ..Default::default()
                }));
                assert!(empty.variable_bindings().is_empty());
            }
            other => panic!("expected NavigateSelect, got {other:?}"),
        }
    }
}
