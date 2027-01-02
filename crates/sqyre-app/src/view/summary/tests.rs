//! Tests of the action tree's rows and summaries.

use sqyre_domain::{Action, ActionKind, ImageSearch, MouseButton, PressInput, PressState};
use sqyre_ui::{ActionIconSpec, TreeNode};

use crate::view::summary::{build_tree_rows, icon_for, summary_params};

#[test]
fn tree_rows_include_else_folder_when_visible() {
    let mut action = Action::new(ActionKind::ImageSearch(Box::default()));
    action.flags.else_enabled = Some(true);
    let rows = build_tree_rows(&action);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].node, TreeNode::Else(action.id));
    assert_eq!(rows[1].depth, rows[0].depth, "level with its action");
}

/// A condition's clauses are one tip line joined by "&" (all) or
/// "|" (any) (action-tree.md), and an empty field the thing needs
/// tips "Not set" (fields.md).
#[test]
fn summaries_join_clauses_and_name_empty_needed_fields() {
    use sqyre_domain::test_support::blank_with;
    use sqyre_domain::{
        ActionType, Condition, ConditionClause, ConditionOperator, MatchMode, ScalarValue,
    };
    let clause = |left: &str, right: &str| ConditionClause {
        left: ScalarValue::String(left.into()),
        operator: ConditionOperator::Equals,
        right: ScalarValue::String(right.into()),
    };
    let with_condition = |match_mode: MatchMode| {
        blank_with(ActionType::Conditional, |k| {
            if let ActionKind::Conditional(c) = k {
                c.condition = Condition {
                    match_mode,
                    clauses: vec![clause("a", "1"), clause("b", "2")],
                };
            }
        })
    };
    let (_, tip, _) = summary_params(&with_condition(MatchMode::All));
    assert!(
        tip.lines().any(|(_, v)| v == "a == 1 & b == 2"),
        "all clauses join with &: {tip:?}"
    );
    let (_, tip, _) = summary_params(&with_condition(MatchMode::Any));
    assert!(
        tip.lines().any(|(_, v)| v == "a == 1 | b == 2"),
        "any clauses join with |: {tip:?}"
    );

    let wait = blank_with(ActionType::Wait, |k| {
        if let ActionKind::Wait(w) = k {
            w.mode = sqyre_domain::WaitMode::ContinueKey;
        }
    });
    let (_, tip, _) = summary_params(&wait);
    assert!(
        tip.lines().any(|(_, v)| v == "Not set"),
        "an empty needed field tips Not set: {tip:?}"
    );
}

/// An empty list reads "Not set" where the action needs it and is left
/// out where it does not, never a count or a blank line (fields.md).
#[test]
fn an_empty_list_reads_not_set_or_is_left_out() {
    use sqyre_domain::ActionType;
    let blank = |kind| sqyre_domain::test_support::blank_with(kind, |_| {});
    let without_clauses = sqyre_domain::test_support::blank_with(ActionType::Conditional, |k| {
        if let ActionKind::Conditional(c) = k {
            c.condition.clauses.clear();
        }
    });
    let prompt = Action::new(ActionKind::Prompt(Default::default()));
    let set = Action::new(ActionKind::SetVariable(Default::default()));
    for (action, label) in [
        (prompt, "Questions"),
        (set, "Assignments"),
        (without_clauses, "Clauses"),
    ] {
        let (_, tip, _) = summary_params(&action);
        let line = tip.lines().find(|(name, _)| name == label);
        let shown = line.map(|(_, value)| value.as_str());
        assert_eq!(shown, Some("Not set"), "{label}: {tip:?}");
    }
    let mut each = blank(ActionType::ForEachRow);
    if let ActionKind::ForEachRow(rows) = &mut each.kind {
        rows.sources.clear();
    }
    let (pills, tip, _) = summary_params(&each);
    assert!(!pills.iter().any(|pill| pill == "0"), "{pills:?}");
    assert!(!tip.lines().any(|(_, value)| value == "0"), "{tip:?}");
}

/// The tooltip groups an action's fields as its form does, a field in no
/// section first, and names the action's type (action-tree.md).
#[test]
fn a_tooltip_has_the_sections_of_the_form() {
    use sqyre_domain::ActionType;
    let search = sqyre_domain::test_support::blank_with(ActionType::ImageSearch, |k| {
        if let ActionKind::ImageSearch(search) = k {
            search.name = "Find".into();
        }
    });
    let (_, tip, _) = summary_params(&search);
    assert_eq!(tip.title, ActionType::ImageSearch.label());
    let titles: Vec<_> = tip.sections.iter().map(|section| section.title).collect();
    assert_eq!(titles, ["", "Area", "Wait"], "{tip:?}");
    let names = |at: usize| -> Vec<&str> {
        let lines = tip.sections[at].lines.iter();
        lines.map(|(name, _)| name.as_str()).collect()
    };
    assert_eq!(names(0), ["Name"]);
    assert_eq!(names(1), ["Search area"]);
}

/// A number that only tunes how an action works is left to its form; one
/// that says what it does shows (fields.md).
#[test]
fn a_tooltip_leaves_tuning_numbers_to_the_form() {
    use sqyre_domain::{test_support::blank_with, ActionType};
    let shown = |action: &Action| -> Vec<String> {
        let (_, tip, _) = summary_params(action);
        tip.lines().map(|(name, _)| name.clone()).collect()
    };
    let glide = blank_with(ActionType::Move, |k| {
        if let ActionKind::Move(to) = k {
            to.smooth = true;
        }
    });
    assert_eq!(shown(&glide), ["Point", "Smooth"]);
    let pixel = shown(&blank_with(ActionType::FindPixel, |_| {}));
    assert!(!pixel.iter().any(|name| name.contains("olerance")));
    let wait = shown(&blank_with(ActionType::Wait, |_| {}));
    assert_eq!(wait, ["Time (ms)"]);
}

/// The place an action's field names goes with its row, for the row's
/// tooltip to picture (lists.md).
#[test]
fn a_rows_places_are_those_its_fields_name() {
    let mut moved = Action::new(ActionKind::blank(sqyre_domain::ActionType::Move));
    let ActionKind::Move(to) = &mut moved.kind else {
        panic!("a Move");
    };
    to.point = sqyre_domain::CoordRef::parse("Game~Spot");
    let spot = sqyre_ui::PlaceRef::parse(sqyre_domain::ProgramEntityKind::Point, "Game~Spot");
    let (_, _, places) = summary_params(&moved);
    assert_eq!(places.into_iter().next(), spot);
    let rows = build_tree_rows(&moved);
    assert_eq!(rows[0].places.len(), 1);
}

#[test]
fn press_icons_follow_input_and_state() {
    let press = Action::new(ActionKind::Press(sqyre_domain::Press::new(
        PressInput::Button(MouseButton::Right),
        PressState::Down,
    )));
    assert_eq!(icon_for(&press), ActionIconSpec::Mouse(MouseButton::Right));
    let side = Action::new(ActionKind::Press(sqyre_domain::Press::new(
        PressInput::Key(sqyre_domain::Key::Mouse4),
        PressState::Tap,
    )));
    assert_eq!(icon_for(&side), ActionIconSpec::Mouse(MouseButton::Mouse4));
    let _ = ImageSearch::default();
}
