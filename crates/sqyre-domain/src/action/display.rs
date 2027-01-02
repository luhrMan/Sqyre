//! Tree / log labels for [`ActionKind`].

use super::*;

impl ActionKind {
    pub fn display_name(&self) -> String {
        let label = self.action_type().label();
        match self {
            Self::Loop(Loop { name, .. })
            | Self::Conditional(Conditional { name, .. })
            | Self::ForEachRow(ForEachRow { name, .. })
            | Self::ForEachCell(ForEachCell { name, .. }) => named_branch_label(label, name),
            Self::ImageSearch(d) => named_branch_label(label, &d.name),
            Self::Ocr(d) => named_branch_label(label, &d.name),
            Self::FindPixel(d) => named_branch_label(label, &d.name),
            Self::NavigateKey(NavigateKey { name, chord, .. }) => {
                let chord_s = if chord.is_empty() {
                    "…".to_string()
                } else {
                    crate::join_keys(chord, "+")
                };
                if name.trim().is_empty() {
                    format!("{label} [{chord_s}]")
                } else {
                    format!("{label}: {name} [{chord_s}]")
                }
            }
            Self::Wait(Wait {
                mode: WaitMode::Timed,
                time,
                ..
            }) => format!("Wait {}", time.0.as_display()),
            Self::Wait(Wait {
                mode: WaitMode::ContinueKey,
                message,
                ..
            }) => {
                if message.trim().is_empty() {
                    "Wait for key".into()
                } else {
                    format!("Wait: {message}")
                }
            }
            Self::Prompt(Prompt { message, questions }) => {
                let n = questions.len();
                if message.trim().is_empty() {
                    format!("Prompt ({n})")
                } else {
                    format!("Prompt: {message}")
                }
            }
            Self::Move(Move { point, .. }) => format!("Move {}", point.display_label()),
            Self::FollowPath(FollowPath { path, .. }) => {
                format!("Follow Path {}", path.display_label())
            }
            Self::Press(press) => format!("Press {press}"),
            Self::Scroll(Scroll { direction }) => format!("Scroll {direction}"),
            Self::Type(Type { text, .. }) => format!("Type {text}"),
            Self::SetVariable(SetVariable { assignments }) => {
                let names: Vec<&str> = assignments
                    .iter()
                    .map(|a| a.variable_name.as_str())
                    .filter(|n| !n.is_empty())
                    .collect();
                if names.is_empty() {
                    label.to_string()
                } else {
                    format!("Set {}", names.join(", "))
                }
            }
            Self::SaveVariable(SaveVariable {
                variable_name,
                destination,
                ..
            }) => format!("Save {variable_name} → {destination}"),
            Self::FocusWindow(FocusWindow { previous: true, .. }) => "Focus previous window".into(),
            Self::FocusWindow(FocusWindow { window_title, .. }) => {
                if window_title.trim().is_empty() {
                    "Focus window".into()
                } else {
                    format!("Focus {window_title}")
                }
            }
            Self::RunMacro(RunMacro { macro_name }) => format!("Run {macro_name}"),
            Self::NavigateSelect(data) => {
                if data.program.is_empty() && data.atlas.is_empty() {
                    label.to_string()
                } else {
                    format!("{label}: {} · {}", data.program, data.atlas)
                }
            }
            Self::LoopJump(LoopJump { mode }) => match mode {
                LoopJumpMode::Break => "Break".into(),
                LoopJumpMode::Continue => "Continue".into(),
            },
        }
    }
}

