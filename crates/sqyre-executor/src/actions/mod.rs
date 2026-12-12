//! Action executors formerly in `misc` (I/O, flow, window, submacro).

mod flow;
mod io;
mod submacro;
mod window;

pub(crate) use flow::{
    execute_continue_key_wait, execute_for_each_cell, execute_for_each_row, execute_prompt,
    execute_while, FlowLoopCtx,
};
pub(crate) use io::{execute_save_variable, execute_set_variable};
pub(crate) use submacro::execute_run_macro;
pub(crate) use window::execute_focus_window;

#[cfg(test)]
mod tests {
    use crate::run::{execute_macro, execute_macro_with, ExecDeps};
    use crate::test_support::{macro_of, RecordingBackend};
    use sqyre_domain::{
        root_loop, Action, ActionId, ActionKind, ConditionClause, ConditionOperator, ListColumn,
        LoopJumpMode, Macro, ScalarValue, VariableAssignment,
    };
    use std::fs;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn set_evaluates_arithmetic_expressions() {
        let mut backend = RecordingBackend::default();
        let mut macro_ = Macro::new("t", 0, vec![]);
        macro_.variable_decls.push(sqyre_domain::VariableDecl {
            name: "n".into(),
            type_: sqyre_domain::VariableType::Number,
            initial_value: "10".into(),
            description: String::new(),
        });
        macro_.root = root_loop(vec![Action::new(ActionKind::SetVariable {
            assignments: vec![VariableAssignment::new(
                "out",
                ScalarValue::String("{n}*2+1".into()),
            )],
        })]);
        execute_macro(&mut macro_, &mut backend).unwrap();
        assert_eq!(
            macro_.variables.get("out").map(|v| v.as_display()),
            Some("21".into())
        );
    }

    #[test]
    fn save_variable_clipboard_and_file() {
        let mut backend = RecordingBackend::default();
        let dir = tempfile::tempdir().unwrap();
        let mut macro_ = Macro::new("t", 0, vec![]);
        macro_.variable_decls.push(sqyre_domain::VariableDecl {
            name: "msg".into(),
            type_: sqyre_domain::VariableType::Text,
            initial_value: "hello".into(),
            description: String::new(),
        });
        macro_.root = root_loop(vec![
            Action::new(ActionKind::SaveVariable {
                variable_name: "msg".into(),
                destination: "clipboard".into(),
                append: false,
                append_newline: false,
            }),
            Action::new(ActionKind::SaveVariable {
                variable_name: "msg".into(),
                destination: "out.txt".into(),
                append: false,
                append_newline: true,
            }),
        ]);
        execute_macro_with(
            &mut macro_,
            ExecDeps::new(&mut backend).variables_dir(dir.path()),
        )
        .unwrap();
        backend.assert_logged("clipboard:hello");
        assert_eq!(
            fs::read_to_string(dir.path().join("out.txt")).unwrap(),
            "hello\n"
        );
    }

    #[test]
    fn while_runs_until_condition_false() {
        let mut backend = RecordingBackend::default();
        let mut macro_ = Macro::new("t", 0, vec![]);
        macro_.variable_decls.push(sqyre_domain::VariableDecl {
            name: "i".into(),
            type_: sqyre_domain::VariableType::Number,
            initial_value: "0".into(),
            description: String::new(),
        });
        macro_.root = root_loop(vec![Action::new(ActionKind::While {
            condition: sqyre_domain::ConditionBlock {
                name: "inc".into(),
                match_mode: sqyre_domain::MatchMode::All,
                clauses: vec![ConditionClause {
                    left: ScalarValue::String("{i}".into()),
                    operator: ConditionOperator::NotEquals,
                    right: ScalarValue::String("3".into()),
                }],
            },
            max_iterations: 10,
            subactions: vec![
                Action::new(ActionKind::timed_wait(ScalarValue::Int(1))),
                Action::new(ActionKind::SetVariable {
                    assignments: vec![VariableAssignment::new(
                        "i",
                        ScalarValue::String("{i}+1".into()),
                    )],
                }),
            ],
        })]);
        execute_macro(&mut macro_, &mut backend).unwrap();
        assert_eq!(
            backend
                .log
                .iter()
                .filter(|e| e.as_str() == "sleep:1")
                .count(),
            3
        );
        assert_eq!(
            macro_.variables.get("i").map(|v| v.as_display()),
            Some("3".into())
        );
    }

