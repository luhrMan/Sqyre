//! Tree / log labels for [`ActionKind`].

use super::*;

impl ActionKind {
    pub fn display_name(&self) -> String {
        let label = self.action_type().label();
        match self {
            Self::Loop { name, .. }
            | Self::ForEachRow { name, .. }
            | Self::ForEachCell { name, .. } => named_branch_label(label, name),
            Self::ImageSearch(d) => named_branch_label(label, &d.name),
            Self::Ocr(d) => named_branch_label(label, &d.name),
            Self::FindPixel(d) => named_branch_label(label, &d.name),
            Self::While { condition, .. } | Self::Conditional { condition, .. } => {
                named_branch_label(label, &condition.name)
            }
            Self::NavigateKey { name, chord, .. } => {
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
            Self::Wait {
                mode: WaitMode::Timed,
                time,
                ..
            } => format!("Wait {}", time.as_display()),
            Self::Wait {
                mode: WaitMode::ContinueKey,
                message,
                ..
            } => {
                if message.trim().is_empty() {
                    "Wait for key".into()
                } else {
                    format!("Wait: {message}")
                }
            }
            Self::Prompt { message, questions } => {
                let n = questions.len();
                if message.trim().is_empty() {
                    format!("Prompt ({n})")
                } else {
                    format!("Prompt: {message}")
                }
            }
            Self::Move { point, .. } => format!("Move {}", point.display_label()),
            Self::Click { button, state } => {
                format!("Click {button} {state}")
            }
            Self::Key { key, state } => {
                format!("Key {key} {state}")
            }
            Self::Type { text, .. } => format!("Type {text}"),
            Self::SetVariable { assignments } => {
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
            Self::SaveVariable {
                variable_name,
                destination,
                ..
            } => format!("Save {variable_name} → {destination}"),
            Self::FocusWindow { previous: true, .. } => "Focus previous window".into(),
            Self::FocusWindow { window_title, .. } => {
                if window_title.trim().is_empty() {
                    "Focus window".into()
                } else {
                    format!("Focus {window_title}")
                }
            }
            Self::RunMacro { macro_name } => format!("Run {macro_name}"),
            Self::NavigateSelect(data) => {
                if data.program.is_empty() && data.atlas.is_empty() {
                    label.to_string()
                } else {
                    format!("{label}: {} · {}", data.program, data.atlas)
                }
            }
            Self::LoopJump { mode } => match mode {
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

    fn kind(key: &str) -> ActionKind {
        ActionKind::blank(ActionType::from_key(key).unwrap_or_else(|| panic!("no type {key}")))
    }

    #[test]
    fn display_name_navigate_key_variants() {
        let named = ActionKind::NavigateKey {
            name: "Inspect".into(),
            chord: vec![crate::Key::Ctrl, crate::Key::I],
            exit: false,
            subactions: Vec::new(),
        };
        assert!(named.display_name().contains("Inspect [ctrl+i]"));

        let unnamed = ActionKind::NavigateKey {
            name: String::new(),
            chord: vec![crate::Key::F9],
            exit: false,
            subactions: Vec::new(),
        };
        assert!(unnamed.display_name().ends_with("[f9]"));
        assert!(!unnamed.display_name().contains(':'));

        let no_chord = ActionKind::NavigateKey {
            name: "X".into(),
            chord: Vec::new(),
            exit: false,
            subactions: Vec::new(),
        };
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
        let click = kind("click").display_name();
        assert!(click.starts_with("Click "), "{click}");
        let key = kind("key").display_name();
        assert!(key.starts_with("Key "), "{key}");
        assert_eq!(
            ActionKind::FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous: true,
            }
            .display_name(),
            "Focus previous window"
        );
        assert_eq!(
            ActionKind::FocusWindow {
                process_path: String::new(),
                window_title: "Game".into(),
                previous: false,
            }
            .display_name(),
            "Focus Game"
        );
        assert_eq!(
            ActionKind::FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous: false,
            }
            .display_name(),
            "Focus window"
        );
        let run = kind("runmacro").display_name();
        assert!(run.starts_with("Run "), "{run}");
        assert_eq!(
            ActionKind::LoopJump {
                mode: LoopJumpMode::Break
            }
            .display_name(),
            "Break"
        );
        assert_eq!(
            ActionKind::LoopJump {
                mode: LoopJumpMode::Continue
            }
            .display_name(),
            "Continue"
        );
        // Continue-key wait with/without message.
        assert_eq!(
            ActionKind::continue_key_wait("", Vec::new(), false).display_name(),
            "Wait for key"
        );
        assert_eq!(
            ActionKind::continue_key_wait("check map", Vec::new(), false).display_name(),
            "Wait: check map"
        );
        // SetVariable lists assigned names, falls back to the bare label.
        assert!(!kind("setvariable").display_name().contains("Set ,"));
        assert_eq!(
            ActionKind::SetVariable {
                assignments: vec![VariableAssignment {
                    variable_name: "score".into(),
                    value: ScalarValue::Int(1),
                }]
            }
            .display_name(),
            "Set score"
        );
    }

    #[test]
    fn display_name_named_branches() {
        // Empty name → bare label; named → "Label: name".
        let bare = kind("loop").display_name();
        assert!(!bare.contains(':'), "{bare}");
        let named = ActionKind::Loop {
            name: "farm".into(),
            count: ScalarValue::Int(3),
            subactions: Vec::new(),
        }
        .display_name();
        assert!(named.ends_with(": farm"), "{named}");

        // While/Conditional label from the condition name.
        let cond = ActionKind::Conditional {
            condition: ConditionBlock {
                name: "hp low".into(),
                ..Default::default()
            },
            subactions: Vec::new(),
            else_actions: Vec::new(),
        }
        .display_name();
        assert!(cond.ends_with(": hp low"), "{cond}");

        // NavigateSelect shows program · atlas when set.
        let nav = ActionKind::NavigateSelect(Box::new(NavigateSelectData {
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