fn named_branch_label(label: &str, name: &str) -> String {
    if name.trim().is_empty() || name == "root" {
        label.to_string()
    } else {
        format!("{label}: {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::test_support::blank_kind as kind;

    #[test]
    fn display_name_navigate_key_variants() {
        let named = ActionKind::NavigateKey(NavigateKey {
            name: "Inspect".into(),
            chord: vec![crate::Key::Ctrl, crate::Key::I],
            exit: false,
            subactions: Vec::new(),
        });
        assert!(named.display_name().contains("Inspect [ctrl+i]"));

        let unnamed = ActionKind::NavigateKey(NavigateKey {
            name: String::new(),
            chord: vec![crate::Key::F9],
            exit: false,
            subactions: Vec::new(),
        });
        assert!(unnamed.display_name().ends_with("[f9]"));
        assert!(!unnamed.display_name().contains(':'));

        let no_chord = ActionKind::NavigateKey(NavigateKey {
            name: "X".into(),
            chord: Vec::new(),
            exit: false,
            subactions: Vec::new(),
        });
        assert!(no_chord.display_name().contains('…'));
    }

    #[test]
    fn display_name_leaf_kinds() {
        assert_eq!(
            kind("wait").display_name(),
            format!(
                "Wait {}",
                ScalarValue::Int(DEFAULT_WAIT_TIME_MS).as_display()
            )
        );
        assert_eq!(kind("press").display_name(), "Press Left button Tap");
        assert_eq!(
            ActionKind::FocusWindow(FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous: true,
            })
            .display_name(),
            "Focus previous window"
        );
        assert_eq!(
            ActionKind::FocusWindow(FocusWindow {
                process_path: String::new(),
                window_title: "Game".into(),
                previous: false,
            })
            .display_name(),
            "Focus Game"
        );
        assert_eq!(
            ActionKind::FocusWindow(FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous: false,
            })
            .display_name(),
            "Focus window"
        );
        let run = kind("runmacro").display_name();
        assert!(run.starts_with("Run "), "{run}");
        assert_eq!(
            ActionKind::LoopJump(LoopJump {
                mode: LoopJumpMode::Break
            })
            .display_name(),
            "Break"
        );
        assert_eq!(
            ActionKind::LoopJump(LoopJump {
                mode: LoopJumpMode::Continue
            })
            .display_name(),
            "Continue"
        );
        // Continue-key wait with/without message.
        for (message, name) in [("", "Wait for key"), ("check map", "Wait: check map")] {
            let wait = ActionKind::Wait(Wait {
                mode: WaitMode::ContinueKey,
                message: message.into(),
                ..Wait::default()
            });
            assert_eq!(wait.display_name(), name);
        }
        // SetVariable lists assigned names, falls back to the bare label.
        assert!(!kind("setvariable").display_name().contains("Set ,"));
        assert_eq!(
            ActionKind::SetVariable(SetVariable {
                assignments: vec![VariableAssignment {
                    variable_name: "score".into(),
                    value: ScalarValue::Int(1),
                }]
            })
            .display_name(),
            "Set score"
        );
    }

    #[test]
    fn display_name_named_branches() {
        // Empty name → bare label; named → "Label: name".
        let bare = kind("loop").display_name();
        assert!(!bare.contains(':'), "{bare}");
        let named = ActionKind::Loop(Loop {
            name: "farm".into(),
            count: Some(crate::Count::Times(3)),
            condition: None,
            subactions: Vec::new(),
        })
        .display_name();
        assert!(named.ends_with(": farm"), "{named}");

        let cond = ActionKind::Conditional(Conditional {
            name: "hp low".into(),
            condition: Condition::default(),
            subactions: Vec::new(),
            else_actions: Vec::new(),
        })
        .display_name();
        assert!(cond.ends_with(": hp low"), "{cond}");

        // NavigateSelect shows program · atlas when set.
        let nav = ActionKind::NavigateSelect(Box::new(NavigateSelect {
            program: "Game".into(),
            atlas: "inv".into(),
            ..Default::default()
        }))
        .display_name();
        assert!(nav.ends_with(": Game · inv"), "{nav}");
        let nav_empty = kind("navigateselect").display_name();
        assert!(!nav_empty.contains('·'), "{nav_empty}");
    }
}