    #[test]
    fn for_each_row_sets_vars_and_respects_range() {
        let mut backend = RecordingBackend::default();
        let mut macro_ = macro_of(vec![Action::new(ActionKind::ForEachRow {
            name: "rows".into(),
            sources: vec![
                ListColumn {
                    source: "a\nb\nc\nd".into(),
                    output_var: "letter".into(),
                    is_file: false,
                    skip_blank_lines: false,
                },
                ListColumn {
                    source: "1\n2\n3\n4".into(),
                    output_var: "digit".into(),
                    is_file: false,
                    skip_blank_lines: false,
                },
            ],
            start_row: ScalarValue::Int(2),
            end_row: ScalarValue::Int(3),
            subactions: vec![Action::new(ActionKind::timed_wait(ScalarValue::Int(1)))],
        })]);
        execute_macro(&mut macro_, &mut backend).unwrap();
        assert_eq!(
            backend
                .log
                .iter()
                .filter(|e| e.as_str() == "sleep:1")
                .count(),
            2
        );
        assert_eq!(
            macro_.variables.get("letter").map(|v| v.as_display()),
            Some("c".into())
        );
        assert_eq!(
            macro_.variables.get("digit").map(|v| v.as_display()),
            Some("3".into())
        );
        assert_eq!(
            macro_.variables.get("Row").map(|v| v.as_display()),
            Some("3".into())
        );
        assert_eq!(
            macro_.variables.get("RowCount").map(|v| v.as_display()),
            Some("4".into())
        );
    }

    #[test]
    fn for_each_row_continue_skips_rest() {
        let mut backend = RecordingBackend::default();
        let mut macro_ = macro_of(vec![Action::new(ActionKind::ForEachRow {
            name: "rows".into(),
            sources: vec![ListColumn {
                source: "a\nb".into(),
                output_var: "letter".into(),
                is_file: false,
                skip_blank_lines: false,
            }],
            start_row: ScalarValue::Null,
            end_row: ScalarValue::Null,
            subactions: vec![
                Action::new(ActionKind::LoopJump {
                    mode: LoopJumpMode::Continue,
                }),
                Action::new(ActionKind::timed_wait(ScalarValue::Int(50))),
            ],
        })]);
        execute_macro(&mut macro_, &mut backend).unwrap();
        backend.assert_not_logged("sleep:50");
    }

    #[test]
    fn for_each_cell_sets_vars_row_major() {
        use crate::test_support::one_atlas;
        use sqyre_domain::CoordinateRef;

        let mut backend = RecordingBackend::default();
        let resolver = one_atlas("bag", 2, 2, (0, 0, 100, 100));
        let mut macro_ = macro_of(vec![Action::new(ActionKind::ForEachCell {
            name: "cells".into(),
            cells: CoordinateRef::collection("P", "bag", 1, 1, 2, 2),
            subactions: vec![Action::new(ActionKind::timed_wait(ScalarValue::Int(1)))],
        })]);
        execute_macro_with(&mut macro_, ExecDeps::new(&mut backend).resolver(&resolver)).unwrap();
        assert_eq!(
            backend
                .log
                .iter()
                .filter(|e| e.as_str() == "sleep:1")
                .count(),
            4
        );
        // Last cell is 2,2 → center (75, 75), bounds 50,50-100,100
        assert_eq!(
            macro_.variables.get("CellX").map(|v| v.as_display()),
            Some("75".into())
        );
        assert_eq!(
            macro_.variables.get("CellY").map(|v| v.as_display()),
            Some("75".into())
        );
        assert_eq!(
            macro_.variables.get("CellRow").map(|v| v.as_display()),
            Some("2".into())
        );
        assert_eq!(
            macro_.variables.get("CellCol").map(|v| v.as_display()),
            Some("2".into())
        );
        assert_eq!(
            macro_.variables.get("CellCount").map(|v| v.as_display()),
            Some("4".into())
        );
        assert_eq!(
            macro_.variables.get("CellLeft").map(|v| v.as_display()),
            Some("50".into())
        );
        assert_eq!(
            macro_.variables.get("CellTop").map(|v| v.as_display()),
            Some("50".into())
        );
        assert_eq!(
            macro_.variables.get("CellRight").map(|v| v.as_display()),
            Some("100".into())
        );
        assert_eq!(
            macro_.variables.get("CellBottom").map(|v| v.as_display()),
            Some("100".into())
        );
    }

