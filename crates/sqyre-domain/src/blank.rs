//! Blank action factories for the Add Action picker.

use crate::{action_type_table, Action, ActionKind, ActionType};

/// One picker entry: label and type.
#[derive(Debug, Clone, Copy)]
pub struct ActionTemplate {
    pub label: &'static str,
    pub action_type: ActionType,
}

impl ActionTemplate {
    pub fn create(&self) -> Action {
        blank_action(self.action_type)
    }
}

/// All addable action kinds for the picker, in taxonomy order.
pub fn action_templates() -> Vec<ActionTemplate> {
    action_type_table()
        .iter()
        .map(|m| ActionTemplate {
            label: m.label,
            action_type: m.action_type,
        })
        .collect()
}

/// A blank action of `action_type` with a fresh UID.
pub fn blank_action(action_type: ActionType) -> Action {
    Action::new(ActionKind::blank(action_type))
}

/// Convenience for tests: wrap a kind with a fresh id.
#[doc(hidden)]
pub fn test_action(kind: ActionKind) -> Action {
    Action::new(kind)
}

/// `test_action!(ActionKind::timed_wait(ScalarValue::Int(1)))`
#[doc(hidden)]
#[macro_export]
macro_rules! test_action {
    ($kind:expr) => {
        $crate::test_action($kind)
    };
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
    fn templates_cover_all_kinds() {
        let t = action_templates();
        assert_eq!(
            t.len(),
            ACTION_KIND_COUNT,
            "bump ACTION_KIND_COUNT when adding a kind"
        );
        for tmpl in &t {
            let a = tmpl.create();
            assert_eq!(a.action_type(), tmpl.action_type);
            assert!(!a.id.is_root());
        }
    }

    #[test]
    fn every_blank_is_its_own_type() {
        for &t in ActionType::ALL {
            assert_eq!(blank_action(t).action_type(), t);
        }
    }

    #[test]
    fn blank_wait_defaults_to_one_second() {
        let a = blank_action(ActionType::Wait);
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
        let a = blank_action(ActionType::Move);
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
                point.as_str(),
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
            let a = blank_action(key);
            let (search_area, subs) = match &a.kind {
                ActionKind::ImageSearch(d) => (&d.search_area, &d.detection.subactions),
                ActionKind::Ocr(d) => (&d.search_area, &d.detection.subactions),
                ActionKind::FindPixel(d) => (&d.search_area, &d.detection.subactions),
                other => panic!("expected detection kind for {key:?}, got {other:?}"),
            };
            assert_eq!(
                search_area.as_str(),
                format!("{GENERAL_PROGRAM}{PROGRAM_DELIMITER}{DEFAULT_SEARCH_AREA}")
            );
            assert_seeded_move(subs, IMAGE_SEARCH_REFERENCE);
        }
    }

    #[test]
    fn blank_foreachcell_seeds_move_to_cell() {
        let a = blank_action(ActionType::ForEachCell);
        match &a.kind {
            ActionKind::ForEachCell { subactions, .. } => {
                assert_seeded_move(subactions, CELL_COORDINATES);
            }
            other => panic!("expected ForEachCell, got {other:?}"),
        }
    }

    #[test]
    fn blank_click_and_key_default_to_tap() {
        let click = blank_action(ActionType::Click);
        match click.kind {
            ActionKind::Click { state, .. } => assert_eq!(state, PressState::Tap),
            other => panic!("expected Click, got {other:?}"),
        }
        assert!(click.matching_release().is_none());

        let key = blank_action(ActionType::Key);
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
        let a = blank_action(ActionType::NavigateSelect);
        match a.kind {
            ActionKind::NavigateSelect(data) => {
                assert_eq!(data.inputs.atlas, NAV_VAR_ATLAS);
                assert_eq!(data.inputs.row, NAV_VAR_ROW);
                assert_eq!(data.inputs.col, NAV_VAR_COL);
                assert_eq!(data.inputs.collection, NAV_VAR_COLLECTION);
                assert_eq!(data.outputs.output_ref, NAV_VAR_REF);
                assert_eq!(data.outputs.output_atlas, NAV_VAR_ATLAS);
                assert_eq!(data.outputs.output_row, NAV_VAR_ROW);
                assert_eq!(data.outputs.output_col, NAV_VAR_COL);
                assert_eq!(data.outputs.output_collection, NAV_VAR_COLLECTION);
                assert_eq!(data.chords.back, vec!["backspace".to_string()]);
                // Empty Default still binds nothing (blank helpers are opt-in).
                assert!(NavOutputs::default().variable_bindings().is_empty());
            }
            other => panic!("expected NavigateSelect, got {other:?}"),
        }
    }
}
