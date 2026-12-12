//! Pins every message validate gives: each action type blank (run check and
//! save check), each bounded field one step past its maximum, and the
//! expression, name and wait checks.
//!
//! Refresh with `SQYRE_UPDATE_VALIDATE_SNAPSHOT=1 cargo test -p sqyre-next-validate message_snapshot`.

use crate::{validate_action, validate_action_persist};
use sqyre_next_domain::test_support::blank_with;
use sqyre_next_domain::Loop;
use sqyre_next_domain::SetVariable;
use sqyre_next_domain::Wait;
use sqyre_next_domain::{
    Action, ActionKind, ActionType, Bounded, FieldMut, FieldRef, FieldSpec, NumberMut, NumberRef,
    RepeatMode, ScalarValue, VariableAssignment, Visit,
};
use std::fmt::Write as _;
use std::num::NonZeroU32;
use std::path::Path;

/// One bounded action field: its action, spec, range, and the smallest
/// step past an end (1 for whole numbers).
pub(crate) struct BoundedCase {
    pub action: ActionType,
    pub field: &'static FieldSpec,
    pub range: Bounded,
    pub step: f64,
}

/// Every bounded field of every action type, read from the field tables.
pub(crate) fn bounded_cases() -> Vec<BoundedCase> {
    let mut cases = Vec::new();
    for &action in ActionType::ALL {
        ActionKind::blank(action).visit(&mut |field, value| {
            if let FieldRef::Bounded(number, range) = value {
                let step = match number {
                    NumberRef::Int(_)
                    | NumberRef::Byte(_)
                    | NumberRef::Positive(_)
                    | NumberRef::OptionalPositive(_) => 1.0,
                    NumberRef::Float(_) | NumberRef::OptionalFloat(_) => 0.01,
                };
                cases.push(BoundedCase {
                    action,
                    field,
                    range,
                    step,
                });
            }
        });
    }
    cases
}

/// A blank `case.action` with its bounded field set to `value`, in a mode
/// that uses the field (a detection that repeats, so its timing counts);
/// `None` when the field's type cannot hold `value` (a whole number from 1
/// cannot hold 0), so no action can carry it.
pub(crate) fn with_bounded(case: &BoundedCase, value: f64) -> Option<Action> {
    let mut held = true;
    let action = blank_with(case.action, |kind| {
        if let Some(detection) = kind.detection_mut() {
            detection.wait.repeat_mode = RepeatMode::RepeatUntilFound;
        }
        kind.visit_mut(&mut |field, slot| {
            if field.key == case.field.key {
                let FieldMut::Bounded(number, _) = slot else {
                    panic!("{} is bounded but holds {slot:?}", field.key);
                };
                match number {
                    NumberMut::Int(n) => *n = value as i32,
                    NumberMut::Float(n) => *n = value,
                    NumberMut::OptionalFloat(n) => *n = Some(value),
                    NumberMut::Byte(n) => match u8::try_from(value as i64) {
                        Ok(v) => *n = v,
                        Err(_) => held = false,
                    },
                    NumberMut::Positive(n) => match NonZeroU32::new(value as u32) {
                        Some(v) => *n = v,
                        None => held = false,
                    },
                    NumberMut::OptionalPositive(n) => match NonZeroU32::new(value as u32) {
                        Some(v) => *n = Some(v),
                        None => held = false,
                    },
                }
            }
        })
    });
    assert!(
        !action.kind.ignores(case.field),
        "{:?} ignores {}",
        case.action,
        case.field.key
    );
    held.then_some(action)
}

const SNAPSHOT: &str = "src/snapshots/messages.txt";

fn line(out: &mut String, label: &str, result: crate::Result<()>) {
    let message = match result {
        Ok(()) => "ok".to_string(),
        Err(e) => e.to_string(),
    };
    let _ = writeln!(out, "{label}: {message}");
}

fn render() -> String {
    let mut out = String::new();
    for &t in ActionType::ALL {
        let a = Action::blank(t);
        line(
            &mut out,
            &format!("blank {} (run)", t.key()),
            validate_action(&a, None),
        );
        line(
            &mut out,
            &format!("blank {} (save)", t.key()),
            validate_action_persist(&a, None),
        );
    }
    for case in bounded_cases() {
        let a = with_bounded(&case, case.range.max + case.step).expect("past the max is held");
        line(
            &mut out,
            &format!("{} {} too high", case.action.key(), case.field.label),
            validate_action_persist(&a, None),
        );
    }
    let expression = ScalarValue::String("${".into());
    let cases: [(&str, Action); 4] = [
        (
            "loop count bad expression",
            blank_with(ActionType::Loop, |k| {
                if let ActionKind::Loop(Loop { count, .. }) = k {
                    *count = Some(sqyre_next_domain::Count::parse("1+${"));
                }
            }),
        ),
        (
            "wait time bad expression",
            blank_with(ActionType::Wait, |k| {
                if let ActionKind::Wait(Wait { time, .. }) = k {
                    time.0 = expression.clone();
                }
            }),
        ),
        set_variable_named("set variable name is an expression", "a+1"),
        set_variable_named("set variable name is a builtin", "Row"),
    ];
    for (label, a) in cases {
        line(&mut out, label, validate_action(&a, None));
    }
    out
}

fn set_variable_named(label: &'static str, name: &str) -> (&'static str, Action) {
    let action = blank_with(ActionType::SetVariable, |k| {
        if let ActionKind::SetVariable(SetVariable { assignments }) = k {
            *assignments = vec![VariableAssignment::new(name, ScalarValue::Int(1))];
        }
    });
    (label, action)
}

#[test]
fn message_snapshot_matches() {
    let got = render();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    if crate::env::update_validate_snapshot() {
        std::fs::create_dir_all(path.parent().expect("snapshot dir")).expect("create dir");
        std::fs::write(&path, &got).expect("write snapshot");
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!("missing {SNAPSHOT}: {e} (set SQYRE_UPDATE_VALIDATE_SNAPSHOT=1 to write)")
    });
    let diff = want
        .lines()
        .zip(got.lines())
        .find(|(w, g)| w != g)
        .map(|(w, g)| format!("- {w}\n+ {g}"))
        .unwrap_or_else(|| "lengths differ".into());
    assert!(
        got == want,
        "validate messages changed (set SQYRE_UPDATE_VALIDATE_SNAPSHOT=1 to refresh)\n{diff}"
    );
}