    #[test]
    fn for_each_cell_visits_only_listed_cells() {
        use crate::test_support::one_atlas;
        use sqyre_domain::{CellSelection, CoordinateRef};

        let mut backend = RecordingBackend::default();
        let resolver = one_atlas("bag", 2, 2, (0, 0, 100, 100));
        let cells = CellSelection::parse_suffix("1,1+2,2").unwrap();
        let mut macro_ = macro_of(vec![Action::new(ActionKind::ForEachCell {
            name: "cells".into(),
            cells: CoordinateRef::collection_cells("P", "bag", &cells),
            subactions: vec![Action::new(ActionKind::timed_wait(ScalarValue::Int(1)))],
        })]);
        execute_macro_with(&mut macro_, ExecDeps::new(&mut backend).resolver(&resolver)).unwrap();
        assert_eq!(
            backend
                .log
                .iter()
                .filter(|e| e.as_str() == "sleep:1")
                .count(),
            2
        );
        assert_eq!(
            macro_.variables.get("CellCount").map(|v| v.as_display()),
            Some("2".into())
        );
        assert_eq!(
            macro_.variables.get("CellRow").map(|v| v.as_display()),
            Some("2".into())
        );
        assert_eq!(
            macro_.variables.get("CellCol").map(|v| v.as_display()),
            Some("2".into())
        );
    }

    #[test]
    fn for_each_cell_break_stops_early() {
        use crate::test_support::one_atlas;
        use sqyre_domain::CoordinateRef;

        let mut backend = RecordingBackend::default();
        let resolver = one_atlas("bag", 2, 2, (0, 0, 100, 100));
        let mut macro_ = macro_of(vec![Action::new(ActionKind::ForEachCell {
            name: "cells".into(),
            cells: CoordinateRef::collection("P", "bag", 1, 1, 2, 2),
            subactions: vec![
                Action::new(ActionKind::timed_wait(ScalarValue::Int(1))),
                Action::new(ActionKind::LoopJump {
                    mode: LoopJumpMode::Break,
                }),
            ],
        })]);
        execute_macro_with(&mut macro_, ExecDeps::new(&mut backend).resolver(&resolver)).unwrap();
        assert_eq!(
            backend
                .log
                .iter()
                .filter(|e| e.as_str() == "sleep:1")
                .count(),
            1
        );
        assert_eq!(
            macro_.variables.get("CellRow").map(|v| v.as_display()),
            Some("1".into())
        );
        assert_eq!(
            macro_.variables.get("CellCol").map(|v| v.as_display()),
            Some("1".into())
        );
    }

    #[test]
    fn while_respects_stop_flag() {
        let mut backend = RecordingBackend::default();
        let stop = AtomicBool::new(true);
        let mut macro_ = Macro::new("t", 0, vec![]);
        macro_.variables.set("i", ScalarValue::Int(0));
        macro_.root = root_loop(vec![Action::new(ActionKind::While {
            condition: sqyre_domain::ConditionBlock {
                name: "forever".into(),
                match_mode: sqyre_domain::MatchMode::All,
                clauses: vec![],
            },
            max_iterations: 100,
            subactions: vec![Action::new(ActionKind::timed_wait(ScalarValue::Int(1)))],
        })]);
        execute_macro_with(&mut macro_, ExecDeps::new(&mut backend).stop_flag(&stop)).unwrap();
        assert!(
            backend
                .log
                .iter()
                .filter(|e| e.as_str() == "sleep:1")
                .count()
                < 5
        );
    }

