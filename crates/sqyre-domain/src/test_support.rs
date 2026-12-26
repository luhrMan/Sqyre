//! Action builders for tests, here and in other crates (through the
//! `test-support` feature, enabled from `[dev-dependencies]` only).

use crate::Millis;
use crate::SetVariable;
use crate::{
    Action, ActionKind, ActionType, Key, Press, PressInput, PressState, ScalarValue,
    VariableAssignment,
};

/// The blank kind of the action type whose wire key is `key`.
pub fn blank_kind(key: &str) -> ActionKind {
    ActionKind::blank(ActionType::from_key(key).unwrap_or_else(|| panic!("no type {key}")))
}

/// Blank action of `t` with `set` applied to its kind.
pub fn blank_with(t: ActionType, set: impl FnOnce(&mut ActionKind)) -> Action {
    let mut a = Action::blank(t);
    set(&mut a.kind);
    a
}

/// A timed Wait of `ms` milliseconds.
pub fn wait_action(ms: i64) -> Action {
    Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(ms))))
}

/// A Press action pressing (or releasing) `key`.
pub fn key_action(key: Key, state: PressState) -> Action {
    Action::new(ActionKind::Press(Press::new(PressInput::Key(key), state)))
}

/// A Set Variable action assigning `value` to `name`.
pub fn set_var(name: &str, value: ScalarValue) -> Action {
    Action::new(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new(name, value)],
    }))
}
