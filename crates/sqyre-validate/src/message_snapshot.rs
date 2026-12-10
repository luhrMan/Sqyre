//! Pins every message validate gives today: each action type blank (run
//! check and save check), each bounded field one step past its maximum, and
//! the expression, name and wait checks. The field-table refactor rewrites
//! these messages once, on purpose, in the step that derives them from the
//! spec; nothing else may change them.
//!
//! Refresh with `SQYRE_UPDATE_VALIDATE_SNAPSHOT=1 cargo test -p sqyre-validate message_snapshot`.

use crate::{validate_action, validate_action_persist};
use sqyre_domain::test_support::blank_with;
use sqyre_domain::{
    Action, ActionKind, ActionType, Bounded, CoordinateRef, ScalarValue, VariableAssignment,
};
use std::fmt::Write as _;
use std::path::Path;

/// Sets one bounded field of an action to a value.
pub(crate) type SetBounded = fn(&mut ActionKind, f64);

/// Every bounded action field: its action, its range, the smallest step
/// past an end, and how to set it.
pub(crate) const BOUNDED_CASES: &[(ActionType, Bounded, f64, SetBounded)] = &[
    (ActionType::ImageSearch, Bounded::BLUR, 1.0, |k, v| {
        if let ActionKind::ImageSearch(d) = k {
            d.blur = v as i32
        }
    }),
    (
        ActionType::ImageSearch,
        Bounded::MATCH_SCALE_PERCENT,
        1.0,
        |k, v| {
            if let ActionKind::ImageSearch(d) = k {
                d.match_scale_percent = v as i32
            }
        },
    ),
    (
        ActionType::ImageSearch,
        Bounded::MATCH_TOLERANCE,
        0.01,
        |k, v| {
            if let ActionKind::ImageSearch(d) = k {
                d.tolerance = v
            }
        },
    ),
    (
        ActionType::ImageSearch,
        Bounded::WAIT_INTERVAL,
        1.0,
        |k, v| {
            if let ActionKind::ImageSearch(d) = k {
                d.detection.wait.wait_til_found_interval_ms = v as i32
            }
        },
    ),
    (ActionType::Ocr, Bounded::BLUR, 1.0, |k, v| {
        if let ActionKind::Ocr(d) = k {
            d.blur = v as i32
        }
    }),
    (ActionType::Ocr, Bounded::OCR_THRESHOLD, 1.0, |k, v| {
        if let ActionKind::Ocr(d) = k {
            d.min_threshold = v as i32
        }
    }),
    (ActionType::Ocr, Bounded::OCR_RESIZE, 0.001, |k, v| {
        if let ActionKind::Ocr(d) = k {
            d.resize = v
        }
    }),
    (
        ActionType::FindPixel,
        Bounded::COLOR_TOLERANCE,
        1.0,
        |k, v| {
            if let ActionKind::FindPixel(d) = k {
                d.color_tolerance = v as i32
            }
        },
    ),
    (ActionType::Type, Bounded::TYPE_DELAY, 1.0, |k, v| {
        if let ActionKind::Type { delay_ms, .. } = k {
            *delay_ms = v as i32
        }
    }),
    (ActionType::Move, Bounded::SMOOTH_DELAY, 1.0, |k, v| {
        if let ActionKind::Move {
            point,
            smooth_delay_ms,
            ..
        } = k
        {
            *point = CoordinateRef("100,200".into());
            *smooth_delay_ms = v as i32;
        }
    }),
    (ActionType::Move, Bounded::SMOOTH_LOW, 0.01, |k, v| {
        if let ActionKind::Move {
            point, smooth_low, ..
        } = k
        {
            *point = CoordinateRef("100,200".into());
            *smooth_low = v;
        }
    }),
    (ActionType::Move, Bounded::SMOOTH_HIGH, 0.01, |k, v| {
        if let ActionKind::Move {
            point, smooth_high, ..
        } = k
        {
            *point = CoordinateRef("100,200".into());
            *smooth_high = v;
        }
    }),
    (ActionType::While, Bounded::MAX_ITERATIONS, 1.0, |k, v| {
        if let ActionKind::While {
            condition,
            max_iterations,
            ..
        } = k
        {
            condition.clauses = vec![sqyre_domain::ConditionClause {
                left: ScalarValue::Int(1),
                operator: sqyre_domain::ConditionOperator::Equals,
                right: ScalarValue::Int(1),
            }];
            *max_iterations = v as i32;
        }
    }),
    (
        ActionType::ImageSearch,
        Bounded::WAIT_SECONDS,
        1.0,
        |k, v| {
            if let ActionKind::ImageSearch(d) = k {
                d.detection.wait.wait_til_found_seconds = v
            }
        },
    ),
    (
        ActionType::ImageSearch,
        Bounded::MAX_ITERATIONS,
        1.0,
        |k, v| {
            if let ActionKind::ImageSearch(d) = k {
                d.detection.wait.max_iterations = v as i32
            }
        },
    ),
];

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
    for &(t, field, step, set) in BOUNDED_CASES {
        let a = blank_with(t, |k| set(k, field.max + step));
        line(
            &mut out,
            &format!("{} {} too high", t.key(), field.label),
            validate_action_persist(&a, None),
        );
    }
    let expression = ScalarValue::String("${".into());
    let cases: [(&str, Action); 4] = [
        (
            "loop count bad expression",
            blank_with(ActionType::Loop, |k| {
                if let ActionKind::Loop { count, .. } = k {
                    *count = expression.clone();
                }
            }),
        ),
        (
            "wait time bad expression",
            blank_with(ActionType::Wait, |k| {
                if let ActionKind::Wait { time, .. } = k {
                    *time = expression.clone();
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
        if let ActionKind::SetVariable { assignments } = k {
            *assignments = vec![VariableAssignment::new(name, ScalarValue::Int(1))];
        }
    });
    (label, action)
}

#[test]
fn message_snapshot_matches() {
    let got = render();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    if std::env::var_os("SQYRE_UPDATE_VALIDATE_SNAPSHOT").is_some() {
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