    #[test]
    fn run_macro_executes_target_children() {
        use crate::test_support::MapMacroLookup;
        use std::collections::BTreeMap;
        use std::sync::Arc;

        let mut helper = Macro::new("helper", 0, vec![]);
        helper.root = root_loop(vec![Action::new(ActionKind::timed_wait(ScalarValue::Int(
            7,
        )))]);
        let lookup = MapMacroLookup {
            macros: BTreeMap::from([("helper".into(), Arc::new(helper))]),
        };

        let mut backend = RecordingBackend::default();
        let mut macro_ = Macro::new("caller", 0, vec![]);
        macro_.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: "helper".into(),
        })]);
        execute_macro_with(&mut macro_, ExecDeps::new(&mut backend).macros(&lookup)).unwrap();
        backend.assert_logged("sleep:7");
    }

    #[test]
    fn run_macro_refuses_an_invalid_target_before_running_it() {
        use crate::test_support::MapMacroLookup;
        use std::collections::BTreeMap;
        use std::sync::Arc;

        let mut helper = Macro::new("helper", 0, vec![]);
        helper.root = root_loop(vec![
            Action::new(ActionKind::timed_wait(ScalarValue::Int(7))),
            Action::new(ActionKind::RunMacro {
                macro_name: String::new(),
            }),
        ]);
        let lookup = MapMacroLookup {
            macros: BTreeMap::from([("helper".into(), Arc::new(helper))]),
        };

        let mut backend = RecordingBackend::default();
        let mut macro_ = Macro::new("caller", 0, vec![]);
        macro_.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: "helper".into(),
        })]);
        let err = execute_macro_with(&mut macro_, ExecDeps::new(&mut backend).macros(&lookup))
            .unwrap_err();

        assert!(
            matches!(&err, crate::error::ExecError::InvalidMacro { name, .. } if name == "helper"),
            "{err:?}"
        );
        assert!(
            !backend.log.iter().any(|e| e == "sleep:7"),
            "the invalid macro ran"
        );
    }

    #[test]
    fn run_macro_rejects_nesting_beyond_max_depth() {
        use crate::test_support::MapMacroLookup;
        use std::collections::BTreeMap;
        use std::sync::Arc;

        let mut inner = Macro::new("inner", 0, vec![]);
        inner.root = root_loop(vec![Action::new(ActionKind::timed_wait(ScalarValue::Int(
            1,
        )))]);
        let mut outer = Macro::new("outer", 0, vec![]);
        outer.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: "inner".into(),
        })]);
        let lookup = MapMacroLookup {
            macros: BTreeMap::from([
                ("outer".into(), Arc::new(outer.clone())),
                ("inner".into(), Arc::new(inner)),
            ]),
        };

        let mut caller = Macro::new("caller", 0, vec![]);
        caller.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: "outer".into(),
        })]);

        let mut backend = RecordingBackend::default();
        let err = execute_macro_with(
            &mut caller,
            ExecDeps::new(&mut backend)
                .run_macro_max_depth(1)
                .macros(&lookup),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("nesting depth exceeded"),
            "expected depth error, got {err}"
        );
    }

    #[test]
    fn while_with_zero_max_iterations_uses_exec_deps_budget() {
        let mut backend = RecordingBackend::default();
        let budget = 3;
        let mut macro_ = macro_of(vec![Action::new(ActionKind::While {
            condition: sqyre_domain::ConditionBlock {
                name: "forever".into(),
                match_mode: sqyre_domain::MatchMode::All,
                clauses: vec![],
            },
            max_iterations: 0,
            subactions: vec![Action::new(ActionKind::timed_wait(ScalarValue::Int(1)))],
        })]);
        execute_macro_with(
            &mut macro_,
            ExecDeps::new(&mut backend).while_max_iterations(budget),
        )
        .unwrap();
        assert_eq!(
            backend
                .log
                .iter()
                .filter(|e| e.as_str() == "sleep:1")
                .count(),
            budget as usize
        );
    }

    #[test]
    fn run_macro_rejects_cycles() {
        use crate::test_support::MapMacroLookup;
        use std::collections::BTreeMap;
        use std::sync::Arc;

        let mut a = Macro::new("A", 0, vec![]);
        a.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: "B".into(),
        })]);
        let mut b = Macro::new("B", 0, vec![]);
        b.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: "A".into(),
        })]);
        let lookup = MapMacroLookup {
            macros: BTreeMap::from([("A".into(), Arc::new(a.clone())), ("B".into(), Arc::new(b))]),
        };

        let mut backend = RecordingBackend::default();
        let err =
            execute_macro_with(&mut a, ExecDeps::new(&mut backend).macros(&lookup)).unwrap_err();
        assert!(
            err.to_string().contains("cycle"),
            "expected cycle error, got {err}"
        );
    }

    #[test]
    fn run_macro_respects_root_loop_count() {
        use crate::test_support::MapMacroLookup;
        use std::collections::BTreeMap;
        use std::sync::Arc;

        let mut helper = Macro::new("helper", 0, vec![]);
        // Root count 3 — must run children three times (not unwrap once).
        helper.root = Action {
            id: ActionId::root(),
            disabled: false,
            else_enabled: None,
            kind: ActionKind::Loop {
                name: "root".into(),
                count: ScalarValue::Int(3),
                subactions: vec![Action::new(ActionKind::timed_wait(ScalarValue::Int(1)))],
            },
        };
        let lookup = MapMacroLookup {
            macros: BTreeMap::from([("helper".into(), Arc::new(helper))]),
        };

        let mut backend = RecordingBackend::default();
        let mut macro_ = Macro::new("caller", 0, vec![]);
        macro_.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: "helper".into(),
        })]);
        execute_macro_with(&mut macro_, ExecDeps::new(&mut backend).macros(&lookup)).unwrap();
        assert_eq!(
            backend
                .log
                .iter()
                .filter(|e| e.as_str() == "sleep:1")
                .count(),
            3
        );
    }

    #[test]
    fn continue_key_wait_uses_continue_waiter() {
        use crate::test_support::ImmediateContinueWaiter;

        let waiter = ImmediateContinueWaiter::default();
        let mut backend = RecordingBackend::default();
        let mut macro_ = macro_of(vec![Action::new(ActionKind::continue_key_wait(
            "hold",
            vec![sqyre_domain::Key::F9],
            false,
        ))]);
        execute_macro_with(
            &mut macro_,
            ExecDeps::new(&mut backend).continue_waiter(&waiter),
        )
        .unwrap();
        let log = waiter.log.lock().unwrap();
        assert!(log.iter().any(|e| e.contains("f9")));
    }

    #[test]
    fn prompt_writes_answers_into_variables() {
        use crate::test_support::FixedAnswersPrompt;
        use sqyre_domain::{PromptQuestion, PromptQuestionKind};

        let prompt = FixedAnswersPrompt::ok(vec!["Game~Sword".into(), "hello".into()]);
        let mut backend = RecordingBackend::default();
        let mut macro_ = macro_of(vec![Action::new(ActionKind::Prompt {
            message: "Pick".into(),
            questions: vec![
                PromptQuestion {
                    label: "Item".into(),
                    variable_name: "Item".into(),
                    kind: PromptQuestionKind::Item,
                },
                PromptQuestion {
                    label: "Note".into(),
                    variable_name: "Note".into(),
                    kind: PromptQuestionKind::Text,
                },
            ],
        })]);
        execute_macro_with(&mut macro_, ExecDeps::new(&mut backend).run_prompt(&prompt)).unwrap();
        assert_eq!(*prompt.asked.lock().unwrap(), 1);
        assert_eq!(
            macro_.variables.get("Item").map(|v| v.as_display()),
            Some("Game~Sword".into())
        );
        assert_eq!(
            macro_.variables.get("Note").map(|v| v.as_display()),
            Some("hello".into())
        );
    }

    #[test]
    fn prompt_cancel_stops_the_run() {
        use crate::test_support::FixedAnswersPrompt;
        use sqyre_domain::{PromptQuestion, PromptQuestionKind};

        let prompt = FixedAnswersPrompt::cancel();
        let mut backend = RecordingBackend::default();
        let mut macro_ = macro_of(vec![
            Action::new(ActionKind::Prompt {
                message: String::new(),
                questions: vec![PromptQuestion {
                    label: String::new(),
                    variable_name: "X".into(),
                    kind: PromptQuestionKind::Text,
                }],
            }),
            Action::new(ActionKind::SetVariable {
                assignments: vec![VariableAssignment::new(
                    "Y",
                    ScalarValue::String("should-not-run".into()),
                )],
            }),
        ]);
        // Stopped is a clean end at the top level (same as continue-key stop).
        execute_macro_with(&mut macro_, ExecDeps::new(&mut backend).run_prompt(&prompt)).unwrap();
        assert!(macro_.variables.get("X").is_none());
        assert!(macro_.variables.get("Y").is_none());
    }

    fn focus(path: &str, title: &str) -> Action {
        Action::new(ActionKind::FocusWindow {
            process_path: path.into(),
            window_title: title.into(),
            previous: false,
        })
    }

    fn focus_previous() -> Action {
        Action::new(ActionKind::FocusWindow {
            process_path: String::new(),
            window_title: String::new(),
            previous: true,
        })
    }

    fn run_focus(
        focuser: &crate::test_support::RecordingWindowFocuser,
        actions: Vec<Action>,
    ) -> crate::error::Result<()> {
        let mut backend = RecordingBackend::default();
        let mut macro_ = macro_of(actions);
        execute_macro_with(
            &mut macro_,
            ExecDeps::new(&mut backend).window_focuser(focuser),
        )
    }

    #[test]
    fn focus_window_uses_focuser() {
        let focuser = crate::test_support::RecordingWindowFocuser::default();
        run_focus(&focuser, vec![focus("/usr/bin/app", "Title")]).unwrap();
        let log = focuser.log.lock().unwrap();
        assert_eq!(log.as_slice(), ["focus:/usr/bin/app:Title"]);
    }

    #[test]
    fn focus_previous_returns_to_window_before_last_focus_and_alternates() {
        let focuser = crate::test_support::RecordingWindowFocuser::focused_on("/bin/editor", "Doc");
        run_focus(
            &focuser,
            vec![
                focus("/bin/game", "Game"),
                focus_previous(),
                focus_previous(),
            ],
        )
        .unwrap();
        let log = focuser.log.lock().unwrap();
        assert_eq!(
            log.as_slice(),
            [
                "focus:/bin/game:Game",
                "focus:/bin/editor:Doc",
                "focus:/bin/game:Game"
            ]
        );
    }

    #[test]
    fn focus_already_focused_window_keeps_previous() {
        let focuser = crate::test_support::RecordingWindowFocuser::focused_on("/bin/editor", "Doc");
        run_focus(
            &focuser,
            vec![
                focus("/bin/game", "Game"),
                focus("/bin/game", "Game"),
                focus_previous(),
            ],
        )
        .unwrap();
        let log = focuser.log.lock().unwrap();
        assert_eq!(
            log.last().map(String::as_str),
            Some("focus:/bin/editor:Doc")
        );
    }

    #[test]
    fn focus_previous_without_earlier_focus_fails() {
        let focuser = crate::test_support::RecordingWindowFocuser::focused_on("/bin/editor", "Doc");
        let err = run_focus(&focuser, vec![focus_previous()]).unwrap_err();
        assert!(err.to_string().contains("no previous window"), "{err}");
        assert!(focuser.log.lock().unwrap().is_empty());
    }
}
