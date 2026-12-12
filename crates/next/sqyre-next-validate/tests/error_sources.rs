//! A validate error keeps its cause: walking `source()` reaches it.

use std::error::Error;

use sqyre_next_domain::test_support::blank_with;
use sqyre_next_domain::{ActionKind, ActionType, Count, Macro};
use sqyre_next_validate::{validate_action, validate_macro, ActionProblem, ValidateError};

/// Each error in `error`'s chain, outermost first, by its message.
fn chain(error: &(dyn Error + 'static)) -> Vec<String> {
    std::iter::successors(Some(error), |&e| e.source())
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_bad_macro_name_keeps_the_rule_it_broke() {
    let error = validate_macro(&Macro::new("a~b", 0, Vec::new())).unwrap_err();
    assert!(
        matches!(error, ValidateError::InvalidName { .. }),
        "{error:?}"
    );
    let rule = ValidateError::KeyDelimiter.to_string();
    assert_eq!(
        chain(&error),
        [format!("macro name \"a~b\": {rule}"), rule.clone()]
    );
}

#[test]
fn an_action_problem_keeps_the_expression_error_under_it() {
    let action = blank_with(ActionType::Loop, |kind| {
        if let ActionKind::Loop(l) = kind {
            l.count = Some(Count::parse("1 +"));
        }
    });
    let error = validate_action(&action, None).unwrap_err();
    let ValidateError::Action {
        problem: ActionProblem::Field { source, .. },
        ..
    } = &error
    else {
        panic!("{error:?}");
    };
    let cause = source.to_string();
    let links = chain(&error);
    assert_eq!(links.len(), 3, "{links:?}");
    assert_eq!(links[2], cause);
    assert!(links[1].ends_with(&format!(": {cause}")), "{links:?}");
    assert!(links[0].ends_with(&links[1]), "{links:?}");
}
